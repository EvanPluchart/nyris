//! Terminaux du démon (spec §5.1, §5.2) : un émulateur par terminal sur son thread (`session`), les
//! octets du pty-host routés vers lui, les images par client (`frames`).
//!
//! Tâches autour du pty-host :
//! - `supervise` tient la connexion (reconnexion comprise) ; sa lectrice (`follow`) vide sans
//!   relâche `PtyHostClient::events()` et n'attend jamais une requête au pty-host : la file des
//!   événements partage la lectrice avec les réponses, l'attendre là serait un interblocage. Elle
//!   confie les octets à chaque terminal sans jamais l'attendre ;
//! - par terminal, une tâche d'écriture envoie dans l'ordre les écritures (frappe des clients,
//!   réponses de l'émulateur, bornées) et les redimensionnements, et une tâche d'accusés accuse ce
//!   que son émulateur a traité : un terminal en retard ne met en pause que son PTY ;
//! - les autres requêtes (`Spawn`, `Kill`) partent des tâches de requête du serveur.
//!
//! Persistance (spec §5.4) : chaque terminal connu a sa ligne en base et son dossier
//! `terminals_dir()/<id>` (journal et point de reprise, tenus par son thread). Au démarrage, ceux qui
//! n'étaient pas sortis sont restaurés avant la connexion au pty-host ; la réponse à `List` dit ensuite
//! si leur PTY vit encore (handover : la suite des octets arrive) ou non (redémarrage de la machine :
//! séparateur, puis un shell neuf dans le même dossier, sous le même identifiant).

mod checkpoint;
mod frames;
pub(crate) mod history;
mod journal;
mod login_env;
mod osc;
mod restore;
mod search;
mod session;
pub(crate) mod shell;

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use nyris_protocol::v1::{self, ClientKind, Envelope, event, response};
use nyris_runtime::Paths;
use nyris_term::{Emulator, EmulatorOptions, ReplyPalette};
use tokio::sync::{Notify, broadcast, mpsc, oneshot, watch};
use tokio::task::{AbortHandle, JoinHandle};
use tokio::time::{sleep, timeout, timeout_at};

use crate::db::Db;
use crate::pty_host::{PtyEvent, PtyHostClient};
use crate::server::{ConnHandle, response};
use journal::Mark;
pub(crate) use session::AgentSignal;
use session::{Cmd, Op, Outputs, Store, Terminal};

/// Pause de `supervise` entre deux connexions, doublée à chaque échec.
const RECONNECT_EVERY: Duration = Duration::from_millis(500);
const RECONNECT_MAX: Duration = Duration::from_secs(10);
/// Attente du pty-host par `TerminalCreate` juste après le démarrage du démon.
const HOST_WAIT: Duration = Duration::from_secs(5);
/// Événements gardés pour une connexion lente avant `Lagged`.
pub(crate) const EVENTS: usize = 256;
/// Taille d'un PTY découvert par ses octets avant la réponse à `List` : cas rare, l'hôte écrit ses
/// réponses avant le rejeu, sauf la part déjà écrite quand la requête lui parvient.
const ADOPTED_SIZE: (u16, u16) = (80, 24);
/// Délai de la résolution de l'environnement de connexion (contrainte globale).
const LOGIN_ENV_TIMEOUT: Duration = Duration::from_secs(5);
/// Inspection des dossiers courants par `TerminalList`, tous terminaux confondus.
const INSPECT_WAIT: Duration = Duration::from_secs(1);
/// Dossier d'un terminal relu par inspection au plus à ce rythme (un agent qui interroge
/// `TerminalList` en boucle).
const INSPECT_EVERY: Duration = Duration::from_secs(1);
/// Lignes d'historique par `TerminalScrollback`.
const MAX_SCROLLBACK_ROWS: usize = 500;

/// Taille maximale d'une réponse d'historique ou d'une image, bien sous `MAX_FRAME_LEN` : au-delà, les
/// lignes partent dans la réponse suivante (historique) ou dans une image de plus.
const MESSAGE_BUDGET: usize = 4 * 1024 * 1024;

type Host = Option<Arc<PtyHostClient>>;
/// Flux ouverts, par `(connexion, stream_id)` : la tâche qui les sert (`None` pendant l'attachement).
type Streams = Arc<Mutex<HashMap<(u64, u64), Option<AbortHandle>>>>;
/// Rendu d'un client : palette et taille de cellule en pixels.
type ClientInfo = (ReplyPalette, (u16, u16));

/// Activité d'un terminal d'espace, par identifiant d'espace (`projects::activity::run`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Activity {
    Started(String),
    Typed(String),
}

/// Environnement du shell de connexion, résolu une fois au démarrage du démon.
enum LoginEnv {
    Pending,
    Resolved(Arc<Vec<(String, String)>>),
    /// Délai dépassé, shell en échec, `NYRIS_LOGIN_ENV=0` ou Windows : repli sur celui du démon.
    Failed,
}

/// Où vivent les terminaux connus : la base et `terminals_dir()`.
struct Persist {
    db: Arc<Mutex<Db>>,
    dir: PathBuf,
    /// Historiques du shell par espace (`history::apply`).
    history: PathBuf,
}

impl Persist {
    /// Dossier du terminal `id`, seulement pour un identifiant de la forme que le démon crée (UUID) : rien
    /// d'autre n'est jamais créé ni supprimé sous `terminals_dir()`.
    fn dir_of(&self, id: &str) -> Option<PathBuf> {
        let id = uuid::Uuid::parse_str(id).ok()?;
        Some(self.dir.join(id.hyphenated().to_string()))
    }

    fn db(&self) -> MutexGuard<'_, Db> {
        lock(&self.db)
    }
}

/// Une écriture en base qui échoue est tracée : le terminal continue, sa persistance est dégradée.
fn logged(what: &str, id: &str, result: rusqlite::Result<()>) {
    if let Err(e) = result {
        tracing::error!(pty_id = id, error = %e, "base : {what}");
    }
}

pub(crate) struct Terminals {
    map: Mutex<HashMap<String, Arc<Terminal>>>,
    /// Créations comptées dans le plafond (`shell::terminal_limit`), pas encore dans `map`.
    creating: AtomicUsize,
    /// Absente dans les tests unitaires.
    persist: Option<Persist>,
    host: watch::Receiver<Host>,
    out: Outputs,
    /// Palette et cellule de chaque connexion (`TerminalSetClientInfo`).
    clients: Mutex<HashMap<u64, ClientInfo>>,
    streams: Streams,
    /// Scripts de l'intégration au shell ; absents s'ils n'ont pas pu être écrits.
    integration: Option<shell::Integration>,
    /// `settings.json`, relu à chaque terminal : le réglage vaut dès le terminal suivant.
    settings: PathBuf,
    /// Environnement du shell de connexion, attendu par chaque terminal jusqu'à `login_deadline`.
    login_env: watch::Receiver<LoginEnv>,
    /// `LOGIN_ENV_TIMEOUT` après le démarrage du démon.
    login_deadline: tokio::time::Instant,
    /// Repères d'agent des terminaux (OSC 7501, 9, 777), pris une fois par `Agents` (J6a).
    agent_signals: Mutex<Option<mpsc::UnboundedReceiver<session::AgentSignal>>>,
    /// Vrai une fois les terminaux connus restaurés (`restore`) : les requêtes qui lisent ou changent
    /// les terminaux ou la disposition l'attendent (`wait_restored`), sans quoi un client verrait une
    /// liste partielle et retirerait de sa disposition les terminaux pas encore restaurés.
    restored: watch::Sender<bool>,
    /// Activité des terminaux d'espace (`Terminals::activity`).
    activity: broadcast::Sender<Activity>,
    /// Un processus d'origine est perdu (`reborn`) : réveille `projects::runner::watch_setups`, seul à
    /// l'attendre.
    pub(crate) reborns: Notify,
}

/// Création comptée dans le plafond jusqu'à son inscription dans la carte, ou son échec.
struct Reserved<'a>(&'a AtomicUsize);

impl Drop for Reserved<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // Aucune section critique ne panique ; un poison ne laisse rien d'incohérent.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn error(code: &str, message: impl Into<String>) -> v1::Error {
    v1::Error {
        code: code.into(),
        message: message.into(),
    }
}

fn not_found(id: &str) -> v1::Error {
    error("not_found", format!("terminal {id} inconnu"))
}

fn unavailable() -> v1::Error {
    error("pty_host_unavailable", "pty-host injoignable")
}

fn pty_host_error(e: io::Error) -> v1::Error {
    error("pty_host", e.to_string())
}

/// Seul point où le démon accepte des octets d'un PTY : dédoublonnés (rejeu après reconnexion), puis
/// confiés à l'émulateur, sans l'attendre. Ils sont accusés une fois traités (`session::acks`) ; la
/// tâche 7 accusera ce qui est à la fois traité et écrit au journal.
fn accept_bytes(term: &Terminal, offset: u64, data: Vec<u8>) {
    let end = offset + data.len() as u64;
    let skip = {
        let mut meta = term.meta();
        if end <= meta.accepted {
            return;
        }
        if offset > meta.accepted {
            tracing::warn!(
                pty_id = term.id,
                from = meta.accepted,
                to = offset,
                "octets manquants"
            );
        }
        let skip = meta.accepted.saturating_sub(offset) as usize;
        meta.accepted = end;
        skip
    };
    let data = if skip == 0 {
        data
    } else {
        data[skip..].to_vec()
    };
    term.feed(data, end);
}

fn done(result: Result<(), v1::Error>) -> response::Result {
    match result {
        Ok(()) => response::Result::Ok(v1::Empty {}),
        Err(e) => response::Result::Error(e),
    }
}

/// Bornes de l'émulateur (`nyris-term`) : la taille gardée ici est toujours la sienne.
fn size(cols: u32, rows: u32) -> (u16, u16) {
    (cols.clamp(2, 1000) as u16, rows.clamp(1, 1000) as u16)
}

/// Dossier personnel de l'utilisateur ; vide si la variable manque.
pub(crate) fn home_dir() -> String {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var(var).unwrap_or_default()
}

/// Restaure les terminaux connus (hors des workers, voir `Terminals::restore`), puis démarre la
/// connexion au pty-host, dans la tâche rendue. Elle tient la connexion : l'interrompre la ferme
/// (jamais le pty-host). `hold` passe avant la restauration (`Terminals::restore`).
pub(crate) fn start(
    paths: Paths,
    bin: PathBuf,
    alive: watch::Sender<bool>,
    db: Arc<Mutex<Db>>,
    hold: impl FnOnce(&Terminals) + Send + 'static,
) -> (Arc<Terminals>, JoinHandle<()>) {
    let (host_tx, host) = watch::channel(None);
    let (events, _) = broadcast::channel(EVENTS);
    let (reap, mut reaped) = mpsc::unbounded_channel();
    let (login_tx, login) = watch::channel(LoginEnv::Pending);
    let (agent_tx, agent_rx) = mpsc::unbounded_channel();
    // `NYRIS_LOGIN_ENV=0` (tests, `.cargo/config.toml`) : pas de shell de connexion lancé.
    if std::env::var_os("NYRIS_LOGIN_ENV").is_some_and(|v| v == "0") {
        login_tx.send_replace(LoginEnv::Failed);
    } else {
        tokio::spawn(async move {
            // `$SHELL` (`default_shell`), jamais `terminal.shell` : l'environnement de connexion est
            // celui de la session de l'utilisateur, résolu une fois au démarrage du démon, alors que le
            // réglage change à tout moment et peut nommer un shell qui ne sait pas le rendre
            // (`nu`, `cmd`…).
            let shell = shell::default_shell();
            let resolved = login_env::resolve_login_env(&shell, LOGIN_ENV_TIMEOUT).await;
            login_tx.send_replace(match resolved {
                Some(env) => {
                    tracing::info!(
                        shell = shell[0],
                        vars = env.len(),
                        "environnement de connexion résolu"
                    );
                    LoginEnv::Resolved(Arc::new(env))
                }
                None => LoginEnv::Failed,
            });
        });
    }
    let dir = paths.terminals_dir();
    if let Err(e) = crate::private::dir(&dir) {
        tracing::error!(dir = %dir.display(), error = %e, "dossier des terminaux");
    }
    let terminals = Arc::new(Terminals {
        map: Mutex::new(HashMap::new()),
        creating: AtomicUsize::new(0),
        persist: Some(Persist {
            db: db.clone(),
            dir,
            history: paths.data_dir.join(history::DIR),
        }),
        host: host.clone(),
        out: Outputs {
            events,
            host: host.clone(),
            db: Some(db.clone()),
            reap,
            local_url: Arc::default(),
            agent: agent_tx,
        },
        clients: Mutex::new(HashMap::new()),
        streams: Arc::default(),
        integration: shell::Integration::install(&paths.data_dir.join("shell-integration"))
            .inspect_err(
                |e| tracing::error!(error = %e, "intégration au shell : scripts non écrits"),
            )
            .ok(),
        settings: paths.settings_path(),
        login_env: login,
        login_deadline: tokio::time::Instant::now() + LOGIN_ENV_TIMEOUT,
        agent_signals: Mutex::new(Some(agent_rx)),
        restored: watch::Sender::new(false),
        activity: broadcast::channel(EVENTS).0,
        reborns: Notify::new(),
    });
    // Terminaux tués à la demande, oubliés une fois leur sortie accusée (`session::acks`).
    let weak = Arc::downgrade(&terminals);
    tokio::spawn(async move {
        while let Some(id) = reaped.recv().await {
            let Some(terminals) = weak.upgrade() else {
                return;
            };
            terminals.forget(&id);
        }
    });
    // La connexion au pty-host après la restauration : la réconciliation de `List` lit la carte.
    let supervisor = tokio::spawn({
        let terminals = terminals.clone();
        async move {
            terminals.clone().restore(hold).await;
            supervise(paths, bin, alive, host_tx, terminals).await;
        }
    });
    (terminals, supervisor)
}

/// Connexion publiée tant qu'elle vit ; retirée (et donc fermée) même si `supervise` est
/// interrompue.
struct Attached<'a> {
    host: &'a watch::Sender<Host>,
    alive: &'a watch::Sender<bool>,
}

impl Drop for Attached<'_> {
    fn drop(&mut self) {
        self.host.send_replace(None);
        self.alive.send_replace(false);
    }
}

/// Tient la connexion au pty-host toute la vie du démon : connexion (ou lancement), événements,
/// puis reconnexion en arrière-plan après une perte ou une attente trop longue.
async fn supervise(
    paths: Paths,
    bin: PathBuf,
    alive: watch::Sender<bool>,
    host: watch::Sender<Host>,
    terminals: Arc<Terminals>,
) {
    let mut pause = RECONNECT_EVERY;
    loop {
        match PtyHostClient::connect_or_launch(&paths, &bin).await {
            Ok(client) => {
                tracing::info!(capabilities = ?client.capabilities(), "pty-host attaché");
                let client = Arc::new(client);
                let attached = Attached {
                    host: &host,
                    alive: &alive,
                };
                host.send_replace(Some(client.clone()));
                alive.send_replace(true);
                terminals.follow(&client).await;
                drop(attached);
                tracing::warn!("connexion au pty-host perdue");
                pause = RECONNECT_EVERY;
            }
            Err(e) => {
                tracing::warn!(error = %e, "pty-host injoignable");
                // Binaire absent, hôte qui ne démarre pas : pas de boucle serrée.
                pause = (pause * 2).min(RECONNECT_MAX);
            }
        }
        sleep(pause).await;
    }
}

/// Nom court du programme de `argv` (`/bin/zsh` → `zsh`, `C:\…\pwsh.exe` → `pwsh.exe`).
fn program_name(argv: &[String]) -> Option<String> {
    let first = argv.first()?;
    let name = first.rsplit(['/', '\\']).next().unwrap_or(first);
    (!name.is_empty()).then(|| name.to_owned())
}

