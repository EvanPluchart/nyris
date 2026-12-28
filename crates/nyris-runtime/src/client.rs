//! Client du démon, partagé par la CLI et l'application : connexion
//! authentifiée et démarrage automatique du démon.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use nyris_protocol::v1::{self, Envelope, envelope::Kind, hello::Auth, request::Method};
use nyris_protocol::v1::{response::Result as Reply, terminal_stream_item};
use nyris_protocol::{FrameError, PROTOCOL_VERSION, read_frame, write_frame};
use prost::Message;
use tokio::sync::{broadcast, mpsc};
use tokio::time::{Instant, sleep, timeout};

use crate::mux::{Detacher, Mux};
use crate::{Endpoint, Paths, layout, token};

/// Connexion locale ouverte par [`open`].
#[cfg(unix)]
pub type LocalStream = tokio::net::UnixStream;
#[cfg(windows)]
pub type LocalStream = tokio::net::windows::named_pipe::NamedPipeClient;

/// Durée maximale d'une poignée de main, et de l'attente de l'EOF après `Shutdown`.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
/// Délai accordé au démon pour répondre quand rien ne dit qu'il démarre encore.
const START_TIMEOUT: Duration = Duration::from_secs(5);
/// Délai accordé au démon lancé par l'appel tant qu'il démarre (vivant, ou effacé devant un autre) :
/// sur une machine lente ou chargée, son démarrage dépasse `START_TIMEOUT`.
const START_LIMIT: Duration = Duration::from_secs(30);
const RETRY_EVERY: Duration = Duration::from_millis(50);

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("le démon Nyris ne tourne pas")]
    NotRunning,
    #[error("binaire du démon introuvable : {} (NYRIS_DAEMON_BIN pour un autre chemin)", .0.display())]
    DaemonBinaryMissing(PathBuf),
    #[error("connexion refusée par le démon : {0:?}")]
    Rejected(v1::RejectReason),
    #[error(
        "le démon lancé ne répond pas après {} s (voir {})",
        .secs,
        .logs_dir.join("daemon.log.*").display()
    )]
    StartTimeout { secs: u64, logs_dir: PathBuf },
    #[error("réponse inattendue du démon : {0}")]
    Protocol(String),
    /// Requête refusée par le démon (`not_found`, `busy`, `exited`…).
    #[error("{} ({})", .0.message, .0.code)]
    Daemon(v1::Error),
    #[error("erreur d'entrée/sortie : {0}")]
    Io(#[from] io::Error),
}

impl From<FrameError> for ClientError {
    fn from(e: FrameError) -> Self {
        match e {
            FrameError::Io(e) => ClientError::Io(e),
            // Démon arrêté au milieu d'une trame : « pas prêt », pas un bug.
            FrameError::Truncated => ClientError::Io(io::ErrorKind::UnexpectedEof.into()),
            e => ClientError::Protocol(e.to_string()),
        }
    }
}

/// Réponse à [`Connection::project_clone`].
#[derive(Debug, Clone, PartialEq)]
pub enum CloneReply {
    /// `dry_run` : nom et chemin que prendrait le clone.
    Plan(v1::ClonePlan),
    /// Clonage lancé : identifiant de l'opération.
    Started(String),
}

/// Réponse à [`Connection::review_create`].
#[derive(Debug, Clone, PartialEq)]
pub enum ReviewCreated {
    /// `dry_run` : titre, corps et base préremplis.
    Draft(v1::ReviewDraft),
    /// Création lancée : identifiant de l'opération.
    Started(String),
}

/// Pourquoi une connexion s'est fermée, selon [`Connection::closed`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClosedReason {
    /// Le démon a annoncé son arrêt (événement `ShuttingDown`).
    ShuttingDown,
    /// Fin de flux sans annonce : démon tué, ou arrêté en pleine trame.
    Eof,
    /// Erreur d'E/S ou de décodage, avec son message.
    Error(String),
}

/// Connexion authentifiée et multiplexée au démon : requêtes concurrentes,
/// événements et flux partagent la connexion (capacité `mux.v1`).
#[derive(Debug)]
pub struct Connection {
    ack: v1::HelloAck,
    mux: Mux,
    /// Prochain `stream_id` choisi par ce client (`terminal_attach`).
    next_stream: AtomicU64,
}

impl Connection {
    pub fn hello_ack(&self) -> &v1::HelloAck {
        &self.ack
    }

    /// Le démon annonce `capability` (`HelloAck.capabilities`).
    pub fn supports(&self, capability: &str) -> bool {
        self.ack.capabilities.iter().any(|c| c == capability)
    }

    pub async fn status(&self) -> Result<v1::Status, ClientError> {
        match self.request(Method::GetStatus(v1::GetStatus {})).await? {
            v1::response::Result::Status(status) => Ok(status),
            other => Err(ClientError::Protocol(format!("Status attendu : {other:?}"))),
        }
    }

    /// Envoie une requête et attend sa réponse ; plusieurs appels peuvent être
    /// en vol à la fois. Annulable à tout moment.
    pub async fn request(&self, method: Method) -> Result<v1::response::Result, ClientError> {
        self.mux.request(method).await
    }

    /// Événements reçus à partir de cet appel.
    pub fn events(&self) -> broadcast::Receiver<v1::Event> {
        self.mux.events()
    }

    /// Trames du flux `stream_id` reçues à partir de cet appel ; celles d'un
    /// flux sans abonné sont jetées. Un abonné qui laisse 64 trames en attente
    /// voit son flux fermé (`recv` rend `None`) : il se réattache pour repartir
    /// d'un instantané neuf. La connexion, elle, n'attend jamais un abonné.
    pub fn subscribe(&self, stream_id: u64) -> mpsc::Receiver<v1::StreamData> {
        self.mux.subscribe(stream_id)
    }

    /// Crée un terminal ; rend son identifiant. Avec un `workspace_id`, démon sans
    /// `CAP_LAYOUT_WORKSPACE` (J2 ignorerait le champ et mettrait le terminal dans `main`) : erreur
    /// `unknown_method`, sans rien envoyer.
    pub async fn terminal_create(&self, create: v1::TerminalCreate) -> Result<String, ClientError> {
        if !create.workspace_id.is_empty() {
            self.require(nyris_protocol::CAP_LAYOUT_WORKSPACE)?;
        }
        match self.request(Method::TerminalCreate(create)).await? {
            Reply::TerminalCreated(created) => Ok(created.terminal_id),
            other => Err(unexpected("TerminalCreated", other)),
        }
    }

    pub async fn terminal_list(&self) -> Result<Vec<v1::TerminalInfo>, ClientError> {
        match self
            .request(Method::TerminalList(v1::TerminalList {}))
            .await?
        {
            Reply::Terminals(terminals) => Ok(terminals.items),
            other => Err(unexpected("Terminals", other)),
        }
    }

    /// S'attache au terminal : l'instantané, puis les images. `cols`/`rows` : taille de la vue,
    /// appliquée quand ce client devient pilote (0 : jamais).
    pub async fn terminal_attach(
        &self,
        terminal_id: &str,
        cols: u16,
        rows: u16,
    ) -> Result<TerminalStream, ClientError> {
        // Abonné avant la requête : aucune trame du flux n'arrive sans destinataire.
        let stream_id = self.next_stream.fetch_add(1, Ordering::Relaxed) + 1;
        // Lâché sur un échec : le flux est retiré des deux côtés.
        let stream = TerminalStream {
            stream_id,
            rx: self.subscribe(stream_id),
            chunks: Vec::new(),
            next_seq: 0,
            detacher: self.mux.detacher(),
        };
        let attach = v1::TerminalAttach {
            terminal_id: terminal_id.into(),
            cols: cols.into(),
            rows: rows.into(),
            stream_id,
        };
        match self.request(Method::TerminalAttach(attach)).await? {
            Reply::TerminalAttached(_) => Ok(stream),
            other => Err(unexpected("TerminalAttached", other)),
        }
    }

    /// Octets tapés ; ce client devient pilote (sauf la CLI).
    pub async fn terminal_input(&self, terminal_id: &str, data: &[u8]) -> Result<(), ClientError> {
        let input = v1::TerminalInput {
            terminal_id: terminal_id.into(),
            data: data.to_vec(),
        };
        self.ok(Method::TerminalInput(input)).await
    }

    /// Ce client devient pilote et donne sa taille au terminal (sans effet pour la CLI).
    pub async fn terminal_resize(
        &self,
        terminal_id: &str,
        cols: u16,
        rows: u16,
    ) -> Result<(), ClientError> {
        let resize = v1::TerminalResize {
            terminal_id: terminal_id.into(),
            cols: cols.into(),
            rows: rows.into(),
        };
        self.ok(Method::TerminalResize(resize)).await
    }

    /// Lignes d'historique `start..start + count` (0 = juste au-dessus de l'écran), 500 au plus, avec le
    /// compteur et l'époque de l'historique au moment de la réponse.
    pub async fn terminal_scrollback(
        &self,
        terminal_id: &str,
        start: u32,
        count: u32,
    ) -> Result<v1::Rows, ClientError> {
        let scrollback = v1::TerminalScrollback {
            terminal_id: terminal_id.into(),
            start,
            count,
        };
        match self.request(Method::TerminalScrollback(scrollback)).await? {
            Reply::Rows(rows) => Ok(rows),
            other => Err(unexpected("Rows", other)),
        }
    }

    /// Correspondances de `query` dans l'écran et l'historique (voir `TerminalSearch`), les 1000 plus
    /// proches de l'écran au plus (`truncated` s'il y en a d'autres) ; `partial` si le démon n'a pas pu
    /// tout lire à temps. Motif invalide ou de plus de 1 Kio : erreur `bad_request`. Démon sans la capacité `terminal.search.v1` : erreur
    /// `unknown_method`, comme celle qu'il répondrait, sans rien envoyer.
    pub async fn terminal_search(
        &self,
        terminal_id: &str,
        query: &str,
        regex: bool,
        case_sensitive: bool,
    ) -> Result<v1::SearchResult, ClientError> {
        if !self.supports(nyris_protocol::CAP_TERMINAL_SEARCH) {
            return Err(ClientError::Daemon(v1::Error {
                code: "unknown_method".into(),
                message: "recherche non prise en charge par ce démon".into(),
            }));
        }
        let search = v1::TerminalSearch {
            terminal_id: terminal_id.into(),
            query: query.into(),
            regex,
            case_sensitive,
            max: 0,
        };
        match self.request(Method::TerminalSearch(search)).await? {
            Reply::SearchResult(result) => Ok(result),
            other => Err(unexpected("SearchResult", other)),
        }
    }

    /// Un programme tourne-t-il dans le terminal (voir `TerminalProbe`) ? Démon sans la capacité
    /// `terminal.probe.v1` : erreur `unknown_method`, sans rien envoyer.
    pub async fn terminal_probe(&self, terminal_id: &str) -> Result<v1::ProbeState, ClientError> {
        Ok(self.terminal_probe_full(terminal_id).await?.state())
    }

    /// `terminal_probe`, avec le nom court du processus au premier plan (`Probe.command`, J6a ; vide :
    /// inconnu ou démon plus ancien).
    pub async fn terminal_probe_full(&self, terminal_id: &str) -> Result<v1::Probe, ClientError> {
        if !self.supports(nyris_protocol::CAP_TERMINAL_PROBE) {
            return Err(ClientError::Daemon(v1::Error {
                code: "unknown_method".into(),
                message: "sonde non prise en charge par ce démon".into(),
            }));
        }
        let probe = v1::TerminalProbe {
            terminal_id: terminal_id.into(),
        };
        match self.request(Method::TerminalProbe(probe)).await? {
            Reply::Probe(probe) => Ok(probe),
            other => Err(unexpected("Probe", other)),
        }
    }

    /// Vivant : SIGHUP ; déjà sorti : le terminal est oublié.
    pub async fn terminal_kill(&self, terminal_id: &str) -> Result<(), ClientError> {
        let kill = v1::TerminalKill {
            terminal_id: terminal_id.into(),
            only_if_exited: false,
        };
        self.ok(Method::TerminalKill(kill)).await
    }

    /// Terminal sorti : oublié. Vivant (relancé par un autre client) : erreur `not_exited`, rien de
    /// tué.
    pub async fn terminal_kill_exited(&self, terminal_id: &str) -> Result<(), ClientError> {
        let kill = v1::TerminalKill {
            terminal_id: terminal_id.into(),
            only_if_exited: true,
        };
        self.ok(Method::TerminalKill(kill)).await
    }

    /// Terminal sorti : shell neuf, même identifiant et même historique.
    pub async fn terminal_relaunch(&self, terminal_id: &str) -> Result<(), ClientError> {
        let relaunch = v1::TerminalRelaunch {
            terminal_id: terminal_id.into(),
        };
        self.ok(Method::TerminalRelaunch(relaunch)).await
    }

    /// Efface écran et historique.
    pub async fn terminal_clear(&self, terminal_id: &str) -> Result<(), ClientError> {
        let clear = v1::TerminalClear {
            terminal_id: terminal_id.into(),
        };
        self.ok(Method::TerminalClear(clear)).await
    }

    /// Réinitialise l'émulateur (RIS).
    pub async fn terminal_reset(&self, terminal_id: &str) -> Result<(), ClientError> {
        let reset = v1::TerminalReset {
            terminal_id: terminal_id.into(),
        };
        self.ok(Method::TerminalReset(reset)).await
    }

    /// Sortie et code de la dernière commande finie (repères OSC 133 de l'intégration au shell).
    pub async fn terminal_last_output(
        &self,
        terminal_id: &str,
    ) -> Result<v1::LastOutput, ClientError> {
        let last = v1::TerminalLastOutput {
            terminal_id: terminal_id.into(),
        };
        match self.request(Method::TerminalLastOutput(last)).await? {
            Reply::LastOutput(last) => Ok(last),
            other => Err(unexpected("LastOutput", other)),
        }
    }

    /// Palette et taille de cellule de ce client, pour les terminaux qu'il pilote.
    pub async fn terminal_set_client_info(
        &self,
        info: v1::TerminalSetClientInfo,
    ) -> Result<(), ClientError> {
        self.ok(Method::TerminalSetClientInfo(info)).await
    }

    /// Disposition principale enregistrée (arbre opaque, JSON de l'application ; vide si aucune) et
    /// sa version. Requête sans nom, comme un ancien client.
    pub async fn layout_get(&self) -> Result<v1::Layout, ClientError> {
        self.layout_get_in("").await
    }

    /// Disposition `name` (`layout::MAIN`, `layout::FLOATING`). Démon sans `CAP_LAYOUT_NAMED` (il
    /// ignorerait le nom et rendrait la principale) : erreur `unknown_method` hors de la principale,
    /// sans rien envoyer.
    pub async fn layout_get_in(&self, name: &str) -> Result<v1::Layout, ClientError> {
        self.named_layouts(name)?;
        let get = v1::LayoutGet { name: name.into() };
        match self.request(Method::LayoutGet(get)).await? {
            Reply::Layout(layout) => Ok(layout),
            other => Err(unexpected("Layout", other)),
        }
    }

    /// Écrit la disposition principale ; rend sa nouvelle version. `expected` donnée et périmée
    /// (écriture d'un autre client entre-temps) : erreur `conflict`, rien d'écrit.
    pub async fn layout_set(
        &self,
        tree_json: &str,
        expected: Option<u64>,
    ) -> Result<u64, ClientError> {
        self.layout_set_in("", tree_json, expected).await
    }

    /// `layout_set` de la disposition `name`. Démon sans `CAP_LAYOUT_NAMED` (il écraserait la
    /// principale) : erreur `unknown_method` hors de la principale, sans rien envoyer.
    pub async fn layout_set_in(
        &self,
        name: &str,
        tree_json: &str,
        expected: Option<u64>,
    ) -> Result<u64, ClientError> {
        self.named_layouts(name)?;
        let set = v1::LayoutSet {
            tree_json: tree_json.into(),
            expected_version: expected,
            name: name.into(),
        };
        match self.request(Method::LayoutSet(set)).await? {
            Reply::Layout(layout) => Ok(layout.version),
            other => Err(unexpected("Layout", other)),
        }
    }

    /// `name` est la principale, ou le démon connaît les dispositions nommées ; une disposition d'espace
    /// ou la barre exige en plus `CAP_LAYOUT_WORKSPACE`, `ui.windows` `CAP_LAYOUT_TABS`.
    fn named_layouts(&self, name: &str) -> Result<(), ClientError> {
        let cap = if name == layout::WINDOWS {
            nyris_protocol::CAP_LAYOUT_TABS
        } else if name == layout::SIDEBAR || layout::layout_workspace_id(name).is_some() {
            nyris_protocol::CAP_LAYOUT_WORKSPACE
        } else {
            nyris_protocol::CAP_LAYOUT_NAMED
        };
        if name.is_empty() || name == layout::MAIN || self.supports(cap) {
            return Ok(());
        }
        Err(ClientError::Daemon(v1::Error {
            code: "unknown_method".into(),
            message: format!("disposition {name} non prise en charge par ce démon"),
        }))
    }

    async fn ok(&self, method: Method) -> Result<(), ClientError> {
        match self.request(method).await? {
            Reply::Ok(_) => Ok(()),
            other => Err(unexpected("Ok", other)),
        }
    }

    /// Le démon annonce `capability` ; sinon erreur `unknown_method`, comme celle qu'il répondrait.
    fn require(&self, capability: &str) -> Result<(), ClientError> {
        if self.supports(capability) {
            return Ok(());
        }
        Err(ClientError::Daemon(v1::Error {
            code: "unknown_method".into(),
            message: format!("{capability} non pris en charge par ce démon"),
        }))
    }

    /// Requête de projets : démon sans `CAP_PROJECT` (J2) → `unknown_method`, rien d'envoyé.
    async fn project_request(&self, method: Method) -> Result<Reply, ClientError> {
        self.require(nyris_protocol::CAP_PROJECT)?;
        self.request(method).await
    }

    async fn project_ok(&self, method: Method) -> Result<(), ClientError> {
        match self.project_request(method).await? {
            Reply::Ok(_) => Ok(()),
            other => Err(unexpected("Ok", other)),
        }
    }

    async fn project_created(&self, method: Method) -> Result<v1::Created, ClientError> {
        match self.project_request(method).await? {
            Reply::Created(created) => Ok(created),
            other => Err(unexpected("Created", other)),
        }
    }

    /// Instantané des groupes, projets et espaces. Les méthodes de projets qui suivent échouent toutes
    /// en `unknown_method`, sans rien envoyer, face à un démon sans `CAP_PROJECT`.
    pub async fn project_list(&self) -> Result<v1::ProjectSnapshot, ClientError> {
        match self
            .project_request(Method::ProjectList(v1::ProjectList {}))
            .await?
        {
            Reply::ProjectSnapshot(snapshot) => Ok(snapshot),
            other => Err(unexpected("ProjectSnapshot", other)),
        }
    }

    /// Déclare le dépôt (ou, `as_folder`, le dossier) `path` ; déjà déclaré : son identifiant et
    /// `already_known`.
    pub async fn project_add(
        &self,
        path: &str,
        as_folder: bool,
    ) -> Result<v1::Created, ClientError> {
        let add = v1::ProjectAdd {
            path: path.into(),
            as_folder,
        };
        self.project_created(Method::ProjectAdd(add)).await
    }

    /// Crée le dossier `parent/name` et le déclare (`kind` vide : dépôt git).
    pub async fn project_create(
        &self,
        parent: &str,
        name: &str,
        kind: &str,
    ) -> Result<v1::Created, ClientError> {
        let create = v1::ProjectCreate {
            parent: parent.into(),
            name: name.into(),
            kind: kind.into(),
        };
        self.project_created(Method::ProjectCreate(create)).await
    }

    /// Oublie le projet (rien n'est effacé du disque) ; ses terminaux sont fermés.
    pub async fn project_remove(&self, project_id: &str) -> Result<(), ClientError> {
        let remove = v1::ProjectRemove {
            project_id: project_id.into(),
        };
        self.project_ok(Method::ProjectRemove(remove)).await
    }

    pub async fn project_update(&self, update: v1::ProjectUpdate) -> Result<(), ClientError> {
        self.project_ok(Method::ProjectUpdate(update)).await
    }

    /// Modifie un groupe, ou le crée (`group_id` vide) ; rend son identifiant.
    pub async fn group_update(&self, update: v1::GroupUpdate) -> Result<v1::Created, ClientError> {
        self.project_created(Method::GroupUpdate(update)).await
    }

    pub async fn group_remove(&self, group_id: &str) -> Result<(), ClientError> {
        let remove = v1::GroupRemove {
            group_id: group_id.into(),
        };
        self.project_ok(Method::GroupRemove(remove)).await
    }

    pub async fn workspace_update(&self, update: v1::WorkspaceUpdate) -> Result<(), ClientError> {
        // Un démon sans `forge.v1` ignorerait les liens sans rien dire.
        if update.linked_review.is_some() || update.linked_issue.is_some() {
            self.require(nyris_protocol::CAP_FORGE)?;
        }
        self.project_ok(Method::WorkspaceUpdate(update)).await
    }

    /// Oublie un espace disparu (`not_gone` s'il est encore là) ou un espace de groupe.
    pub async fn workspace_forget(&self, workspace_id: &str) -> Result<(), ClientError> {
        let forget = v1::WorkspaceForget {
            workspace_id: workspace_id.into(),
        };
        self.project_ok(Method::WorkspaceForget(forget)).await
    }

    /// Espace actif de ce client (`""` : hors projet).
    pub async fn workspace_activate(&self, workspace_id: &str) -> Result<(), ClientError> {
        let activate = v1::WorkspaceActivate {
            workspace_id: workspace_id.into(),
        };
        self.project_ok(Method::WorkspaceActivate(activate)).await
    }

    /// Relit git pour le projet (`""` : tous).
    pub async fn project_refresh(&self, project_id: &str) -> Result<(), ClientError> {
        let refresh = v1::ProjectRefresh {
            project_id: project_id.into(),
        };
        self.project_ok(Method::ProjectRefresh(refresh)).await
    }

    /// Importe (ou, `dry_run`, simule l'import de) l'état d'Orca.
    pub async fn import_orca(
        &self,
        import: v1::ImportOrca,
    ) -> Result<v1::OrcaImportReport, ClientError> {
        match self.project_request(Method::ImportOrca(import)).await? {
            Reply::OrcaImportReport(report) => Ok(report),
            other => Err(unexpected("OrcaImportReport", other)),
        }
    }

    /// Parcourt un dossier (`dry_run` : ses dépôts seulement), puis ajoute ses dépôts (J3d). Démon
    /// trop ancien : `unknown_method`.
    pub async fn scan_folder(&self, req: v1::ScanFolder) -> Result<v1::FolderScan, ClientError> {
        match self.project_request(Method::ScanFolder(req)).await? {
            Reply::FolderScan(scan) => Ok(scan),
            other => Err(unexpected("FolderScan", other)),
        }
    }

    /// Rangs posés d'un coup (J3d) ; démon J3b : `unknown_method`.
    pub async fn rank_update(&self, ranks: Vec<v1::Rank>) -> Result<(), ClientError> {
        self.project_ok(Method::RankUpdate(v1::RankUpdate { ranks }))
            .await
    }