impl Terminals {
    fn map(&self) -> MutexGuard<'_, HashMap<String, Arc<Terminal>>> {
        lock(&self.map)
    }

    /// Le terminal `id` est connu (vivant ou sorti, pas encore oublié).
    pub(crate) fn knows(&self, id: &str) -> bool {
        self.get(id).is_some()
    }

    fn get(&self, id: &str) -> Option<Arc<Terminal>> {
        self.map().get(id).cloned()
    }

    pub(crate) fn events(&self) -> broadcast::Receiver<v1::Event> {
        self.out.events.subscribe()
    }

    /// Émetteur des événements des connexions, partagé avec les projets.
    pub(crate) fn event_sender(&self) -> broadcast::Sender<v1::Event> {
        self.out.events.clone()
    }

    /// Signal du service des ports : une URL locale vient de paraître dans un terminal.
    pub(crate) fn local_url(&self) -> Arc<Notify> {
        self.out.local_url.clone()
    }

    pub(crate) fn activity(&self) -> broadcast::Receiver<Activity> {
        self.activity.subscribe()
    }

    /// Terminaux non sortis, par espace.
    pub(crate) fn live_by_workspace(&self) -> HashMap<String, u32> {
        let mut live = HashMap::new();
        for term in self.map().values() {
            let meta = term.meta();
            if let (Some(ws), None) = (&meta.workspace_id, meta.exit) {
                *live.entry(ws.clone()).or_default() += 1;
            }
        }
        live
    }

    /// Terminaux non sortis de l'espace `ws`.
    pub(crate) fn live_in(&self, ws: &str) -> Vec<String> {
        self.map()
            .iter()
            .filter(|(_, term)| {
                let meta = term.meta();
                meta.workspace_id.as_deref() == Some(ws) && meta.exit.is_none()
            })
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Repères d'agent de tous les terminaux ; `None` après le premier appel.
    pub(crate) fn take_agent_signals(
        &self,
    ) -> Option<mpsc::UnboundedReceiver<session::AgentSignal>> {
        self.agent_signals
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    /// Verdict de la sonde 7501 `seq` du terminal `id` (agent du catalogue au premier plan ou non).
    pub(crate) fn status_verdict(&self, id: &str, seq: u64, agent: bool) {
        if let Some(term) = self.get(id) {
            term.send(Cmd::StatusVerdict(seq, agent));
        }
    }

    /// Espace du terminal `terminal_id`, `None` hors espace ou s'il est inconnu.
    pub(crate) fn workspace_of(&self, terminal_id: &str) -> Option<String> {
        self.get(terminal_id)?.meta().workspace_id.clone()
    }

    /// Pid du shell du terminal `id`, et s'il est un shell neuf qui remplace un processus perdu
    /// (`reborn`) ; `None` : terminal inconnu.
    pub(crate) fn shell_of(&self, id: &str) -> Option<(u32, bool)> {
        let term = self.get(id)?;
        let meta = term.meta();
        Some((meta.pid, meta.reborn))
    }

    /// Fin du processus lancé dans le terminal `id` : `None` s'il vit, sinon son code (`None` : inconnu,
    /// terminal oublié, ou processus perdu et remplacé par un shell neuf sous le même identifiant).
    /// Jamais sous le verrou de la base : `note_exit` prend les métadonnées, puis la base.
    pub(crate) fn ended(&self, id: &str) -> Option<Option<i32>> {
        let Some(term) = self.get(id) else {
            return Some(None);
        };
        let meta = term.meta();
        if meta.reborn { Some(None) } else { meta.exit }
    }

    /// Le terminal `id` est sorti ou oublié. Un shell neuf (`reborn`) qui vit ne l'est pas, à la
    /// différence de `ended`.
    pub(crate) fn gone(&self, id: &str) -> bool {
        self.get(id).is_none_or(|term| term.meta().exit.is_some())
    }

    /// Le shell du terminal `id` a affiché son invite (premier OSC 133 A), et son dossier courant ;
    /// `None` : terminal inconnu.
    pub(crate) fn readiness(&self, id: &str) -> Option<(bool, String)> {
        let term = self.get(id)?;
        let meta = term.meta();
        Some((meta.shell_ready, meta.cwd.clone()))
    }

    /// Une frappe d'un client est arrivée dans `id` depuis son dernier repère OSC 133 A ou B.
    pub(crate) fn typed_since_prompt(&self, id: &str) -> bool {
        self.get(id).is_some_and(|t| t.meta().typed)
    }

    /// Nom court du programme lancé par le démon dans le PTY de `id` (son shell) ; `None` : inconnu.
    pub(crate) fn launched_shell(&self, id: &str) -> Option<String> {
        self.get(id)?.meta().shell.clone()
    }

    /// Repères OSC 133 A lus dans le terminal `id` depuis le lancement du démon ; `None` : inconnu.
    pub(crate) fn prompts(&self, id: &str) -> Option<u64> {
        Some(self.get(id)?.meta().prompts)
    }

    /// Les `n` dernières lignes de texte du terminal `id`, historique puis écran : lignes repliées
    /// rejointes, blancs de fin ôtés. `None` : terminal inconnu ou fermé.
    pub(crate) async fn tail(&self, id: &str, n: usize) -> Option<Vec<String>> {
        let term = self.get(id)?;
        let history = term.scrollback(0..n.min(MAX_SCROLLBACK_ROWS)).await?;
        let view = term.view().await?;
        // L'historique vient du plus récent au plus ancien.
        let rows = history.rows.iter().rev().chain(&view.rows);
        let mut lines: Vec<String> = Vec::new();
        let mut continued = false;
        for row in rows {
            let text = row.runs.iter().map(|r| r.text.as_str());
            match lines.last_mut() {
                Some(last) if continued => last.extend(text),
                _ => lines.push(text.collect()),
            }
            continued = row.wrapped;
        }
        for line in &mut lines {
            line.truncate(line.trim_end().len());
        }
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        Some(lines.split_off(lines.len().saturating_sub(n)))
    }

    /// `settings.json` du démon.
    pub(crate) fn settings_path(&self) -> &Path {
        &self.settings
    }

    /// `PATH` de l'environnement de connexion s'il est résolu, sinon celui du démon ; sans attendre.
    pub(crate) fn login_path_now(&self) -> Option<std::ffi::OsString> {
        if let LoginEnv::Resolved(env) = &*self.login_env.borrow() {
            let path = env.iter().rev().find(|(k, _)| k == "PATH");
            if let Some((_, v)) = path {
                return Some(v.into());
            }
        }
        std::env::var_os("PATH")
    }

    /// L'environnement de connexion est résolu ou en échec : `login_path_now` ne changera plus.
    pub(crate) fn login_settled(&self) -> bool {
        !matches!(&*self.login_env.borrow(), LoginEnv::Pending)
    }

    /// Diffuse `kind` à toutes les connexions.
    pub(crate) fn publish(&self, kind: event::Kind) {
        let _ = self.out.events.send(v1::Event { kind: Some(kind) });
    }

    /// Réglages d'un émulateur créé ou restauré maintenant (`shell::emulator_options`).
    fn emulator_options(&self) -> EmulatorOptions {
        shell::emulator_options(&self.settings)
    }

    /// `TerminalExited` de chaque terminal sorti encore connu : renvoyés à un client qui a perdu des
    /// événements.
    pub(crate) fn exits(&self) -> Vec<v1::Event> {
        self.map()
            .values()
            .filter_map(|term| {
                let code = term.meta().exit?;
                let exited = v1::TerminalExited {
                    terminal_id: term.id.clone(),
                    code,
                };
                Some(v1::Event {
                    kind: Some(event::Kind::TerminalExited(exited)),
                })
            })
            .collect()
    }

    /// `PATH` de l'environnement de connexion, attendu comme dans `command()` (au plus `LOGIN_ENV_TIMEOUT`
    /// après le démarrage du démon) ; `None` si `NYRIS_LOGIN_ENV=0`, en échec ou délai dépassé.
    pub(crate) async fn login_path(&self) -> Option<String> {
        let mut login = self.login_env.clone();
        let settled = |e: &LoginEnv| !matches!(e, LoginEnv::Pending);
        let env = timeout_at(self.login_deadline, login.wait_for(settled))
            .await
            .ok()?
            .ok()?;
        let LoginEnv::Resolved(env) = &*env else {
            return None;
        };
        env.iter()
            .find(|(k, _)| k == "PATH")
            .map(|(_, v)| v.clone())
    }

    /// Commande et environnement d'un terminal (`argv` vide : shell par défaut des réglages, avec
    /// l'intégration si le réglage la permet), et l'avis d'un shell réglé introuvable ou d'un réglage
    /// invalide, une fois l'environnement de connexion résolu ou en échec : attendu au plus jusqu'à
    /// `LOGIN_ENV_TIMEOUT` après le démarrage du démon, celui du démon à défaut. Le pty-host est
    /// attendu en même temps (`HOST_WAIT` au plus) : un hôte d'avant `pty.batch.v1` ne reçoit
    /// jamais un script `.cmd`/`.bat` réglé, le shell par défaut part à sa place. `workspace_id` : son
    /// historique du shell (`history::apply`), le même à la création et à chaque relance.
    /// `identity` (`agents::token::terminal_env`) est posée en dernier.
    fn command(
        &self,
        argv: Vec<String>,
        env: Vec<String>,
        workspace_id: Option<String>,
        identity: Vec<String>,
    ) -> impl Future<Output = (Vec<String>, Vec<String>, Option<String>)> + Send + 'static {
        let integration = self
            .integration
            .clone()
            .filter(|_| argv.is_empty() && shell::integration_enabled(&self.settings));
        let mut login = self.login_env.clone();
        let deadline = self.login_deadline;
        let settings = self.settings.clone();
        let mut host = self.host.clone();
        // Sans persistance (tests unitaires), aucun dossier d'historique.
        let history = self.persist.as_ref().map(|p| p.history.clone());
        async move {
            let settled = |e: &LoginEnv| !matches!(e, LoginEnv::Pending);
            let login_env = async {
                match timeout_at(deadline, login.wait_for(settled)).await {
                    Ok(Ok(env)) => match &*env {
                        LoginEnv::Resolved(env) => Some(env.clone()),
                        _ => None,
                    },
                    _ => None,
                }
            };
            // ponytail: capacité de la connexion du moment ; une reconnexion avant `Spawn` vers un
            // autre hôte n'est pas suivie (un hôte n'est remplacé que sans PTY vivant). Sans hôte,
            // rien ne sera lancé : on suppose la capacité.
            let batch_ok = async {
                match timeout(HOST_WAIT, host.wait_for(Option::is_some)).await {
                    Ok(Ok(client)) => client
                        .as_ref()
                        .is_none_or(|c| c.supports(crate::pty_host::BATCH)),
                    _ => true,
                }
            };
            let (login_env, batch_ok) = tokio::join!(login_env, batch_ok);
            let login_env = login_env.as_deref().map(Vec::as_slice);
            let (argv, mut env, notice) = shell::command(
                argv,
                env,
                login_env,
                integration.as_ref(),
                &settings,
                batch_ok,
            );
            let shell = argv
                .first()
                .map(|a| Path::new(a).file_stem().unwrap_or_default());
            let shell = shell.map(|s| s.to_string_lossy()).unwrap_or_default();
            let (root, workspace_id) = match &history {
                Some(root) => (root.as_path(), workspace_id.as_deref()),
                None => (Path::new(""), None),
            };
            let scope = history::Scope::read(&settings);
            history::apply(&mut env, &shell, workspace_id, root, scope);
            env.extend(identity);
            (argv, env, notice)
        }
    }

    /// Persistance neuve du terminal `id` (dossier créé) ; `None` sans persistance possible.
    fn new_store(&self, id: &str) -> Option<Store> {
        let dir = self.persist.as_ref()?.dir_of(id)?;
        Store::create(dir)
            .inspect_err(|e| tracing::error!(pty_id = id, error = %e, "persistance du terminal"))
            .ok()
    }

    /// Terminal d'un PTY inconnu de la base (créé par un démon d'avant la persistance) : émulateur
    /// vide, puis les octets non accusés.
    fn adopt(&self, pty_id: &str, size: (u16, u16), accepted: u64) -> Option<Arc<Terminal>> {
        let out = self.out.clone();
        let emu = Emulator::with_options(size.0, size.1, &self.emulator_options());
        let store = self.new_store(pty_id);
        // En base seulement s'il a un dossier : il sera restauré au prochain démarrage.
        if let Some(p) = self.persist.as_ref().filter(|_| store.is_some()) {
            logged(
                "PTY repris",
                pty_id,
                p.db().terminal_insert(pty_id, "", false),
            );
        }
        match Terminal::start(
            pty_id.into(),
            String::new(),
            false,
            emu,
            accepted,
            store,
            out,
        ) {
            Ok(term) => {
                tracing::info!(pty_id, "PTY repris");
                self.map().insert(pty_id.into(), term.clone());
                Some(term)
            }
            Err(e) => {
                tracing::error!(pty_id, error = %e, "thread du terminal");
                None
            }
        }
    }

    /// `restore_all` hors des workers Tokio (M5), qui servent les connexions pendant ce temps (`GetStatus`
    /// répond aussitôt), puis ouvre `restored`, même après une panique : jamais de requête en attente
    /// pour toujours, au prix d'une liste partielle si la panique a coupé la boucle (lignes non
    /// restaurées : leurs PTY seront repris vides par `adopt`). `hold` passe avant la restauration, sur
    /// le même thread (tests : restauration retenue).
    async fn restore(self: Arc<Self>, hold: impl FnOnce(&Terminals) + Send + 'static) {
        let terminals = self.clone();
        let restored = tokio::task::spawn_blocking(move || {
            hold(&terminals);
            terminals.restore_all();
        })
        .await;
        if let Err(e) = restored {
            tracing::error!(error = %e, "restauration interrompue");
        }
        self.restored.send_replace(true);
    }

    /// Attend la fin de la restauration (`restore`).
    pub(crate) async fn wait_restored(&self) {
        let _ = self.restored.subscribe().wait_for(|done| *done).await;
    }

    /// Terminaux connus en base : les sortis sont oubliés (ligne et dossier), les autres restaurés
    /// depuis leur point de reprise et leur journal, en attente de la réponse à `List`.
    // ponytail: restauration en série, requêtes de terminaux en attente jusqu'au bout ; en parallèle
    // si le nombre de terminaux la rend lente.
    fn restore_all(&self) {
        let Some(p) = &self.persist else { return };
        let rows = match p.db().terminals() {
            Ok(rows) => rows,
            Err(e) => {
                tracing::error!(error = %e, "base : terminaux connus illisibles");
                return;
            }
        };
        let opts = self.emulator_options();
        for row in rows {
            let Some(dir) = p.dir_of(&row.id) else {
                continue;
            };
            if row.exited {
                logged("oubli", &row.id, p.db().terminal_delete(&row.id));
                if let Err(e) = std::fs::remove_dir_all(&dir)
                    && e.kind() != io::ErrorKind::NotFound
                {
                    tracing::warn!(pty_id = row.id, error = %e, "dossier du terminal non supprimé");
                }
                continue;
            }
            // Relecture isolée : un fichier qui la fait paniquer (ou la bloque) ne coûte que ce
            // terminal, mis en quarantaine (jamais supprimé) et repris sur son point de reprise seul.
            let load = {
                let dir = dir.clone();
                restore::guarded(move || restore::load(&dir, &opts)).flatten()
            };
            let (restored, store) = match load {
                Some(restored) => {
                    let store = Store::open(dir, restored.journal_len, restored.next_seq);
                    (restored, store)
                }
                None => match restore::quarantine(&dir) {
                    Some(quarantined) => {
                        tracing::error!(
                            pty_id = row.id,
                            "relecture en échec : dossier en quarantaine"
                        );
                        let restored = restore::fallback(Some(quarantined), &opts);
                        (restored, Store::create(dir))
                    }
                    // Dossier non déplacé : laissé intact (rien n'y est écrit), sans persistance pour
                    // cette session ; le prochain démarrage réessaiera.
                    None => {
                        tracing::error!(
                            pty_id = row.id,
                            "relecture en échec, quarantaine impossible : terminal sans persistance"
                        );
                        let restored = restore::fallback(Some(dir), &opts);
                        (restored, Err(io::Error::other("dossier laissé intact")))
                    }
                },
            };
            let store = store
                .inspect_err(|e| tracing::error!(pty_id = row.id, error = %e, "persistance"))
                .ok();
            let out = self.out.clone();
            let id = row.id.clone();
            let end = restored.end;
            match Terminal::start(id, row.cwd, row.background, restored.emu, end, store, out) {
                Ok(term) => {
                    tracing::info!(pty_id = row.id, offset = end, "terminal restauré");
                    let mut meta = term.meta();
                    meta.restored = true;
                    // Repères relus : justes si le PTY vit encore (handover) ; sinon `reborn` remet
                    // `shell_ready` et la phase à zéro, la dernière sortie reste.
                    meta.shell_ready = row.shell.shell_ready;
                    meta.last_phase = row
                        .shell
                        .last_phase
                        .and_then(|p| v1::CommandPhase::try_from(p).ok());
                    meta.last_output = row.shell.last_output;
                    meta.last_truncated = row.shell.last_truncated;
                    meta.last_exit_code = row.shell.last_exit_code;
                    meta.workspace_id = row.workspace_id;
                    meta.tab_title = row.tab_title;
                    meta.tab_color = row.tab_color;
                    drop(meta);
                    self.map().insert(row.id, term);
                }
                Err(e) => tracing::error!(pty_id = row.id, error = %e, "thread du terminal"),
            }
        }
    }

    /// Oublie le terminal : sa ligne en base, puis son dossier, par son thread (fichiers fermés) ou ici
    /// s'il est déjà arrêté (panne : fichiers fermés en sortant).
    fn forget(&self, id: &str) {
        if let Some(term) = self.map().remove(id) {
            let Some(p) = &self.persist else {
                term.send(Cmd::Close);
                return;
            };
            logged("oubli", id, p.db().terminal_delete(id));
            if !term.send(Cmd::Close)
                && let Some(dir) = p.dir_of(id)
                && let Err(e) = std::fs::remove_dir_all(&dir)
                && e.kind() != io::ErrorKind::NotFound
            {
                tracing::warn!(pty_id = id, error = %e, "dossier du terminal non supprimé");
            }
        }
    }

    /// PTY disparu avec la machine, ou terminal sorti relancé à la demande : `separator` après
    /// l'historique, puis un shell neuf dans le même dossier, sous le même identifiant (tâche à part :
    /// `follow` n'attend ni une réponse du pty-host, ni l'environnement de connexion). `exit_ack` : fin du
    /// flux d'un PTY sorti dont l'accusé de sortie a pu être écrasé par la remise à zéro ; accusé avant
    /// `Spawn`, sur la même connexion, pour que l'hôte l'oublie (sinon `Spawn` est refusé : `exists`).
    fn reborn(&self, term: Arc<Terminal>, separator: String, exit_ack: Option<u64>) {
        {
            let mut meta = term.meta();
            // Le flux du nouveau PTY repart de 0 ; `Reborn` part avant ses octets.
            meta.accepted = 0;
            // Shell neuf : ni invite ni OSC 7 encore.
            meta.shell_ready = false;
            meta.last_phase = None;
            meta.cwd_reported = false;
            meta.reborning = true;
            meta.reborn = true;
            meta.spawn_deferred = false;
        }
        self.reborns.notify_one();
        let (reset_tx, reset) = oneshot::channel();
        term.send(Cmd::Reborn(separator, reset_tx));
        let cwd = term.meta().cwd.clone();
        // Venu de la base (OSC 7 d'une session précédente) : vérifié avant tout accès au disque.
        let cwd = if osc::valid_cwd(&cwd) && std::path::Path::new(&cwd).is_dir() {
            cwd
        } else {
            home_dir()
        };
        let workspace_id = term.meta().workspace_id.clone();
        // Shell neuf, jeton neuf : son empreinte est rangée avant le `Spawn`.
        let (identity, hash) =
            crate::agents::token::terminal_env(&term.id, workspace_id.as_deref());
        // L'empreinte d'avant, remise si ce `Spawn` est refusé alors qu'un shell d'avant vit (réponse d'un
        // `Spawn` précédent perdue, `exists`) : ce shell porte encore l'ancien jeton.
        let token_db = self.persist.as_ref().map(|p| p.db.clone());
        let previous_hash = self.persist.as_ref().and_then(|p| {
            let db = p.db();
            let previous = db.agent_token_hash(&term.id).ok().flatten();
            logged(
                "jeton d'agent",
                &term.id,
                db.agent_token_set(&term.id, &hash),
            );
            previous
        });
        let command = self.command(Vec::new(), Vec::new(), workspace_id, identity);
        let host = self.host.clone();
        let reap = self.out.reap.clone();
        // Annoncé aux agents une fois le shell lancé : sans `exit_ack`, le PTY a disparu (restauration).
        let agent = self.out.agent.clone();
        let lost = exit_ack.is_none();
        tokio::spawn(async move {
            // Le nouveau PTY porte le même identifiant : avant lui, l'accusé de l'ancien flux est remis
            // à zéro, et celui qui était peut-être en route est parti. Thread arrêté : terminal fermé
            // (sa panne l'a noté sorti) ; plus de relance en cours, sinon `busy` sans fin aux frappes.
            // Un `kill` accepté entre-temps (confié à cette tâche) oublie le terminal.
            if reset.await.is_err() {
                let killed = {
                    let mut meta = term.meta();
                    meta.reborning = false;
                    meta.kill_requested
                };
                if killed {
                    let _ = reap.send(term.id.clone());
                }
                return;
            }
            drop(term.acks_turn.lock().await);
            let (argv, env, notice) = command.await;
            {
                let mut meta = term.meta();
                meta.shell = program_name(&argv);
                meta.typed = false;
            }
            // Après le séparateur, avant tout octet du nouveau PTY.
            if let Some(notice) = notice {
                term.send(Cmd::Notice(notice));
            }
            // Taille du moment : un pilote a pu redimensionner pendant l'attente.
            let (cols, rows) = {
                let meta = term.meta();
                (meta.cols, meta.rows)
            };
            let spawn = v1::Spawn {
                pty_id: term.id.clone(),
                argv,
                cwd,
                env,
                cols: cols.into(),
                rows: rows.into(),
                // L'écran garde l'historique (et le séparateur) : ConPTY y reprend le curseur, sans
                // l'effacer à sa première peinture. Sa requête de position (`ESC[6n`) reçoit la réponse
                // de l'émulateur, comme toute requête. Hôte sans la capacité : retiré (`spawn`).
                inherit_cursor: true,
            };
            // Connexion du moment, attendue comme pour une création. Sans elle, le terminal n'est pas
            // sorti : marqué sorti, il serait effacé (base et historique) au démarrage suivant.
            let mut host = host;
            let client = match timeout(HOST_WAIT, host.wait_for(Option::is_some)).await {
                Ok(Ok(client)) => client.clone(),
                _ => None,
            };
            // Sortie de l'ancien PTY accusée d'abord, même s'il est tué ensuite : sinon l'hôte le garde.
            if let (Some(client), Some(end)) = (&client, exit_ack) {
                let _ = client.ack(&term.id, end, true).await;
            }
            // Tué pendant l'attente : aucun nouveau PTY, oublié directement (`reborning` reste vrai : un
            // second `kill` d'ici là passe aussi par cette tâche).
            if term.meta().kill_requested {
                let _ = reap.send(term.id.clone());
                return;
            }
            let spawned = match client {
                Some(client) => client.spawn(spawn).await.map(|pid| (pid, client)),
                None => Err(io::ErrorKind::BrokenPipe.into()),
            };
            match spawned {
                Ok((pid, client)) => {
                    tracing::info!(pty_id = term.id, pid, "shell relancé");
                    let killed = {
                        let mut meta = term.meta();
                        meta.pid = pid;
                        meta.reborning = false;
                        meta.spawn_deferred = false;
                        meta.kill_requested
                    };
                    // `kill` arrivé pendant `Spawn` : il a laissé le signal à cette tâche.
                    if killed {
                        if let Err(e) = client.kill(&term.id, 0).await {
                            tracing::warn!(pty_id = term.id, error = %e, "shell relancé non tué");
                        }
                    } else {
                        let _ = agent.send(AgentSignal::Reborn(term.id.clone(), lost));
                    }
                }
                // Jamais « sorti » : la base et l'historique seraient effacés au démarrage suivant.
                // Relancé par le prochain `List` (un second séparateur au plus) ; s'il y est (`Spawn`
                // abouti, réponse perdue), `apply_list` porte un `kill` resté en attente.
                Err(e) => {
                    tracing::warn!(pty_id = term.id, error = %e, "shell non relancé, relance différée");
                    let mut meta = term.meta();
                    // Refusé par un hôte joignable : aucun shell, rien à tuer.
                    if meta.kill_requested && e.kind() != io::ErrorKind::BrokenPipe {
                        drop(meta);
                        let _ = reap.send(term.id.clone());
                        return;
                    }
                    meta.reborning = false;
                    meta.restored = true;
                    // `relaunch` peut le relancer sans attendre `List`. Sauf si un pid est arrivé
                    // entre-temps (`List` : un `Spawn` d'avant a abouti, celui-ci est refusé, `exists`) :
                    // le shell vit, une relance le remettrait à zéro.
                    meta.spawn_deferred = meta.pid == 0;
                    if meta.pid != 0
                        && let (Some(db), Some(previous)) = (&token_db, previous_hash)
                    {
                        drop(meta);
                        let db = db.lock().unwrap_or_else(|e| e.into_inner());
                        logged(
                            "jeton d'agent",
                            &term.id,
                            db.agent_token_set(&term.id, &previous),
                        );
                    }
                }
            }
        });
    }

    /// Suit une connexion au pty-host jusqu'à sa perte.
    async fn follow(&self, client: &PtyHostClient) {
        let mut events = client.events();
        // Seuls les PTY que l'hôte avait déjà (pid reçu) avant `List` peuvent y manquer : un `Spawn`
        // parti en même temps peut être traité après.
        let known: HashSet<String> = self
            .map()
            .values()
            .filter(|t| t.meta().pid != 0)
            .map(|t| t.id.clone())
            .collect();
        let list = client.list();
        tokio::pin!(list);
        let mut listed = false;
        loop {
            tokio::select! {
                // `List` d'abord : la requête part dès le premier tour, même sous un flot.
                biased;
                ptys = &mut list, if !listed => {
                    listed = true;
                    let Ok(ptys) = ptys else { return };
                    // La réponse s'applique d'abord ; les événements déjà en file (lus avant
                    // elle) passent ensuite, sans qu'une sortie inconnue n'écrase un vrai code.
                    let queued: Vec<PtyEvent> =
                        (0..events.len()).map_while(|_| events.try_recv().ok()).collect();
                    self.apply_list(client, ptys, &known, &queued).await;
                    for event in queued {
                        if !self.route(client, event).await {
                            return;
                        }
                    }
                }
                event = events.recv() => match event {
                    Some(event) => if !self.route(client, event).await { return },
                    None => return,
                },
            }
        }
    }

    /// État des PTY d'après `List`. `known` : PTY connus de l'hôte avant la requête ; `queued` :
    /// événements reçus avant la réponse, pas encore traités.
    async fn apply_list(
        &self,
        client: &PtyHostClient,
        ptys: Vec<v1::PtyInfo>,
        known: &HashSet<String>,
        queued: &[PtyEvent],
    ) {
        let listed: HashSet<&str> = ptys.iter().map(|p| p.pty_id.as_str()).collect();
        let exit_queued = |id: &str| {
            queued
                .iter()
                .any(|e| matches!(e, PtyEvent::Exit { pty_id, .. } if pty_id == id))
        };
        // Vivants pour nous, absents de la liste : sortis, code inconnu (rien d'eux en file). Sauf si
        // leur vraie sortie attend en file.
        let vanished: Vec<Arc<Terminal>> = self
            .map()
            .values()
            .filter(|t| known.contains(&t.id) && t.meta().exit.is_none())
            .filter(|t| !listed.contains(t.id.as_str()) && !exit_queued(&t.id))
            .cloned()
            .collect();
        for term in vanished {
            term.send(Cmd::Exited(None));
        }
        // Restaurés au démarrage (ou relance différée) : PTY absent, la machine a redémarré. Relance
        // notée sous le même verrou : un `relaunch` venu avant `reborn` n'en lance pas une seconde.
        let reborn: Vec<Arc<Terminal>> = self
            .map()
            .values()
            .filter(|t| {
                let mut meta = t.meta();
                let listed = listed.contains(t.id.as_str());
                let due = std::mem::take(&mut meta.restored) && !listed;
                // Listé : son PTY existe, plus rien de différé.
                if listed {
                    meta.spawn_deferred = false;
                }
                if due {
                    meta.reborning = true;
                    meta.spawn_deferred = false;
                }
                due
            })
            .cloned()
            .collect();
        for term in reborn {
            self.reborn(term, restore::separator(), None);
        }
        let mut kills = Vec::new();
        for pty in ptys {
            if pty.exited {
                // Connu : son `Exit` vient derrière ses derniers octets (en file, ou après cette
                // réponse, que l'hôte écrit avant le rejeu) ; son terminal l'accusera une fois tout
                // journalisé. Inconnu (état perdu) : repris de même, jamais accusé ici avant son
                // rejeu, que l'hôte oublierait alors. Accusé ici sans octet à rejouer (son `Exit` seul
                // a pu passer, sans terminal pour l'accuser) ou si la reprise échoue : sans cet
                // accusé, l'hôte le garde et ne se retire jamais.
                if self.get(&pty.pty_id).is_none()
                    && (pty.acked_offset == pty.next_offset
                        || self
                            .adopt(&pty.pty_id, size(pty.cols, pty.rows), pty.acked_offset)
                            .is_none())
                {
                    let _ = client.ack(&pty.pty_id, pty.next_offset, true).await;
                }
                continue;
            }
            let size = size(pty.cols, pty.rows);
            let term = match self.get(&pty.pty_id) {
                Some(term) => term,
                None => match self.adopt(&pty.pty_id, size, pty.acked_offset) {
                    Some(term) => term,
                    None => continue,
                },
            };
            let kill = {
                let mut meta = term.meta();
                meta.pid = pty.pid;
                // `Spawn` abouti, réponse perdue : le shell vit.
                meta.spawn_deferred = false;
                // Taille du PTY, à l'émulateur seulement (repris à 80×24 avant la réponse).
                if (meta.cols, meta.rows) != size {
                    (meta.cols, meta.rows) = size;
                    term.send(Cmd::Resize(size.0, size.1));
                }
                meta.kill_requested
            };
            // `kill` accepté pendant une relance dont la réponse s'est perdue avec la connexion.
            if kill {
                kills.push(pty.pty_id.clone());
            }
        }
        // Hors de `follow` : la lectrice de la connexion peut attendre que `follow` vide la file
        // d'événements (bornée), pleine d'octets reçus avant la réponse.
        let host = self.host.borrow().clone();
        if let Some(host) = host
            && !kills.is_empty()
        {
            tokio::spawn(async move {
                for id in kills {
                    if let Err(e) = host.kill(&id, 0).await {
                        tracing::warn!(pty_id = id, error = %e, "kill en attente non envoyé");
                    }
                }
            });
        }
    }

    /// Faux : connexion perdue.
    async fn route(&self, client: &PtyHostClient, event: PtyEvent) -> bool {
        match event {
            PtyEvent::Data {
                pty_id,
                offset,
                data,
            } => {
                let term = match self.get(&pty_id) {
                    Some(term) => term,
                    None => match self.adopt(&pty_id, ADOPTED_SIZE, offset) {
                        Some(term) => term,
                        None => return true,
                    },
                };
                accept_bytes(&term, offset, data);
            }
            PtyEvent::Exit {
                pty_id,
                code,
                signal,
            } => {
                tracing::info!(pty_id, ?code, ?signal, "PTY sorti");
                // Inconnu : accusé avec la réponse à `List` (rien à rejouer, ou reprise refusée).
                // Connu : son terminal note la sortie et l'accuse une fois ses octets traités ; à sa
                // place s'il est en panne (sortie déjà notée).
                if let Some(term) = self.get(&pty_id)
                    && !term.send(Cmd::Exited(code))
                {
                    let end = term.meta().accepted;
                    let _ = client.ack(&pty_id, end, true).await;
                }
            }
            PtyEvent::Lost => return false,
        }
        true
    }

    /// Terminaux non sortis (`Status.terminals_live`).
    pub(crate) fn live_count(&self) -> u32 {
        let live = self
            .map()
            .values()
            .filter(|t| t.meta().exit.is_none())
            .count();
        u32::try_from(live).unwrap_or(u32::MAX)
    }

    /// `bytes` au PTY sans connexion ni pilote (commande d'un onglet par défaut), sur le modèle de
    /// `mark`. Refusés si le terminal est sorti (`exited`) ou renaît (`busy`).
    pub(crate) fn write_startup(&self, id: &str, bytes: &[u8]) -> Result<(), v1::Error> {
        let term = self.get(id).ok_or_else(|| not_found(id))?;
        let (exited, reborning) = {
            let meta = term.meta();
            (meta.exit.is_some(), meta.reborning)
        };
        if exited {
            return Err(error("exited", format!("terminal {id} sorti")));
        }
        if reborning {
            return Err(error("busy", format!("terminal {id} en cours de relance")));
        }
        for permit in term.reserve(1, bytes.len())? {
            permit.send(Op::Write(bytes.to_vec()));
        }
        Ok(())
    }

    /// Une place sous le plafond, comptée et réservée sous le verrou de la carte : de créations
    /// simultanées, celles au-delà sont refusées (`limit`). Comptés : les terminaux non sortis et les
    /// créations en cours ; la restauration et la relance n'y passent jamais.
    fn reserve(&self) -> Result<Reserved<'_>, v1::Error> {
        let limit = shell::terminal_limit(&self.settings);
        let map = self.map();
        let open = map.values().filter(|t| t.meta().exit.is_none()).count()
            + self.creating.load(Ordering::Relaxed);
        if open >= limit {
            let message = format!("{open} terminaux ouverts, le maximum : fermez-en un d'abord");
            return Err(error("limit", message));
        }
        self.creating.fetch_add(1, Ordering::Relaxed);
        Ok(Reserved(&self.creating))
    }

    async fn wait_host(&self) -> Result<Arc<PtyHostClient>, v1::Error> {
        let mut host = self.host.clone();
        match timeout(HOST_WAIT, host.wait_for(Option::is_some)).await {
            Ok(Ok(client)) => client.clone().ok_or_else(unavailable),
            _ => Err(unavailable()),
        }
    }

    pub(crate) async fn create(
        self: &Arc<Self>,
        req: v1::TerminalCreate,
    ) -> Result<String, v1::Error> {
        // Espace vérifié avant toute attente ou écriture : son dossier remplace `$HOME`.
        let workspace = if req.workspace_id.is_empty() {
            None
        } else {
            let row = match &self.persist {
                Some(p) => p
                    .db()
                    .workspace(&req.workspace_id)
                    .map_err(|e| error("db", e.to_string()))?,
                None => None,
            };
            let row = row.ok_or_else(|| {
                let message = format!("unknown workspace: {}", req.workspace_id);
                error("unknown_workspace", message)
            })?;
            Some((req.workspace_id, row.path))
        };
        // Terminal d'espace toujours `background` : un client J2 ne l'adopte jamais dans sa principale.
        let background = req.background || workspace.is_some();
        // Attentes d'abord : rien n'est encore créé si le demandeur part pendant l'une d'elles.
        // Restauration finie : le plafond compte les terminaux restaurés. Ensuite, ensemble : 5 s,
        // 10 s au pire (connexion tombée pendant l'attente), le délai du CLI.
        self.wait_restored().await;
        let workspace_id = workspace.as_ref().map(|(id, _)| id.clone());
        let id = uuid::Uuid::now_v7().to_string();
        let (identity, token_hash) =
            crate::agents::token::terminal_env(&id, workspace_id.as_deref());
        let ((argv, env, notice), client) = tokio::join!(
            self.command(req.argv, req.env, workspace_id, identity),
            self.wait_host()
        );
        client?;
        // Connexion du moment : celle d'avant l'attente a pu tomber entre-temps.
        let client = self.wait_host().await?;
        shell::refuse_batch(
            &argv,
            cfg!(windows),
            client.supports(crate::pty_host::BATCH),
        )?;
        // Plus aucune attente d'ici l'inscription : la réservation ne survit pas à un demandeur parti.
        let reserved = self.reserve()?;
        let (cols, rows) = size(
            if req.cols == 0 { 80 } else { req.cols },
            if req.rows == 0 { 24 } else { req.rows },
        );
        // Dossier de l'espace venu de la base (import d'Orca compris) : vérifié comme dans `reborn`,
        // dossier personnel s'il a disparu.
        let cwd = match (req.cwd.is_empty(), &workspace) {
            (false, _) => req.cwd,
            (true, Some((_, path)))
                if osc::valid_cwd(path) && std::path::Path::new(path).is_dir() =>
            {
                path.clone()
            }
            (true, _) => home_dir(),
        };
        let workspace_id = workspace.map(|(id, _)| id);
        // Titre et couleur d'onglet nettoyés : hors des noms connus, la couleur est jetée, sans erreur.
        let tab_title = nyris_runtime::layout::clean_title(&req.tab_title);
        let tab_color = nyris_runtime::tabs::clean_color(&req.tab_color).map(str::to_owned);
        if let Some(p) = &self.persist {
            p.db()
                .in_transaction(|db| {
                    db.terminal_insert_in(&id, &cwd, background, workspace_id.as_deref())?;
                    db.agent_token_set(&id, &token_hash)?;
                    if tab_title.is_some() || tab_color.is_some() {
                        db.terminal_set_tab_hints(&id, tab_title.as_deref(), tab_color.as_deref())?;
                    }
                    Ok(())
                })
                .map_err(|e| error("db", e.to_string()))?;
        }
        let emu = Emulator::with_options(cols, rows, &self.emulator_options());
        let store = self.new_store(&id);
        let started = Terminal::start(
            id.clone(),
            cwd.clone(),
            background,
            emu,
            0,
            store,
            self.out.clone(),
        );
        let term = match started {
            Ok(term) => {
                let mut meta = term.meta();
                meta.workspace_id = workspace_id.clone();
                meta.shell = program_name(&argv);
                meta.tab_title = tab_title;
                meta.tab_color = tab_color;
                drop(meta);
                term
            }
            Err(e) => {
                if let Some(p) = &self.persist {
                    logged("oubli", &id, p.db().terminal_delete(&id));
                }
                return Err(error("io", e.to_string()));
            }
        };
        // Avant tout octet du PTY : en tête du terminal, comme le séparateur d'une relance.
        if let Some(notice) = notice {
            term.send(Cmd::Notice(notice));
        }
        // Inscrit avant `Spawn` : ses premiers octets peuvent précéder la réponse. Réservation rendue
        // sous le même verrou : jamais comptée deux fois.
        {
            let mut map = self.map();
            map.insert(id.clone(), term.clone());
            drop(reserved);
        }
        let spawn = v1::Spawn {
            pty_id: id.clone(),
            argv,
            cwd,
            env,
            cols: cols.into(),
            rows: rows.into(),
            inherit_cursor: false,
        };
        // Inscrit en base et dans la carte : la suite va au bout même si le demandeur part (Ctrl-C sur
        // `nyris term new`), jamais un terminal à moitié créé.
        let terminals = self.clone();
        let spawned = tokio::spawn(async move {
            match client.spawn(spawn).await {
                Ok(pid) => {
                    term.meta().pid = pid;
                    // Lancé, et inscrit : `live_by_workspace` le compte déjà. Un échec n'annonce rien,
                    // `forget` ne publiant aucune sortie.
                    if let Some(ws) = workspace_id {
                        let _ = terminals.activity.send(Activity::Started(ws));
                    }
                    Ok(id)
                }
                Err(e) => {
                    terminals.forget(&id);
                    Err(error("spawn_failed", e.to_string()))
                }
            }
        });
        spawned.await.map_err(|e| error("io", e.to_string()))?
    }

    /// Terminaux connus. Le dossier courant de ceux sans OSC 7 (intégration absente ou désactivée) est
    /// d'abord relu par l'inspection du pty-host, s'il l'annonce.
    pub(crate) async fn list(&self) -> Vec<v1::TerminalInfo> {
        self.wait_restored().await;
        let _ = timeout(INSPECT_WAIT, self.inspect_cwds()).await;
        let mut items: Vec<v1::TerminalInfo> = self
            .map()
            .values()
            .map(|t| {
                let meta = t.meta();
                v1::TerminalInfo {
                    terminal_id: t.id.clone(),
                    cwd: meta.cwd.clone(),
                    title: meta.title.clone(),
                    pid: meta.pid,
                    exited: meta.exit.is_some(),
                    exit_code: meta.exit.flatten(),
                    background: t.background,
                    shell_ready: meta.shell_ready,
                    workspace_id: meta.workspace_id.clone().unwrap_or_default(),
                    tab_title: meta.tab_title.clone().unwrap_or_default(),
                    tab_color: meta.tab_color.clone().unwrap_or_default(),
                    agent: None,
                    pending_launch: false,
                    banner: None,
                }
            })
            .collect();
        // UUIDv7 : ordre de création.
        items.sort_by(|a, b| a.terminal_id.cmp(&b.terminal_id));
        items
    }

    /// Dossier courant des terminaux vivants sans OSC 7, d'après le processus au premier plan.
    // ponytail: relu à chaque `TerminalList`, un terminal après l'autre ; pas de suivi continu sans
    // intégration (un shell relancé après un redémarrage part du dernier dossier relu).
    async fn inspect_cwds(&self) {
        let Some(client) = self.host.borrow().clone() else {
            return;
        };
        if !client.supports(crate::pty_host::INSPECT) {
            return;
        }
        let terms: Vec<Arc<Terminal>> = self
            .map()
            .values()
            .filter(|t| {
                let mut meta = t.meta();
                let due = meta
                    .inspected
                    .is_none_or(|at| at.elapsed() >= INSPECT_EVERY);
                let wanted = meta.pid != 0 && meta.exit.is_none() && !meta.cwd_reported && due;
                if wanted {
                    meta.inspected = Some(std::time::Instant::now());
                }
                wanted
            })
            .cloned()
            .collect();
        for term in terms {
            match client.inspect(&term.id).await {
                // Même contrôle que l'OSC 7 : un nom de dossier peut porter des caractères de contrôle.
                Ok(found) if osc::valid_cwd(&found.cwd) => term.set_cwd(found.cwd, &self.out),
                Ok(_) => {}
                Err(e) => tracing::debug!(pty_id = term.id, error = %e, "inspection"),
            }
        }
    }

    pub(crate) async fn attach(
        &self,
        conn: &ConnHandle,
        req: v1::TerminalAttach,
    ) -> Result<u64, v1::Error> {
        self.wait_restored().await;
        let term = self
            .get(&req.terminal_id)
            .ok_or_else(|| not_found(&req.terminal_id))?;
        let key = (conn.id, req.stream_id);
        {
            let mut streams = lock(&self.streams);
            if streams.contains_key(&key) {
                return Err(error(
                    "stream_in_use",
                    format!("flux {} déjà ouvert", req.stream_id),
                ));
            }
            streams.insert(key, None);
        }
        if req.cols > 0 && req.rows > 0 {
            term.meta().views.insert(conn.id, size(req.cols, req.rows));
        }
        let Some((chunks, base)) = term.attach().await else {
            lock(&self.streams).remove(&key);
            return Err(not_found(&req.terminal_id));
        };
        let mut streams = lock(&self.streams);
        // Détaché ou connexion fermée pendant l'attente.
        let Some(slot) = streams.get_mut(&key) else {
            return Err(error("detached", "flux arrêté pendant l'attachement"));
        };
        let all = self.streams.clone();
        let conn = conn.clone();
        // Verrou tenu : la tâche ne peut pas finir avant d'être inscrite.
        let task = tokio::spawn(async move {
            frames::push(term, conn, key.1, chunks, base).await;
            let mut streams = lock(&all);
            if streams
                .get(&key)
                .is_some_and(|t| t.as_ref().is_some_and(|t| t.id() == tokio::task::id()))
            {
                streams.remove(&key);
            }
        });
        *slot = Some(task.abort_handle());
        Ok(key.1)
    }

    /// Arrête un flux de `conn` ; sans effet s'il n'existe plus.
    pub(crate) fn detach(&self, conn: &ConnHandle, req: v1::TerminalDetach) {
        if let Some(Some(task)) = lock(&self.streams).remove(&(conn.id, req.stream_id)) {
            task.abort();
        }
    }

    /// `conn` devient pilote de `term` (jamais la CLI) ; rend la taille à donner au PTY si elle change.
    fn take_pilot(
        &self,
        conn: &ConnHandle,
        term: &Terminal,
        view: Option<(u16, u16)>,
    ) -> Option<(u16, u16)> {
        if conn.kind == ClientKind::Cli {
            return None;
        }
        let mut meta = term.meta();
        if let Some(view) = view {
            meta.views.insert(conn.id, view);
        }
        if meta.pilot != Some(conn.id) {
            meta.pilot = Some(conn.id);
            if let Some(&(palette, cell)) = lock(&self.clients).get(&conn.id) {
                term.send(Cmd::Palette(palette, cell));
            }
        }
        let want = *meta.views.get(&conn.id)?;
        if want == (meta.cols, meta.rows) {
            return None;
        }
        (meta.cols, meta.rows) = want;
        term.send(Cmd::Resize(want.0, want.1));
        Some(want)
    }

    /// Frappe d'un client, dans l'ordre de ses requêtes : appelée par la lectrice de la connexion,
    /// répond dès que les octets sont en file d'écriture du terminal.
    pub(crate) fn input(
        &self,
        conn: &ConnHandle,
        id: u64,
        req: v1::TerminalInput,
        permit: mpsc::OwnedPermit<Envelope>,
    ) {
        let result = self.queue(conn, &req.terminal_id, None, Some(Op::Write(req.data)));
        if result.is_ok()
            && let Some(term) = self.get(&req.terminal_id)
        {
            term.meta().typed = true;
        }
        if result.is_ok()
            && let Some(ws) = self.workspace_of(&req.terminal_id)
        {
            let _ = self.activity.send(Activity::Typed(ws));
        }
        permit.send(response(id, done(result)));
    }

    /// Comme [`Terminals::input`].
    pub(crate) fn resize(
        &self,
        conn: &ConnHandle,
        id: u64,
        req: v1::TerminalResize,
        permit: mpsc::OwnedPermit<Envelope>,
    ) {
        let view = size(req.cols, req.rows);
        let result = self.queue(conn, &req.terminal_id, Some(view), None);
        permit.send(response(id, done(result)));
    }

    /// `conn` prend la main (taille de sa vue `view` si donnée) puis `op` part, dans l'ordre, après
    /// l'éventuel redimensionnement.
    fn queue(
        &self,
        conn: &ConnHandle,
        id: &str,
        view: Option<(u16, u16)>,
        op: Option<Op>,
    ) -> Result<(), v1::Error> {
        let term = self.get(id).ok_or_else(|| not_found(id))?;
        let (exited, reborning) = {
            let meta = term.meta();
            (meta.exit.is_some(), meta.reborning)
        };
        // Plus de PTY pour la recevoir : la frappe serait perdue sans le dire.
        if op.is_some() && exited {
            return Err(error("exited", format!("terminal {id} sorti")));
        }
        // Relance acceptée, nouveau PTY pas encore lancé : la frappe attend (le client renvoie le
        // même morceau après `busy`), au lieu de partir vers un PTY qui n'existe pas.
        if op.is_some() && reborning {
            return Err(error("busy", format!("terminal {id} en cours de relance")));
        }
        // Places prises avant tout changement : une file pleine ne laisse rien à moitié fait.
        let input = match &op {
            Some(Op::Write(data)) => data.len(),
            _ => 0,
        };
        let permits = term.reserve(2, input)?;
        let resize = self.take_pilot(conn, &term, view).map(Op::Resize);
        for (permit, op) in permits.zip(resize.into_iter().chain(op)) {
            permit.send(op);
        }
        Ok(())
    }

    pub(crate) async fn scrollback(
        &self,
        req: v1::TerminalScrollback,
    ) -> Result<v1::Rows, v1::Error> {
        let term = self
            .get(&req.terminal_id)
            .ok_or_else(|| not_found(&req.terminal_id))?;
        let start = req.start as usize;
        let count = (req.count as usize).min(MAX_SCROLLBACK_ROWS);
        term.scrollback(start..start + count)
            .await
            .ok_or_else(|| not_found(&req.terminal_id))
    }

    /// Recherche dans l'historique et l'écran (voir `TerminalSearch`).
    pub(crate) async fn search(
        &self,
        req: v1::TerminalSearch,
    ) -> Result<v1::SearchResult, v1::Error> {
        self.wait_restored().await;
        let id = &req.terminal_id;
        let term = self.get(id).ok_or_else(|| not_found(id))?;
        // Compilé ici : un motif coûteux ou invalide n'atteint jamais le thread de l'émulateur.
        let query = search::compile(&req)?;
        term.search(query).await.ok_or_else(|| not_found(id))
    }

    /// Un programme tourne-t-il dans le terminal (voir `TerminalProbe`) ?
    pub(crate) async fn probe(&self, id: &str) -> Result<v1::ProbeState, v1::Error> {
        Ok(self.probe_full(id).await?.0)
    }

    /// `probe`, et le nom court du processus au premier plan quand ce n'est pas le shell (`Probe.command`,
    /// vide : inconnu, pty-host d'avant J6).
    pub(crate) async fn probe_full(&self, id: &str) -> Result<(v1::ProbeState, String), v1::Error> {
        self.wait_restored().await;
        let term = self.get(id).ok_or_else(|| not_found(id))?;
        let (pid, phase) = {
            let meta = term.meta();
            if meta.exit.is_some() {
                return Ok((v1::ProbeState::Idle, String::new()));
            }
            (meta.pid, meta.last_phase)
        };
        // Unix seulement : sous Windows, l'inspection rend l'enfant lui-même, toujours « au repos ».
        #[cfg(unix)]
        let foreground = self.foreground(id, pid).await;
        #[cfg(not(unix))]
        let foreground: Option<(u32, String)> = None;
        let command = match &foreground {
            Some((fg, name)) if *fg != pid => name.clone(),
            _ => String::new(),
        };
        let state = probe_state(foreground.map(|(fg, _)| fg), pid, phase);
        Ok((state, command))
    }

    /// Groupe au premier plan du terminal `id` et son nom court ; `None` sans shell, sans la capacité,
    /// en cas d'échec, ou sans nom (pty-host d'avant J6, tenu pour inconnu sans erreur ; Windows).
    pub(crate) async fn foreground_name(&self, id: &str) -> Option<(u32, String)> {
        #[cfg(unix)]
        {
            let pid = self.get(id)?.meta().pid;
            let (fg, name) = self.foreground(id, pid).await?;
            (!name.is_empty()).then_some((fg, name))
        }
        #[cfg(not(unix))]
        {
            let _ = id;
            None
        }
    }

    /// Groupe au premier plan du PTY `id` (`pty.inspect.v1`) et son nom (vide : inconnu) ; `None` sans
    /// shell lancé (`pid` 0), sans la capacité, en cas d'échec, ou une fois l'enfant récolté (pid 0).
    #[cfg(unix)]
    async fn foreground(&self, id: &str, pid: u32) -> Option<(u32, String)> {
        if pid == 0 {
            return None;
        }
        let client = self.host.borrow().clone()?;
        if !client.supports(crate::pty_host::INSPECT) {
            return None;
        }
        match client.inspect(id).await {
            Ok(found) => (found.pid != 0).then_some((found.pid, found.name)),
            Err(e) => {
                tracing::debug!(pty_id = id, error = %e, "sonde");
                None
            }
        }
    }

    pub(crate) async fn kill(&self, req: v1::TerminalKill) -> Result<(), v1::Error> {
        self.wait_restored().await;
        let id = &req.terminal_id;
        let term = self.get(id).ok_or_else(|| not_found(id))?;
        // Noté avant le signal : sa sortie, une fois accusée, l'oubliera (`session::acks`). Déjà
        // sorti : oublié tout de suite.
        let (exited, reborning) = {
            let mut meta = term.meta();
            // Sous le verrou de `relaunch` : un shell relancé entre-temps n'est ni tué ni marqué.
            if req.only_if_exited && meta.exit.is_none() {
                return Err(error("not_exited", format!("terminal {id} vivant")));
            }
            meta.kill_requested = true;
            (meta.exit.is_some(), meta.reborning)
        };
        if exited {
            self.forget(id);
            return Ok(());
        }
        // Shell en cours de relance : sa tâche voit la demande (avant ou après `Spawn`).
        if reborning {
            return Ok(());
        }
        let client = self.host.borrow().clone();
        let killed = match client {
            Some(client) => client.kill(id, 0).await.map_err(pty_host_error),
            None => Err(unavailable()),
        };
        // Signal non parti : une sortie venue plus tard ne doit pas oublier le terminal. Sauf si une
        // relance a commencé entre-temps : un autre `kill` lui a confié la demande.
        if let Err(e) = &killed {
            let mut meta = term.meta();
            // Aucun PTY derrière (relance refusée, différée) : rien à signaler, oublié tout de suite.
            if meta.pid == 0 && !meta.reborning && e.message.starts_with("not_found") {
                drop(meta);
                self.forget(id);
                return Ok(());
            }
            if !meta.reborning {
                meta.kill_requested = false;
            }
        }
        killed
    }

    /// Terminal sorti, encore connu : un shell par défaut neuf par le chemin de `reborn`, même identifiant
    /// et même historique (suivi d'une ligne vide), flux attachés conservés. `Ok` une fois la relance
    /// lancée ; un `Spawn` en échec la diffère comme après un redémarrage. Relance différée : lancée tout
    /// de suite, sans attendre le prochain `List`. Relance déjà en cours : `Ok`, sans second essai.
    /// Création ou restauration en cours (pid 0, `Spawn` en vol ou `List` attendu) : `starting`, que le
    /// client traite comme `busy`.
    pub(crate) fn relaunch(&self, id: &str) -> Result<(), v1::Error> {
        let term = self.get(id).ok_or_else(|| not_found(id))?;
        // Émulateur en panne : thread arrêté, plus d'écran pour un shell.
        if !term.send(Cmd::Wake) {
            return Err(error("exited", format!("terminal {id} en panne")));
        }
        // Vérifié, écrit en base et basculé sous le même verrou : deux relances simultanées, une seule
        // passe ; un `kill` attend la bascule.
        let end = {
            let mut meta = term.meta();
            if meta.exit.is_none() {
                if meta.reborning {
                    return Ok(());
                }
                if meta.spawn_deferred && meta.pid == 0 {
                    // Séparateur déjà écrit par la relance différée. `restored` retiré : le prochain
                    // `List` ne la relance pas une seconde fois.
                    meta.spawn_deferred = false;
                    meta.restored = false;
                    meta.reborning = true;
                    drop(meta);
                    self.reborn(term, String::new(), None);
                    return Ok(());
                }
                if meta.pid == 0 {
                    return Err(error(
                        "starting",
                        format!("terminal {id} en cours de lancement"),
                    ));
                }
                return Err(error("not_exited", format!("terminal {id} vivant")));
            }
            // Plus sorti en base d'abord : resté sorti, il serait effacé (ligne et historique) au
            // prochain démarrage. En échec, rien n'a changé.
            if let Some(p) = &self.persist {
                p.db()
                    .terminal_relaunched(id)
                    .map_err(|e| error("db", e.to_string()))?;
            }
            meta.exit = None;
            meta.kill_requested = false;
            meta.pid = 0;
            // Dès maintenant : un `kill` arrivé avant `reborn` passe déjà par sa tâche.
            meta.reborning = true;
            meta.accepted
        };
        self.reborn(term, "\r\n".into(), Some(end));
        Ok(())
    }

    /// Sortie de la dernière commande finie (repères OSC 133 C et D) et son code.
    pub(crate) fn last_output(&self, id: &str) -> Result<v1::LastOutput, v1::Error> {
        let term = self.get(id).ok_or_else(|| not_found(id))?;
        let meta = term.meta();
        Ok(v1::LastOutput {
            text: meta.last_output.clone(),
            exit_code: meta.last_exit_code,
            truncated: meta.last_truncated,
        })
    }

    /// Efface écran et historique (journalisé, rejoué à la restauration).
    pub(crate) fn clear(&self, id: &str) -> Result<(), v1::Error> {
        self.mark(id, Mark::Clear)
    }

    /// Réinitialise l'émulateur, RIS (journalisé, rejoué à la restauration).
    pub(crate) fn reset(&self, id: &str) -> Result<(), v1::Error> {
        self.mark(id, Mark::Reset)
    }

    /// `mark` à l'émulateur ; puis `^L` au shell s'il est à son invite (dernier repère OSC 133 A ou B),
    /// pour qu'il la redessine. Sans repère, ou une commande en cours : rien n'est écrit au PTY.
    fn mark(&self, id: &str, mark: Mark) -> Result<(), v1::Error> {
        use v1::CommandPhase::{Input, Prompt};
        let term = self.get(id).ok_or_else(|| not_found(id))?;
        let at_prompt = {
            let meta = term.meta();
            meta.exit.is_none() && matches!(meta.last_phase, Some(Prompt | Input))
        };
        // Place prise d'abord : `busy` ne laisse rien à moitié fait.
        let permits = if at_prompt {
            Some(term.reserve(1, 1)?)
        } else {
            None
        };
        if !term.send(Cmd::Mark(mark)) {
            return Err(not_found(id));
        }
        // Derrière `mark` : le shell redessine sur l'écran effacé.
        for permit in permits.into_iter().flatten() {
            permit.send(Op::Write(vec![0x0c]));
        }
        Ok(())
    }

    pub(crate) fn set_client_info(&self, conn: &ConnHandle, req: v1::TerminalSetClientInfo) {
        let rgb = |c: u32| [(c >> 16) as u8, (c >> 8) as u8, c as u8];
        let palette = ReplyPalette {
            foreground: rgb(req.foreground),
            background: rgb(req.background),
        };
        let cell = (
            req.cell_width.clamp(1, 1000) as u16,
            req.cell_height.clamp(1, 1000) as u16,
        );
        lock(&self.clients).insert(conn.id, (palette, cell));
        for term in self.map().values() {
            if term.meta().pilot == Some(conn.id) {
                term.send(Cmd::Palette(palette, cell));
            }
        }
    }

    /// La connexion `conn` est fermée : plus pilote, plus de vue, plus de flux.
    pub(crate) fn disconnected(&self, conn: u64) {
        lock(&self.clients).remove(&conn);
        lock(&self.streams).retain(|&(c, _), task| {
            if c == conn
                && let Some(task) = task
            {
                task.abort();
            }
            c != conn
        });
        for term in self.map().values() {
            let mut meta = term.meta();
            meta.views.remove(&conn);
            if meta.pilot == Some(conn) {
                meta.pilot = None;
            }
        }
    }
}