    /// Requête de worktrees : démon sans `CAP_WORKTREE` (J3b) → `unknown_method`, rien d'envoyé.
    async fn worktree_request(&self, method: Method) -> Result<Reply, ClientError> {
        self.require(nyris_protocol::CAP_WORKTREE)?;
        self.request(method).await
    }

    async fn worktree_ok(&self, method: Method) -> Result<(), ClientError> {
        match self.worktree_request(method).await? {
            Reply::Ok(_) => Ok(()),
            other => Err(unexpected("Ok", other)),
        }
    }

    /// Opération lancée : son identifiant (son issue arrive par `OperationDone`).
    async fn worktree_started(&self, method: Method) -> Result<String, ClientError> {
        match self.worktree_request(method).await? {
            Reply::OperationStarted(started) => Ok(started.op_id),
            other => Err(unexpected("OperationStarted", other)),
        }
    }

    /// Requête git : démon sans `CAP_GIT` → `unknown_method`, rien d'envoyé.
    async fn git_request(&self, method: Method) -> Result<Reply, ClientError> {
        self.require(nyris_protocol::CAP_GIT)?;
        self.request(method).await
    }

    async fn git_ok(&self, method: Method) -> Result<(), ClientError> {
        match self.git_request(method).await? {
            Reply::Ok(_) => Ok(()),
            other => Err(unexpected("Ok", other)),
        }
    }

    /// Opération git lancée : son identifiant (son issue arrive par `OperationDone`).
    async fn git_started(&self, method: Method) -> Result<String, ClientError> {
        match self.git_request(method).await? {
            Reply::OperationStarted(started) => Ok(started.op_id),
            other => Err(unexpected("OperationStarted", other)),
        }
    }

    /// Espaces suivis par cette connexion (remplace l'ensemble précédent) ; `selected` : espace de la
    /// fenêtre focalisée, `visible` : espaces montrés par une fenêtre (cadence des hébergeurs).
    pub async fn git_watch(
        &self,
        ids: Vec<String>,
        selected: String,
        visible: Vec<String>,
    ) -> Result<(), ClientError> {
        let watch = v1::GitWatch {
            workspace_ids: ids,
            selected,
            visible,
        };
        self.git_ok(Method::GitWatch(watch)).await
    }

    pub async fn git_status_get(&self, ws: &str) -> Result<v1::GitStatus, ClientError> {
        let get = v1::GitStatusGet {
            workspace_id: ws.into(),
        };
        match self.git_request(Method::GitStatusGet(get)).await? {
            Reply::GitStatus(status) => Ok(status),
            other => Err(unexpected("GitStatus", other)),
        }
    }

    pub async fn git_stage(&self, req: v1::GitStage) -> Result<(), ClientError> {
        self.git_ok(Method::GitStage(req)).await
    }

    pub async fn git_discard(&self, req: v1::GitDiscard) -> Result<(), ClientError> {
        self.git_ok(Method::GitDiscard(req)).await
    }

    /// Lance la validation ; rend l'identifiant de l'opération.
    pub async fn git_commit(&self, req: v1::GitCommit) -> Result<String, ClientError> {
        self.git_started(Method::GitCommit(req)).await
    }

    pub async fn git_remote_op(&self, req: v1::GitRemoteOp) -> Result<String, ClientError> {
        self.git_started(Method::GitRemoteOp(req)).await
    }

    pub async fn git_ref_op(&self, req: v1::GitRefOp) -> Result<String, ClientError> {
        self.git_started(Method::GitRefOp(req)).await
    }

    /// Plan d'annulation de la dernière action (`dry_run`), ou son exécution.
    pub async fn git_undo(&self, req: v1::GitUndo) -> Result<v1::UndoPlan, ClientError> {
        match self.git_request(Method::GitUndo(req)).await? {
            Reply::UndoPlan(plan) => Ok(plan),
            other => Err(unexpected("UndoPlan", other)),
        }
    }

    /// Ouvre le graphe de l'emplacement de l'espace (ou renouvelle son bail) : ses infos.
    pub async fn git_graph_open(
        &self,
        req: v1::GitGraphOpen,
    ) -> Result<v1::GraphInfo, ClientError> {
        match self.git_request(Method::GitGraphOpen(req)).await? {
            Reply::GraphInfo(info) => Ok(info),
            other => Err(unexpected("GraphInfo", other)),
        }
    }

    /// Lignes `from..from + count` du graphe ; expiré : `not_found`, à rouvrir.
    pub async fn git_graph_rows(
        &self,
        graph_id: &str,
        from: u32,
        count: u32,
    ) -> Result<v1::GraphRows, ClientError> {
        let rows = v1::GitGraphRows {
            graph_id: graph_id.into(),
            from,
            count,
        };
        match self.git_request(Method::GitGraphRows(rows)).await? {
            Reply::GraphRows(rows) => Ok(rows),
            other => Err(unexpected("GraphRows", other)),
        }
    }

    pub async fn git_graph_search(
        &self,
        req: v1::GitGraphSearch,
    ) -> Result<v1::GraphMatches, ClientError> {
        match self.git_request(Method::GitGraphSearch(req)).await? {
            Reply::GraphMatches(m) => Ok(m),
            other => Err(unexpected("GraphMatches", other)),
        }
    }

    pub async fn git_commit_get(
        &self,
        req: v1::GitCommitGet,
    ) -> Result<v1::CommitDetail, ClientError> {
        match self.git_request(Method::GitCommitGet(req)).await? {
            Reply::CommitDetail(d) => Ok(d),
            other => Err(unexpected("CommitDetail", other)),
        }
    }

    pub async fn git_merge_preview(
        &self,
        req: v1::GitMergePreview,
    ) -> Result<v1::MergePreview, ClientError> {
        match self.git_request(Method::GitMergePreview(req)).await? {
            Reply::MergePreview(p) => Ok(p),
            other => Err(unexpected("MergePreview", other)),
        }
    }

    /// Requête d'hébergeur : démon sans `CAP_FORGE` → `unknown_method`, rien d'envoyé.
    async fn forge_request(&self, method: Method) -> Result<Reply, ClientError> {
        self.require(nyris_protocol::CAP_FORGE)?;
        self.request(method).await
    }

    async fn forge_ok(&self, method: Method) -> Result<(), ClientError> {
        match self.forge_request(method).await? {
            Reply::Ok(_) => Ok(()),
            other => Err(unexpected("Ok", other)),
        }
    }

    /// Hôtes du projet et ses PR ouvertes (cache).
    pub async fn forge_status(&self, project_id: &str) -> Result<v1::ForgeState, ClientError> {
        let status = v1::ForgeStatus {
            project_id: project_id.into(),
            cached: false,
        };
        match self.forge_request(Method::ForgeStatus(status)).await? {
            Reply::ForgeState(state) => Ok(state),
            other => Err(unexpected("ForgeState", other)),
        }
    }

    /// PR ouvertes du projet, du cache du démon seul (`ForgeStatus { cached }`) : ni détection ni réseau,
    /// lisibles hors d'un geste.
    pub async fn open_reviews(
        &self,
        project_id: &str,
    ) -> Result<Vec<v1::ReviewSummary>, ClientError> {
        let status = v1::ForgeStatus {
            project_id: project_id.into(),
            cached: true,
        };
        match self.forge_request(Method::ForgeStatus(status)).await? {
            Reply::ForgeState(state) => Ok(state.open_reviews),
            other => Err(unexpected("ForgeState", other)),
        }
    }

    pub async fn review_get(&self, req: v1::ReviewGet) -> Result<v1::Review, ClientError> {
        match self.forge_request(Method::ReviewGet(req)).await? {
            Reply::Review(review) => Ok(*review),
            other => Err(unexpected("Review", other)),
        }
    }

    pub async fn review_action(&self, req: v1::ReviewAction) -> Result<(), ClientError> {
        self.forge_ok(Method::ReviewAction(req)).await
    }

    /// `dry_run` : brouillon prérempli ; sinon création lancée.
    pub async fn review_create(&self, req: v1::ReviewCreate) -> Result<ReviewCreated, ClientError> {
        match self.forge_request(Method::ReviewCreate(req)).await? {
            Reply::ReviewDraft(draft) => Ok(ReviewCreated::Draft(draft)),
            Reply::OperationStarted(started) => Ok(ReviewCreated::Started(started.op_id)),
            other => Err(unexpected("ReviewDraft ou OperationStarted", other)),
        }
    }

    pub async fn checks_get(&self, req: v1::ChecksGet) -> Result<v1::Checks, ClientError> {
        match self.forge_request(Method::ChecksGet(req)).await? {
            Reply::Checks(checks) => Ok(checks),
            other => Err(unexpected("Checks", other)),
        }
    }

    pub async fn check_log_get(&self, req: v1::CheckLogGet) -> Result<v1::CheckLog, ClientError> {
        match self.forge_request(Method::CheckLogGet(req)).await? {
            Reply::CheckLog(log) => Ok(log),
            other => Err(unexpected("CheckLog", other)),
        }
    }

    pub async fn work_item_search(
        &self,
        req: v1::WorkItemSearch,
    ) -> Result<v1::WorkItems, ClientError> {
        match self.forge_request(Method::WorkItemSearch(req)).await? {
            Reply::WorkItems(items) => Ok(items),
            other => Err(unexpected("WorkItems", other)),
        }
    }

    /// Relecture demandée hors cadence ; rend aussitôt.
    pub async fn forge_refresh(&self, req: v1::ForgeRefresh) -> Result<(), ClientError> {
        self.forge_ok(Method::ForgeRefresh(req)).await
    }

    /// Liste des fichiers d'un diff (J5b).
    pub async fn git_diff_list(
        &self,
        source: v1::DiffSource,
    ) -> Result<v1::DiffSummary, ClientError> {
        let list = v1::GitDiffList {
            source: Some(source),
        };
        match self.git_request(Method::GitDiffList(list)).await? {
            Reply::DiffSummary(summary) => Ok(summary),
            other => Err(unexpected("DiffSummary", other)),
        }
    }

    pub async fn git_diff_file(&self, req: v1::GitDiffFile) -> Result<v1::DiffPatch, ClientError> {
        match self.git_request(Method::GitDiffFile(req)).await? {
            Reply::DiffPatch(patch) => Ok(patch),
            other => Err(unexpected("DiffPatch", other)),
        }
    }

    pub async fn git_blob_get(&self, req: v1::GitBlobGet) -> Result<v1::Blob, ClientError> {
        match self.git_request(Method::GitBlobGet(req)).await? {
            Reply::Blob(blob) => Ok(blob),
            other => Err(unexpected("Blob", other)),
        }
    }

    async fn review_notes(&self, method: Method) -> Result<v1::ReviewNotes, ClientError> {
        match self.git_request(method).await? {
            Reply::ReviewNotes(notes) => Ok(notes),
            other => Err(unexpected("ReviewNotes", other)),
        }
    }

    pub async fn review_note_list(&self, ws: &str) -> Result<v1::ReviewNotes, ClientError> {
        let list = v1::ReviewNoteList {
            workspace_id: ws.into(),
        };
        self.review_notes(Method::ReviewNoteList(list)).await
    }

    pub async fn review_note_set(
        &self,
        req: v1::ReviewNoteSet,
    ) -> Result<v1::ReviewNotes, ClientError> {
        self.review_notes(Method::ReviewNoteSet(req)).await
    }

    async fn conflict(&self, method: Method) -> Result<v1::Conflict, ClientError> {
        match self.git_request(method).await? {
            Reply::Conflict(conflict) => Ok(conflict),
            other => Err(unexpected("Conflict", other)),
        }
    }

    pub async fn git_conflict_get(
        &self,
        ws: &str,
        path: &str,
    ) -> Result<v1::Conflict, ClientError> {
        let get = v1::GitConflictGet {
            workspace_id: ws.into(),
            path: path.into(),
        };
        self.conflict(Method::GitConflictGet(get)).await
    }

    pub async fn git_conflict_resolve(
        &self,
        req: v1::GitConflictResolve,
    ) -> Result<v1::Conflict, ClientError> {
        self.conflict(Method::GitConflictResolve(req)).await
    }

    /// Requête d'entretien (J5e) : démon sans `CAP_UPKEEP` → `unknown_method`, rien d'envoyé.
    async fn upkeep_request(&self, method: Method) -> Result<Reply, ClientError> {
        self.require(nyris_protocol::CAP_UPKEEP)?;
        self.request(method).await
    }

    async fn upkeep_ok(&self, method: Method) -> Result<(), ClientError> {
        match self.upkeep_request(method).await? {
            Reply::Ok(_) => Ok(()),
            other => Err(unexpected("Ok", other)),
        }
    }

    /// Ports à l'écoute attribués à `ws` (vide : à tous les espaces) ; `rescan` relit avant de répondre.
    pub async fn ports_list(&self, ws: &str, rescan: bool) -> Result<v1::Ports, ClientError> {
        let list = v1::PortsList {
            workspace_id: ws.into(),
            rescan,
        };
        match self.upkeep_request(Method::PortsList(list)).await? {
            Reply::Ports(ports) => Ok(ports),
            other => Err(unexpected("Ports", other)),
        }
    }

    /// Arrête le processus d'identité `(pid, start)` ; une identité périmée est refusée par le démon.
    pub async fn port_kill(&self, pid: u32, start: u64) -> Result<(), ClientError> {
        self.upkeep_ok(Method::PortKill(v1::PortKill { pid, start }))
            .await
    }

    /// Mesure l'espace disque de `ids` (vide : tous) ; rend l'identifiant de l'opération.
    pub async fn space_scan(&self, ids: Vec<String>) -> Result<String, ClientError> {
        let scan = v1::SpaceScan { workspace_ids: ids };
        match self.upkeep_request(Method::SpaceScan(scan)).await? {
            Reply::OperationStarted(started) => Ok(started.op_id),
            other => Err(unexpected("OperationStarted", other)),
        }
    }

    /// Dernier relevé d'espace disque de chaque espace, sans relire le disque.
    pub async fn space_report_get(&self) -> Result<v1::SpaceReport, ClientError> {
        match self
            .upkeep_request(Method::SpaceReportGet(v1::SpaceReportGet {}))
            .await?
        {
            Reply::SpaceReport(report) => Ok(report),
            other => Err(unexpected("SpaceReport", other)),
        }
    }

    /// Remplace la règle de nettoyage automatique.
    pub async fn cleanup_policy_set(&self, p: v1::CleanupPolicy) -> Result<(), ClientError> {
        let set = v1::CleanupPolicySet { policy: Some(p) };
        self.upkeep_ok(Method::CleanupPolicySet(set)).await
    }

    /// Plan de nettoyage ; `refresh` relit les preuves au lieu de rendre le plan en mémoire.
    pub async fn cleanup_preview(&self, refresh: bool) -> Result<v1::CleanupPlan, ClientError> {
        let preview = v1::CleanupPreview { refresh };
        match self.upkeep_request(Method::CleanupPreview(preview)).await? {
            Reply::CleanupPlan(plan) => Ok(plan),
            other => Err(unexpected("CleanupPlan", other)),
        }
    }

    /// Exécute ce que le client a validé : rien ne disparaît sans cet appel. Rend l'identifiant du lot, que
    /// porte l'`UpkeepChanged` de sa fin (vide : démon plus ancien, qui ne le dit pas).
    pub async fn cleanup_run(&self, req: v1::CleanupRun) -> Result<String, ClientError> {
        match self.upkeep_request(Method::CleanupRun(req)).await? {
            Reply::CleanupStarted(started) => Ok(started.batch_id),
            Reply::Ok(_) => Ok(String::new()),
            other => Err(unexpected("CleanupStarted", other)),
        }
    }

    /// Requête d'agents (J6a) : démon sans `CAP_AGENT` → `unknown_method`, rien d'envoyé.
    async fn agent_request(&self, method: Method) -> Result<Reply, ClientError> {
        self.require(nyris_protocol::CAP_AGENT)?;
        self.request(method).await
    }

    async fn agent_catalog_reply(&self, method: Method) -> Result<v1::AgentCatalog, ClientError> {
        match self.agent_request(method).await? {
            Reply::AgentReply(v1::AgentReply {
                kind: Some(v1::agent_reply::Kind::Catalog(catalog)),
            }) => Ok(catalog),
            other => Err(unexpected("AgentCatalog", other)),
        }
    }

    /// Catalogue des agents (installés, activés, défaut), sans redétecter si la dernière détection a
    /// moins de 5 min.
    pub async fn agent_catalog(&self) -> Result<v1::AgentCatalog, ClientError> {
        self.agent_catalog_reply(Method::AgentCatalogGet(v1::AgentCatalogGet {}))
            .await
    }

    /// Catalogue après détection ; `force` redétecte même si la dernière a moins de 5 min.
    pub async fn agent_detect(&self, force: bool) -> Result<v1::AgentCatalog, ClientError> {
        self.agent_catalog_reply(Method::AgentDetect(v1::AgentDetect { force }))
            .await
    }

    /// État de l'agent de chaque terminal qui en a un.
    pub async fn agent_states(&self) -> Result<Vec<v1::TerminalAgent>, ClientError> {
        match self
            .agent_request(Method::AgentStatesGet(v1::AgentStatesGet {}))
            .await?
        {
            Reply::AgentReply(v1::AgentReply {
                kind: Some(v1::agent_reply::Kind::States(states)),
            }) => Ok(states.items),
            other => Err(unexpected("AgentStates", other)),
        }
    }

    /// État des intégrations de Claude et Codex (J6b).
    pub async fn agent_integrations(&self) -> Result<Vec<v1::AgentIntegration>, ClientError> {
        match self
            .agent_request(Method::AgentIntegrationGet(v1::AgentIntegrationGet {}))
            .await?
        {
            Reply::AgentIntegrations(list) => Ok(list.items),
            other => Err(unexpected("AgentIntegrations", other)),
        }
    }

    /// Active ou coupe l'intégration de `agent` pour `account_id` (vide : le compte du système) ; rend
    /// l'état de toutes les intégrations.
    pub async fn agent_integration_set(
        &self,
        agent: &str,
        account_id: &str,
        enabled: bool,
    ) -> Result<Vec<v1::AgentIntegration>, ClientError> {
        let set = v1::AgentIntegrationSet {
            agent: agent.to_owned(),
            account_id: account_id.to_owned(),
            enabled,
        };
        match self.agent_request(Method::AgentIntegrationSet(set)).await? {
            Reply::AgentIntegrations(list) => Ok(list.items),
            other => Err(unexpected("AgentIntegrations", other)),
        }
    }

    async fn agent_terminal_request(&self, method: Method) -> Result<(), ClientError> {
        match self.agent_request(method).await? {
            Reply::Ok(_) => Ok(()),
            other => Err(unexpected("Ok", other)),
        }
    }

    /// « Lancer quand même » : la commande d'agent en attente du terminal est écrite tout de suite.
    pub async fn agent_launch_now(&self, terminal_id: &str) -> Result<(), ClientError> {
        let terminal_id = terminal_id.to_owned();
        self.agent_terminal_request(Method::AgentLaunchNow(v1::AgentLaunchNow { terminal_id }))
            .await
    }

    /// « Réessayer » : la reprise de la session ouverte du terminal est refaite.
    pub async fn agent_resume(&self, terminal_id: &str) -> Result<(), ClientError> {
        let terminal_id = terminal_id.to_owned();
        self.agent_terminal_request(Method::AgentResume(v1::AgentResume { terminal_id }))
            .await
    }

    /// « Fermer » : le bandeau du terminal est effacé pour tous les clients.
    pub async fn agent_banner_dismiss(&self, terminal_id: &str) -> Result<(), ClientError> {
        let terminal_id = terminal_id.to_owned();
        self.agent_terminal_request(Method::AgentBannerDismiss(v1::AgentBannerDismiss {
            terminal_id,
        }))
        .await
    }

    /// Événement de hook d'agent (`nyris hook`), réduit par la CLI.
    pub async fn agent_hook_event(&self, ev: v1::AgentHookEvent) -> Result<(), ClientError> {
        match self
            .agent_request(Method::AgentHookEvent(Box::new(ev)))
            .await?
        {
            Reply::Ok(_) => Ok(()),
            other => Err(unexpected("Ok", other)),
        }
    }

    /// Annule une opération en cours. Les méthodes de worktrees qui suivent échouent toutes en
    /// `unknown_method`, sans rien envoyer, face à un démon sans `CAP_WORKTREE`.
    pub async fn operation_cancel(&self, op_id: &str) -> Result<(), ClientError> {
        let cancel = v1::OperationCancel {
            op_id: op_id.into(),
        };
        self.worktree_ok(Method::OperationCancel(cancel)).await
    }

    /// Lance la création d'un espace ; rend l'identifiant de l'opération.
    pub async fn workspace_create(&self, req: v1::WorkspaceCreate) -> Result<String, ClientError> {
        // Un démon sans `forge.v1` créerait un espace ordinaire au lieu de celui de la PR.
        if !req.from_review.is_empty() || !req.from_issue.is_empty() {
            self.require(nyris_protocol::CAP_FORGE)?;
        }
        self.worktree_started(Method::WorkspaceCreate(req)).await
    }

    /// Nom, branche, chemin, base et setup que prendrait l'espace.
    pub async fn workspace_create_preview(
        &self,
        req: v1::WorkspaceCreatePreview,
    ) -> Result<v1::CreatePreview, ClientError> {
        match self
            .worktree_request(Method::WorkspaceCreatePreview(req))
            .await?
        {
            Reply::CreatePreview(preview) => Ok(preview),
            other => Err(unexpected("CreatePreview", other)),
        }
    }

    /// Références du projet qui correspondent à `query`.
    pub async fn ref_search(
        &self,
        project_id: &str,
        query: &str,
    ) -> Result<Vec<v1::Ref>, ClientError> {
        let search = v1::RefSearch {
            project_id: project_id.into(),
            query: query.into(),
        };
        match self.worktree_request(Method::RefSearch(search)).await? {
            Reply::RefList(list) => Ok(list.refs),
            other => Err(unexpected("RefList", other)),
        }
    }

    /// Ce que la suppression de l'espace emporterait.
    pub async fn workspace_delete_check(
        &self,
        workspace_id: &str,
    ) -> Result<v1::DeleteCheck, ClientError> {
        let check = v1::WorkspaceDeleteCheck {
            workspace_id: workspace_id.into(),
        };
        match self
            .worktree_request(Method::WorkspaceDeleteCheck(check))
            .await?
        {
            Reply::DeleteCheck(check) => Ok(check),
            other => Err(unexpected("DeleteCheck", other)),
        }
    }

    /// Lance la suppression d'un espace ; rend l'identifiant de l'opération.
    pub async fn workspace_delete(&self, req: v1::WorkspaceDelete) -> Result<String, ClientError> {
        self.worktree_started(Method::WorkspaceDelete(req)).await
    }

    pub async fn branch_delete(&self, project_id: &str, branch: &str) -> Result<(), ClientError> {
        let delete = v1::BranchDelete {
            project_id: project_id.into(),
            branch: branch.into(),
        };
        self.worktree_ok(Method::BranchDelete(delete)).await
    }