/// Décision de `TerminalProbe` : `foreground`, groupe au premier plan lu par le pty-host (s'il l'a lu),
/// comparé au shell `shell` ; puis le dernier repère OSC 133. Un repère C l'emporte sur un groupe égal
/// au shell : le pty-host se rabat sur le shell quand il ne peut pas lire le processus au premier plan
/// (celui d'un autre utilisateur, `sudo`).
fn probe_state(
    foreground: Option<u32>,
    shell: u32,
    phase: Option<v1::CommandPhase>,
) -> v1::ProbeState {
    use v1::CommandPhase::{Finished, Input, Prompt, Running};
    use v1::ProbeState::{Busy, Idle, Unknown};
    match (foreground, phase) {
        (Some(pid), _) if pid != shell => Busy,
        (_, Some(Running)) => Busy,
        (Some(_), _) | (None, Some(Prompt | Input | Finished)) => Idle,
        (None, _) => Unknown,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::atomic::Ordering;

    use nyris_protocol::v1::{envelope, terminal_stream_item};
    use nyris_term::DEFAULT_SCROLLBACK;
    use prost::Message;

    use super::*;

    const WAIT: Duration = Duration::from_secs(5);
    /// Échéance d'`until`, relevée de 5 à 30 s pour les runners lents : les 12 Mio
    /// d'`endless_sequence_is_cut_to_bound_the_journal` ont dépassé 5 s sous Windows. C'est un délai
    /// relevé, pas une cause corrigée (le débit du runner) ; la condition attendue reste un signal réel,
    /// et un vrai blocage met désormais 30 s à échouer.
    const SLOW_RUNNER_WAIT: Duration = Duration::from_secs(30);

    /// `NYRIS_LOGIN_ENV=0` (environnement en échec) : `None` sans attendre ; en attente, `None` à l'échéance
    /// et pas avant ; résolu, son `PATH`.
    #[tokio::test(start_paused = true)]
    async fn login_path_bounded() {
        let (mut t, _host) = bare();
        let start = tokio::time::Instant::now();
        assert_eq!(t.login_path().await, None);
        assert_eq!(start.elapsed(), Duration::ZERO);
        let (tx, rx) = watch::channel(LoginEnv::Pending);
        t.login_env = rx;
        t.login_deadline = start + LOGIN_ENV_TIMEOUT;
        assert_eq!(t.login_path().await, None);
        assert_eq!(start.elapsed(), LOGIN_ENV_TIMEOUT);
        tx.send_replace(LoginEnv::Resolved(Arc::new(vec![
            ("HOME".into(), "/h".into()),
            ("PATH".into(), "/opt/homebrew/bin:/usr/bin".into()),
        ])));
        assert_eq!(
            t.login_path().await.as_deref(),
            Some("/opt/homebrew/bin:/usr/bin")
        );
    }

    /// Terminaux sans pty-host (`supervise` non lancé) ; garder l'émetteur rendu.
    pub(crate) fn bare() -> (Terminals, watch::Sender<Host>) {
        let (host_tx, host) = watch::channel(None);
        let (events, _) = broadcast::channel(EVENTS);
        let terminals = Terminals {
            map: Mutex::default(),
            creating: AtomicUsize::new(0),
            persist: None,
            host: host.clone(),
            out: Outputs {
                events,
                host,
                db: None,
                reap: mpsc::unbounded_channel().0,
                local_url: Arc::default(),
                agent: mpsc::unbounded_channel().0,
            },
            clients: Mutex::default(),
            streams: Arc::default(),
            integration: None,
            settings: PathBuf::new(),
            login_env: watch::channel(LoginEnv::Failed).1,
            login_deadline: tokio::time::Instant::now(),
            agent_signals: Mutex::new(None),
            restored: watch::Sender::new(true),
            activity: broadcast::channel(EVENTS).0,
            reborns: Notify::new(),
        };
        (terminals, host_tx)
    }

    /// `bare`, avec `settings` pour `settings.json`.
    #[cfg(unix)]
    pub(crate) fn bare_with_settings(settings: PathBuf) -> Terminals {
        let (mut terminals, _) = bare();
        terminals.settings = settings;
        terminals
    }

    /// Terminal inscrit et vivant pour le démon, sans PTY (tests des autres modules).
    pub(crate) fn add_live(terminals: &Terminals, id: &str) {
        add(terminals, id);
    }

    /// Terminal vivant de l'espace `workspace_id`, sans PTY, derrière un faux pty-host qui accepte tout
    /// (`Kill` compris) : `kill_requested` dit ensuite s'il a été fermé.
    pub(crate) fn add_live_in(
        terminals: &Terminals,
        host: &watch::Sender<Host>,
        id: &str,
        workspace_id: &str,
    ) {
        host.send_replace(Some(fake_host(Fake::Spawns).0));
        add(terminals, id).meta().workspace_id = Some(workspace_id.into());
    }

    /// Terminal vivant de l'espace `workspace_id`, sans PTY ni pty-host, au dernier repère `phase` :
    /// sa sonde rend `Busy` (`Running`), `Idle` ou `Unknown` (aucun repère).
    pub(crate) fn add_in_phase(
        terminals: &Terminals,
        id: &str,
        workspace_id: &str,
        phase: Option<v1::CommandPhase>,
    ) {
        let term = add(terminals, id);
        let mut meta = term.meta();
        meta.workspace_id = Some(workspace_id.into());
        meta.last_phase = phase;
    }

    /// Shell du terminal `id` : pid `pid`, neuf (`reborn`) ou non.
    #[cfg(unix)]
    pub(crate) fn set_shell(terminals: &Terminals, id: &str, pid: u32, reborn: bool) {
        let term = terminals.get(id).unwrap();
        let mut meta = term.meta();
        (meta.pid, meta.reborn) = (pid, reborn);
    }

    pub(crate) fn kill_requested(terminals: &Terminals, id: &str) -> bool {
        terminals.get(id).unwrap().meta().kill_requested
    }

    /// Sortie notée du terminal `id`, sans évènement.
    /// Terminal connu rattaché à l'espace `workspace_id`.
    #[cfg(unix)]
    pub(crate) fn set_workspace(terminals: &Terminals, id: &str, workspace_id: &str) {
        terminals.get(id).unwrap().meta().workspace_id = Some(workspace_id.into());
    }

    pub(crate) fn set_exit(terminals: &Terminals, id: &str, code: i32) {
        terminals.get(id).unwrap().meta().exit = Some(Some(code));
    }

    fn add(terminals: &Terminals, id: &str) -> Arc<Terminal> {
        let out = terminals.out.clone();
        let emu = Emulator::new(80, 24, DEFAULT_SCROLLBACK);
        let term = Terminal::start(id.into(), String::new(), false, emu, 0, None, out).unwrap();
        terminals.map().insert(id.into(), term.clone());
        term
    }

    async fn until(what: &str, done: impl Fn() -> bool) {
        timeout(SLOW_RUNNER_WAIT, async {
            while !done() {
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{what} : pas vu en {SLOW_RUNNER_WAIT:?}"));
    }

    /// Deux terminaux de l'espace `w`, dont un sorti, et un hors espace : seul le vivant de `w` compte.
    #[tokio::test]
    async fn live_by_workspace_counts_running_only() {
        let (terminals, _host) = bare();
        for id in ["a", "b"] {
            add(&terminals, id).meta().workspace_id = Some("w".into());
        }
        add(&terminals, "hors");
        terminals.get("b").unwrap().meta().exit = Some(Some(0));
        let ended = ["a", "b", "absent"].map(|id| terminals.ended(id));
        assert_eq!(ended, [None, Some(Some(0)), Some(None)]);
        let live = terminals.live_by_workspace();
        assert_eq!(live, HashMap::from([("w".to_string(), 1)]));
    }

    /// Une frappe acceptée publie `Typed` pour un terminal d'espace, rien hors espace.
    #[tokio::test]
    async fn typed_activity_for_workspace_terminals_only() {
        let (terminals, _host) = bare();
        add(&terminals, "t").meta().workspace_id = Some("w".into());
        add(&terminals, "hors");
        // Frappe refusée (`exited`) : pas de `Typed`.
        let fini = add(&terminals, "fini");
        fini.meta().workspace_id = Some("w".into());
        fini.meta().exit = Some(Some(0));
        let mut activity = terminals.activity();
        let (tx, mut rx) = mpsc::channel(4);
        let conn = crate::server::ConnHandle {
            tx: tx.clone(),
            id: 1,
            kind: v1::ClientKind::Desktop,
            caps: crate::server::ClientCaps::default(),
        };
        for (id, accepted) in [("fini", false), ("t", true), ("hors", true)] {
            let req = v1::TerminalInput {
                terminal_id: id.into(),
                data: b"x".to_vec(),
            };
            let permit = tx.clone().reserve_owned().await.unwrap();
            terminals.input(&conn, 7, req, permit);
            let reply = rx.recv().await.unwrap();
            let refused = matches!(
                reply.kind,
                Some(envelope::Kind::Response(v1::Response {
                    result: Some(response::Result::Error(_)),
                    ..
                }))
            );
            assert_eq!(refused, !accepted, "{id} : {reply:?}");
        }
        assert_eq!(activity.try_recv().unwrap(), Activity::Typed("w".into()));
        assert!(activity.try_recv().is_err());
    }

    #[test]
    fn mentions_local_port_cases() {
        for (bytes, want) in [
            (&b"  Local:   http://localhost:5173/"[..], true),
            (b"listening on localhost", false),
            (b"localhost: ready", false),
            (b"http://127.0.0.1:8080", true),
            (b"[::1]:3000", true),
            (b"host:80", false),
            (b"", false),
        ] {
            assert_eq!(
                session::mentions_local_port(bytes),
                want,
                "{}",
                String::from_utf8_lossy(bytes)
            );
        }
    }

    /// Une URL locale par tranche, dix tranches : un seul signal dans les 5 s (le premier), aucune
    /// activité (`last_activity_at` inchangé).
    #[tokio::test]
    async fn local_url_throttled() {
        let (terminals, _host) = bare();
        let term = add(&terminals, "t");
        let mut activity = terminals.activity();
        let url = terminals.local_url();
        let line = b"  Local:   http://localhost:5173/\r\n";
        let mut end = 0;
        let mut feed = |n: usize| {
            for _ in 0..n {
                end += line.len() as u64;
                term.feed(line.to_vec(), end);
            }
        };
        let signalled = || async { timeout(Duration::ZERO, url.notified()).await.is_ok() };
        feed(1);
        until("tranche traitée", || term.pending() == 0).await;
        assert!(signalled().await, "premier signal");
        feed(9);
        until("tranches traitées", || term.pending() == 0).await;
        assert!(!signalled().await, "un seul signal en 5 s");
        assert!(activity.try_recv().is_err());
    }

    /// `Spawn` refusé : `spawn_failed`, ni `Started` ni terminal vivant. Témoin (C11) : la création
    /// suivante, lancée, dont le `Started` est le premier reçu.
    #[tokio::test]
    async fn started_only_after_successful_spawn() {
        use crate::db::{GroupRow, WorkspaceRow};
        let home = tempfile::tempdir().unwrap();
        let db = crate::db::open(&home.path().join("nyris.db")).unwrap();
        db.group_upsert(&GroupRow {
            id: "g".into(),
            name: "G".into(),
            created_from: "manual".into(),
            ..Default::default()
        })
        .unwrap();
        db.workspace_upsert(&WorkspaceRow {
            id: "w".into(),
            group_id: Some("g".into()),
            path: home.path().display().to_string(),
            kind: "folder".into(),
            instance_id: "i".into(),
            origin: "nyris".into(),
            ..Default::default()
        })
        .unwrap();
        let (mut terminals, host) = bare();
        terminals.persist = Some(Persist {
            db: Arc::new(Mutex::new(db)),
            dir: home.path().join("terminals"),
            history: home.path().join(history::DIR),
        });
        let terminals = Arc::new(terminals);
        let mut activity = terminals.activity();
        let req = || v1::TerminalCreate {
            workspace_id: "w".into(),
            ..Default::default()
        };
        host.send_replace(Some(fake_host(Fake::Exists).0));
        let e = terminals.create(req()).await.unwrap_err();
        assert_eq!(e.code, "spawn_failed", "{e:?}");
        assert!(terminals.live_by_workspace().is_empty());
        host.send_replace(Some(fake_host(Fake::Spawns).0));
        terminals.create(req()).await.unwrap();
        assert_eq!(activity.try_recv().unwrap(), Activity::Started("w".into()));
        assert!(activity.try_recv().is_err());
        let live = terminals.live_by_workspace();
        assert_eq!(live, HashMap::from([("w".to_string(), 1)]));
    }

    /// Un émulateur qui panique ferme son terminal (sortie au code inconnu) ; les autres continuent.
    #[tokio::test]
    async fn panicked_emulator_closes_only_its_terminal() {
        let home = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(
            crate::db::open(&home.path().join("nyris.db")).unwrap(),
        ));
        for id in ["a", "b"] {
            lock(&db).terminal_insert(id, "", false).unwrap();
        }
        let (mut terminals, _host) = bare();
        terminals.out.db = Some(db.clone());
        let mut events = terminals.events();
        let a = add(&terminals, "a");
        let b = add(&terminals, "b");
        assert!(a.send(Cmd::Panic));
        let event = timeout(WAIT, events.recv()).await.unwrap().unwrap();
        let Some(event::Kind::TerminalExited(exited)) = event.kind else {
            panic!("{event:?}");
        };
        assert_eq!((exited.terminal_id.as_str(), exited.code), ("a", None));
        assert_eq!(a.meta().exit, Some(None));
        // Noté sorti en base : jamais relu (ni rejoué) au démarrage suivant.
        let exited: Vec<_> = lock(&db)
            .terminals()
            .unwrap()
            .into_iter()
            .map(|r| (r.id, r.exited))
            .collect();
        assert_eq!(exited, [("a".to_string(), true), ("b".to_string(), false)]);
        // Ses octets ne sont plus comptés en attente : rien ne les attendra.
        until("thread de A arrêté", || !a.send(Cmd::Resize(80, 24))).await;
        accept_bytes(&a, 0, vec![b'x'; 1024 * 1024]);
        assert_eq!(a.pending(), 0);
        assert!(a.attach().await.is_none());

        let mut generation = b.generation();
        accept_bytes(&b, 0, b"vivant".to_vec());
        timeout(WAIT, generation.changed()).await.unwrap().unwrap();
        let view = b.view().await.unwrap();
        let text: String = view.rows[0].runs.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(text.trim_end(), "vivant");
        assert!(events.try_recv().is_err(), "une seule sortie publiée");
    }

    /// Mise à jour synchronisée jamais terminée (`?2026h` sans `?2026l`) : les octets retenus
    /// s'affichent après 1 s, comme sous xterm.
    #[tokio::test]
    async fn pending_sync_update_is_flushed_after_a_second() {
        let (terminals, _host) = bare();
        let term = add(&terminals, "s");
        let start = std::time::Instant::now();
        accept_bytes(&term, 0, b"\x1b[?2026hretenu".to_vec());
        let text = |view: &session::View| -> String {
            view.rows[0].runs.iter().map(|r| r.text.as_str()).collect()
        };
        sleep(Duration::from_millis(300)).await;
        assert_eq!(text(&term.view().await.unwrap()).trim_end(), "");
        let mut generation = term.generation();
        while text(&term.view().await.unwrap()).trim_end() != "retenu" {
            timeout(WAIT, generation.changed()).await.unwrap().unwrap();
        }
        assert!(
            start.elapsed() >= Duration::from_millis(950),
            "{:?}",
            start.elapsed()
        );
    }

    /// Une séquence sans fin (OSC jamais terminé) ne laisse jamais de point sûr : au-delà de 10 Mio
    /// de journal, elle est abandonnée et le point de reprise vide le journal. Le disque reste borné.
    #[tokio::test]
    async fn endless_sequence_is_cut_to_bound_the_journal() {
        let dir = tempfile::tempdir().unwrap();
        let (terminals, _host) = bare();
        let store = Store::create(dir.path().join("t")).unwrap();
        let emu = Emulator::new(80, 24, DEFAULT_SCROLLBACK);
        let out = terminals.out.clone();
        let term =
            Terminal::start("t".into(), String::new(), false, emu, 0, Some(store), out).unwrap();
        accept_bytes(&term, 0, b"\x1b]0;".to_vec());
        let mut offset = 4;
        for _ in 0..(12 << 20) / 65536 {
            accept_bytes(&term, offset, vec![b'x'; 65536]);
            offset += 65536;
        }
        until("octets traités", || term.pending() == 0).await;
        let journal = std::fs::metadata(dir.path().join("t/journal.bin"))
            .unwrap()
            .len();
        assert!(journal < 3 << 20, "journal de {journal} octets");
        let checkpoint = std::fs::read(dir.path().join("t/checkpoint.bin")).unwrap();
        let at = u64::from_le_bytes(checkpoint[..8].try_into().unwrap());
        assert!(at >= 10 << 20, "point de reprise à {at}");
    }

    /// Terminaux persistés dans un dossier temporaire, sans pty-host.
    fn persisted(home: &std::path::Path) -> (Terminals, Arc<Mutex<Db>>, PathBuf) {
        let db = Arc::new(Mutex::new(crate::db::open(&home.join("nyris.db")).unwrap()));
        let dir = home.join("terminals");
        let (terminals, _host) = persisted_in(db.clone(), dir.clone());
        (terminals, db, dir)
    }

    /// `bare` avec sa persistance dans `db` et `dir`.
    pub(crate) fn persisted_in(
        db: Arc<Mutex<Db>>,
        dir: PathBuf,
    ) -> (Terminals, watch::Sender<Host>) {
        let (mut terminals, host) = bare();
        terminals.persist = Some(Persist {
            db: db.clone(),
            history: dir.with_file_name(history::DIR),
            dir,
        });
        terminals.out.db = Some(db);
        (terminals, host)
    }

    /// Un terminal connu en base : point de reprise « avant-<id> » à l'offset 100, puis `data` au journal.
    fn seed(db: &Mutex<Db>, dir: &std::path::Path, data: &[u8]) -> String {
        let id = uuid::Uuid::now_v7().to_string();
        lock(db).terminal_insert(&id, "", false).unwrap();
        let at = dir.join(&id);
        crate::private::dir(&at).unwrap();
        let mut emu = Emulator::new(80, 24, DEFAULT_SCROLLBACK);
        emu.feed(format!("avant-{id} ").as_bytes());
        checkpoint::write(&at, &emu.snapshot().encode(), 100, 0).unwrap();
        let path = at.join(journal::FILE);
        let mut journal = journal::Journal::open(&path, 0, 0).unwrap();
        journal.data(100, data).unwrap();
        id
    }

    async fn screen(terminals: &Terminals, id: &str) -> String {
        let term = terminals.map().get(id).cloned().unwrap();
        let view = term.view().await.unwrap();
        let rows: Vec<String> = view
            .rows
            .iter()
            .map(|r| r.runs.iter().map(|r| r.text.as_str()).collect())
            .collect();
        rows.join("\n")
    }

    /// Fin d'un terminal : historique puis écran, dans l'ordre, sans les lignes vides du bas.
    #[tokio::test]
    async fn tail_reads_history_then_screen() {
        let home = tempfile::tempdir().unwrap();
        let (terminals, db, dir) = persisted(home.path());
        let lines: String = (1..=60).map(|i| format!("ligne {i}\r\n")).collect();
        let id = seed(&db, &dir, lines.as_bytes());
        terminals.restore_all();
        let tail = terminals.tail(&id, 40).await.unwrap();
        let want: Vec<String> = (21..=60).map(|i| format!("ligne {i}")).collect();
        assert_eq!(tail, want);
        assert_eq!(
            terminals.tail(&id, 2).await.unwrap(),
            ["ligne 59", "ligne 60"]
        );
        assert!(terminals.tail("inconnu", 2).await.is_none());
    }

    /// Contenu de chaque fichier de `dir`, par nom.
    fn files(dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                (
                    e.file_name().to_string_lossy().into_owned(),
                    std::fs::read(e.path()).unwrap(),
                )
            })
            .collect();
        files.sort();
        files
    }

    /// Un journal dont la relecture panique, ou un point de reprise illisible, ne coûte que son
    /// terminal : le démon démarre, l'autre terminal est restauré, le dossier fautif est mis en
    /// quarantaine (intact), et le terminal repart de son point de reprise s'il se lit, avec une ligne
    /// qui le dit.
    #[tokio::test]
    async fn poisoned_journal_is_quarantined() {
        let home = tempfile::tempdir().unwrap();
        let (terminals, db, dir) = persisted(home.path());
        let sain = seed(&db, &dir, b"sain");
        let poison = seed(&db, &dir, restore::POISON);
        let illisible = seed(&db, &dir, b"jamais relu");
        let mut garbage = vec![0; 16];
        garbage.extend_from_slice(&[0xff; 64]);
        std::fs::write(dir.join(&illisible).join(checkpoint::FILE), &garbage).unwrap();
        let before = files(&dir.join(&illisible));
        terminals.restore_all();

        let sain_screen = screen(&terminals, &sain).await;
        assert!(
            sain_screen.contains(&format!("avant-{sain} sain")),
            "{sain_screen}"
        );
        let poison_screen = screen(&terminals, &poison).await;
        assert!(
            poison_screen.contains(&format!("avant-{poison}")),
            "{poison_screen}"
        );
        assert!(
            poison_screen.contains("Historique illisible"),
            "{poison_screen}"
        );
        let illisible_screen = screen(&terminals, &illisible).await;
        assert!(
            illisible_screen.contains("Historique illisible"),
            "{illisible_screen}"
        );
        assert!(
            !illisible_screen.contains("jamais relu"),
            "{illisible_screen}"
        );

        let quarantined = |id: &str| -> PathBuf {
            let found: Vec<_> = std::fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with(&format!("{id}.quarantine-")))
                .collect();
            assert_eq!(found.len(), 1, "{found:?}");
            dir.join(&found[0])
        };
        let kept = std::fs::read(quarantined(&poison).join(journal::FILE)).unwrap();
        assert!(kept.ends_with(restore::POISON));
        assert_eq!(files(&quarantined(&illisible)), before);
        // Dossiers neufs : le prochain démarrage ne relit plus le poison.
        for id in [&poison, &illisible] {
            assert!(dir.join(id).join(checkpoint::FILE).exists());
            let journal = std::fs::metadata(dir.join(id).join(journal::FILE)).unwrap();
            assert_eq!(journal.len(), 0);
        }
    }

    /// Quarantaine impossible (renommage refusé) : le dossier fautif reste intact, octet pour octet, et
    /// le terminal tourne sans persistance.
    #[tokio::test]
    async fn failed_quarantine_leaves_files_untouched() {
        let home = tempfile::tempdir().unwrap();
        let (terminals, db, dir) = persisted(home.path());
        let poison = seed(&db, &dir, restore::POISON);
        let before = files(&dir.join(&poison));
        restore::QUARANTINE_FAILS.set(true);
        terminals.restore_all();
        restore::QUARANTINE_FAILS.set(false);
        let screen = screen(&terminals, &poison).await;
        assert!(screen.contains("Historique illisible"), "{screen}");
        let term = terminals.map().get(&poison).cloned().unwrap();
        accept_bytes(&term, 100, b"apres".to_vec());
        until("octets traités", || term.pending() == 0).await;
        assert_eq!(files(&dir.join(&poison)), before);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    }

    /// Point de reprise après 60 s d'activité (300 ms en test), sans attendre 5 Mio de journal.
    #[tokio::test]
    async fn idle_activity_is_checkpointed() {
        let dir = tempfile::tempdir().unwrap();
        let (terminals, _host) = bare();
        let store = Store::create(dir.path().join("t")).unwrap();
        let emu = Emulator::new(80, 24, DEFAULT_SCROLLBACK);
        let out = terminals.out.clone();
        let term =
            Terminal::start("t".into(), String::new(), false, emu, 0, Some(store), out).unwrap();
        let offset = || {
            let checkpoint = std::fs::read(dir.path().join("t").join(checkpoint::FILE)).unwrap();
            u64::from_le_bytes(checkpoint[..8].try_into().unwrap())
        };
        until("point de reprise initial", || {
            dir.path().join("t").join(checkpoint::FILE).exists()
        })
        .await;
        accept_bytes(&term, 0, b"abc".to_vec());
        until("point de reprise à 3", || offset() == 3).await;
        // Le journal est vidé juste après le renommage du point de reprise : attendu, pas lu aussitôt.
        let journal = || {
            std::fs::metadata(dir.path().join("t").join(journal::FILE))
                .unwrap()
                .len()
        };
        until("journal vidé", || journal() == 0).await;
    }

    /// Un `fsync` de journal bloqué sur le disque (celui de A, puis celui de B) ne retarde jamais l'écran
    /// de B : ni sa vue, ni donc son image (`frames::push` la demande par `view`). Relâchés, les `fsync`
    /// passent tous, dans l'ordre de leur demande.
    #[tokio::test]
    async fn stuck_journal_sync_never_delays_a_view() {
        let dir = tempfile::tempdir().unwrap();
        let (terminals, _host) = bare();
        let (entered_tx, mut entered) = mpsc::unbounded_channel::<PathBuf>();
        let (release, released) = std::sync::mpsc::channel::<()>();
        let released = Mutex::new(released);
        let syncer = journal::Syncer::spawn(move |path, _| {
            let _ = entered_tx.send(path.to_path_buf());
            // Garde : jamais retenu au-delà de `WAIT`, même quand le test échoue.
            let _ = lock(&released).recv_timeout(WAIT);
            Ok(())
        });
        let start = |id: &str| {
            let mut store = Store::create(dir.path().join(id)).unwrap();
            store.set_syncer(syncer.clone());
            let emu = Emulator::new(80, 24, DEFAULT_SCROLLBACK);
            let out = terminals.out.clone();
            Terminal::start(id.into(), String::new(), false, emu, 0, Some(store), out).unwrap()
        };
        // B d'abord : son `fsync` est dû (1 s après l'ouverture de son journal) avant celui de A.
        let b = start("b");
        let a = start("a");
        accept_bytes(&a, 0, b"a".to_vec());
        let path = timeout(WAIT, entered.recv()).await.unwrap().unwrap();
        assert_eq!(path, dir.path().join("a").join(journal::FILE));
        // `fsync` de A bloqué ; celui de B est dû dès ses premiers octets.
        accept_bytes(&b, 0, b"b-visible".to_vec());
        let text = |view: &session::View| -> String {
            view.rows[0].runs.iter().map(|r| r.text.as_str()).collect()
        };
        let mut generation = b.generation();
        let shown = timeout(Duration::from_secs(2), async {
            while text(&b.view().await.unwrap()).trim_end() != "b-visible" {
                generation.changed().await.unwrap();
            }
        })
        .await;
        assert!(shown.is_ok(), "écran de B retenu par un fsync bloqué");
        release.send(()).unwrap();
        let path = timeout(WAIT, entered.recv()).await.unwrap().unwrap();
        assert_eq!(path, dir.path().join("b").join(journal::FILE));
        release.send(()).unwrap();
    }

    /// L'avis d'un shell réglé introuvable va au point de reprise, comme le séparateur d'une relance :
    /// un démon redémarré le rend, avant les octets du PTY qui le suivent, sans décaler leurs offsets.
    #[tokio::test]
    async fn missing_shell_notice_is_checkpointed() {
        let home = tempfile::tempdir().unwrap();
        let (terminals, db, dir) = persisted(home.path());
        let id = uuid::Uuid::now_v7().to_string();
        lock(&db).terminal_insert(&id, "", false).unwrap();
        let store = Store::create(dir.join(&id)).unwrap();
        let emu = Emulator::new(80, 24, DEFAULT_SCROLLBACK);
        let out = terminals.out.clone();
        let term =
            Terminal::start(id.clone(), String::new(), false, emu, 0, Some(store), out).unwrap();
        assert!(term.send(Cmd::Notice(shell::missing_notice("absent"))));
        accept_bytes(&term, 0, b"invite$ ".to_vec());
        until("octets traités", || term.pending() == 0).await;
        // Fichier brut : l'offset (8 octets) puis l'instantané encodé, qui porte le texte.
        let checkpoint = || std::fs::read(dir.join(&id).join(checkpoint::FILE)).unwrap_or_default();
        until("avis au point de reprise", || {
            let c = checkpoint();
            c.starts_with(&0u64.to_le_bytes()) && c.windows(11).any(|w| w == b"introuvable")
        })
        .await;
        drop(term);

        let (restarted, _, _) = persisted(home.path());
        restarted.restore_all();
        let screen = screen(&restarted, &id).await;
        assert!(
            screen.contains("shell `absent` introuvable, shell par défaut lancé\ninvite$"),
            "{screen}"
        );
    }

    /// Client bloqué pendant un flot de repères (A, B, C, D, OSC 7) sur plusieurs terminaux : sa file
    /// déborde (`Lagged`), mais la sortie d'un terminal, publiée au milieu, lui arrive quand même.
    #[tokio::test]
    async fn exit_survives_lagged_events() {
        use nyris_protocol::v1::envelope::Kind;
        let (terminals, _host) = bare();
        let terminals = Arc::new(terminals);
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let conn = crate::server::ConnHandle {
            tx,
            id: 1,
            kind: v1::ClientKind::Desktop,
            caps: crate::server::ClientCaps::default(),
        };
        let home = tempfile::tempdir().unwrap();
        let db = crate::db::open(&home.path().join("nyris.db")).unwrap();
        let projects =
            crate::projects::Projects::new(Arc::new(Mutex::new(db)), terminals.event_sender());
        let caps = crate::server::ClientCaps {
            layout_named: true,
            ..Default::default()
        };
        let pusher = tokio::spawn(crate::server::push_events(
            conn,
            terminals.events(),
            terminals.clone(),
            caps,
            projects,
        ));
        let terms: Vec<_> = (0..8).map(|i| add(&terminals, &format!("t{i}"))).collect();
        let mut offsets = [0u64; 8];
        let start = std::time::Instant::now();
        let mut round = 0;
        while start.elapsed() < Duration::from_millis(1500) {
            for (term, offset) in terms.iter().zip(&mut offsets) {
                let data = format!(
                    "\x1b]133;A\x07\x1b]133;B\x07\x1b]133;C\x07\x1b]133;D;{round}\x07\x1b]7;file://localhost/C:/r{round}\x07"
                )
                .into_bytes();
                let len = data.len() as u64;
                accept_bytes(term, *offset, data);
                *offset += len;
            }
            if round == 5 {
                terms[3].send(Cmd::Exited(Some(7)));
            }
            round += 1;
            sleep(Duration::from_millis(10)).await;
        }
        let (mut received, mut exited) = (0, false);
        while let Ok(Some(envelope)) = timeout(Duration::from_millis(500), rx.recv()).await {
            received += 1;
            if let Some(Kind::Event(v1::Event {
                kind: Some(event::Kind::TerminalExited(e)),
            })) = envelope.kind
            {
                assert_eq!((e.terminal_id.as_str(), e.code), ("t3", Some(7)));
                exited = true;
            }
        }
        pusher.abort();
        assert!(exited, "sortie perdue ({received} événements reçus)");
    }

    /// File d'un client débordée (`Lagged`) : un client `project.v1` reçoit aussitôt `ProjectsChanged` à la
    /// révision courante, pour relire la barre ; un client sans la capacité ne le reçoit pas.
    #[tokio::test]
    async fn lagged_client_gets_projects_changed() {
        use nyris_protocol::v1::envelope::Kind;
        let (terminals, _host) = bare();
        let terminals = Arc::new(terminals);
        let (events, _) = broadcast::channel(1);
        let home = tempfile::tempdir().unwrap();
        let db = crate::db::open(&home.path().join("nyris.db")).unwrap();
        let projects = crate::projects::Projects::new(Arc::new(Mutex::new(db)), events.clone());
        let mut clients = Vec::new();
        for project in [true, false] {
            let (tx, rx) = tokio::sync::mpsc::channel(8);
            let conn = crate::server::ConnHandle {
                tx,
                id: 1,
                kind: v1::ClientKind::Desktop,
                caps: crate::server::ClientCaps::default(),
            };
            let caps = crate::server::ClientCaps {
                project,
                ..Default::default()
            };
            clients.push((conn, events.subscribe(), caps, rx));
        }
        // Canal de capacité 1 débordé avant toute lecture : révision 2, puis la sentinelle seule en file.
        projects.changed();
        projects.changed();
        let sentinel = event::Kind::TerminalTitle(v1::TerminalTitle {
            terminal_id: "s".into(),
            title: None,
        });
        let _ = events.send(v1::Event {
            kind: Some(sentinel.clone()),
        });
        let mut firsts = Vec::new();
        for (conn, rx_events, caps, mut rx) in clients {
            let pusher = tokio::spawn(crate::server::push_events(
                conn,
                rx_events,
                terminals.clone(),
                caps,
                projects.clone(),
            ));
            let first = timeout(WAIT, rx.recv()).await.unwrap().unwrap();
            pusher.abort();
            let Some(Kind::Event(v1::Event { kind: Some(first) })) = first.kind else {
                panic!("événement attendu : {first:?}");
            };
            firsts.push(first);
        }
        let changed = event::Kind::ProjectsChanged(v1::ProjectsChanged { revision: 2 });
        assert_eq!(firsts, [changed, sentinel]);
    }

    /// Un premier repère part aussitôt (moins de 100 ms), puis le thread du terminal se repose : aucune
    /// échéance ne reste dans le passé à le faire tourner.
    #[tokio::test]
    async fn first_mark_is_published_promptly_then_idle() {
        let (terminals, _host) = bare();
        let mut events = terminals.events();
        let term = add(&terminals, "m");
        accept_bytes(&term, 0, b"\x1b]133;A\x07".to_vec());
        let event = timeout(Duration::from_millis(100), events.recv())
            .await
            .expect("repère pas publié en 100 ms")
            .unwrap();
        assert!(
            matches!(&event.kind, Some(event::Kind::TerminalCommand(c))
                if c.phase() == v1::CommandPhase::Prompt),
            "{event:?}"
        );
        sleep(Duration::from_millis(50)).await;
        let before = term.meta().loops;
        sleep(Duration::from_millis(500)).await;
        let loops = term.meta().loops;
        assert!(
            loops - before <= 3,
            "{} tours de boucle au repos en 500 ms",
            loops - before
        );
        // Depuis le lancement : quelques tours (octets, lecture, échéance), jamais une rafale.
        assert!(loops <= 10, "{loops} tours de boucle en tout");
    }

    /// Un programme qui écrit 100 000 OSC 7 en boucle : le dossier suit aussitôt en mémoire, mais seuls
    /// quelques événements et écritures en base partent, et une sortie publiée pendant ce temps arrive.
    #[tokio::test]
    async fn osc_flood_is_coalesced() {
        let home = tempfile::tempdir().unwrap();
        let (terminals, db, _dir) = persisted(home.path());
        let id = uuid::Uuid::now_v7().to_string();
        lock(&db).terminal_insert(&id, "", false).unwrap();
        let mut events = terminals.events();
        let term = add(&terminals, &id);
        let writes = || term.meta().saves;
        let writes_before = writes();
        let start = std::time::Instant::now();
        let (mut data, mut offset) = (Vec::new(), 0u64);
        for i in 0..100_000 {
            let mark = format!("\x1b]7;file://localhost/C:/flood{}\x07", i % 2);
            data.extend_from_slice(mark.as_bytes());
            if data.len() >= 65536 || i == 99_999 {
                let chunk = std::mem::take(&mut data);
                let len = chunk.len() as u64;
                accept_bytes(&term, offset, chunk);
                offset += len;
            }
            if i == 50_000 {
                term.send(Cmd::Exited(Some(0)));
            }
        }
        until("octets traités", || term.pending() == 0).await;
        let elapsed = start.elapsed();
        let want = if cfg!(windows) {
            "C:/flood1"
        } else {
            "/C:/flood1"
        };
        assert_eq!(term.meta().cwd, want);
        // Dernier état publié puis écrit en base à leur échéance.
        until("base à jour", || {
            lock(&db).terminals().unwrap()[0].cwd == want
        })
        .await;
        let (mut cwds, mut exited) = (0, false);
        loop {
            match events.try_recv() {
                Ok(v1::Event {
                    kind: Some(event::Kind::TerminalCwd(_)),
                }) => cwds += 1,
                Ok(v1::Event {
                    kind: Some(event::Kind::TerminalExited(_)),
                }) => exited = true,
                Ok(_) => {}
                Err(broadcast::error::TryRecvError::Empty) => break,
                Err(e) => panic!("{e:?}"),
            }
        }
        assert!(exited, "sortie perdue");
        let budget = elapsed.as_millis() as usize / 50 + 3;
        assert!(
            cwds <= budget && cwds < 100,
            "{cwds} événements en {elapsed:?}"
        );
        // Écritures de ce terminal seulement (pas d'un compteur global, que les relances des tests voisins
        // font monter) : au plus une par seconde sur `elapsed` plus la seconde d'échéance de la dernière
        // (une au début, puis `elapsed.as_secs() + 1`), plus celle, forcée, de la sortie.
        let written = writes() - writes_before;
        let budget = elapsed.as_secs() + 3;
        assert!(written <= budget, "{written} écritures en {elapsed:?}");
    }

    /// `Exit` lu derrière un flot d'octets : `TerminalExited` (et la sortie en base) ne part qu'une fois
    /// tous les octets d'avant traités.
    #[tokio::test]
    async fn exit_waits_for_queued_bytes() {
        let home = tempfile::tempdir().unwrap();
        let (terminals, db, _dir) = persisted(home.path());
        let id = uuid::Uuid::now_v7().to_string();
        lock(&db).terminal_insert(&id, "", false).unwrap();
        let mut events = terminals.events();
        let term = add(&terminals, &id);
        for i in 0..128 {
            accept_bytes(&term, i * 65536, vec![b'x'; 65536]);
        }
        assert!(term.send(Cmd::Exited(Some(0))));
        loop {
            let event = timeout(WAIT, events.recv()).await.unwrap().unwrap();
            if let Some(event::Kind::TerminalExited(_)) = event.kind {
                break;
            }
        }
        assert_eq!(term.pending(), 0, "sortie publiée avant les octets en file");
        assert!(lock(&db).terminals().unwrap()[0].exited);
    }

    /// Oublier un terminal dont le thread est déjà arrêté (panne) supprime quand même son dossier.
    #[tokio::test]
    async fn forget_after_panic_removes_the_directory() {
        let home = tempfile::tempdir().unwrap();
        let (terminals, db, dir) = persisted(home.path());
        let id = seed(&db, &dir, b"x");
        terminals.restore_all();
        let term = terminals.map().get(&id).cloned().unwrap();
        assert!(term.send(Cmd::Panic));
        until("thread arrêté", || !term.send(Cmd::Wake)).await;
        assert!(dir.join(&id).exists());
        terminals.forget(&id);
        assert!(!dir.join(&id).exists());
        assert!(dir.exists());
    }

    /// Relance après redémarrage sans pty-host joignable : le terminal n'est pas sorti (sa ligne et
    /// son historique survivent) et le prochain `List` le relancera.
    #[tokio::test]
    async fn reborn_without_host_is_deferred() {
        let home = tempfile::tempdir().unwrap();
        let (terminals, db, dir) = persisted(home.path());
        let id = seed(&db, &dir, b"x");
        terminals.restore_all();
        let term = terminals.map().get(&id).cloned().unwrap();
        term.meta().restored = false;
        terminals.reborn(term.clone(), restore::separator(), None);
        until("relance différée", || term.meta().restored).await;
        {
            let meta = term.meta();
            assert!(meta.exit.is_none() && !meta.reborning && meta.spawn_deferred);
        }
        // Pas sorti, mais son processus d'origine (un setup, par exemple) est bien fini.
        assert_eq!(terminals.ended(&id), Some(None));
        timeout(WAIT, terminals.reborns.notified()).await.unwrap();
        assert!(!lock(&db).terminals().unwrap()[0].exited);
        assert!(dir.join(&id).exists());
    }

    /// Faux pty-host : connexion déjà perdue, `Spawn` → pid 4242, ou `Spawn` refusé (`exists`).
    #[derive(PartialEq)]
    enum Fake {
        Dead,
        Spawns,
        Exists,
    }

    /// Faux pty-host sur un tube en mémoire (`Fake`), toute requête autre que `Spawn` → `Done`. Rend
    /// le client et le nom des requêtes reçues, dans l'ordre.
    fn fake_host(mode: Fake) -> (Arc<PtyHostClient>, Arc<Mutex<Vec<&'static str>>>) {
        use nyris_protocol::v1::{
            HostResponse, PtyHostFrame, host_request::Method, host_response, pty_host_frame::Kind,
        };
        use nyris_protocol::{read_frame, write_frame};
        let (ours, mut theirs) = tokio::io::duplex(1 << 16);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let client = Arc::new(PtyHostClient::start(ours, Vec::new()));
        if mode == Fake::Dead {
            drop(theirs);
            return (client, seen);
        }
        let log = seen.clone();
        tokio::spawn(async move {
            while let Ok(Some(frame)) = read_frame::<_, PtyHostFrame>(&mut theirs).await {
                let Some(Kind::Request(req)) = frame.kind else {
                    continue;
                };
                let (name, result) = match req.method {
                    Some(Method::Spawn(_)) if mode == Fake::Exists => (
                        "spawn",
                        host_response::Result::Err(v1::Err {
                            code: "exists".into(),
                            message: "PTY déjà là".into(),
                        }),
                    ),
                    Some(Method::Spawn(_)) => (
                        "spawn",
                        host_response::Result::Spawned(v1::SpawnOk { pid: 4242 }),
                    ),
                    Some(Method::List(_)) => {
                        ("list", host_response::Result::Listed(v1::ListOk::default()))
                    }
                    _ => ("other", host_response::Result::Done(v1::Done {})),
                };
                lock(&log).push(name);
                let response = HostResponse {
                    id: req.id,
                    result: Some(result),
                };
                let frame = PtyHostFrame {
                    kind: Some(Kind::Response(response)),
                };
                if write_frame(&mut theirs, &frame).await.is_err() {
                    return;
                }
            }
        });
        (client, seen)
    }

    /// Faux pty-host qui garde les octets de chaque `Write` (réponses de l'émulateur), dans l'ordre.
    fn fake_host_writes() -> (Arc<PtyHostClient>, Arc<Mutex<Vec<u8>>>) {
        use nyris_protocol::v1::{
            HostResponse, PtyHostFrame, host_request::Method, host_response, pty_host_frame::Kind,
        };
        use nyris_protocol::{read_frame, write_frame};
        let (ours, mut theirs) = tokio::io::duplex(1 << 16);
        let written = Arc::new(Mutex::new(Vec::new()));
        let client = Arc::new(PtyHostClient::start(ours, Vec::new()));
        let log = written.clone();
        tokio::spawn(async move {
            while let Ok(Some(frame)) = read_frame::<_, PtyHostFrame>(&mut theirs).await {
                let Some(Kind::Request(req)) = frame.kind else {
                    continue;
                };
                if let Some(Method::Write(w)) = req.method {
                    lock(&log).extend_from_slice(&w.data);
                }
                let frame = PtyHostFrame {
                    kind: Some(Kind::Response(HostResponse {
                        id: req.id,
                        result: Some(host_response::Result::Done(v1::Done {})),
                    })),
                };
                if write_frame(&mut theirs, &frame).await.is_err() {
                    return;
                }
            }
        });
        (client, written)
    }

    /// Terminaux, terminal `t`, ses écritures, ses repères d'agent.
    type Probed = (
        Terminals,
        Arc<Terminal>,
        Arc<Mutex<Vec<u8>>>,
        mpsc::UnboundedReceiver<AgentSignal>,
    );

    /// Terminal `t` derrière un faux pty-host qui garde ses écritures, ses repères d'agent sur le
    /// récepteur rendu.
    fn probed() -> Probed {
        let (mut terminals, host) = bare();
        let (tx, rx) = mpsc::unbounded_channel();
        terminals.out.agent = tx;
        let (client, written) = fake_host_writes();
        host.send_replace(Some(client));
        std::mem::forget(host);
        let term = add(&terminals, "t");
        (terminals, term, written, rx)
    }

    /// Sonde 7501 puis DA1 dans le même bloc, verdict « agent » : la réponse à la sonde part avant celle
    /// à DA1 (Claude conclut sinon que le terminal ignore le protocole).
    #[tokio::test]
    async fn probe_reply_precedes_da1() {
        let (terminals, term, written, mut rx) = probed();
        let data = b"\x1b]7501;?\x1b\\\x1b[c".to_vec();
        let end = data.len() as u64;
        term.feed(data, end);
        let Some(AgentSignal::StatusQuery(id, seq)) = rx.recv().await else {
            panic!("sonde attendue")
        };
        assert_eq!(id, "t");
        // Rien ne part avant le verdict.
        sleep(Duration::from_millis(50)).await;
        assert!(lock(&written).is_empty(), "réponse partie avant le verdict");
        terminals.status_verdict("t", seq, true);
        until("réponses écrites", || {
            lock(&written).len() > crate::agents::status_osc::PROBE_REPLY.len()
        })
        .await;
        let out = lock(&written).clone();
        assert!(
            out.starts_with(crate::agents::status_osc::PROBE_REPLY),
            "{out:?}"
        );
        assert!(
            out[crate::agents::status_osc::PROBE_REPLY.len()..].starts_with(b"\x1b[?"),
            "{out:?}"
        );
    }

    /// Aucun verdict en 250 ms (simple shell, démon occupé) : DA1 part seul, sans réponse à la sonde.
    #[tokio::test]
    async fn probe_timeout_releases_replies() {
        let (_terminals, term, written, mut rx) = probed();
        let data = b"\x1b]7501;?\x07\x1b[c".to_vec();
        let end = data.len() as u64;
        term.feed(data, end);
        assert!(matches!(
            rx.recv().await,
            Some(AgentSignal::StatusQuery(..))
        ));
        until("DA1 écrit", || !lock(&written).is_empty()).await;
        let out = lock(&written).clone();
        assert!(out.starts_with(b"\x1b[?"), "{out:?}");
        assert!(!out.windows(5).any(|w| w == b"7501;"), "{out:?}");
    }

    /// Verdict « pas un agent » (`cat` d'un fichier forgé dans un shell) : aucune réponse à la sonde, DA1
    /// part ; un rapport et une notification passent au côté asynchrone, qui jugera.
    #[tokio::test]
    async fn forged_probe_in_shell_gets_no_reply() {
        let (terminals, term, written, mut rx) = probed();
        let data = b"\x1b]7501;?\x07\x1b]7501;state=blocked:kind=permission\x07\x1b[c".to_vec();
        let end = data.len() as u64;
        term.feed(data, end);
        let Some(AgentSignal::StatusQuery(_, seq)) = rx.recv().await else {
            panic!("sonde attendue")
        };
        assert!(matches!(rx.recv().await, Some(AgentSignal::Status(..))));
        terminals.status_verdict("t", seq, false);
        until("DA1 écrit", || !lock(&written).is_empty()).await;
        assert!(!lock(&written).windows(5).any(|w| w == b"7501;"));
    }

    /// Relance différée (pty-host injoignable), puis l'hôte revient : `relaunch` lance le shell tout
    /// de suite, sans attendre le `List` suivant ; une seconde demande pendant la relance n'en lance
    /// pas un autre.
    #[tokio::test]
    async fn relaunch_unstarted_spawns_now() {
        let (terminals, host) = bare();
        let term = add(&terminals, "t");
        host.send_replace(Some(fake_host(Fake::Dead).0));
        terminals.reborn(term.clone(), "\r\n".into(), None);
        until("relance différée", || term.meta().spawn_deferred).await;
        assert!(!term.meta().reborning);

        let (client, seen) = fake_host(Fake::Spawns);
        host.send_replace(Some(client));
        // Tour des accusés tenu : la tâche de relance attend avant `Spawn`.
        let turn = term.acks_turn.clone().lock_owned().await;
        terminals.relaunch("t").unwrap();
        terminals.relaunch("t").unwrap();
        drop(turn);
        until("shell lancé", || term.meta().pid == 4242).await;
        let meta = term.meta();
        assert!(!meta.spawn_deferred && !meta.reborning && !meta.restored);
        drop(meta);
        assert_eq!(*lock(&seen), ["spawn"]);
        let e = terminals.relaunch("t").unwrap_err();
        assert_eq!(e.code, "not_exited", "{e:?}");
    }

    /// `Spawn` refusé (`exists`) alors qu'un pid est arrivé entre-temps (`List` : le `Spawn` d'avant,
    /// réponse perdue, a abouti) : rien de différé, une relance ne remet pas le shell vivant à zéro.
    #[tokio::test]
    async fn refused_spawn_with_live_pid_is_not_deferred() {
        let (terminals, host) = bare();
        let term = add(&terminals, "t");
        host.send_replace(Some(fake_host(Fake::Exists).0));
        let turn = term.acks_turn.clone().lock_owned().await;
        terminals.reborn(term.clone(), "\r\n".into(), None);
        // `List` pendant la relance : le PTY du `Spawn` d'avant vit.
        term.meta().pid = 77;
        drop(turn);
        until("relance refusée", || !term.meta().reborning).await;
        let meta = term.meta();
        assert!(!meta.spawn_deferred && meta.pid == 77);
        drop(meta);
        let e = terminals.relaunch("t").unwrap_err();
        assert_eq!(e.code, "not_exited", "{e:?}");
    }

    /// Pid 0 sans relance différée : création (`Spawn` en vol) ou restauration en attente de `List`.
    /// `relaunch` répond `starting` (le client renvoie comme après `busy`), jamais un second shell.
    #[tokio::test]
    async fn relaunch_while_starting_is_refused() {
        let (terminals, _host) = bare();
        let term = add(&terminals, "t");
        let e = terminals.relaunch("t").unwrap_err();
        assert_eq!(e.code, "starting", "{e:?}");
        let meta = term.meta();
        assert!(!meta.reborning && meta.pid == 0);
    }

    /// Écriture en base refusée (repère D) : la sortie reste à écrire, et part au tour suivant une
    /// fois la base de nouveau disponible.
    #[tokio::test]
    async fn failed_save_keeps_output_unsaved() {
        let home = tempfile::tempdir().unwrap();
        let (terminals, db, _dir) = persisted(home.path());
        let id = uuid::Uuid::now_v7().to_string();
        lock(&db).terminal_insert(&id, "", false).unwrap();
        let term = add(&terminals, &id);
        lock(&db)
            .conn()
            .execute_batch(
                "CREATE TRIGGER refus BEFORE UPDATE ON terminals \
                 BEGIN SELECT RAISE(ABORT, 'refus'); END",
            )
            .unwrap();
        let before = term.meta().saves;
        accept_bytes(&term, 0, b"\x1b]133;C\x07un\r\n\x1b]133;D;0\x07".to_vec());
        until("écriture tentée", || term.meta().saves > before).await;
        lock(&db)
            .conn()
            .execute_batch("DROP TRIGGER refus")
            .unwrap();
        until("sortie écrite au tour suivant", || {
            lock(&db).terminals().unwrap()[0]
                .shell
                .last_output
                .as_deref()
                == Some("un")
        })
        .await;
    }

    /// Sortie de 3 Mio entre C et D : `MAX_OUTPUT` octets, la fin, marqués tronqués, sans lire tout
    /// l'historique.
    #[tokio::test]
    async fn huge_output_reads_only_tail() {
        let (terminals, _host) = bare();
        let emu = Emulator::new(1000, 24, 10_000);
        let out = terminals.out.clone();
        let term = Terminal::start("h".into(), String::new(), false, emu, 0, None, out).unwrap();
        terminals.map().insert("h".into(), term.clone());
        let x = "x".repeat(993);
        let lines: Vec<String> = (0..3200).map(|i| format!("{i:06}{x}")).collect();
        let mut data = b"\x1b]133;C\x07".to_vec();
        for line in &lines {
            data.extend_from_slice(line.as_bytes());
            data.extend_from_slice(b"\r\n");
        }
        data.extend_from_slice(b"\x1b]133;D;0\x07");
        accept_bytes(&term, 0, data);
        until("sortie", || term.meta().last_exit_code.is_some()).await;
        let out = terminals.last_output("h").unwrap();
        let text = out.text.unwrap();
        let full = lines.join("\n");
        assert_eq!(text.len(), session::MAX_OUTPUT);
        assert!(
            text == full[full.len() - session::MAX_OUTPUT..],
            "fin attendue"
        );
        assert!(out.truncated);
        let read = term.meta().rows_read;
        assert!(read > 0 && read < 2000, "{read} lignes lues");
    }

    /// Même lecture bornée sur des lignes de caractères multioctets et larges (é, 日本, emoji), la
    /// coupe de `MAX_OUTPUT` tombant au milieu d'un caractère : le texte rendu reprend au caractère
    /// suivant, identique à la fin du texte entier.
    #[tokio::test]
    async fn huge_multibyte_output_cuts_on_char_boundary() {
        let (terminals, _host) = bare();
        let emu = Emulator::new(1000, 24, 10_000);
        let out = terminals.out.clone();
        let term = Terminal::start("u".into(), String::new(), false, emu, 0, None, out).unwrap();
        terminals.map().insert("u".into(), term.clone());
        let unit = "é日本😀a".repeat(120);
        let lines: Vec<String> = (0..2100).map(|i| format!("{i:06}{unit}")).collect();
        let full = lines.join("\n");
        let cut = full.len() - session::MAX_OUTPUT;
        assert!(
            !full.is_char_boundary(cut),
            "la coupe doit tomber dans un caractère"
        );
        let mut data = b"\x1b]133;C\x07".to_vec();
        for line in &lines {
            data.extend_from_slice(line.as_bytes());
            data.extend_from_slice(b"\r\n");
        }
        data.extend_from_slice(b"\x1b]133;D;0\x07");
        accept_bytes(&term, 0, data);
        until("sortie", || term.meta().last_exit_code.is_some()).await;
        let out = terminals.last_output("u").unwrap();
        let text = out.text.unwrap();
        let start = (cut..).find(|&i| full.is_char_boundary(i)).unwrap();
        assert!(text == full[start..], "fin attendue");
        assert!(text.len() < session::MAX_OUTPUT);
        assert!(out.truncated);
        let read = term.meta().rows_read;
        assert!(read > 0 && read < 1500, "{read} lignes lues");
    }

    /// Émulateur en panne puis `TerminalKill` : terminal oublié (liste, dossier).
    #[tokio::test]
    async fn panicked_then_killed_is_forgotten() {
        let home = tempfile::tempdir().unwrap();
        let (terminals, db, dir) = persisted(home.path());
        let id = seed(&db, &dir, b"x");
        terminals.restore_all();
        let term = terminals.get(&id).unwrap();
        assert!(term.send(Cmd::Panic));
        until("thread arrêté", || !term.send(Cmd::Wake)).await;
        until("sortie notée", || term.meta().exit.is_some()).await;
        let kill = v1::TerminalKill {
            terminal_id: id.clone(),
            ..Default::default()
        };
        terminals.kill(kill).await.unwrap();
        assert!(terminals.list().await.iter().all(|t| t.terminal_id != id));
        assert!(!dir.join(&id).exists());
    }

    /// Repères gardés en base relus à la restauration (avant la réponse à `List`).
    #[tokio::test]
    async fn restored_marks_are_loaded() {
        let home = tempfile::tempdir().unwrap();
        let (terminals, db, dir) = persisted(home.path());
        let id = seed(&db, &dir, b"x");
        let shell = crate::db::ShellState {
            shell_ready: true,
            last_output: Some("un\ndeux".into()),
            last_truncated: true,
            last_exit_code: Some(7),
            last_phase: Some(v1::CommandPhase::Input.into()),
        };
        lock(&db).terminal_save(&id, "/tmp", &shell, true).unwrap();
        terminals.restore_all();
        let out = terminals.last_output(&id).unwrap();
        assert_eq!(out.text.as_deref(), Some("un\ndeux"));
        assert_eq!(out.exit_code, Some(7));
        assert!(out.truncated);
        let term = terminals.get(&id).unwrap();
        let meta = term.meta();
        assert!(meta.shell_ready);
        assert_eq!(meta.last_phase, Some(v1::CommandPhase::Input));
    }

    /// Groupe au premier plan égal au shell mais repère C : le pty-host a pu se rabattre sur le shell
    /// (processus d'un autre utilisateur, `sudo`) ; occupé, pour demander plutôt que tuer.
    #[test]
    fn probe_state_prefers_running_mark() {
        use v1::CommandPhase::{Finished, Prompt, Running};
        use v1::ProbeState::{Busy, Idle, Unknown};
        assert_eq!(probe_state(Some(7), 7, Some(Running)), Busy);
        assert_eq!(probe_state(Some(7), 7, Some(Prompt)), Idle);
        assert_eq!(probe_state(Some(7), 7, None), Idle);
        assert_eq!(probe_state(Some(8), 7, Some(Finished)), Busy);
        assert_eq!(probe_state(None, 7, Some(Running)), Busy);
        assert_eq!(probe_state(None, 7, Some(Finished)), Idle);
        assert_eq!(probe_state(None, 7, None), Unknown);
    }

    /// Sonde sans inspection (shell pas encore lancé, ou Windows) : le dernier repère OSC 133 décide ;
    /// sorti : au repos ; inconnu : `not_found`.
    #[tokio::test]
    async fn probe_falls_back_to_marks() {
        use v1::CommandPhase::{Finished, Input, Prompt, Running};
        use v1::ProbeState::{Busy, Idle, Unknown};
        let home = tempfile::tempdir().unwrap();
        let (terminals, db, dir) = persisted(home.path());
        let id = seed(&db, &dir, b"x");
        terminals.restore_all();
        let term = terminals.get(&id).unwrap();
        assert_eq!(term.meta().pid, 0, "aucun pty-host : rien d'inspecté");
        for (phase, want) in [
            (None, Unknown),
            (Some(Running), Busy),
            (Some(Prompt), Idle),
            (Some(Input), Idle),
            (Some(Finished), Idle),
        ] {
            term.meta().last_phase = phase;
            assert_eq!(terminals.probe(&id).await.unwrap(), want, "{phase:?}");
        }
        {
            let mut meta = term.meta();
            meta.last_phase = Some(Running);
            meta.exit = Some(None);
        }
        assert_eq!(terminals.probe(&id).await.unwrap(), Idle, "sorti");
        assert_eq!(
            terminals.probe("absent").await.unwrap_err().code,
            "not_found"
        );
    }

    /// Restauration lancée comme au démarrage (`start`), retenue jusqu'à `release` : rend les
    /// terminaux, un signal de la restauration retenue, l'ordre de reprise, et (à la fin) si la reprise
    /// est venue du test plutôt que du délai de garde.
    fn held_restore(
        home: &std::path::Path,
    ) -> (
        Arc<Terminals>,
        String,
        oneshot::Receiver<()>,
        std::sync::mpsc::Sender<()>,
        JoinHandle<bool>,
    ) {
        let (terminals, db, dir) = persisted(home);
        let id = seed(&db, &dir, b"x");
        terminals.restored.send_replace(false);
        let terminals = Arc::new(terminals);
        let (held_tx, held) = oneshot::channel();
        let (release, released) = std::sync::mpsc::channel();
        let (by_test_tx, by_test) = oneshot::channel();
        let restoring = tokio::spawn(terminals.clone().restore(move |_| {
            let _ = held_tx.send(());
            // Garde : une restauration qui bloquerait le seul worker du test échoue au lieu de pendre.
            let _ = by_test_tx.send(released.recv_timeout(WAIT).is_ok());
        }));
        let done = tokio::spawn(async move {
            restoring.await.unwrap();
            by_test.await.unwrap()
        });
        (terminals, id, held, release, done)
    }

    /// `TerminalList` attend la fin de la restauration : jamais de liste partielle, d'où un client
    /// retirerait de sa disposition les terminaux pas encore restaurés (F2).
    #[tokio::test]
    async fn list_waits_for_restore() {
        let home = tempfile::tempdir().unwrap();
        let (terminals, id, held, release, done) = held_restore(home.path());
        held.await.unwrap();
        // Délai nul : `list` sondée une fois, prête seulement si elle n'attend pas.
        assert!(
            timeout(Duration::ZERO, terminals.list()).await.is_err(),
            "liste rendue pendant la restauration"
        );
        let _ = release.send(());
        let ids: Vec<String> = terminals
            .list()
            .await
            .into_iter()
            .map(|t| t.terminal_id)
            .collect();
        assert_eq!(ids, [id]);
        assert!(done.await.unwrap(), "restauration reprise par le délai");
    }

    /// Attend `done` sur un thread bloquant (celui de la restauration retenue), `WAIT` au plus ; rend
    /// `false` si le délai passe.
    fn polled(done: impl Fn() -> bool) -> bool {
        let deadline = std::time::Instant::now() + WAIT;
        while !done() {
            if std::time::Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        true
    }

    /// Démon complet dans le test (`server::run_with`), sur `home` avec un terminal connu, pty-host
    /// introuvable ; `hold` retient sa restauration. Rend ses chemins, l'identifiant du terminal et la
    /// tâche du démon.
    fn daemon_holding(
        home: &std::path::Path,
        hold: impl FnOnce(&Terminals) + Send + 'static,
    ) -> (
        Paths,
        String,
        JoinHandle<Result<(), crate::server::DaemonError>>,
    ) {
        let paths = Paths::from_home(home.to_path_buf()).unwrap();
        let db = Mutex::new(crate::db::open(&paths.db_path).unwrap());
        let id = seed(&db, &paths.terminals_dir(), b"x");
        drop(db);
        let bin = home.join("pty-host-absent");
        let daemon = tokio::spawn(crate::server::run_with(paths.clone(), bin, hold));
        (paths, id, daemon)
    }

    /// Pendant la restauration (retenue), le démon répond à `GetStatus` (M5 : restauration hors des
    /// workers, ici un seul), tandis que `LayoutGet`, `LayoutSet` et `TerminalRelaunch` (attente dans
    /// `server.rs`) attendent la barrière ; relâchée, la relance voit le terminal restauré.
    #[tokio::test]
    async fn status_answers_during_restore() {
        let home = tempfile::tempdir().unwrap();
        let (entered_tx, entered) = oneshot::channel();
        let (parked_tx, parked) = oneshot::channel();
        let (release, released) = std::sync::mpsc::channel::<()>();
        let (by_test_tx, by_test) = oneshot::channel();
        let (paths, id, daemon) = daemon_holding(home.path(), move |t| {
            let _ = entered_tx.send(());
            let _ = parked_tx.send(polled(|| t.restored.receiver_count() >= 3));
            let _ = by_test_tx.send(released.recv_timeout(WAIT).is_ok());
        });
        entered.await.unwrap();
        let conn = nyris_runtime::client::connect(&paths, ClientKind::Desktop)
            .await
            .unwrap();
        let requests = async {
            tokio::join!(
                conn.layout_get(),
                conn.layout_set("{}", None),
                conn.terminal_relaunch(&id),
            )
        };
        let control = async {
            assert!(
                parked.await.unwrap(),
                "requêtes non retenues par la barrière"
            );
            conn.status().await.unwrap();
            release.send(()).unwrap();
        };
        let ((get, set, relaunch), ()) = tokio::join!(requests, control);
        assert!(by_test.await.unwrap(), "restauration reprise par le délai");
        get.unwrap();
        set.unwrap();
        let e = relaunch.unwrap_err().to_string();
        assert!(e.contains("starting"), "{e}");
        conn.shutdown().await.unwrap();
        daemon.await.unwrap().unwrap();
    }

    /// Un arrêt demandé pendant la restauration attend sa fin avant de rendre le verrou de vie : jamais
    /// deux démons sur les mêmes fichiers.
    #[tokio::test]
    async fn shutdown_waits_for_restore() {
        let home = tempfile::tempdir().unwrap();
        let lock_path = Paths::from_home(home.path().to_path_buf())
            .unwrap()
            .lock_path();
        let (entered_tx, entered) = oneshot::channel();
        let (seen_tx, seen) = oneshot::channel();
        let (paths, id, daemon) = daemon_holding(home.path(), move |t| {
            let _ = entered_tx.send(());
            // L'arrêt attend la barrière ; le verrou est alors toujours tenu.
            let parked = polled(|| t.restored.receiver_count() >= 1);
            let locked = matches!(
                crate::endpoint::lock(&lock_path),
                Err(crate::endpoint::PublishError::AlreadyRunning)
            );
            let _ = seen_tx.send((parked, locked));
        });
        entered.await.unwrap();
        let conn = nyris_runtime::client::connect(&paths, ClientKind::Cli)
            .await
            .unwrap();
        conn.shutdown().await.unwrap();
        assert_eq!(
            seen.await.unwrap(),
            (true, true),
            "(arrêt en attente, verrou tenu)"
        );
        daemon.await.unwrap().unwrap();
        // Restauration allée au bout : le terminal restauré est toujours en base.
        let db = crate::db::open(&paths.db_path).unwrap();
        assert!(db.terminals().unwrap().iter().any(|row| row.id == id));
    }

    /// `list`, `attach`, `kill`, `search`, `probe` et `create` attendent la barrière : sondés une
    /// fois, aucun n'aboutit, et `create` n'a encore rien inscrit (pty-host là).
    #[tokio::test]
    async fn entry_points_wait_for_restore() {
        let (terminals, host_tx) = bare();
        terminals.restored.send_replace(false);
        let (client, _seen) = fake_host(Fake::Spawns);
        host_tx.send_replace(Some(client));
        let terminals = Arc::new(terminals);
        let conn = ConnHandle {
            tx: mpsc::channel(4).0,
            id: 1,
            kind: v1::ClientKind::Desktop,
            caps: crate::server::ClientCaps::default(),
        };
        let absent = || "absent".to_string();
        let mut ready = Vec::new();
        let zero = Duration::ZERO;
        if timeout(zero, terminals.list()).await.is_ok() {
            ready.push("list");
        }
        let attach = v1::TerminalAttach {
            terminal_id: absent(),
            ..Default::default()
        };
        if timeout(zero, terminals.attach(&conn, attach)).await.is_ok() {
            ready.push("attach");
        }
        let kill = v1::TerminalKill {
            terminal_id: absent(),
            ..Default::default()
        };
        if timeout(zero, terminals.kill(kill)).await.is_ok() {
            ready.push("kill");
        }
        let search = v1::TerminalSearch {
            terminal_id: absent(),
            query: "x".into(),
            ..Default::default()
        };
        if timeout(zero, terminals.search(search)).await.is_ok() {
            ready.push("search");
        }
        if timeout(zero, terminals.probe("absent")).await.is_ok() {
            ready.push("probe");
        }
        let create = terminals.create(v1::TerminalCreate::default());
        if timeout(zero, create).await.is_ok() || !terminals.map().is_empty() {
            ready.push("create");
        }
        assert!(
            ready.is_empty(),
            "sans attendre la restauration : {ready:?}"
        );
        assert_eq!(terminals.creating.load(Ordering::Relaxed), 0);
    }

    /// Sortie tronquée (début sorti de l'historique) : toujours marquée tronquée après un redémarrage.
    #[tokio::test]
    async fn truncated_output_survives_restart() {
        let home = tempfile::tempdir().unwrap();
        let (terminals, db, dir) = persisted(home.path());
        let id = seed(&db, &dir, b"x");
        terminals.restore_all();
        let term = terminals.get(&id).unwrap();
        let mut data = b"\x1b]133;C\x07".to_vec();
        for i in 0..DEFAULT_SCROLLBACK + 1000 {
            data.extend_from_slice(format!("{i}\r\n").as_bytes());
        }
        data.extend_from_slice(b"\x1b]133;D;0\x07");
        // Le point de reprise semé est à 100, son journal porte un octet.
        accept_bytes(&term, 101, data);
        until("sortie tronquée en base", || {
            lock(&db).terminals().unwrap()[0].shell.last_truncated
        })
        .await;
        drop((terminals, term));

        let (terminals, _db, _dir) = persisted(home.path());
        terminals.restore_all();
        let out = terminals.last_output(&id).unwrap();
        assert!(out.truncated, "{:?}", out.exit_code);
        let last = (DEFAULT_SCROLLBACK + 999).to_string();
        assert!(out.text.unwrap().ends_with(&last));
    }

    /// Les repères A et B (chaque invite) n'écrivent que leur état, jamais la dernière sortie (jusqu'à
    /// 1 Mio) : seul un D la réécrit.
    #[tokio::test]
    async fn prompt_marks_do_not_rewrite_output() {
        let home = tempfile::tempdir().unwrap();
        let (terminals, db, _dir) = persisted(home.path());
        let id = uuid::Uuid::now_v7().to_string();
        lock(&db).terminal_insert(&id, "", false).unwrap();
        let term = add(&terminals, &id);
        let row = || lock(&db).terminals().unwrap()[0].shell.clone();
        let command = b"\x1b]133;C\x07un\r\n\x1b]133;D;0\x07".to_vec();
        let len = command.len() as u64;
        accept_bytes(&term, 0, command);
        until("sortie en base", || row().last_output.is_some()).await;
        // Témoin : réécrite, la sortie redeviendrait « un ».
        lock(&db)
            .conn()
            .execute("UPDATE terminals SET last_output = 'témoin'", [])
            .unwrap();
        accept_bytes(&term, len, b"\x1b]133;A\x07\x1b]133;B\x07".to_vec());
        let input = Some(v1::CommandPhase::Input.into());
        until("phase en base", || row().last_phase == input).await;
        assert_eq!(row().last_output.as_deref(), Some("témoin"));
    }

    /// Sortie entre C et D : la dernière ligne jusqu'au curseur, une ligne repliée recollée ; un D sans
    /// C n'a pas de sortie, mais son code.
    #[tokio::test]
    async fn last_output_ends_at_cursor() {
        let (terminals, _host) = bare();
        let term = add(&terminals, "o");
        let long = "y".repeat(85);
        let data = format!("$ cmd\r\n\x1b]133;C\x07un\r\n{long}\r\nabc\x1b]133;D;1\x07$ ");
        accept_bytes(&term, 0, data.clone().into_bytes());
        until("sortie", || term.meta().last_exit_code.is_some()).await;
        let out = terminals.last_output("o").unwrap();
        assert_eq!(out.text, Some(format!("un\n{long}\nabc")));
        assert_eq!(out.exit_code, Some(1));
        accept_bytes(&term, data.len() as u64, b"\x1b]133;D;2\x07".to_vec());
        until("D sans C", || term.meta().last_exit_code == Some(2)).await;
        assert_eq!(terminals.last_output("o").unwrap().text, None);
    }

    /// Relance dont l'écriture en base échoue : refusée (`db`), le terminal reste sorti, en mémoire comme
    /// en base, et un `kill` l'oublie.
    #[tokio::test]
    async fn relaunch_db_failure_keeps_exit() {
        let home = tempfile::tempdir().unwrap();
        let (terminals, db, dir) = persisted(home.path());
        let id = seed(&db, &dir, b"x");
        terminals.restore_all();
        let term = terminals.get(&id).unwrap();
        term.send(Cmd::Exited(Some(3)));
        // En base, pas seulement en mémoire : le déclencheur posé avant refuserait l'écriture de la sortie.
        until("sortie en base", || {
            lock(&db).terminals().unwrap()[0].exited
        })
        .await;
        lock(&db)
            .conn()
            .execute_batch(
                "CREATE TRIGGER refus BEFORE UPDATE ON terminals \
                 BEGIN SELECT RAISE(ABORT, 'refus'); END",
            )
            .unwrap();
        let e = terminals.relaunch(&id).unwrap_err();
        assert_eq!(e.code, "db", "{e:?}");
        {
            let meta = term.meta();
            assert_eq!(meta.exit, Some(Some(3)));
            assert!(!meta.reborning);
        }
        assert!(lock(&db).terminals().unwrap()[0].exited);
        terminals
            .kill(v1::TerminalKill {
                terminal_id: id.clone(),
                ..Default::default()
            })
            .await
            .unwrap();
        assert!(terminals.get(&id).is_none());
    }

    /// Relance d'un terminal dont l'émulateur est arrêté : elle abandonne sans laisser `reborning`,
    /// sinon chaque frappe recevrait `busy` pour toujours.
    #[tokio::test]
    async fn reborn_on_stopped_emulator_clears_reborning() {
        let (terminals, _host) = bare();
        let term = add(&terminals, "t");
        assert!(term.send(Cmd::Panic));
        until("thread arrêté", || !term.send(Cmd::Resize(80, 24))).await;
        terminals.reborn(term.clone(), "\r\n".into(), None);
        until("relance abandonnée", || !term.meta().reborning).await;
    }

    /// Sortie écrite en base sous le verrou des métadonnées, dans l'ordre de `relaunch`
    /// (métadonnées puis base) : une relance ne passe pas entre les deux, sinon l'écriture tardive
    /// noterait sorti un terminal relancé (effacé, base et historique, au démarrage suivant).
    // La base est tenue exprès pendant l'attente : le thread de l'émulateur s'y bloque.
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn exit_is_written_under_the_meta_lock() {
        let home = tempfile::tempdir().unwrap();
        let (terminals, db, _dir) = persisted(home.path());
        lock(&db).terminal_insert("t", "", false).unwrap();
        let term = add(&terminals, "t");
        let held = lock(&db);
        assert!(term.send(Cmd::Exited(Some(0))));
        // Tenu d'un sondage à l'autre : pas un passage bref (compteur de tours, repères).
        let hits = std::cell::Cell::new(0);
        until("verrou des métadonnées tenu pendant l'écriture", || {
            hits.set(if term.meta_busy() { hits.get() + 1 } else { 0 });
            hits.get() >= 3
        })
        .await;
        let rt = tokio::runtime::Handle::current();
        std::thread::scope(|s| {
            let relaunch = s.spawn(|| {
                let _rt = rt.enter();
                terminals.relaunch("t")
            });
            drop(held);
            relaunch.join().unwrap().unwrap();
        });
        assert!(term.meta().exit.is_none());
        assert!(!lock(&db).terminals().unwrap()[0].exited, "relancé en base");
    }

    /// Shell neuf après relance : l'état laissé par le programme d'avant (suivi du focus, forme du
    /// curseur, couleurs OSC 4 / 10 / 11 / 12) est remis aux défauts.
    #[tokio::test]
    async fn reborn_resets_program_state() {
        let (terminals, _host) = bare();
        let term = add(&terminals, "t");
        let state: &[u8] = b"\x1b[?1004h\x1b[5 q\x1b]4;1;rgb:12/34/56\x07\x1b]10;rgb:aa/bb/cc\x07\
                             \x1b]11;rgb:01/02/03\x07\x1b]12;rgb:ff/00/00\x07";
        term.feed(state.to_vec(), state.len() as u64);
        let view = term.view().await.unwrap();
        assert_ne!(view.modes & nyris_protocol::term::modes::FOCUS_IN_OUT, 0);
        assert!(view.style.2, "forme posée");
        assert_eq!(view.colors.len(), 4, "{:?}", view.colors);
        let (tx, rx) = oneshot::channel();
        assert!(term.send(Cmd::Reborn("\r\n".into(), tx)));
        rx.await.unwrap();
        let view = term.view().await.unwrap();
        assert_eq!(
            view.modes & nyris_protocol::term::modes::FOCUS_IN_OUT,
            0,
            "suivi du focus coupé"
        );
        assert!(!view.style.2, "forme du curseur par défaut");
        assert!(view.colors.is_empty(), "{:?}", view.colors);
    }

    /// `kill` accepté pendant une relance, puis émulateur arrêté : la relance abandonne et le
    /// terminal est oublié (sinon il resterait connu, `kill_requested` sans suite).
    #[tokio::test]
    async fn kill_during_reborn_on_stopped_emulator_forgets() {
        let (mut terminals, _host) = bare();
        let term = add(&terminals, "t");
        term.meta().reborning = true;
        let kill = v1::TerminalKill {
            terminal_id: "t".into(),
            ..Default::default()
        };
        terminals.kill(kill).await.unwrap();
        assert!(term.meta().kill_requested);
        assert!(term.send(Cmd::Panic));
        until("thread arrêté", || !term.send(Cmd::Resize(80, 24))).await;
        let (reap, mut reaped) = mpsc::unbounded_channel();
        terminals.out.reap = reap;
        terminals.reborn(term.clone(), "\r\n".into(), None);
        let got = timeout(WAIT, reaped.recv()).await.unwrap();
        assert_eq!(got.as_deref(), Some("t"));
        assert!(!term.meta().reborning);
    }

    /// `kill` pendant `relaunch` (terminal sorti relancé à la demande) : accepté, puis le terminal
    /// est oublié au lieu d'être relancé. Le tour des accusés, tenu, garde la tâche de relance avant
    /// `Spawn` jusqu'au `kill`.
    #[tokio::test]
    async fn kill_during_relaunch_forgets() {
        let home = tempfile::tempdir().unwrap();
        let (mut terminals, db, dir) = persisted(home.path());
        let id = seed(&db, &dir, b"x");
        terminals.restore_all();
        let term = terminals.map().get(&id).cloned().unwrap();
        term.meta().exit = Some(Some(0));
        let (reap, mut reaped) = mpsc::unbounded_channel();
        terminals.out.reap = reap;
        let turn = term.acks_turn.clone().lock_owned().await;
        terminals.relaunch(&id).unwrap();
        let kill = v1::TerminalKill {
            terminal_id: id.clone(),
            ..Default::default()
        };
        terminals.kill(kill).await.unwrap();
        drop(turn);
        let got = timeout(WAIT, reaped.recv()).await.unwrap();
        assert_eq!(got.as_deref(), Some(id.as_str()));
        assert_eq!(term.meta().pid, 0, "aucun shell relancé");
    }

    /// `kill` pendant la relance : accepté, puis le terminal est oublié au lieu d'être relancé.
    #[tokio::test]
    async fn kill_during_reborn_forgets() {
        let home = tempfile::tempdir().unwrap();
        let (terminals, db, dir) = persisted(home.path());
        let id = seed(&db, &dir, b"x");
        terminals.restore_all();
        let term = terminals.map().get(&id).cloned().unwrap();
        term.meta().restored = false;
        term.meta().reborning = true;
        let kill = v1::TerminalKill {
            terminal_id: id.clone(),
            ..Default::default()
        };
        let (reap, mut reaped) = mpsc::unbounded_channel();
        let mut terminals = terminals;
        terminals.out.reap = reap;
        terminals.kill(kill).await.unwrap();
        terminals.reborn(term.clone(), restore::separator(), None);
        let got = timeout(WAIT, reaped.recv()).await.unwrap();
        assert_eq!(got.as_deref(), Some(id.as_str()));
        assert!(term.meta().pid == 0 && term.meta().reborning);
    }

    /// `kill` sans pty-host : erreur, et la demande n'est pas gardée.
    #[tokio::test]
    async fn failed_kill_is_not_remembered() {
        let (terminals, _host) = bare();
        let term = add(&terminals, "t");
        let kill = v1::TerminalKill {
            terminal_id: "t".into(),
            ..Default::default()
        };
        assert!(terminals.kill(kill).await.is_err());
        assert!(!term.meta().kill_requested);
    }

    /// Se réattacher dix fois (`TerminalDetach` entre deux) laisse une seule tâche de flux ; oublier
    /// le terminal finit ce flux par `end`.
    #[tokio::test]
    async fn reattach_leaves_one_push_task() {
        let live = || frames::tests::LIVE.load(Ordering::SeqCst);
        let (terminals, _host) = bare();
        add(&terminals, "t");
        let (tx, mut rx) = mpsc::channel(64);
        let conn = ConnHandle {
            tx,
            id: 1,
            kind: ClientKind::Desktop,
            caps: crate::server::ClientCaps::default(),
        };
        for stream_id in 1..=10 {
            if stream_id > 1 {
                let previous = v1::TerminalDetach {
                    stream_id: stream_id - 1,
                };
                terminals.detach(&conn, previous);
            }
            let attach = v1::TerminalAttach {
                terminal_id: "t".into(),
                cols: 80,
                rows: 24,
                stream_id,
            };
            assert_eq!(terminals.attach(&conn, attach).await.unwrap(), stream_id);
        }
        until("une seule tâche de flux", || live() == 1).await;
        assert_eq!(lock(&terminals.streams).len(), 1);

        terminals.forget("t");
        until("plus de tâche de flux", || live() == 0).await;
        assert!(lock(&terminals.streams).is_empty());
        let mut last = None;
        while let Ok(envelope) = rx.try_recv() {
            if let Some(envelope::Kind::StreamData(data)) = envelope.kind {
                last = Some(data);
            }
        }
        let last = last.unwrap();
        let item = v1::TerminalStreamItem::decode(last.data.as_slice()).unwrap();
        assert_eq!(last.stream_id, 10);
        assert!(matches!(
            item.kind,
            Some(terminal_stream_item::Kind::End(_))
        ));
    }

    /// Connexion de test `id`, de type `kind`, et ce que le démon lui envoie.
    fn test_conn(id: u64, kind: ClientKind) -> (ConnHandle, mpsc::Receiver<Envelope>) {
        let (tx, rx) = mpsc::channel(256);
        (
            ConnHandle {
                tx,
                id,
                kind,
                caps: crate::server::ClientCaps::default(),
            },
            rx,
        )
    }

    async fn attach_to(terminals: &Terminals, conn: &ConnHandle, id: &str) {
        let attach = v1::TerminalAttach {
            terminal_id: id.into(),
            cols: 80,
            rows: 24,
            stream_id: 1,
        };
        terminals.attach(conn, attach).await.unwrap();
    }

    /// Images reçues par `rx`, jusqu'à la première qui satisfait `done` comprise.
    async fn frames_until(
        rx: &mut mpsc::Receiver<Envelope>,
        done: impl Fn(&v1::Frame) -> bool,
    ) -> Vec<v1::Frame> {
        let mut frames = Vec::new();
        timeout(WAIT, async {
            loop {
                let envelope = rx.recv().await.expect("flux fermé");
                let Some(envelope::Kind::StreamData(data)) = envelope.kind else {
                    continue;
                };
                let item = v1::TerminalStreamItem::decode(data.data.as_slice()).unwrap();
                if let Some(terminal_stream_item::Kind::Frame(f)) = item.kind {
                    let stop = done(&f);
                    frames.push(f);
                    if stop {
                        return;
                    }
                }
            }
        })
        .await
        .unwrap_or_else(|_| panic!("image attendue pas vue en {WAIT:?} : {frames:?}"));
        frames
    }

    fn shows(f: &v1::Frame, text: &str) -> bool {
        f.rows
            .iter()
            .flat_map(|r| &r.row)
            .flat_map(|r| &r.runs)
            .any(|r| r.text.contains(text))
    }

    fn clipboards(frames: &[v1::Frame]) -> Vec<&str> {
        frames
            .iter()
            .filter_map(|f| f.clipboard.as_deref())
            .collect()
    }

    /// OSC 52 : sans pilote, chaque client Desktop (jamais la CLI) ; avec un pilote (celui qui a
    /// tapé), lui seul ; pilote détaché, de nouveau les clients Desktop. Écran inchangé (curseur
    /// immobile) : l'image part quand même.
    #[tokio::test]
    async fn osc52_reaches_pilot_only() {
        let (terminals, _host) = bare();
        let term = add(&terminals, "t");
        let (a, mut rx_a) = test_conn(1, ClientKind::Desktop);
        let (b, mut rx_b) = test_conn(2, ClientKind::Desktop);
        let (cli, mut rx_cli) = test_conn(3, ClientKind::Cli);
        for conn in [&a, &b, &cli] {
            attach_to(&terminals, conn, "t").await;
        }
        let mut end = 0;
        let mut feed = |bytes: &[u8]| {
            end += bytes.len() as u64;
            term.feed(bytes.to_vec(), end);
        };
        feed(b"\x1b]52;c;dW4=\x07");
        for rx in [&mut rx_a, &mut rx_b] {
            let frames = frames_until(rx, |f| f.clipboard.is_some()).await;
            assert_eq!(clipboards(&frames), ["un"]);
            assert!(frames.last().unwrap().rows.is_empty(), "écran inchangé");
        }
        feed(b"x");
        let frames = frames_until(&mut rx_cli, |f| shows(f, "x")).await;
        assert!(clipboards(&frames).is_empty(), "{frames:?}");

        terminals
            .queue(&a, "t", None, Some(Op::Write(b"k".to_vec())))
            .unwrap();
        assert_eq!(terminals.get("t").unwrap().meta().pilot, Some(1));
        feed(b"\x1b]52;c;ZGV1eA==\x07y");
        let frames = frames_until(&mut rx_a, |f| shows(f, "y")).await;
        assert_eq!(clipboards(&frames), ["deux"]);
        let frames = frames_until(&mut rx_b, |f| shows(f, "y")).await;
        assert!(clipboards(&frames).is_empty(), "{frames:?}");

        // Le pilote se détache sans fermer sa connexion : retour aux clients Desktop.
        terminals.detach(&a, v1::TerminalDetach { stream_id: 1 });
        until("flux du pilote fermé", || {
            !term.meta().streams.contains_key(&1)
        })
        .await;
        assert_eq!(term.meta().pilot, Some(1));
        feed(b"\x1b]52;c;dHJvaXM=\x07z");
        let frames = frames_until(&mut rx_b, |f| shows(f, "z")).await;
        assert_eq!(clipboards(&frames), ["trois"]);
    }

    /// `terminal.allow_osc52` de `settings.json` : absent, vrai (le presse-papiers part) ; faux, un
    /// terminal créé ensuite n'écrit rien.
    #[tokio::test]
    async fn osc52_disabled_by_setting() {
        let dir = tempfile::tempdir().unwrap();
        let (mut terminals, _host) = bare();
        terminals.settings = dir.path().join("settings.json");
        let mut seen = Vec::new();
        for (id, conn_id) in [("on", 1), ("off", 2)] {
            if id == "off" {
                std::fs::write(&terminals.settings, r#"{"terminal":{"allow_osc52":false}}"#)
                    .unwrap();
            }
            let term = terminals.adopt(id, (80, 24), 0).unwrap();
            let (conn, mut rx) = test_conn(conn_id, ClientKind::Desktop);
            attach_to(&terminals, &conn, id).await;
            let bytes = b"\x1b]52;c;aGVsbG8=\x07fin";
            term.feed(bytes.to_vec(), bytes.len() as u64);
            let frames = frames_until(&mut rx, |f| shows(f, "fin")).await;
            seen.push(clipboards(&frames).join(","));
        }
        assert_eq!(seen, ["hello", ""]);
    }
}