    /// Clone un dépôt en nouveau projet, ou (`dry_run`) rend le plan du clone.
    pub async fn project_clone(&self, req: v1::ProjectClone) -> Result<CloneReply, ClientError> {
        match self.worktree_request(Method::ProjectClone(req)).await? {
            Reply::ClonePlan(plan) => Ok(CloneReply::Plan(plan)),
            Reply::OperationStarted(started) => Ok(CloneReply::Started(started.op_id)),
            other => Err(unexpected("ClonePlan ou OperationStarted", other)),
        }
    }

    pub async fn project_settings_get(
        &self,
        project_id: &str,
    ) -> Result<v1::ProjectSettings, ClientError> {
        let get = v1::ProjectSettingsGet {
            project_id: project_id.into(),
        };
        match self
            .worktree_request(Method::ProjectSettingsGet(get))
            .await?
        {
            Reply::ProjectSettings(settings) => Ok(settings),
            other => Err(unexpected("ProjectSettings", other)),
        }
    }

    pub async fn project_settings_set(
        &self,
        req: v1::ProjectSettingsSet,
    ) -> Result<(), ClientError> {
        // Un démon sans `forge.v1` ignorerait le distant choisi sans rien dire.
        if req.forge_remote.is_some() {
            self.require(nyris_protocol::CAP_FORGE)?;
        }
        self.worktree_ok(Method::ProjectSettingsSet(req)).await
    }

    /// Approuve un script du dépôt (son empreinte, ou `always` : tous ceux du projet).
    pub async fn hook_trust(&self, req: v1::HookTrust) -> Result<(), ClientError> {
        self.worktree_ok(Method::HookTrust(req)).await
    }

    /// Relance le setup de l'espace.
    pub async fn setup_run(
        &self,
        workspace_id: &str,
        approved_hash: &str,
    ) -> Result<(), ClientError> {
        let run = v1::SetupRun {
            workspace_id: workspace_id.into(),
            approved_hash: approved_hash.into(),
            trust_only: false,
        };
        self.worktree_ok(Method::SetupRun(run)).await
    }

    /// Retient la confiance du contenu d'empreinte `approved_hash` de l'espace, sans lancer son setup.
    /// Démon sans `CAP_SETUP_TRUST_ONLY` : refusé sur place (`unknown_method`), rien d'envoyé ; il
    /// ignorerait `trust_only` et lancerait le setup.
    pub async fn setup_trust(
        &self,
        workspace_id: &str,
        approved_hash: &str,
    ) -> Result<(), ClientError> {
        if !self.supports(nyris_protocol::CAP_SETUP_TRUST_ONLY) {
            return Err(ClientError::Daemon(v1::Error {
                code: "unknown_method".into(),
                message: "approbation sans lancement non prise en charge par ce démon".into(),
            }));
        }
        let run = v1::SetupRun {
            workspace_id: workspace_id.into(),
            approved_hash: approved_hash.into(),
            trust_only: true,
        };
        self.worktree_ok(Method::SetupRun(run)).await
    }

    /// Demande l'arrêt et attend que le démon ferme la connexion : il le fait
    /// après avoir libéré son verrou, un démon suivant peut alors démarrer.
    pub async fn shutdown(mut self) -> Result<(), ClientError> {
        match self.request(Method::Shutdown(v1::Shutdown {})).await? {
            v1::response::Result::Ok(_) => {}
            other => return Err(ClientError::Protocol(format!("Ok attendu : {other:?}"))),
        }
        timeout(HANDSHAKE_TIMEOUT, self.mux.finished())
            .await
            .map_err(|_| io::Error::from(io::ErrorKind::TimedOut).into())
    }

    /// Attend que la connexion se ferme ; `ShuttingDown` dès l'annonce du
    /// démon. Annulable à tout moment, la connexion continue de servir.
    pub async fn closed(&self) -> ClosedReason {
        self.mux.closed().await
    }
}

fn unexpected(want: &str, got: Reply) -> ClientError {
    ClientError::Protocol(format!("{want} attendu : {got:?}"))
}

/// Ce que montre un terminal attaché.
#[derive(Debug, Clone, PartialEq)]
pub enum TerminalUpdate {
    /// État complet, en premier (morceaux recollés).
    Snapshot(Box<v1::TerminalSnapshot>),
    /// Changements depuis l'élément précédent (voir `Frame` dans `terminal.proto`).
    Frame(v1::Frame),
}

/// Flux d'un terminal attaché ([`Connection::terminal_attach`]).
#[derive(Debug)]
pub struct TerminalStream {
    stream_id: u64,
    rx: mpsc::Receiver<v1::StreamData>,
    chunks: Vec<u8>,
    next_seq: u64,
    detacher: Detacher,
}

/// Lâcher le flux l'arrête aussi côté démon.
impl Drop for TerminalStream {
    fn drop(&mut self) {
        self.detacher.detach(self.stream_id);
    }
}

impl TerminalStream {
    pub fn stream_id(&self) -> u64 {
        self.stream_id
    }

    /// Élément suivant. `None` : flux fini (terminal oublié, connexion perdue, abonné trop lent,
    /// trou de séquence, donnée illisible) ; se réattacher pour repartir d'un instantané neuf.
    pub async fn next(&mut self) -> Option<TerminalUpdate> {
        loop {
            let data = self.rx.recv().await?;
            let item = (data.seq == self.next_seq)
                .then(|| v1::TerminalStreamItem::decode(data.data.as_slice()).ok())
                .flatten()
                .and_then(|item| item.kind);
            let Some(item) = item else {
                self.rx.close();
                return None;
            };
            self.next_seq += 1;
            match item {
                terminal_stream_item::Kind::Chunk(chunk) => {
                    self.chunks.extend_from_slice(&chunk.data);
                    if chunk.index + 1 >= chunk.total {
                        let bytes = std::mem::take(&mut self.chunks);
                        let Ok(snapshot) = v1::TerminalSnapshot::decode(bytes.as_slice()) else {
                            self.rx.close();
                            return None;
                        };
                        return Some(TerminalUpdate::Snapshot(Box::new(snapshot)));
                    }
                }
                terminal_stream_item::Kind::Frame(frame) => {
                    return Some(TerminalUpdate::Frame(frame));
                }
                terminal_stream_item::Kind::End(_) => {
                    self.rx.close();
                    return None;
                }
            }
        }
    }
}

/// Se connecte au démon s'il tourne ; ne démarre rien.
pub async fn connect(paths: &Paths, kind: v1::ClientKind) -> Result<Connection, ClientError> {
    connect_within(paths, kind, HANDSHAKE_TIMEOUT).await
}

/// [`ensure_daemon_with`] et le binaire de [`daemon_binary`].
pub async fn ensure_daemon(paths: &Paths, kind: v1::ClientKind) -> Result<Connection, ClientError> {
    ensure_daemon_with(paths, kind, &daemon_binary()).await
}

/// Se connecte au démon, en lançant `daemon_bin` s'il ne tourne pas.
pub async fn ensure_daemon_with(
    paths: &Paths,
    kind: v1::ClientKind,
    daemon_bin: &Path,
) -> Result<Connection, ClientError> {
    let mut spawned = None;
    match connect(paths, kind).await {
        Err(ClientError::NotRunning) => spawned = Some(spawn_daemon(paths, daemon_bin)?),
        Err(e) if not_ready(&e) => {}
        done => return done,
    }
    // Plusieurs clients peuvent lancer chacun un démon : un seul publie, les autres sortent aussitôt
    // (« daemon déjà lancé », sortie 0). Le délai suit un signal réel, pas l'horloge seule : tant que
    // le démon lancé ici démarre, `START_LIMIT` ; sorti en échec, ou rien lancé, `START_TIMEOUT`.
    let started = Instant::now();
    loop {
        let limit = match spawned.as_ref().map(|exit| exit.get()) {
            Some(None) => START_LIMIT,
            Some(Some(status)) if status.success() => START_LIMIT,
            _ => START_TIMEOUT,
        };
        let left = limit.saturating_sub(started.elapsed());
        if left.is_zero() {
            return Err(ClientError::StartTimeout {
                secs: started.elapsed().as_secs(),
                logs_dir: paths.logs_dir.clone(),
            });
        }
        match connect_within(paths, kind, left.min(HANDSHAKE_TIMEOUT)).await {
            // Premier essai tombé sur un démon en train de s'arrêter : il est
            // parti depuis, on lance le nôtre (une fois par appel).
            Err(ClientError::NotRunning) if spawned.is_none() => {
                spawned = Some(spawn_daemon(paths, daemon_bin)?);
            }
            Err(e) if not_ready(&e) => sleep(RETRY_EVERY).await,
            // Publié, pas encore à l'écoute (base qui s'ouvre) : on réessaie dans le délai, que le
            // tour suivant vérifie. Pause : un `TimedOut` rendu aussitôt par le système ne boucle pas.
            Err(ClientError::Io(e)) if e.kind() == io::ErrorKind::TimedOut => {
                sleep(RETRY_EVERY).await
            }
            done => return done,
        }
    }
}

/// `NYRIS_DAEMON_BIN` (rendu absolu : le démon est lancé depuis un autre
/// dossier), sinon `nyris-daemon` à côté de l'exécutable courant.
pub fn daemon_binary() -> PathBuf {
    if let Some(bin) = std::env::var_os("NYRIS_DAEMON_BIN").filter(|v| !v.is_empty()) {
        let bin = PathBuf::from(bin);
        return std::path::absolute(&bin).unwrap_or(bin);
    }
    let name = format!("nyris-daemon{}", std::env::consts::EXE_SUFFIX);
    match std::env::current_exe() {
        Ok(exe) => exe.with_file_name(name),
        Err(_) => PathBuf::from(name),
    }
}

/// Erreurs de la fenêtre de démarrage : socket pas encore publié, jeton pas
/// encore écrit ou encore celui du démon précédent, démon qui s'arrête et
/// coupe la connexion, tube momentanément occupé.
fn not_ready(e: &ClientError) -> bool {
    match e {
        ClientError::NotRunning | ClientError::Rejected(v1::RejectReason::BadToken) => true,
        ClientError::Io(e) => {
            #[cfg(windows)]
            if e.raw_os_error() == Some(windows_sys::Win32::Foundation::ERROR_PIPE_BUSY as i32) {
                return true;
            }
            matches!(
                e.kind(),
                io::ErrorKind::NotFound
                    | io::ErrorKind::ConnectionRefused
                    | io::ErrorKind::ConnectionReset
                    | io::ErrorKind::ConnectionAborted
                    | io::ErrorKind::BrokenPipe
                    | io::ErrorKind::UnexpectedEof
            )
        }
        _ => false,
    }
}

async fn connect_within(
    paths: &Paths,
    kind: v1::ClientKind,
    limit: Duration,
) -> Result<Connection, ClientError> {
    let endpoint = paths.endpoint().map_err(io::Error::other)?;
    // R14 : le délai couvre toute la poignée de main ; s'il expire, la
    // connexion est abandonnée avec la lecture en cours.
    timeout(limit, handshake(&endpoint, paths, kind))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

async fn handshake(
    endpoint: &Endpoint,
    paths: &Paths,
    kind: v1::ClientKind,
) -> Result<Connection, ClientError> {
    let mut stream = open(endpoint).await?;
    // Relu à chaque tentative : le démon le recrée à chaque démarrage.
    let token = token::read(&paths.token_path())?;
    let hello = Kind::Hello(v1::Hello {
        protocol_version: PROTOCOL_VERSION,
        client_kind: kind as i32,
        client_version: env!("CARGO_PKG_VERSION").into(),
        capabilities: vec![
            nyris_protocol::CAP_LAYOUT_NAMED.into(),
            nyris_protocol::CAP_PROJECT.into(),
            nyris_protocol::CAP_LAYOUT_WORKSPACE.into(),
            nyris_protocol::CAP_WORKTREE.into(),
            nyris_protocol::CAP_LAYOUT_TABS.into(),
            nyris_protocol::CAP_GIT.into(),
            // Événements `GitChanged{review|checks}` (J5d).
            nyris_protocol::CAP_FORGE.into(),
            nyris_protocol::CAP_UPKEEP.into(),
            nyris_protocol::CAP_AGENT.into(),
        ],
        auth: Some(Auth::LocalToken(token.to_vec())),
    });
    write_frame(&mut stream, &Envelope { kind: Some(hello) }).await?;
    match read_frame::<_, Envelope>(&mut stream).await? {
        Some(Envelope {
            kind: Some(Kind::HelloAck(ack)),
        }) => Ok(Connection {
            ack,
            mux: Mux::start(stream),
            next_stream: AtomicU64::new(0),
        }),
        Some(Envelope {
            kind: Some(Kind::HelloRejected(r)),
        }) => Err(ClientError::Rejected(
            v1::RejectReason::try_from(r.reason).unwrap_or(v1::RejectReason::Unspecified),
        )),
        None => Err(io::Error::from(io::ErrorKind::UnexpectedEof).into()),
        Some(other) => Err(ClientError::Protocol(format!(
            "HelloAck attendu : {other:?}"
        ))),
    }
}

/// Ouvre le point d'accès (démon ou pty-host) ; absent ou refusé →
/// `NotRunning`. Sous Windows, refuse un tube dont le serveur n'est pas
/// l'utilisateur courant.
pub async fn open(endpoint: &Endpoint) -> Result<LocalStream, ClientError> {
    let opened = match endpoint {
        #[cfg(unix)]
        Endpoint::UnixSocket { dir, name } => tokio::net::UnixStream::connect(dir.join(name)).await,
        #[cfg(windows)]
        Endpoint::NamedPipe(name) => {
            tokio::net::windows::named_pipe::ClientOptions::new().open(name)
        }
        other => {
            return Err(ClientError::Protocol(format!(
                "point d'accès inattendu sur cette plateforme : {other:?}"
            )));
        }
    };
    let stream = match opened {
        Ok(stream) => stream,
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
            ) =>
        {
            return Err(ClientError::NotRunning);
        }
        Err(e) => return Err(e.into()),
    };
    // R15 : un tube peut avoir été créé par un autre utilisateur ; le jeton
    // ne part que vers un serveur de l'utilisateur courant.
    #[cfg(windows)]
    if !crate::win_pipe::pipe_server_is_current_user(&stream)? {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "le tube appartient à un autre utilisateur",
        )
        .into());
    }
    Ok(stream)
}

/// Lance le démon ; binaire absent → `DaemonBinaryMissing`. Rend sa sortie, remplie quand il sort.
fn spawn_daemon(
    paths: &Paths,
    daemon_bin: &Path,
) -> Result<Arc<OnceLock<ExitStatus>>, ClientError> {
    spawn_detached(paths, daemon_bin).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => ClientError::DaemonBinaryMissing(daemon_bin.to_path_buf()),
        _ => e.into(),
    })
}

/// Lance `bin` (démon ou pty-host) détaché de ce processus (nouvelle session,
/// ou `DETACHED_PROCESS` sous Windows), sans entrée ni sortie, dans le dossier
/// de données de `paths` et avec `NYRIS_HOME` ; le reste de l'environnement
/// est hérité. Binaire absent : `NotFound`. Rend la sortie du processus, remplie quand il sort.
pub fn spawn_detached(paths: &Paths, bin: &Path) -> io::Result<Arc<OnceLock<ExitStatus>>> {
    if !bin.is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let mut command = Command::new(bin);
    // Lancé depuis un terminal Nyris (démon par la CLI, pty-host par le démon) : son identité de
    // terminal ne suit pas, sinon les hooks de ses enfants parleraient au nom de ce terminal (J6a).
    for var in crate::agents::IDENTITY_VARS {
        command.env_remove(var);
    }
    command
        .env("NYRIS_HOME", &paths.data_dir)
        // Ne retient pas le dossier courant du lanceur (démontage, suppression).
        .current_dir(&paths.data_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid est async-signal-safe, seul appel entre fork et exec.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(())
                }
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::Foundation::{
            HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, SetHandleInformation,
        };
        use windows_sys::Win32::System::Console::{
            GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
        };
        use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        // std appelle CreateProcessW avec bInheritHandles = TRUE : tout handle
        // héritable d'ici suit le processus lancé, nos stdout/stderr compris.
        // Tube de `nyris status | jq` ou d'assert_cmd : son lecteur attendrait
        // l'EOF toute sa vie. On les rend non héritables, pour de bon :
        // un `Stdio::inherit` ultérieur les duplique en handles héritables.
        for id in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            // SAFETY: GetStdHandle n'a pas de précondition ; SetHandleInformation
            // ne reçoit qu'un handle valide de ce processus, et son échec est sans
            // conséquence.
            unsafe {
                let handle = GetStdHandle(id);
                if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
                    SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
                }
            }
        }
    }
    let mut child = command.spawn()?;
    let exit = Arc::new(OnceLock::new());
    // Récolte le processus à sa sortie (sinon zombie sous Unix tant que ce
    // processus vit) ; le fil dort jusque-là.
    let seen = exit.clone();
    std::thread::spawn(move || {
        if let Ok(status) = child.wait() {
            let _ = seen.set(status);
        }
    });
    Ok(exit)
}

#[cfg(test)]
mod tests {
    use tokio::io::AsyncReadExt;

    use super::*;

    /// Démon sans `project.worktree.v1` (J3b) : chaque appel échoue en `unknown_method` sans rien
    /// envoyer.
    #[test]
    fn worktree_calls_need_capability() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(worktree_calls_unsent());
    }

    async fn worktree_calls_unsent() {
        let (ours, mut daemon) = tokio::io::duplex(1 << 16);
        let conn = Connection {
            ack: v1::HelloAck {
                capabilities: vec![
                    nyris_protocol::CAP_PROJECT.into(),
                    nyris_protocol::CAP_LAYOUT_WORKSPACE.into(),
                ],
                ..Default::default()
            },
            mux: Mux::start(ours),
            next_stream: AtomicU64::new(0),
        };
        let code = |r: Result<(), ClientError>| match r {
            Err(ClientError::Daemon(e)) => e.code,
            other => panic!("unknown_method attendu : {other:?}"),
        };
        let codes = [
            code(conn.operation_cancel("o").await),
            code(conn.workspace_create(Default::default()).await.map(drop)),
            code(
                conn.workspace_create_preview(Default::default())
                    .await
                    .map(drop),
            ),
            code(conn.ref_search("p", "q").await.map(drop)),
            code(conn.workspace_delete_check("w").await.map(drop)),
            code(conn.workspace_delete(Default::default()).await.map(drop)),
            code(conn.branch_delete("p", "b").await),
            code(conn.project_clone(Default::default()).await.map(drop)),
            code(conn.project_settings_get("p").await.map(drop)),
            code(conn.project_settings_set(Default::default()).await),
            code(conn.hook_trust(Default::default()).await),
            code(conn.setup_run("w", "h").await),
        ];
        assert!(codes.iter().all(|c| c == "unknown_method"), "{codes:?}");
        drop(conn);
        let mut sent = Vec::new();
        daemon.read_to_end(&mut sent).await.unwrap();
        assert!(sent.is_empty(), "{} octets envoyés", sent.len());
    }

    /// Démon sans `git.v1` : chaque méthode git (J5a et J5b) échoue en `unknown_method` sans rien
    /// envoyer ; avec elle, `GitStatusGet` (48) et `GitDiffFile` (59) partent et leur réponse revient.
    #[test]
    fn git_methods_need_git_cap() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                git_calls_unsent().await;
                git_status_sent().await;
                git_diff_file_sent().await;
            });
    }

    /// Méthodes du graphe (J5c) : démon sans `git.v1` → `unknown_method` local, rien d'envoyé.
    #[test]
    fn graph_methods_need_git_cap() {
        use std::task::{Context, Poll, Waker};
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let (ours, mut daemon) = tokio::io::duplex(1 << 16);
                let conn = conn_with(&[nyris_protocol::CAP_WORKTREE], ours);
                let mut cx = Context::from_waker(Waker::noop());
                fn code<T: std::fmt::Debug>(r: Poll<Result<T, ClientError>>) -> String {
                    match r {
                        Poll::Ready(Err(ClientError::Daemon(e))) => e.code,
                        other => panic!("unknown_method attendu : {other:?}"),
                    }
                }
                let codes = [
                    code(std::pin::pin!(conn.git_graph_open(Default::default())).poll(&mut cx)),
                    code(std::pin::pin!(conn.git_graph_rows("g", 0, 300)).poll(&mut cx)),
                    code(std::pin::pin!(conn.git_graph_search(Default::default())).poll(&mut cx)),
                    code(std::pin::pin!(conn.git_commit_get(Default::default())).poll(&mut cx)),
                    code(std::pin::pin!(conn.git_merge_preview(Default::default())).poll(&mut cx)),
                ];
                assert!(codes.iter().all(|c| c == "unknown_method"), "{codes:?}");
                drop(conn);
                let mut sent = Vec::new();
                daemon.read_to_end(&mut sent).await.unwrap();
                assert!(sent.is_empty(), "{} octets envoyés", sent.len());
            });
    }

    /// Démon sans `forge.v1` : chaque méthode d'hébergeur échoue en `unknown_method` sans rien envoyer ;
    /// avec elle, `ReviewCreate` part et rend un brouillon (`dry_run`) ou un identifiant d'opération.
    #[test]
    fn forge_methods_need_forge_cap() {
        use std::task::{Context, Poll, Waker};
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let (ours, mut daemon) = tokio::io::duplex(1 << 16);
                let conn = conn_with(
                    &[
                        nyris_protocol::CAP_PROJECT,
                        nyris_protocol::CAP_WORKTREE,
                        nyris_protocol::CAP_GIT,
                    ],
                    ours,
                );
                let mut cx = Context::from_waker(Waker::noop());
                fn code<T: std::fmt::Debug>(r: Poll<Result<T, ClientError>>) -> String {
                    match r {
                        Poll::Ready(Err(ClientError::Daemon(e))) => e.code,
                        other => panic!("unknown_method attendu : {other:?}"),
                    }
                }
                let codes = [
                    code(std::pin::pin!(conn.forge_status("p")).poll(&mut cx)),
                    code(std::pin::pin!(conn.review_get(Default::default())).poll(&mut cx)),
                    code(std::pin::pin!(conn.review_action(Default::default())).poll(&mut cx)),
                    code(std::pin::pin!(conn.review_create(Default::default())).poll(&mut cx)),
                    code(std::pin::pin!(conn.checks_get(Default::default())).poll(&mut cx)),
                    code(std::pin::pin!(conn.check_log_get(Default::default())).poll(&mut cx)),
                    code(std::pin::pin!(conn.work_item_search(Default::default())).poll(&mut cx)),
                    code(std::pin::pin!(conn.forge_refresh(Default::default())).poll(&mut cx)),
                    // Champs de `forge.v1` dans des messages plus anciens : un vieux démon les ignorerait.
                    code(
                        std::pin::pin!(conn.workspace_update(v1::WorkspaceUpdate {
                            linked_review: Some(String::new()),
                            ..Default::default()
                        }))
                        .poll(&mut cx),
                    ),
                    code(
                        std::pin::pin!(conn.workspace_update(v1::WorkspaceUpdate {
                            linked_issue: Some("github:1".into()),
                            ..Default::default()
                        }))
                        .poll(&mut cx),
                    ),
                    code(
                        std::pin::pin!(conn.workspace_create(v1::WorkspaceCreate {
                            from_review: "github:1".into(),
                            ..Default::default()
                        }))
                        .poll(&mut cx),
                    ),
                    code(
                        std::pin::pin!(conn.workspace_create(v1::WorkspaceCreate {
                            from_issue: "github:1".into(),
                            ..Default::default()
                        }))
                        .poll(&mut cx),
                    ),
                    code(
                        std::pin::pin!(conn.project_settings_set(v1::ProjectSettingsSet {
                            forge_remote: Some("origin".into()),
                            ..Default::default()
                        }))
                        .poll(&mut cx),
                    ),
                ];
                assert!(codes.iter().all(|c| c == "unknown_method"), "{codes:?}");
                drop(conn);
                let mut sent = Vec::new();
                daemon.read_to_end(&mut sent).await.unwrap();
                assert!(sent.is_empty(), "{} octets envoyés", sent.len());

                let (ours, mut daemon) = tokio::io::duplex(1 << 16);
                let conn = conn_with(&[nyris_protocol::CAP_FORGE], ours);
                // Faux démon : un brouillon pour `dry_run`, sinon une opération lancée.
                let fake = tokio::spawn(async move {
                    for _ in 0..2 {
                        let request = match read_frame::<_, Envelope>(&mut daemon).await.unwrap() {
                            Some(Envelope {
                                kind: Some(Kind::Request(request)),
                            }) => request,
                            other => panic!("requête attendue : {other:?}"),
                        };
                        let Some(Method::ReviewCreate(create)) = request.method else {
                            panic!("ReviewCreate attendu : {request:?}");
                        };
                        let result = if create.dry_run {
                            Reply::ReviewDraft(v1::ReviewDraft {
                                title: create.title,
                                ..Default::default()
                            })
                        } else {
                            Reply::OperationStarted(v1::OperationStarted { op_id: "op".into() })
                        };
                        let response = Envelope {
                            kind: Some(Kind::Response(v1::Response {
                                id: request.id,
                                result: Some(result),
                            })),
                        };
                        write_frame(&mut daemon, &response).await.unwrap();
                    }
                    daemon
                });
                let draft = conn
                    .review_create(v1::ReviewCreate {
                        title: "T".into(),
                        dry_run: true,
                        ..Default::default()
                    })
                    .await
                    .unwrap();
                assert_eq!(
                    draft,
                    ReviewCreated::Draft(v1::ReviewDraft {
                        title: "T".into(),
                        ..Default::default()
                    })
                );
                let started = conn.review_create(Default::default()).await.unwrap();
                assert_eq!(started, ReviewCreated::Started("op".into()));
                drop(fake.await.unwrap());
            });
    }

    fn conn_with(caps: &[&str], ours: tokio::io::DuplexStream) -> Connection {
        Connection {
            ack: v1::HelloAck {
                capabilities: caps.iter().map(|&c| c.into()).collect(),
                ..Default::default()
            },
            mux: Mux::start(ours),
            next_stream: AtomicU64::new(0),
        }
    }

    async fn git_calls_unsent() {
        use std::task::{Context, Poll, Waker};
        let (ours, mut daemon) = tokio::io::duplex(1 << 16);
        let conn = conn_with(
            &[nyris_protocol::CAP_PROJECT, nyris_protocol::CAP_WORKTREE],
            ours,
        );
        // Un seul tour : la réponse locale est immédiate, une requête envoyée attendrait le démon.
        let mut cx = Context::from_waker(Waker::noop());
        fn code<T: std::fmt::Debug>(r: Poll<Result<T, ClientError>>) -> String {
            match r {
                Poll::Ready(Err(ClientError::Daemon(e))) => e.code,
                other => panic!("unknown_method attendu : {other:?}"),
            }
        }
        let codes = [
            code(
                std::pin::pin!(conn.git_watch(vec!["w".into()], String::new(), Vec::new()))
                    .poll(&mut cx),
            ),
            code(std::pin::pin!(conn.git_status_get("w")).poll(&mut cx)),
            code(std::pin::pin!(conn.git_stage(Default::default())).poll(&mut cx)),
            code(std::pin::pin!(conn.git_discard(Default::default())).poll(&mut cx)),
            code(std::pin::pin!(conn.git_commit(Default::default())).poll(&mut cx)),
            code(std::pin::pin!(conn.git_remote_op(Default::default())).poll(&mut cx)),
            code(std::pin::pin!(conn.git_ref_op(Default::default())).poll(&mut cx)),
            code(std::pin::pin!(conn.git_undo(Default::default())).poll(&mut cx)),
            code(std::pin::pin!(conn.git_diff_list(Default::default())).poll(&mut cx)),
            code(std::pin::pin!(conn.git_diff_file(Default::default())).poll(&mut cx)),
            code(std::pin::pin!(conn.git_blob_get(Default::default())).poll(&mut cx)),
            code(std::pin::pin!(conn.review_note_list("w")).poll(&mut cx)),
            code(std::pin::pin!(conn.review_note_set(Default::default())).poll(&mut cx)),
            code(std::pin::pin!(conn.git_conflict_get("w", "f")).poll(&mut cx)),
            code(std::pin::pin!(conn.git_conflict_resolve(Default::default())).poll(&mut cx)),
        ];
        assert!(codes.iter().all(|c| c == "unknown_method"), "{codes:?}");
        drop(conn);
        let mut sent = Vec::new();
        daemon.read_to_end(&mut sent).await.unwrap();
        assert!(sent.is_empty(), "{} octets envoyés", sent.len());
    }

    async fn git_status_sent() {
        let (ours, mut daemon) = tokio::io::duplex(1 << 16);
        let conn = conn_with(&[nyris_protocol::CAP_GIT], ours);
        // Faux démon : lit la requête, rend un statut.
        let fake = tokio::spawn(async move {
            let request = match read_frame::<_, Envelope>(&mut daemon).await.unwrap() {
                Some(Envelope {
                    kind: Some(Kind::Request(request)),
                }) => request,
                other => panic!("requête attendue : {other:?}"),
            };
            let Some(Method::GitStatusGet(get)) = request.method else {
                panic!("GitStatusGet attendu : {request:?}");
            };
            assert_eq!(get.workspace_id, "w");
            let status = v1::GitStatus {
                workspace_id: get.workspace_id,
                branch: "main".into(),
                ..Default::default()
            };
            let response = Envelope {
                kind: Some(Kind::Response(v1::Response {
                    id: request.id,
                    result: Some(Reply::GitStatus(status)),
                })),
            };
            write_frame(&mut daemon, &response).await.unwrap();
            daemon
        });
        let status = conn.git_status_get("w").await.unwrap();
        assert_eq!(status.branch, "main");
        drop(fake.await.unwrap());
    }

    async fn git_diff_file_sent() {
        let (ours, mut daemon) = tokio::io::duplex(1 << 16);
        let conn = conn_with(&[nyris_protocol::CAP_GIT], ours);
        let fake = tokio::spawn(async move {
            let request = match read_frame::<_, Envelope>(&mut daemon).await.unwrap() {
                Some(Envelope {
                    kind: Some(Kind::Request(request)),
                }) => request,
                other => panic!("requête attendue : {other:?}"),
            };
            let Some(Method::GitDiffFile(file)) = request.method else {
                panic!("GitDiffFile attendu : {request:?}");
            };
            let patch = v1::DiffPatch {
                path: file.path,
                ..Default::default()
            };
            let response = Envelope {
                kind: Some(Kind::Response(v1::Response {
                    id: request.id,
                    result: Some(Reply::DiffPatch(patch)),
                })),
            };
            write_frame(&mut daemon, &response).await.unwrap();
            daemon
        });
        let req = v1::GitDiffFile {
            path: "f".into(),
            ..Default::default()
        };
        assert_eq!(conn.git_diff_file(req).await.unwrap().path, "f");
        drop(fake.await.unwrap());
    }

    /// Démon sans `workspace.upkeep.v1`, même avec `git.v1` : chaque méthode d'entretien (J5e) échoue
    /// en `unknown_method` (« Démon trop ancien » dans l'app) sans rien envoyer.
    #[test]
    fn upkeep_methods_need_cap() {
        use std::task::{Context, Poll, Waker};
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let (ours, mut daemon) = tokio::io::duplex(1 << 16);
                let conn = conn_with(
                    &[
                        nyris_protocol::CAP_PROJECT,
                        nyris_protocol::CAP_WORKTREE,
                        nyris_protocol::CAP_GIT,
                    ],
                    ours,
                );
                // Un seul tour : le refus local est immédiat, une requête envoyée attendrait le démon.
                let mut cx = Context::from_waker(Waker::noop());
                fn code<T: std::fmt::Debug>(r: Poll<Result<T, ClientError>>) -> String {
                    match r {
                        Poll::Ready(Err(ClientError::Daemon(e))) => {
                            assert!(e.message.contains(nyris_protocol::CAP_UPKEEP), "{e:?}");
                            e.code
                        }
                        other => panic!("unknown_method attendu : {other:?}"),
                    }
                }
                let codes = [
                    code(std::pin::pin!(conn.ports_list("w", true)).poll(&mut cx)),
                    code(std::pin::pin!(conn.port_kill(4242, 7)).poll(&mut cx)),
                    code(std::pin::pin!(conn.space_scan(vec!["w".into()])).poll(&mut cx)),
                    code(std::pin::pin!(conn.space_report_get()).poll(&mut cx)),
                    code(std::pin::pin!(conn.cleanup_policy_set(Default::default())).poll(&mut cx)),
                    code(std::pin::pin!(conn.cleanup_preview(true)).poll(&mut cx)),
                    code(std::pin::pin!(conn.cleanup_run(Default::default())).poll(&mut cx)),
                ];
                assert!(codes.iter().all(|c| c == "unknown_method"), "{codes:?}");
                drop(conn);
                let mut sent = Vec::new();
                daemon.read_to_end(&mut sent).await.unwrap();
                assert!(sent.is_empty(), "{} octets envoyés", sent.len());
            });
    }

    /// Démon sans `agent.v1` : les neuf méthodes d'agents (J6a, J6b) échouent en `unknown_method` sans rien
    /// envoyer ; avec elle, `AgentStatesGet` (87) part et sa réponse (45) revient.
    #[test]
    fn agent_methods_need_agent_cap() {
        use std::task::{Context, Poll, Waker};
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let (ours, mut daemon) = tokio::io::duplex(1 << 16);
                let conn = conn_with(
                    &[nyris_protocol::CAP_PROJECT, nyris_protocol::CAP_UPKEEP],
                    ours,
                );
                let mut cx = Context::from_waker(Waker::noop());
                fn code<T: std::fmt::Debug>(r: Poll<Result<T, ClientError>>) -> String {
                    match r {
                        Poll::Ready(Err(ClientError::Daemon(e))) => {
                            assert!(e.message.contains(nyris_protocol::CAP_AGENT), "{e:?}");
                            e.code
                        }
                        other => panic!("unknown_method attendu : {other:?}"),
                    }
                }
                let codes = [
                    code(std::pin::pin!(conn.agent_catalog()).poll(&mut cx)),
                    code(std::pin::pin!(conn.agent_detect(true)).poll(&mut cx)),
                    code(std::pin::pin!(conn.agent_states()).poll(&mut cx)),
                    code(std::pin::pin!(conn.agent_hook_event(Default::default())).poll(&mut cx)),
                    code(std::pin::pin!(conn.agent_integrations()).poll(&mut cx)),
                    code(
                        std::pin::pin!(conn.agent_integration_set("claude", "", true))
                            .poll(&mut cx),
                    ),
                    code(std::pin::pin!(conn.agent_launch_now("t")).poll(&mut cx)),
                    code(std::pin::pin!(conn.agent_resume("t")).poll(&mut cx)),
                    code(std::pin::pin!(conn.agent_banner_dismiss("t")).poll(&mut cx)),
                ];
                assert!(codes.iter().all(|c| c == "unknown_method"), "{codes:?}");
                drop(conn);
                let mut sent = Vec::new();
                daemon.read_to_end(&mut sent).await.unwrap();
                assert!(sent.is_empty(), "{} octets envoyés", sent.len());

                let (ours, mut daemon) = tokio::io::duplex(1 << 16);
                let conn = conn_with(&[nyris_protocol::CAP_AGENT], ours);
                let fake = tokio::spawn(async move {
                    let request = match read_frame::<_, Envelope>(&mut daemon).await.unwrap() {
                        Some(Envelope {
                            kind: Some(Kind::Request(request)),
                        }) => request,
                        other => panic!("requête attendue : {other:?}"),
                    };
                    assert!(matches!(request.method, Some(Method::AgentStatesGet(_))));
                    let states = v1::AgentStates {
                        items: vec![v1::TerminalAgent {
                            terminal_id: "t".into(),
                            state: Some(v1::AgentState {
                                agent: "claude".into(),
                                ..Default::default()
                            }),
                        }],
                    };
                    let response = Envelope {
                        kind: Some(Kind::Response(v1::Response {
                            id: request.id,
                            result: Some(Reply::AgentReply(v1::AgentReply {
                                kind: Some(v1::agent_reply::Kind::States(states)),
                            })),
                        })),
                    };
                    write_frame(&mut daemon, &response).await.unwrap();
                    daemon
                });
                let items = conn.agent_states().await.unwrap();
                assert_eq!(items[0].terminal_id, "t");
                drop(fake.await.unwrap());
            });
    }

    /// Avec `agent.v1`, `AgentIntegrationSet` (90) part avec ses champs et `AgentIntegrations` (46) revient ;
    /// `AgentResume` (92) rend `Ok`.
    #[test]
    fn agent_integration_round_trip() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let (ours, mut daemon) = tokio::io::duplex(1 << 16);
                let conn = conn_with(&[nyris_protocol::CAP_AGENT], ours);
                let fake = tokio::spawn(async move {
                    for _ in 0..2 {
                        let request = match read_frame::<_, Envelope>(&mut daemon).await.unwrap() {
                            Some(Envelope {
                                kind: Some(Kind::Request(request)),
                            }) => request,
                            other => panic!("requête attendue : {other:?}"),
                        };
                        let result = match request.method {
                            Some(Method::AgentIntegrationSet(set)) => {
                                assert_eq!(
                                    (set.agent.as_str(), set.account_id.as_str(), set.enabled),
                                    ("codex", "", false)
                                );
                                Reply::AgentIntegrations(v1::AgentIntegrations {
                                    items: vec![v1::AgentIntegration {
                                        agent: "codex".into(),
                                        ..Default::default()
                                    }],
                                })
                            }
                            Some(Method::AgentResume(r)) => {
                                assert_eq!(r.terminal_id, "t");
                                Reply::Ok(v1::Empty {})
                            }
                            other => panic!("{other:?}"),
                        };
                        let response = Envelope {
                            kind: Some(Kind::Response(v1::Response {
                                id: request.id,
                                result: Some(result),
                            })),
                        };
                        write_frame(&mut daemon, &response).await.unwrap();
                    }
                    daemon
                });
                let items = conn
                    .agent_integration_set("codex", "", false)
                    .await
                    .unwrap();
                assert_eq!(items[0].agent, "codex");
                conn.agent_resume("t").await.unwrap();
                drop(fake.await.unwrap());
            });
    }

    /// Avec `workspace.upkeep.v1`, les sept méthodes partent avec leurs champs (numéros 78 à 84 du
    /// `Request`) et chaque réponse revient : `Ports`, `SpaceReport`, `CleanupPlan`, `OperationStarted`
    /// (l'identifiant d'opération) ou `Empty`.
    #[test]
    fn upkeep_round_trip() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(upkeep_round_trip_served());
    }

    async fn upkeep_round_trip_served() {
        let (ours, mut daemon) = tokio::io::duplex(1 << 16);
        let conn = conn_with(&[nyris_protocol::CAP_UPKEEP], ours);
        let fake = tokio::spawn(async move {
            let mut seen = Vec::new();
            for _ in 0..7 {
                let request = match read_frame::<_, Envelope>(&mut daemon).await.unwrap() {
                    Some(Envelope {
                        kind: Some(Kind::Request(request)),
                    }) => request,
                    other => panic!("requête attendue : {other:?}"),
                };
                let result = match request.method.expect("méthode") {
                    Method::PortsList(list) => {
                        assert_eq!((list.workspace_id.as_str(), list.rescan), ("w", true));
                        seen.push("ports_list");
                        Reply::Ports(v1::Ports {
                            items: vec![v1::Port {
                                workspace_id: "w".into(),
                                port: 3000,
                                pid: 4242,
                                start: 7,
                                matched_by: "cwd".into(),
                                ..Default::default()
                            }],
                            scanned_at: 5,
                            backoff_until: 9,
                            truncated: true,
                        })
                    }
                    Method::PortKill(kill) => {
                        assert_eq!((kill.pid, kill.start), (4242, 7));
                        seen.push("port_kill");
                        Reply::Ok(v1::Empty {})
                    }
                    Method::SpaceScan(scan) => {
                        assert_eq!(scan.workspace_ids, ["w"]);
                        seen.push("space_scan");
                        Reply::OperationStarted(v1::OperationStarted {
                            op_id: "op1".into(),
                        })
                    }
                    Method::SpaceReportGet(_) => {
                        seen.push("space_report_get");
                        Reply::SpaceReport(v1::SpaceReport {
                            items: vec![v1::SpaceEntry {
                                workspace_id: "w".into(),
                                bytes: 10,
                                reclaimable_bytes: 4,
                                scanned_at: 3,
                                incomplete: true,
                            }],
                            total_bytes: 10,
                        })
                    }
                    Method::CleanupPolicySet(set) => {
                        let policy = set.policy.expect("politique");
                        assert!(policy.merged && policy.inactive_action == "sleep");
                        seen.push("cleanup_policy_set");
                        Reply::Ok(v1::Empty {})
                    }
                    Method::CleanupPreview(preview) => {
                        assert!(preview.refresh);
                        seen.push("cleanup_preview");
                        Reply::CleanupPlan(v1::CleanupPlan {
                            items: vec![v1::CleanupCandidate {
                                workspace_id: "w".into(),
                                action: "delete".into(),
                                fingerprint: "f".into(),
                                ..Default::default()
                            }],
                            evaluated_at: 8,
                            pending: true,
                            ..Default::default()
                        })
                    }
                    Method::CleanupRun(run) => {
                        assert_eq!(run.delete[0].workspace_id, "w");
                        assert_eq!(run.delete[0].fingerprint, "f");
                        assert!(run.later);
                        seen.push("cleanup_run");
                        Reply::CleanupStarted(v1::CleanupStarted {
                            batch_id: "lot".into(),
                        })
                    }
                    other => panic!("méthode d'entretien attendue : {other:?}"),
                };
                let response = Envelope {
                    kind: Some(Kind::Response(v1::Response {
                        id: request.id,
                        result: Some(result),
                    })),
                };
                write_frame(&mut daemon, &response).await.unwrap();
            }
            (daemon, seen)
        });

        let ports = conn.ports_list("w", true).await.unwrap();
        assert_eq!((ports.items[0].port, ports.items[0].pid), (3000, 4242));
        assert_eq!((ports.scanned_at, ports.backoff_until), (5, 9));
        assert!(ports.truncated);
        conn.port_kill(4242, 7).await.unwrap();
        assert_eq!(conn.space_scan(vec!["w".into()]).await.unwrap(), "op1");
        let report = conn.space_report_get().await.unwrap();
        assert_eq!((report.total_bytes, report.items[0].bytes), (10, 10));
        let policy = v1::CleanupPolicy {
            merged: true,
            inactive_action: "sleep".into(),
            ..Default::default()
        };
        conn.cleanup_policy_set(policy).await.unwrap();
        let plan = conn.cleanup_preview(true).await.unwrap();
        assert_eq!(plan.items[0].fingerprint, "f");
        assert!(plan.pending);
        let run = v1::CleanupRun {
            delete: vec![v1::CleanupTarget {
                workspace_id: "w".into(),
                fingerprint: "f".into(),
            }],
            later: true,
            ..Default::default()
        };
        assert_eq!(conn.cleanup_run(run).await.unwrap(), "lot");
        let (daemon, seen) = fake.await.unwrap();
        drop(daemon);
        assert_eq!(
            seen,
            [
                "ports_list",
                "port_kill",
                "space_scan",
                "space_report_get",
                "cleanup_policy_set",
                "cleanup_preview",
                "cleanup_run"
            ]
        );
    }

    /// Démon à worktrees sans `CAP_SETUP_TRUST_ONLY` : `setup_trust` refusé sur place, rien
    /// d'envoyé ; jamais un `SetupRun` que ce démon lancerait.
    #[test]
    fn setup_trust_needs_capability() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                use std::task::{Context, Poll, Waker};
                let (ours, mut daemon) = tokio::io::duplex(1 << 16);
                let conn = Connection {
                    ack: v1::HelloAck {
                        capabilities: vec![
                            nyris_protocol::CAP_PROJECT.into(),
                            nyris_protocol::CAP_WORKTREE.into(),
                        ],
                        ..Default::default()
                    },
                    mux: Mux::start(ours),
                    next_stream: AtomicU64::new(0),
                };
                let mut cx = Context::from_waker(Waker::noop());
                match std::pin::pin!(conn.setup_trust("w", "h")).poll(&mut cx) {
                    Poll::Ready(Err(ClientError::Daemon(e))) => {
                        assert_eq!(e.code, "unknown_method")
                    }
                    other => panic!("refus sur place attendu : {other:?}"),
                }
                drop(conn);
                let mut sent = Vec::new();
                daemon.read_to_end(&mut sent).await.unwrap();
                assert!(sent.is_empty(), "{} octets envoyés", sent.len());
            });
    }

    /// Démon sans `layout.tabs.v1` (J3) : `ui.windows` refusé sur place, `unknown_method` (« Démon trop
    /// ancien » dans l'app), rien d'envoyé.
    #[test]
    fn windows_layout_needs_tabs_cap() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(windows_layout_unsent());
    }

    async fn windows_layout_unsent() {
        use std::task::{Context, Poll, Waker};
        let (ours, mut daemon) = tokio::io::duplex(1 << 16);
        let conn = Connection {
            ack: v1::HelloAck {
                capabilities: vec![
                    nyris_protocol::CAP_LAYOUT_NAMED.into(),
                    nyris_protocol::CAP_PROJECT.into(),
                    nyris_protocol::CAP_LAYOUT_WORKSPACE.into(),
                ],
                ..Default::default()
            },
            mux: Mux::start(ours),
            next_stream: AtomicU64::new(0),
        };
        // Un seul tour : la réponse locale est immédiate, une requête envoyée attendrait le démon.
        let mut cx = Context::from_waker(Waker::noop());
        let code = |r| match r {
            Poll::Ready(Err(ClientError::Daemon(e))) => e.code,
            other => panic!("unknown_method attendu : {other:?}"),
        };
        let get = std::pin::pin!(conn.layout_get_in(layout::WINDOWS)).poll(&mut cx);
        assert_eq!(code(get.map(|r| r.map(drop))), "unknown_method");
        let set = std::pin::pin!(conn.layout_set_in(layout::WINDOWS, "{}", None)).poll(&mut cx);
        assert_eq!(code(set.map(|r| r.map(drop))), "unknown_method");
        drop(conn);
        let mut sent = Vec::new();
        daemon.read_to_end(&mut sent).await.unwrap();
        assert!(sent.is_empty(), "{} octets envoyés", sent.len());
    }
}
