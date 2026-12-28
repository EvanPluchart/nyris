//! Vie du démon : publication, poignée de main authentifiée, requêtes, arrêt
//! ordonné.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nyris_protocol::v1::{
    self, ClientKind, Envelope, RejectReason, envelope::Kind, hello::Auth, request::Method,
    response,
};
use nyris_protocol::{FrameError, MAX_FRAME_LEN, PROTOCOL_VERSION, read_frame, write_frame};
use nyris_runtime::layout::{self, FLOATING, MAIN, SIDEBAR, WINDOWS};
use nyris_runtime::{Paths, PathsError, token};
use prost::Message;
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::task::JoinSet;
use tokio::time::timeout;

use crate::db;
use crate::endpoint::{self, PublishError, Stream};
use crate::projects::operations::{self, OpCtx};
use crate::projects::{
    self, Projects, activity, add, bases, clone, config, create, delete, discovery, mutate,
    orca_import, runner, scan, trust,
};
use crate::terminals::{self, Terminals};

const DAEMON_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Délai de la poignée de main complète.
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
/// Délai d'écriture pendant l'arrêt : un client qui ne lit plus ne le retient pas.
const SHUTDOWN_WRITE_TIMEOUT: Duration = Duration::from_secs(1);
/// Délai laissé aux connexions pour se fermer avant d'être interrompues.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
/// Délai de chaque `kill` des terminaux d'un espace retiré.
const KILL_TIMEOUT: Duration = Duration::from_secs(5);
/// Trames en attente d'écriture, par connexion.
const OUTBOX: usize = 64;
/// Capacités annoncées dans `HelloAck`.
const CAPABILITIES: &[&str] = &[
    "mux.v1",
    nyris_protocol::CAP_TERMINAL_SEARCH,
    nyris_protocol::CAP_TERMINAL_PROBE,
    nyris_protocol::CAP_LAYOUT_NAMED,
    nyris_protocol::CAP_PROJECT,
    nyris_protocol::CAP_LAYOUT_WORKSPACE,
    nyris_protocol::CAP_WORKTREE,
    nyris_protocol::CAP_LAYOUT_TABS,
    nyris_protocol::CAP_SETUP_TRUST_ONLY,
    nyris_protocol::CAP_GIT,
    nyris_protocol::CAP_FORGE,
    nyris_protocol::CAP_UPKEEP,
    nyris_protocol::CAP_AGENT,
];

#[derive(Debug, thiserror::Error)]
pub enum DaemonError {
    #[error("daemon déjà lancé")]
    AlreadyRunning,
    #[error(transparent)]
    Paths(#[from] PathsError),
    #[error("publication du point d'accès : {0}")]
    Publish(PublishError),
    #[error("jeton local {} : {source}", path.display())]
    Token { path: PathBuf, source: io::Error },
    #[error("base {} : {source}", path.display())]
    Db {
        path: PathBuf,
        source: rusqlite::Error,
    },
}

/// Étapes de l'arrêt, vues par les connexions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Running,
    /// `ShuttingDown` à envoyer aux clients.
    ShuttingDown,
    /// Écoute fermée, verrou rendu : les connexions peuvent se fermer.
    Closed,
}

/// Demande d'arrêt. `run` répond, une fois l'écoute arrêtée, par l'émetteur à
/// déclencher quand le `Ok` est parti.
type ShutdownRequest = oneshot::Sender<oneshot::Sender<()>>;

struct State {
    token: [u8; 32],
    host_id: String,
    started_at_ms: i64,
    /// Connexion au pty-host établie, tenue par les terminaux.
    pty_host_alive: watch::Receiver<bool>,
    terminals: Arc<Terminals>,
    projects: Arc<Projects>,
    /// Agents (J6a) : catalogue, détection.
    agents: Arc<crate::agents::Agents>,
    /// Base : disposition ici, terminaux connus par `Terminals`, projets par `Projects`.
    db: Arc<Mutex<db::Db>>,
    shutdown: mpsc::Sender<ShutdownRequest>,
    writes: WriteGate,
    /// Identifiant de la prochaine connexion acceptée.
    next_conn_id: AtomicU64,
}

/// Publie le point d'accès, sert les clients jusqu'à un `Shutdown`, puis
/// s'arrête dans l'ordre (R6). Le socket n'est jamais supprimé, et le
/// pty-host n'est jamais arrêté : le démon suivant s'y rattache.
pub async fn run(paths: Paths, pty_host_bin: PathBuf) -> Result<(), DaemonError> {
    run_with(paths, pty_host_bin, |_| {}).await
}

/// `run`, avec `hold` passé avant la restauration des terminaux (tests).
pub(crate) async fn run_with(
    paths: Paths,
    pty_host_bin: PathBuf,
    hold: impl FnOnce(&Terminals) + Send + 'static,
) -> Result<(), DaemonError> {
    let endpoint = paths.endpoint()?;
    let lock = match endpoint::lock(&paths.lock_path()) {
        Ok(lock) => lock,
        Err(PublishError::AlreadyRunning) => return Err(DaemonError::AlreadyRunning),
        Err(e) => return Err(DaemonError::Publish(e)),
    };
    // Verrou en main, jeton avant socket : seul ce démon remplace le jeton, et
    // un client qui se connecte dès la publication ne lit jamais l'ancien.
    let path = paths.token_path();
    let token = token::create(&path).map_err(|source| DaemonError::Token { path, source })?;
    let mut listener = endpoint::publish_locked(&endpoint, lock)
        .await
        .map_err(DaemonError::Publish)?;
    let db = db::open(&paths.db_path).map_err(|source| DaemonError::Db {
        path: paths.db_path.clone(),
        source,
    })?;
    let host_id = db.host_id();
    // Sorties des git réseau d'un démon précédent.
    crate::projects::git::init_net_dir(&paths.data_dir);
    // Sorties de `gh` / `glab` d'un démon précédent (données de dépôts privés).
    crate::forge::exec::init(&paths.data_dir);
    // Quarantaines d'aperçus de fusion d'un démon précédent (sous le dossier posé juste avant).
    crate::scm::graph::preview::clear_orphans();
    if let Err(e) = db.setups_settle_exited() {
        tracing::error!(error = %e, "base : setups finis avant l'arrêt");
    }
    // Liens d'Orca gardés dans `extra_json` (J3), recopiés une seule fois (J5d).
    if let Err(e) = crate::projects::orca_import::copy_orca_links(&db) {
        tracing::error!(error = %e, "base : recopie des liens d'Orca");
    }
    let db = Arc::new(Mutex::new(db));
    // En arrière-plan : ni le démarrage ni `GetStatus` n'attendent le pty-host. Les terminaux connus
    // sont restaurés (point de reprise et journal) avant la connexion au pty-host.
    let (alive, pty_host_alive) = watch::channel(false);
    let (terminals, supervisor) =
        terminals::start(paths.clone(), pty_host_bin, alive, db.clone(), hold);
    let projects = Projects::new(db.clone(), terminals.event_sender());
    // Lue une fois : toute requête J5 la vérifie.
    projects.scm.git_version();
    // Veille git (relecture de tout au lancement) et activité des espaces, jusqu'à l'étape 4.
    let watch = discovery::spawn_watch(projects.clone());
    // Statut git vivant : cadence, veille des arbres, récupération périodique.
    let git_status = crate::scm::watch::spawn(
        projects.clone(),
        terminals.clone(),
        terminals.settings_path().to_path_buf(),
    );
    // Hébergeur de chaque projet (`Project.forge`), en arrière-plan sans sonde ni `ssh`.
    let forge_detect = crate::forge::spawn(projects.clone(), terminals.clone());
    // Historiques du shell des espaces oubliés ou disparus depuis 30 jours : au démarrage, puis toutes
    // les 24 h, hors du runtime.
    let history = {
        let (db, root) = (db.clone(), paths.data_dir.join(terminals::history::DIR));
        tokio::spawn(async move {
            let mut every = tokio::time::interval(terminals::history::PRUNE_EVERY);
            loop {
                every.tick().await;
                let (db, root) = (db.clone(), root.clone());
                let _ = tokio::task::spawn_blocking(move || {
                    // Base verrouillée le temps de la lecture seulement, pas des effacements.
                    let rows = lock_db(&db).workspaces();
                    match rows {
                        Ok(rows) => terminals::history::prune(&root, &rows, crate::db::now_ms()),
                        Err(e) => tracing::warn!(error = %e, "history cleanup skipped: database unreadable"),
                    }
                })
                .await;
            }
        })
    };
    // Ports à l'écoute par espace (J5e).
    let ports = tokio::spawn(crate::upkeep::ports::run(
        projects.clone(),
        terminals.local_url(),
        crate::upkeep::ports::scan::scan,
    ));
    let activity = {
        let terminals = terminals.clone();
        tokio::spawn(activity::run(
            projects.clone(),
            terminals.events(),
            terminals.activity(),
            move |t| terminals.workspace_of(t),
        ))
    };
    let started_at_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    let (shutdown, mut shutdown_requests) = mpsc::channel(1);
    // Barrière d'écriture, partagée avec les agents (fins de session venues des terminaux).
    let writes = WriteGate::default();
    let agents = crate::agents::Agents::new(
        terminals.clone(),
        db.clone(),
        &paths.data_dir,
        // Tests en processus : jamais les dossiers d'agents du vrai `HOME`, même hors de cargo.
        if cfg!(test) {
            crate::agents::AgentHomes::default()
        } else {
            crate::agents::AgentHomes::from_env()
        },
        writes.clone(),
    );
    // Script du `statusLine` de Claude, réécrit à chaque démarrage (J6b).
    if let Err(e) = crate::agents::claude::write_script(&paths.data_dir) {
        tracing::warn!(error = %e, "script du statusLine de Claude non écrit");
    }
    // Dossier d'attente des hooks : vidé maintenant, puis toutes les 5 s tant qu'il n'est pas vide.
    let spool = tokio::spawn(agents.clone().spool_loop());
    // États des agents : repères des terminaux, titres, phases du shell ; `AgentChanged` regroupé.
    let agent_states = tokio::spawn(agents.clone().run());
    let state = Arc::new(State {
        token,
        host_id,
        started_at_ms,
        pty_host_alive,
        terminals,
        projects,
        agents,
        db: db.clone(),
        shutdown,
        writes,
        next_conn_id: AtomicU64::new(1),
    });
    // Intégrations des agents vérifiées au démarrage (J6b), hors du runtime, sous la barrière.
    let integrations = tokio::spawn(verify_integrations(state.clone()));
    let ctx = state.op_ctx();
    let setups = runner::watch_setups(ctx.clone());
    let forge_poll = crate::forge::cadence::spawn(
        state.projects.clone(),
        state.terminals.clone(),
        state.writes.clone(),
    );
    // Espace disque (J5e) : passage quotidien, au démarrage puis toutes les 24 h.
    let space = tokio::spawn(crate::upkeep::space::run(ctx.clone()));
    // Nettoyage (J5e) : 2 min après le démarrage, puis toutes les heures ; ne supprime jamais rien.
    let cleanup = tokio::spawn(crate::upkeep::cleanup::plan::scheduled(ctx.clone()));
    let (phase, phase_rx) = watch::channel(Phase::Running);
    tracing::info!(pid = std::process::id(), ?endpoint, "démon prêt");

    let mut connections = JoinSet::new();
    let request = loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok(stream) => {
                    connections.spawn(connection(stream, state.clone(), phase_rx.clone()));
                }
                Err(e) => {
                    tracing::warn!(error = %e, "accept a échoué");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            },
            Some(request) = shutdown_requests.recv() => break request,
            Some(done) = connections.join_next(), if !connections.is_empty() => {
                if let Err(e) = done {
                    tracing::error!(error = %e, "tâche de connexion interrompue");
                }
            }
        }
    };

    // 1. Plus d'`accept`. Les demandes d'arrêt suivantes échouent aussitôt.
    drop(shutdown_requests);
    tracing::info!("arrêt demandé");
    // 2. `Ok` au demandeur.
    let (sent, ok_sent) = oneshot::channel();
    if request.send(sent).is_ok() {
        let _ = ok_sent.await;
    }
    // 3. `ShuttingDown` aux autres connexions.
    phase.send_replace(Phase::ShuttingDown);
    // 4. Opérations de worktrees annulées et nettoyées d'abord : leur nettoyage écrit en base, sous
    // la barrière. Puis mutations des projets (imports d'Orca compris) refusées désormais, celles en
    // cours attendues :
    // aucune n'écrit après l'étape 6. Restauration finie (elle écrit en base et sous `terminals_dir()`, et ne s'interrompt pas) :
    // pas de second démon sur ses fichiers avant. Puis connexion au pty-host fermée ; lui et ses PTY
    // continuent.
    // Veille, activité et suivi des setups aussi, avant de lâcher la base.
    operations::shutdown(&ctx).await;
    // Rejeu du dossier d'attente des hooks arrêté avant la barrière : il écrit en base (jetons, lignes).
    for task in [spool, agent_states] {
        task.abort();
        let _ = task.await;
    }
    state.writes.close().await;
    operations::abandon_launches(&ctx).await;
    state.terminals.wait_restored().await;
    for task in [
        supervisor,
        watch,
        git_status,
        forge_detect,
        forge_poll,
        history,
        activity,
        setups,
        ports,
        space,
        cleanup,
        integrations,
    ] {
        task.abort();
        let _ = task.await;
    }
    // 5. Base.
    drop(db);
    // 6. Écoute fermée et verrou de vie rendu ; le socket reste en place.
    drop(listener);
    // 7. Connexions restantes.
    phase.send_replace(Phase::Closed);
    let drained = timeout(CLOSE_TIMEOUT, async {
        while connections.join_next().await.is_some() {}
    })
    .await;
    if drained.is_err() {
        connections.shutdown().await;
    }
    tracing::info!("démon arrêté");
    Ok(())
}

/// Une connexion : poignée de main, puis requêtes. Une erreur de trame ne
/// ferme que cette connexion.
async fn connection(
    mut stream: Box<dyn Stream>,
    state: Arc<State>,
    mut phase: watch::Receiver<Phase>,
) {
    let accepted = tokio::select! {
        // R14 : le délai couvre toute la poignée de main ; s'il expire, la
        // connexion est fermée, la lecture abandonnée ne reprend jamais.
        handshake = timeout(HELLO_TIMEOUT, handshake(&mut stream, &state)) => match handshake {
            Ok(Ok(accepted)) => accepted,
            Ok(Err(e)) => {
                tracing::warn!(error = %e, "poignée de main : trame invalide");
                None
            }
            Err(_) => {
                tracing::debug!("pas de Hello dans le délai");
                None
            }
        },
        () = closed(&mut phase) => None,
    };
    if let Some((kind, caps)) = accepted {
        serve(stream, state, phase, kind, caps).await;
    }
}

/// Capacités annoncées par le client dans `Hello` : elles règlent les événements qu'il reçoit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ClientCaps {
    pub(crate) layout_named: bool,
    pub(crate) layout_workspace: bool,
    pub(crate) project: bool,
    pub(crate) worktree: bool,
    pub(crate) layout_tabs: bool,
    pub(crate) git: bool,
    pub(crate) forge: bool,
    pub(crate) upkeep: bool,
    pub(crate) agent: bool,
}

impl ClientCaps {
    fn from_hello(capabilities: &[String]) -> ClientCaps {
        let has = |cap: &str| capabilities.iter().any(|c| c == cap);
        ClientCaps {
            layout_named: has(nyris_protocol::CAP_LAYOUT_NAMED),
            layout_workspace: has(nyris_protocol::CAP_LAYOUT_WORKSPACE),
            project: has(nyris_protocol::CAP_PROJECT),
            worktree: has(nyris_protocol::CAP_WORKTREE),
            layout_tabs: has(nyris_protocol::CAP_LAYOUT_TABS),
            git: has(nyris_protocol::CAP_GIT),
            forge: has(nyris_protocol::CAP_FORGE),
            upkeep: has(nyris_protocol::CAP_UPKEEP),
            agent: has(nyris_protocol::CAP_AGENT),
        }
    }

    /// Version de document que ce client sait écrire : 2 avec `layout.tabs.v1`, sinon 1.
    pub(crate) fn layout_level(&self) -> u32 {
        if self.layout_tabs { 2 } else { 1 }
    }

    /// `event` part vers ce client : il ne reçoit que ce qu'il sait lire. Un client sans
    /// `layout.named.v1` prendrait une autre disposition pour la principale ; un document d'une version
    /// au-delà de son niveau, il le lirait illisible et l'effacerait.
    pub(crate) fn forwards(&self, event: &v1::Event) -> bool {
        match &event.kind {
            Some(v1::event::Kind::ProjectsChanged(_)) => self.project,
            Some(v1::event::Kind::OperationProgress(_) | v1::event::Kind::OperationDone(_)) => {
                self.worktree
            }
            // PR et vérifications (J5d) : aux seuls clients `forge.v1`.
            Some(v1::event::Kind::GitChanged(c))
                if c.kinds.iter().any(|k| k == "review" || k == "checks") =>
            {
                self.forge
            }
            Some(v1::event::Kind::GitChanged(_)) => self.git,
            Some(v1::event::Kind::UpkeepChanged(_)) => self.upkeep,
            Some(
                v1::event::Kind::AgentChanged(_) | v1::event::Kind::AgentIntegrationsChanged(_),
            ) => self.agent,
            Some(v1::event::Kind::LayoutChanged(l)) => {
                // ponytail: une lecture JSON par événement et par connexion, à mettre en cache par
                // version si les dispositions grossissent.
                if layout::doc_version(&l.tree_json) > self.layout_level() {
                    false
                } else if l.name == WINDOWS {
                    self.layout_tabs
                } else if l.name == SIDEBAR || layout::layout_workspace_id(&l.name).is_some() {
                    self.layout_workspace
                } else {
                    l.name == MAIN || self.layout_named
                }
            }
            _ => true,
        }
    }
}

/// Genre et capacités du client s'il est accepté ; sinon la connexion se ferme.
async fn handshake(
    stream: &mut Box<dyn Stream>,
    state: &State,
) -> Result<Option<(ClientKind, ClientCaps)>, FrameError> {
    let hello = match read_frame::<_, Envelope>(stream).await? {
        Some(Envelope {
            kind: Some(Kind::Hello(hello)),
        }) => hello,
        // EOF immédiat : une sonde (sous Windows, elle prend une instance du tube).
        None => return Ok(None),
        Some(_) => {
            tracing::debug!("première trame autre que Hello");
            return Ok(None);
        }
    };
    let rejected = if hello.protocol_version != PROTOCOL_VERSION {
        Some(RejectReason::UnsupportedVersion)
    } else {
        match &hello.auth {
            Some(Auth::LocalToken(got)) if token::matches(&state.token, got) => None,
            Some(Auth::DeviceProof(_)) => Some(RejectReason::UnsupportedAuth),
            _ => Some(RejectReason::BadToken),
        }
    };
    let reply = match rejected {
        None => Kind::HelloAck(v1::HelloAck {
            protocol_version: PROTOCOL_VERSION,
            daemon_version: DAEMON_VERSION.into(),
            host_id: state.host_id.clone(),
            capabilities: CAPABILITIES.iter().map(|&c| c.into()).collect(),
        }),
        Some(reason) => {
            tracing::info!(?reason, version = hello.protocol_version, "client refusé");
            Kind::HelloRejected(v1::HelloRejected {
                reason: reason as i32,
                daemon_protocol_version: PROTOCOL_VERSION,
            })
        }
    };
    write_frame(stream, &Envelope { kind: Some(reply) }).await?;
    Ok(rejected.is_none().then(|| {
        let kind = ClientKind::try_from(hello.client_kind).unwrap_or(ClientKind::Unspecified);
        (kind, ClientCaps::from_hello(&hello.capabilities))
    }))
}

/// Accès d'une connexion pour lui pousser réponses, événements et flux : tout
/// passe par la tâche écrivain, dans l'ordre d'envoi.
#[derive(Clone)]
pub(crate) struct ConnHandle {
    pub(crate) tx: mpsc::Sender<Envelope>,
    pub(crate) id: u64,
    pub(crate) kind: ClientKind,
    /// Capacités annoncées dans `Hello` : `dispatch` y lit le niveau de disposition du client.
    pub(crate) caps: ClientCaps,
}

/// Un client accepté : une lectrice (ici), une tâche par requête, un écrivain
/// alimenté par un canal unique. Jusqu'au départ du client ou l'arrêt du démon.
async fn serve(
    stream: Box<dyn Stream>,
    state: Arc<State>,
    mut phase: watch::Receiver<Phase>,
    kind: ClientKind,
    caps: ClientCaps,
) {
    let (mut reader, writer) = tokio::io::split(stream);
    let (tx, rx) = mpsc::channel(OUTBOX);
    let conn = ConnHandle {
        tx,
        id: state.next_conn_id.fetch_add(1, Ordering::Relaxed),
        kind,
        caps,
    };
    tokio::spawn(push_pty_host_state(
        conn.clone(),
        state.pty_host_alive.clone(),
    ));
    // Une app (pas un hook, qui se connecte en CLI) : agents redétectés si la détection a plus de 5 min.
    if kind == ClientKind::Desktop {
        state.agents.on_app_connected();
    }
    tokio::spawn(push_events(
        conn.clone(),
        state.terminals.events(),
        state.terminals.clone(),
        caps,
        state.projects.clone(),
    ));
    let conn_id = conn.id;
    let terminals = state.terminals.clone();
    let projects = state.projects.clone();
    let (read_done, read_done_rx) = oneshot::channel::<()>();
    let read = async move {
        // Lâchées à la sortie : les requêtes en cours sont interrompues.
        let mut requests = JoinSet::new();
        let notify = loop {
            let frame = tokio::select! {
                biased;
                // R14 : la lecture en cours est abandonnée, on ne relit plus.
                _ = phase.wait_for(|p| *p != Phase::Running) => break true,
                frame = read_frame::<_, Envelope>(&mut reader) => frame,
            };
            while requests.try_join_next().is_some() {}
            let request = match frame {
                Ok(Some(Envelope {
                    kind: Some(Kind::Request(request)),
                })) => request,
                Ok(None) => break false,
                Ok(Some(_)) => {
                    tracing::warn!(conn = conn.id, "trame inattendue, connexion fermée");
                    break false;
                }
                Err(e) => {
                    tracing::warn!(conn = conn.id, error = %e, "trame invalide, connexion fermée");
                    break false;
                }
            };
            if let Some(Method::Shutdown(_)) = request.method {
                // Ni `ShuttingDown` ni autre requête pour le demandeur : `Ok`, puis EOF.
                shutdown(&conn, &state, request.id).await;
                closed(&mut phase).await;
                break false;
            }
            // Place de la réponse prise avant de lancer la requête : au plus
            // `OUTBOX` requêtes en vol, et un client qui ne lit plus cesse
            // d'être lu (contre-pression). Écrivain parti : fin de la lecture.
            let permit = tokio::select! {
                biased;
                _ = phase.wait_for(|p| *p != Phase::Running) => break true,
                permit = conn.tx.clone().reserve_owned() => match permit {
                    Ok(permit) => permit,
                    Err(_) => break false,
                },
            };
            // Frappe et taille partent dans l'ordre des requêtes de la connexion.
            match request.method {
                Some(Method::TerminalInput(input)) => {
                    state.terminals.input(&conn, request.id, input, permit);
                }
                Some(Method::TerminalResize(resize)) => {
                    state.terminals.resize(&conn, request.id, resize, permit);
                }
                _ => {
                    requests.spawn(handle(request, state.clone(), conn.clone(), permit));
                }
            }
        };
        if notify {
            let event = Envelope {
                kind: Some(Kind::Event(v1::Event {
                    kind: Some(v1::event::Kind::ShuttingDown(v1::ShuttingDown {})),
                })),
            };
            let _ = timeout(SHUTDOWN_WRITE_TIMEOUT, conn.tx.send(event)).await;
            // EOF seulement une fois l'écoute fermée et le verrou rendu (R6).
            closed(&mut phase).await;
        }
        drop(read_done);
    };
    tokio::join!(read, write_loop(writer, rx, read_done_rx));
    terminals.disconnected(conn_id);
    projects.disconnected(conn_id);
}

/// Relaie au client les événements des terminaux, jusqu'à la fermeture de la connexion. N'attend
/// que la file de cette connexion ; un client trop lent perd des événements (`Lagged`), sauf les
/// sorties : renvoyées alors pour chaque terminal sorti encore connu (le client les reçoit au plus
/// deux fois, sans effet la seconde), puis, à un client `project.v1`, `ProjectsChanged` à la révision
/// courante : une rafale d'événements de terminaux ne laisse jamais sa barre périmée. Seuls partent
/// les événements que le client sait lire (`ClientCaps::forwards`).
pub(crate) async fn push_events(
    conn: ConnHandle,
    mut events: broadcast::Receiver<v1::Event>,
    terminals: Arc<Terminals>,
    caps: ClientCaps,
    projects: Arc<Projects>,
) {
    loop {
        let event = tokio::select! {
            event = events.recv() => event,
            () = conn.tx.closed() => return,
        };
        let event = match event {
            Ok(event) => event,
            Err(broadcast::error::RecvError::Lagged(n)) => {
                tracing::warn!(conn = conn.id, n, "événements de terminal perdus");
                let changed = caps.project.then(|| v1::Event {
                    kind: Some(v1::event::Kind::ProjectsChanged(v1::ProjectsChanged {
                        revision: projects.revision(),
                    })),
                });
                for event in terminals.exits().into_iter().chain(changed) {
                    let envelope = Envelope {
                        kind: Some(Kind::Event(event)),
                    };
                    if conn.tx.send(envelope).await.is_err() {
                        return;
                    }
                }
                continue;
            }
            Err(broadcast::error::RecvError::Closed) => return,
        };
        if !caps.forwards(&event) {
            continue;
        }
        let envelope = Envelope {
            kind: Some(Kind::Event(event)),
        };
        if conn.tx.send(envelope).await.is_err() {
            return;
        }
    }
}

/// Pousse `PtyHostState` au client : l'état courant juste après `HelloAck`,
/// puis chaque changement, jusqu'à la fermeture de la connexion.
async fn push_pty_host_state(conn: ConnHandle, mut alive: watch::Receiver<bool>) {
    loop {
        let state = v1::PtyHostState {
            alive: *alive.borrow_and_update(),
        };
        let event = Envelope {
            kind: Some(Kind::Event(v1::Event {
                kind: Some(v1::event::Kind::PtyHostState(state)),
            })),
        };
        if conn.tx.send(event).await.is_err() {
            return;
        }
        tokio::select! {
            changed = alive.changed() => if changed.is_err() { return },
            () = conn.tx.closed() => return,
        }
    }
}

/// Écrit les trames de la connexion. Une fois la lectrice partie, envoie ce
/// qui reste en file (en `SHUTDOWN_WRITE_TIMEOUT` au plus) puis ferme.
async fn write_loop<W>(
    mut w: W,
    mut rx: mpsc::Receiver<Envelope>,
    mut read_done: oneshot::Receiver<()>,
) where
    W: tokio::io::AsyncWrite + Unpin,
{
    loop {
        // L'écriture se fait hors du `select!` : jamais abandonnée en pleine trame.
        let envelope = tokio::select! {
            _ = &mut read_done => break,
            envelope = rx.recv() => envelope,
        };
        let Some(envelope) = envelope else { return };
        let Some(envelope) = fit(envelope) else {
            continue;
        };
        if let Err(e) = write_frame(&mut w, &envelope).await {
            tracing::debug!(error = %e, "trame non remise, connexion fermée");
            return;
        }
    }
    // Plus d'envoi accepté : les détenteurs d'un `ConnHandle` le voient fermé.
    rx.close();
    let _ = timeout(SHUTDOWN_WRITE_TIMEOUT, async {
        while let Some(envelope) = rx.recv().await {
            let Some(envelope) = fit(envelope) else {
                continue;
            };
            if write_frame(&mut w, &envelope).await.is_err() {
                return;
            }
        }
    })
    .await;
}

/// Une trame trop grosse ne coupe jamais la connexion : une réponse devient une erreur, le reste
/// est jeté (un flux voit alors un trou de séquence, et son client se réattache).
fn fit(envelope: Envelope) -> Option<Envelope> {
    if envelope.encoded_len() <= MAX_FRAME_LEN {
        return Some(envelope);
    }
    tracing::warn!(
        len = envelope.encoded_len(),
        "trame trop grosse, non envoyée"
    );
    match envelope.kind {
        Some(Kind::Response(r)) => Some(response(
            r.id,
            response::Result::Error(v1::Error {
                code: "too_large".into(),
                message: "réponse trop grosse".into(),
            }),
        )),
        _ => None,
    }
}

fn lock_db(db: &Mutex<db::Db>) -> std::sync::MutexGuard<'_, db::Db> {
    // Aucune section critique ne panique ; un poison ne laisse rien d'incohérent.
    db.lock().unwrap_or_else(|e| e.into_inner())
}

/// Nom canonique d'une disposition : vide (ancien client) = `main` ; `main`, `floating`, `ui.sidebar`,
/// `ui.windows`, et `ws:<id>` si l'espace `id` existe (disparu compris), sinon `unknown_workspace`.
/// Un autre nom est refusé (`invalid_name`) au lieu d'ajouter une ligne.
fn layout_name(name: String, db: &db::Db) -> Result<String, v1::Error> {
    if let Some(id) = layout::layout_workspace_id(&name) {
        return match db.workspace(id) {
            Ok(Some(_)) => Ok(name),
            Ok(None) => Err(projects::err(
                "unknown_workspace",
                format!("unknown workspace: {id}"),
            )),
            Err(e) => Err(db_error(e)),
        };
    }
    match name.as_str() {
        "" => Ok(MAIN.into()),
        MAIN | FLOATING | SIDEBAR | WINDOWS => Ok(name),
        _ => Err(projects::err(
            "invalid_name",
            format!("disposition inconnue : {name}"),
        )),
    }
}

fn db_error(e: rusqlite::Error) -> v1::Error {
    v1::Error {
        code: "db".into(),
        message: e.to_string(),
    }
}

/// Une requête, traitée dans sa propre tâche. Une mutation des projets passe par la barrière
/// d'écriture (`WriteGate::run`).
async fn handle(
    request: v1::Request,
    state: Arc<State>,
    conn: ConnHandle,
    permit: mpsc::OwnedPermit<Envelope>,
) {
    let result = if mutates(request.method.as_ref()) {
        let body = dispatch(request.method, state.clone(), conn);
        state
            .writes
            .run(body)
            .await
            .unwrap_or_else(response::Result::Error)
    } else {
        dispatch(request.method, state, conn).await
    };
    permit.send(response(request.id, result));
}

/// Requête qui écrit la base ou le disque (projets, groupes, espaces, import d'Orca, git, création de PR).
/// Jamais `ReviewAction` : il attend `gh` jusqu'à 30 s, hors de la barrière.
fn mutates(method: Option<&Method>) -> bool {
    matches!(
        method,
        Some(
            Method::ProjectAdd(_)
                | Method::ProjectCreate(_)
                | Method::ProjectRemove(_)
                | Method::ProjectUpdate(_)
                | Method::ProjectRefresh(_)
                | Method::GroupUpdate(_)
                | Method::GroupRemove(_)
                | Method::WorkspaceUpdate(_)
                | Method::WorkspaceForget(_)
                | Method::WorkspaceActivate(_)
                | Method::ImportOrca(_)
                | Method::WorkspaceCreate(_)
                | Method::WorkspaceDelete(_)
                | Method::BranchDelete(_)
                | Method::ProjectSettingsSet(_)
                | Method::HookTrust(_)
                | Method::SetupRun(_)
                | Method::RankUpdate(_)
                | Method::GitStage(_)
                | Method::GitDiscard(_)
                | Method::GitCommit(_)
                | Method::GitRemoteOp(_)
                | Method::GitRefOp(_)
                | Method::GitUndo(_)
                | Method::ReviewCreate(_)
                | Method::ReviewNoteSet(_)
                | Method::GitConflictResolve(_)
                | Method::PortKill(_)
                | Method::SpaceScan(_)
                | Method::CleanupPolicySet(_)
                | Method::AgentHookEvent(_)
                | Method::AgentIntegrationSet(_)
                | Method::AgentLaunchNow(_)
                | Method::AgentResume(_)
                | Method::AgentBannerDismiss(_)
        )
    )
}

/// Résultat de la requête `method`.
async fn dispatch(method: Option<Method>, state: Arc<State>, conn: ConnHandle) -> response::Result {
    use response::Result::{Error, Ok as Done};
    let terminals = &state.terminals;
    let ok = |r: Result<(), v1::Error>| r.map_or_else(Error, |()| Done(v1::Empty {}));
    let op = |r: Result<response::Result, v1::Error>| r.unwrap_or_else(Error);
    // Après la restauration, comme les requêtes de terminaux qui l'attendent dans `terminals`.
    if let Some(
        Method::LayoutGet(_)
        | Method::LayoutSet(_)
        | Method::TerminalRelaunch(_)
        | Method::ProjectList(_)
        | Method::ProjectRemove(_)
        | Method::GroupRemove(_)
        | Method::WorkspaceForget(_)
        // Un hook d'un terminal pas encore restauré serait refusé : il attend (la CLI met l'événement au
        // dossier d'attente passé 300 ms).
        | Method::AgentHookEvent(_),
    ) = method
    {
        terminals.wait_restored().await;
    }
    match method {
        Some(Method::GetStatus(_)) => response::Result::Status(status(&state)),
        // Terminal d'agent (J6b) : shell, puis la commande de l'agent à la première invite.
        Some(Method::TerminalCreate(create)) if create.agent.is_some() => state
            .agents
            .launch_terminal(create, None)
            .await
            .map_or_else(Error, |terminal_id| {
                response::Result::TerminalCreated(v1::TerminalCreated { terminal_id })
            }),
        Some(Method::TerminalCreate(create)) => terminals
            .create(create)
            .await
            .map_or_else(Error, |terminal_id| {
                response::Result::TerminalCreated(v1::TerminalCreated { terminal_id })
            }),
        Some(Method::TerminalList(_)) => {
            let mut items = terminals.list().await;
            for t in &mut items {
                t.agent = state.agents.state_of(&t.terminal_id);
                t.banner = state.agents.banner_of(&t.terminal_id);
                t.pending_launch = state.agents.pending_launch(&t.terminal_id);
            }
            response::Result::Terminals(v1::Terminals { items })
        }
        Some(Method::TerminalAttach(attach)) => terminals
            .attach(&conn, attach)
            .await
            .map_or_else(Error, |stream_id| {
                response::Result::TerminalAttached(v1::TerminalAttached { stream_id })
            }),
        Some(Method::TerminalScrollback(scrollback)) => terminals
            .scrollback(scrollback)
            .await
            .map_or_else(Error, response::Result::Rows),
        Some(Method::TerminalSearch(search)) => terminals
            .search(search)
            .await
            .map_or_else(Error, response::Result::SearchResult),
        Some(Method::TerminalProbe(probe)) => terminals
            .probe_full(&probe.terminal_id)
            .await
            .map_or_else(Error, |(state, command)| {
                response::Result::Probe(v1::Probe {
                    state: state.into(),
                    command,
                })
            }),
        // Fermé par un client : la session de son agent est close (J6b) ; une mort du PTY sans `kill`
        // (SIGTERM, redémarrage) la laisse reprenable.
        Some(Method::TerminalKill(kill)) => {
            let id = kill.terminal_id.clone();
            let killed = terminals.kill(kill).await;
            if killed.is_ok() {
                state.agents.terminal_closed(&id).await;
            }
            ok(killed)
        }
        Some(Method::TerminalSetClientInfo(info)) => {
            terminals.set_client_info(&conn, info);
            Done(v1::Empty {})
        }
        Some(Method::TerminalDetach(detach)) => {
            terminals.detach(&conn, detach);
            Done(v1::Empty {})
        }
        Some(Method::LayoutGet(get)) => {
            let db = lock_db(&state.db);
            match layout_name(get.name, &db) {
                Err(e) => Error(e),
                Ok(name) => match db.layout_get(&name) {
                    Ok((tree_json, version)) => response::Result::Layout(v1::Layout {
                        tree_json,
                        version,
                        name,
                    }),
                    Err(e) => Error(db_error(e)),
                },
            }
        }
        Some(Method::LayoutSet(set)) => {
            // Verrou gardé jusqu'à la diffusion : nom, version et niveau vérifiés et écrits d'un tenant, et
            // les `LayoutChanged` partent dans l'ordre des écritures.
            let db = lock_db(&state.db);
            let conflict = || {
                Error(v1::Error {
                    code: "conflict".into(),
                    message: "disposition modifiée entre-temps".into(),
                })
            };
            let name = match layout_name(set.name, &db) {
                Ok(name) => name,
                Err(e) => return Error(e),
            };
            let (stored, current) = match db.layout_get(&name) {
                Ok(row) => row,
                Err(e) => return Error(db_error(e)),
            };
            // `conflict` d'abord : un vieux client relit une fois, puis s'arrête sur `layout_too_new`.
            if set.expected_version.is_some_and(|e| e != current) {
                return conflict();
            }
            if layout::doc_version(&stored) > conn.caps.layout_level() {
                return Error(v1::Error {
                    code: "layout_too_new".into(),
                    message: "disposition d'une version plus récente : mettez Nyris à jour".into(),
                });
            }
            match db.layout_set(&name, &set.tree_json, Some(current)) {
                Ok(Ok(version)) => {
                    let changed = v1::LayoutChanged {
                        tree_json: set.tree_json,
                        version,
                        name: name.clone(),
                    };
                    terminals.publish(v1::event::Kind::LayoutChanged(changed));
                    // Arbre déjà connu de l'écrivain : la version seule.
                    response::Result::Layout(v1::Layout {
                        tree_json: String::new(),
                        version,
                        name,
                    })
                }
                Ok(Err(_)) => conflict(),
                Err(e) => Error(db_error(e)),
            }
        }
        Some(Method::TerminalRelaunch(r)) => ok(terminals.relaunch(&r.terminal_id)),
        Some(Method::TerminalClear(c)) => ok(terminals.clear(&c.terminal_id)),
        Some(Method::TerminalReset(r)) => ok(terminals.reset(&r.terminal_id)),
        Some(Method::TerminalLastOutput(r)) => terminals
            .last_output(&r.terminal_id)
            .map_or_else(Error, response::Result::LastOutput),
        Some(Method::ProjectList(_)) => state
            .projects
            .snapshot(&terminals.live_by_workspace())
            .map_or_else(|e| Error(db_error(e)), response::Result::ProjectSnapshot),
        Some(Method::ProjectAdd(a)) => add::add(&state.projects, Path::new(&a.path), a.as_folder)
            .await
            .map_or_else(Error, response::Result::Created),
        Some(Method::ProjectCreate(c)) => {
            add::create(&state.projects, Path::new(&c.parent), &c.name, &c.kind)
                .await
                .map_or_else(Error, response::Result::Created)
        }
        Some(Method::ProjectRemove(r)) => {
            let removed = add::remove(&state.projects, &r.project_id);
            ok(close_workspaces(terminals, removed).await)
        }
        Some(Method::ProjectUpdate(u)) => ok(mutate::project_update(&state.projects, u)),
        Some(Method::GroupUpdate(u)) => {
            mutate::group_update(&state.projects, u).map_or_else(Error, response::Result::Created)
        }
        Some(Method::GroupRemove(r)) => {
            let removed = mutate::group_remove(&state.projects, &r.group_id);
            ok(close_workspaces(terminals, removed).await)
        }
        Some(Method::WorkspaceUpdate(u)) => ok(mutate::workspace_update(&state.projects, u)),
        Some(Method::WorkspaceForget(f)) => {
            let removed = mutate::workspace_forget(&state.projects, &f.workspace_id)
                .map(|()| vec![f.workspace_id]);
            ok(close_workspaces(terminals, removed).await)
        }
        Some(Method::WorkspaceActivate(a)) => {
            let done = state
                .projects
                .activate(conn.id, &a.workspace_id, || !conn.tx.is_closed());
            // Première ouverture d'un projet `pre-trust` : confiance de Codex, dans sa propre tâche.
            if done.is_ok() && !a.workspace_id.is_empty() {
                create::trust_on_open(&state.op_ctx(), &a.workspace_id);
            }
            ok(done)
        }
        Some(Method::ProjectRefresh(r)) => ok(refresh(&state.projects, &r.project_id).await),
        Some(Method::ImportOrca(req)) => import_orca(&state, req)
            .await
            .map_or_else(Error, response::Result::OrcaImportReport),
        Some(Method::OperationCancel(c)) => ok(operations::cancel(&state.projects, &c.op_id)),
        // Depuis une PR ou un ticket (T11) : l'hébergeur n'est lu que dans la tâche de l'opération.
        Some(Method::WorkspaceCreate(r)) => op(create::start(&state.op_ctx(), r).await),
        Some(Method::WorkspaceCreatePreview(r)) => op(create::preview(&state.op_ctx(), r).await),
        Some(Method::RefSearch(r)) => op(bases::search(&state.op_ctx(), r).await),
        Some(Method::WorkspaceDeleteCheck(r)) => op(delete::check(&state.op_ctx(), r).await),
        Some(Method::WorkspaceDelete(r)) => op(delete::start(&state.op_ctx(), r).await),
        Some(Method::BranchDelete(r)) => op(delete::branch_delete(&state.op_ctx(), r).await),
        Some(Method::ProjectClone(r)) => op(clone::start(&state.op_ctx(), r).await),
        Some(Method::ProjectSettingsGet(r)) => op(config::settings_get(&state.op_ctx(), r).await),
        Some(Method::ProjectSettingsSet(r)) => op(config::settings_set(&state.op_ctx(), r).await),
        Some(Method::HookTrust(r)) => op(trust::approve(&state.op_ctx(), r).await),
        Some(Method::SetupRun(r)) => op(runner::setup_run(&state.op_ctx(), r).await),
        Some(Method::RankUpdate(r)) => ok(mutate::rank_update(&state.projects, r)),
        Some(Method::ScanFolder(r)) => scan::scan_folder(&state.op_ctx(), r)
            .await
            .map_or_else(Error, response::Result::FolderScan),
        // `git.v1` : servi tâche par tâche ; git trop ancien, refusé d'abord.
        Some(Method::GitWatch(r)) => ok(crate::scm::version::require_git(
            state.projects.scm.git_version(),
        )
        .map(|()| {
            let scm = &state.projects.scm;
            scm.watch(conn.id, r.workspace_ids, r.selected, r.visible);
            // Priorités de la cadence des hébergeurs changées.
            crate::forge::exec::forge().wake.notify_one();
        })),
        Some(Method::GitStatusGet(r)) => {
            let ctx = state.op_ctx();
            match ctx.projects.scm.status(&ctx, &r.workspace_id).await {
                Ok(s) => response::Result::GitStatus(s),
                Err(e) => Error(e),
            }
        }
        Some(Method::GitUndo(r)) => {
            let ran = match crate::scm::version::require_git(state.projects.scm.git_version()) {
                Ok(()) => crate::scm::undo::undo(&state.op_ctx(), r).await,
                Err(e) => Err(e),
            };
            ran.map_or_else(Error, response::Result::UndoPlan)
        }
        Some(Method::GitStage(r)) => ok(match git_ready(&state) {
            Ok(()) => crate::scm::stage::stage(&state.op_ctx(), r).await,
            Err(e) => Err(e),
        }),
        Some(Method::GitDiscard(r)) => ok(match git_ready(&state) {
            Ok(()) => crate::scm::stage::discard(&state.op_ctx(), r).await,
            Err(e) => Err(e),
        }),
        Some(Method::GitCommit(r)) => op(match git_ready(&state) {
            Ok(()) => crate::scm::commit::commit(&state.op_ctx(), r).await,
            Err(e) => Err(e),
        }),
        Some(Method::GitRemoteOp(r)) => op(match git_ready(&state) {
            Ok(()) => crate::scm::remote::remote_op(&state.op_ctx(), r).await,
            Err(e) => Err(e),
        }),
        Some(Method::GitRefOp(r)) => op(match git_ready(&state) {
            Ok(()) => crate::scm::refs::ref_op(&state.op_ctx(), r).await,
            Err(e) => Err(e),
        }),
        // J5c : lectures, hors de la barrière d'écriture.
        Some(Method::GitGraphOpen(r)) => {
            let ctx = state.op_ctx();
            let opened = match git_ready(&state) {
                Ok(()) => ctx.projects.scm.graphs.open(&ctx, r).await,
                Err(e) => Err(e),
            };
            opened.map_or_else(Error, response::Result::GraphInfo)
        }
        Some(Method::GitGraphRows(r)) => git_ready(&state)
            .and_then(|()| (state.projects.scm.graphs).rows(&r.graph_id, r.from, r.count))
            .map_or_else(Error, response::Result::GraphRows),
        Some(Method::GitGraphSearch(r)) => {
            let searched = match git_ready(&state) {
                Ok(()) => (state.projects.scm.graphs).search(&state.projects, r).await,
                Err(e) => Err(e),
            };
            searched.map_or_else(Error, response::Result::GraphMatches)
        }
        Some(Method::GitCommitGet(r)) => {
            let got = match git_ready(&state) {
                Ok(()) => crate::scm::graph::detail::commit_get(&state.op_ctx(), r).await,
                Err(e) => Err(e),
            };
            got.map_or_else(Error, response::Result::CommitDetail)
        }
        Some(Method::GitMergePreview(r)) => {
            let previewed = match git_ready(&state) {
                Ok(()) => crate::scm::graph::preview::merge_preview(&state.op_ctx(), r).await,
                Err(e) => Err(e),
            };
            previewed.map_or_else(Error, response::Result::MergePreview)
        }
        Some(Method::ForgeStatus(r)) => crate::forge::status(&state.projects, &state.terminals, r)
            .await
            .map_or_else(Error, response::Result::ForgeState),
        // Page de PR : hors de la barrière ; une action ne la prend que pour son écriture locale.
        Some(Method::ReviewGet(r)) => match git_ready(&state) {
            Ok(()) => crate::forge::review::get(&review_ctx(&state).await, r).await,
            Err(e) => Err(e),
        }
        .map_or_else(Error, |r| response::Result::Review(Box::new(r))),
        Some(Method::ReviewAction(r)) => match git_ready(&state) {
            Ok(()) => crate::forge::review::action(&review_ctx(&state).await, r).await,
            Err(e) => Err(e),
        }
        .map_or_else(Error, |()| Done(v1::Empty {})),
        // Vérifications et journal : lectures de geste, hors de la barrière.
        Some(Method::ChecksGet(r)) => match git_ready(&state) {
            Ok(()) => crate::forge::checks::get(&review_ctx(&state).await, r).await,
            Err(e) => Err(e),
        }
        .map_or_else(Error, response::Result::Checks),
        Some(Method::CheckLogGet(r)) => match git_ready(&state) {
            Ok(()) => crate::forge::checks::log(&review_ctx(&state).await, r).await,
            Err(e) => Err(e),
        }
        .map_or_else(Error, response::Result::CheckLog),
        // Créer la PR : lectures locales sous la barrière, l'hébergeur dans l'opération `git-forge-create`.
        Some(Method::ReviewCreate(r)) => op(match git_ready(&state) {
            Ok(()) => {
                let rc = review_ctx(&state).await;
                crate::forge::create::create(&state.op_ctx(), &rc, r).await
            }
            Err(e) => Err(e),
        }),
        // Recherche du dialogue « Nouvel espace » : lecture de geste, hors de la barrière.
        Some(Method::WorkItemSearch(r)) => match git_ready(&state) {
            Ok(()) => crate::forge::items::search(&review_ctx(&state).await, r).await,
            Err(e) => Err(e),
        }
        .map_or_else(Error, response::Result::WorkItems),
        // Hors de la barrière : demande la lecture et rend aussitôt (la cadence lit en fond).
        Some(Method::ForgeRefresh(r)) => ok(crate::forge::cadence::refresh(
            &state.projects,
            &state.terminals,
            &r,
        )),
        Some(Method::GitDiffList(r)) => match git_ready(&state) {
            Ok(()) => crate::scm::diff::list(&state.op_ctx(), r.source.unwrap_or_default()).await,
            Err(e) => Err(e),
        }
        .map_or_else(Error, response::Result::DiffSummary),
        Some(Method::GitDiffFile(r)) => match git_ready(&state) {
            Ok(()) => crate::scm::diff::file(&state.op_ctx(), r).await,
            Err(e) => Err(e),
        }
        .map_or_else(Error, response::Result::DiffPatch),
        Some(Method::GitBlobGet(r)) => match git_ready(&state) {
            Ok(()) => crate::scm::blob::get(&state.op_ctx(), r).await,
            Err(e) => Err(e),
        }
        .map_or_else(Error, response::Result::Blob),
        Some(Method::GitConflictGet(r)) => match git_ready(&state) {
            Ok(()) => crate::scm::conflict::get(&state.op_ctx(), &r.workspace_id, &r.path).await,
            Err(e) => Err(e),
        }
        .map_or_else(Error, response::Result::Conflict),
        Some(Method::GitConflictResolve(r)) => match git_ready(&state) {
            Ok(()) => crate::scm::conflict::resolve(&state.op_ctx(), r).await,
            Err(e) => Err(e),
        }
        .map_or_else(Error, response::Result::Conflict),
        // Notes de revue : la base seule, jamais git.
        Some(Method::ReviewNoteList(r)) => notes_of(&state.projects, &r.workspace_id)
            .map_or_else(Error, response::Result::ReviewNotes),
        Some(Method::ReviewNoteSet(r)) => {
            note_set(&state.projects, r).map_or_else(Error, response::Result::ReviewNotes)
        }
        // Entretien (J5e) : ports (tâche 2) ; un arrêt est un signal et une lecture d'identité, sans
        // attente longue sous la barrière.
        Some(Method::PortsList(r)) => {
            response::Result::Ports(crate::upkeep::ports::list(&state.projects, r).await)
        }
        Some(Method::PortKill(r)) => ok(state.projects.upkeep.ports.kill(&r)),
        // Espace disque : la mesure tourne dans sa propre tâche, hors de la barrière.
        Some(Method::SpaceScan(r)) => op(crate::upkeep::space::scan(&state.op_ctx(), r)),
        Some(Method::SpaceReportGet(_)) => crate::upkeep::space::report(&state.projects)
            .map_or_else(Error, response::Result::SpaceReport),
        // Nettoyage (tâche 4) : la politique s'écrit sous la barrière ; l'aperçu lit, hors d'elle (son
        // évaluation cède à l'arrêt).
        Some(Method::CleanupPolicySet(r)) => {
            ok(crate::upkeep::cleanup::policy_set(&state.op_ctx(), r))
        }
        Some(Method::CleanupPreview(r)) => {
            crate::upkeep::cleanup::preview(&state.op_ctx(), r.refresh)
                .await
                .map_or_else(Error, response::Result::CleanupPlan)
        }
        // Hors de la barrière : réponse dès la prise en compte, le lot (réévaluations, suppressions) court
        // dans sa propre tâche, chaque écriture sous `enter()`.
        Some(Method::CleanupRun(r)) => crate::upkeep::cleanup::plan::run(&state.op_ctx(), r)
            .await
            .map_or_else(Error, |batch_id| {
                response::Result::CleanupStarted(v1::CleanupStarted { batch_id })
            }),
        // Agents (J6a). Le catalogue lit le disque (détection, réglages) : hors du runtime.
        Some(Method::AgentCatalogGet(_)) => agent_catalog(&state, false).await,
        // Chaque détection vérifie aussi les intégrations (une entrée retirée est remise).
        Some(Method::AgentDetect(r)) => {
            let catalog = agent_catalog(&state, r.force).await;
            verify_integrations(state.clone()).await;
            catalog
        }
        Some(Method::AgentStatesGet(_)) => response::Result::AgentReply(v1::AgentReply {
            kind: Some(v1::agent_reply::Kind::States(v1::AgentStates {
                items: state.agents.states(),
            })),
        }),
        // Sous la barrière d'écriture (`mutates`) ; jeté (`Stale`, `NotForeground`, `Ignored`) est un
        // succès. Son dossier d'attente est vidé derrière lui.
        Some(Method::AgentHookEvent(ev)) => {
            let id = ev.terminal_id.clone();
            match state.agents.accept(*ev, crate::db::now_ms()).await {
                Ok(how) => {
                    tracing::debug!(terminal = id, ?how, "hook reçu");
                    state.agents.after_hook(&id);
                    Done(v1::Empty {})
                }
                Err(e) => Error(e),
            }
        }
        // Intégrations (J6b) : lectures de fichiers hors du runtime ; `Set` sous la barrière, mené à son terme
        // dans sa propre tâche (serveur d'app de Codex compris) même si le client part.
        Some(Method::AgentIntegrationGet(_)) => {
            let agents = state.agents.clone();
            match tokio::task::spawn_blocking(move || agents.integrations()).await {
                Ok(items) => response::Result::AgentIntegrations(v1::AgentIntegrations { items }),
                Err(e) => Error(projects::err("io", e.to_string())),
            }
        }
        Some(Method::AgentIntegrationSet(r)) => {
            let agents = state.agents.clone();
            match tokio::spawn(async move {
                agents
                    .set_integration(&r.agent, &r.account_id, r.enabled)
                    .await
            })
            .await
            {
                Ok(Ok(items)) => {
                    response::Result::AgentIntegrations(v1::AgentIntegrations { items })
                }
                Ok(Err(e)) => Error(e),
                Err(e) => Error(projects::err("io", e.to_string())),
            }
        }
        // Reprise et bandeaux (J6b, tâche 7), sous la barrière d'écriture (`mutates`).
        Some(Method::AgentResume(r)) => ok(state.agents.resume_request(&r.terminal_id).await),
        Some(Method::AgentBannerDismiss(r)) => ok(state.agents.dismiss_banner(&r.terminal_id)),
        // « Lancer quand même » (J6b), sous la barrière d'écriture (`mutates`).
        Some(Method::AgentLaunchNow(r)) => ok(state.agents.launch_now(&r.terminal_id).await),
        // Traités par `serve` avant d'arriver ici.
        Some(Method::Shutdown(_) | Method::TerminalInput(_) | Method::TerminalResize(_)) | None => {
            response::Result::Error(v1::Error {
                code: "unknown_method".into(),
                message: "méthode inconnue".into(),
            })
        }
    }
}

/// Vérifie les intégrations des agents sous la barrière d'écriture ; arrêt commencé : rien.
async fn verify_integrations(state: Arc<State>) {
    // Environnement de connexion d'abord (au plus son délai) : une app lancée du Finder n'a qu'un `PATH`
    // minimal, où ni `claude` ni `codex` ne seraient trouvés. Hors de la barrière : l'arrêt n'attend pas.
    let _ = state.terminals.login_path().await;
    let Ok(entered) = state.writes.enter().await else {
        return;
    };
    let agents = state.agents.clone();
    // La garde vit avec l'écriture : une requête abandonnée (client parti) ne la rend pas avant la fin.
    let _ = tokio::spawn(async move {
        let _entered = entered;
        agents.verify_integrations().await;
    })
    .await;
}

/// Catalogue des agents (`AgentReply::Catalog`), détection refaite si `force` ou trop vieille.
async fn agent_catalog(state: &Arc<State>, force: bool) -> response::Result {
    let agents = state.agents.clone();
    match tokio::task::spawn_blocking(move || agents.catalog(force)).await {
        Ok(catalog) => response::Result::AgentReply(v1::AgentReply {
            kind: Some(v1::agent_reply::Kind::Catalog(catalog)),
        }),
        Err(e) => response::Result::Error(projects::err("io", e.to_string())),
    }
}

/// Contexte de la page de PR : l'exécuteur du démon, `gh` et `glab` du `PATH` de connexion.
async fn review_ctx(state: &State) -> crate::forge::review::Ctx {
    use crate::forge::exec::{Cli, locate};
    crate::forge::review::Ctx {
        forge: crate::forge::exec::forge(),
        projects: state.projects.clone(),
        writes: state.writes.clone(),
        gh: locate(Cli::Gh, &state.terminals).await,
        glab: locate(Cli::Glab, &state.terminals).await,
        gesture: true,
    }
}

/// Plus long corps de note de revue, rogné.
const NOTE_BODY_MAX: usize = 64 * 1024;
/// Plus long chemin de note de revue (octets).
const NOTE_PATH_MAX: usize = 4096;

/// Notes de l'espace `ws` (bras 61) ; espace inconnu refusé.
fn notes_of(projects: &Projects, ws: &str) -> Result<v1::ReviewNotes, v1::Error> {
    let db = projects.db();
    db.workspace(ws)
        .map_err(db_error)?
        .ok_or_else(|| projects::err("unknown_workspace", format!("unknown workspace {ws}")))?;
    let notes = db.notes_list(ws).map_err(db_error)?;
    Ok(v1::ReviewNotes {
        workspace_id: ws.to_owned(),
        notes: notes
            .into_iter()
            .map(|n| v1::ReviewNote {
                id: n.id,
                path: n.path,
                side: n.side,
                line_start: n.line_start,
                line_end: n.line_end,
                body: n.body,
                source: n.source,
                state: n.state,
                created_at: n.created_at,
                updated_at: n.updated_at,
                sent_at: n.sent_at.unwrap_or_default(),
            })
            .collect(),
    })
}

/// Chemin relatif au dépôt, sur toutes les plates-formes : ni racine (`/`, `\`, `C:`), ni `..`, ni NUL.
fn note_path_ok(path: &str) -> bool {
    let bytes = path.as_bytes();
    !path.is_empty()
        && path.len() <= NOTE_PATH_MAX
        && !path.contains('\0')
        && !matches!(bytes[0], b'/' | b'\\')
        && !(bytes[0].is_ascii_alphabetic() && bytes.get(1) == Some(&b':'))
        && !path.split(['/', '\\']).any(|c| c == "..")
}

fn note_state_ok(state: &str) -> bool {
    matches!(state, "open" | "sent" | "resolved")
}

/// Bras 62 : supprimer (`delete`, `note.id`), changer l'état de `ids`, ou écrire `note` (neuve si son
/// `id` est vide) ; rend la liste de l'espace, puis `GitChanged{notes}`.
fn note_set(projects: &Projects, r: v1::ReviewNoteSet) -> Result<v1::ReviewNotes, v1::Error> {
    let invalid = |m: &str| projects::err("invalid_argument", m);
    let ws = r.workspace_id.as_str();
    let checkout = {
        let db = projects.db();
        let w = db
            .workspace(ws)
            .map_err(db_error)?
            .ok_or_else(|| projects::err("unknown_workspace", format!("unknown workspace {ws}")))?;
        let now = db::now_ms();
        match r.note {
            Some(n) if r.delete => db.note_delete(ws, &n.id).map_err(db_error)?,
            _ if !r.ids.is_empty() => {
                if !note_state_ok(&r.state) {
                    return Err(invalid("state: open | sent | resolved"));
                }
                if r.ids.len() > db::scm::NOTES_MAX as usize {
                    return Err(invalid("too many ids"));
                }
                db.notes_set_state(ws, &r.ids, &r.state, now)
                    .map_err(db_error)?
            }
            Some(n) => {
                let body = n.body.trim();
                let lines_ok = match (n.line_start, n.line_end) {
                    (0, 0) => true,
                    (a, b) => a >= 1 && a <= b,
                };
                let state = if n.state.is_empty() {
                    "open"
                } else {
                    n.state.as_str()
                };
                let source = if n.source.is_empty() {
                    "diff"
                } else {
                    n.source.as_str()
                };
                if !matches!(n.side.as_str(), "old" | "new") {
                    return Err(invalid("side: old | new"));
                }
                if !lines_ok {
                    return Err(invalid("lines: 0 and 0, or 1 <= start <= end"));
                }
                if body.is_empty() || body.len() > NOTE_BODY_MAX {
                    return Err(invalid("body: 1 byte to 64 KiB"));
                }
                if !note_path_ok(&n.path) {
                    return Err(invalid("path: relative, without .."));
                }
                if !note_state_ok(state) || source != "diff" {
                    return Err(invalid("state or source"));
                }
                if n.id.is_empty() && !db.notes_room(ws).map_err(db_error)? {
                    return Err(invalid("too many notes"));
                }
                let row = db::scm::NoteRow {
                    id: n.id,
                    workspace_id: ws.to_owned(),
                    path: n.path,
                    side: n.side,
                    line_start: n.line_start,
                    line_end: n.line_end,
                    body: body.to_owned(),
                    source: source.to_owned(),
                    state: state.to_owned(),
                    created_at: now,
                    updated_at: now,
                    sent_at: (state == "sent").then_some(now),
                };
                match db.note_upsert(&row) {
                    Err(rusqlite::Error::QueryReturnedNoRows) => {
                        return Err(invalid("unknown note"));
                    }
                    other => other.map_err(db_error)?,
                };
            }
            None => return Err(invalid("note or ids required")),
        }
        w.checkout_id.unwrap_or_default()
    };
    crate::scm::publish_changed(projects, ws, &checkout, "notes");
    notes_of(projects, ws)
}

/// Après le retrait d'espaces (`removed` : leurs identifiants), ferme leurs terminaux. Un terminal qui
/// refuse de mourir est journalisé : le retrait est fait.
pub(crate) async fn close_workspaces(
    terminals: &Terminals,
    removed: Result<Vec<String>, v1::Error>,
) -> Result<(), v1::Error> {
    let ids = removed?;
    if ids.is_empty() {
        return Ok(());
    }
    for t in terminals.list().await {
        if !ids.contains(&t.workspace_id) {
            continue;
        }
        let kill = v1::TerminalKill {
            terminal_id: t.terminal_id.clone(),
            only_if_exited: false,
        };
        // Borné : l'arrêt (étape 4) attend cette mutation, un pty-host muet ne le retient pas.
        match timeout(KILL_TIMEOUT, terminals.kill(kill)).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                tracing::warn!(terminal = %t.terminal_id, code = %e.code, "terminal d'un espace retiré : {}", e.message);
            }
            Err(_) => {
                tracing::warn!(terminal = %t.terminal_id, "terminal d'un espace retiré : pas de réponse du pty-host en {KILL_TIMEOUT:?}");
            }
        }
    }
    Ok(())
}

/// `ProjectRefresh` : `""` relit tous les emplacements (erreurs journalisées) ; sinon l'emplacement
/// local du projet, dont l'erreur est rendue.
async fn refresh(projects: &Projects, project_id: &str) -> Result<(), v1::Error> {
    if project_id.is_empty() {
        discovery::refresh_all(projects).await;
        return Ok(());
    }
    let checkout = projects
        .db()
        .checkouts()
        .map_err(db_error)?
        .into_iter()
        .find(|c| c.project_id == project_id && c.host_id == "local");
    let checkout = checkout
        .ok_or_else(|| projects::err("unknown_project", format!("unknown project {project_id}")))?;
    let id = checkout.id;
    discovery::refresh_checkout(projects, &id)
        .await
        .inspect_err(|e| {
            tracing::warn!("relecture de l'emplacement {id} : {} {}", e.code, e.message);
        })?;
    Ok(())
}

/// `ImportOrca` : import (bloquant) hors du runtime, relecture des emplacements écrits, puis
/// `ProjectsChanged`, et `LayoutChanged` si `ui.sidebar` a été écrite (C21). Tenu par la barrière
/// d'écriture (`handle`).
async fn import_orca(
    state: &State,
    req: v1::ImportOrca,
) -> Result<v1::OrcaImportReport, v1::Error> {
    let projects = state.projects.clone();
    let (report, checkouts, sidebar) =
        tokio::task::spawn_blocking(move || orca_import::import(&projects, req))
            .await
            .map_err(|e| projects::err("db", format!("import interrompu : {e}")))??;
    if report.dry_run {
        return Ok(report);
    }
    for id in &checkouts {
        if let Err(e) = discovery::refresh_checkout(&state.projects, id).await {
            tracing::warn!("relecture de l'emplacement {id} : {} {}", e.code, e.message);
        }
    }
    state.projects.changed();
    if sidebar {
        // Verrou tenu jusqu'à la diffusion, comme `LayoutSet` : les `LayoutChanged` dans l'ordre.
        let db = lock_db(&state.db);
        let (tree_json, version) = db.layout_get(SIDEBAR).map_err(db_error)?;
        let changed = v1::LayoutChanged {
            tree_json,
            version,
            name: SIDEBAR.into(),
        };
        state
            .terminals
            .publish(v1::event::Kind::LayoutChanged(changed));
    }
    Ok(report)
}

/// Requêtes de `git.v1` : git trop ancien, refusées d'abord.
fn git_ready(state: &State) -> Result<(), v1::Error> {
    crate::scm::version::require_git(state.projects.scm.git_version())
}

/// Mutations en cours (`mutates`) et écritures des opérations : chacune tient une lecture ; l'arrêt
/// prend l'écriture, qui attend celles en cours, et ferme. Les entrées suivantes, et celles qui
/// attendaient derrière, sont refusées.
#[derive(Default, Clone)]
pub(crate) struct WriteGate(Arc<tokio::sync::RwLock<bool>>, Arc<Closing>);

/// `true` dès que `close` commence (`WriteGate::closing`).
struct Closing(tokio::sync::watch::Sender<bool>);

impl Default for Closing {
    fn default() -> Self {
        Closing(tokio::sync::watch::Sender::new(false))
    }
}

impl WriteGate {
    /// Prêt dès que l'arrêt commence à fermer la barrière, avant même que les entrées en cours finissent :
    /// une requête qui la tient et attend un verrou (qu'un git abandonné peut garder) s'arrête là (`db`).
    pub(crate) fn closing(&self) -> impl Future<Output = ()> + use<> {
        let mut closing = self.1.0.subscribe();
        async move {
            let _ = closing.wait_for(|c| *c).await;
        }
    }

    /// Entre : la barrière est tenue tant que la garde vit. Arrêt commencé : `db` (le démon lâche sa
    /// base ; aucun code stable ne nomme l'arrêt).
    pub(crate) async fn enter(&self) -> Result<tokio::sync::OwnedRwLockReadGuard<bool>, v1::Error> {
        let entered = self.0.clone().read_owned().await;
        if *entered {
            return Err(projects::err("db", "daemon shutting down"));
        }
        Ok(entered)
    }

    /// `body` dans sa propre tâche, la barrière tenue jusqu'à sa fin : un client parti (sa requête
    /// interrompue) ne la coupe pas, et ce qu'elle publie part quand même.
    async fn run<T: Send + 'static>(
        &self,
        body: impl Future<Output = T> + Send + 'static,
    ) -> Result<T, v1::Error> {
        let entered = self.enter().await?;
        tokio::spawn(async move {
            let _entered = entered;
            body.await
        })
        .await
        .map_err(|e| projects::err("db", format!("request interrupted: {e}")))
    }

    /// Tests : la barrière tenue comme par une écriture en cours, sans la fermer.
    #[cfg(test)]
    pub(crate) async fn hold(&self) -> tokio::sync::OwnedRwLockWriteGuard<bool> {
        self.0.clone().write_owned().await
    }

    /// Attend les mutations en cours, puis ferme.
    pub(crate) async fn close(&self) {
        self.1.0.send_replace(true);
        *self.0.write().await = true;
    }
}

/// Demande l'arrêt à `run` et répond `Ok` une fois l'écoute arrêtée. Si un
/// arrêt est déjà en cours, répond `Ok` aussitôt.
async fn shutdown(conn: &ConnHandle, state: &State, id: u64) {
    let (request, accepted) = oneshot::channel();
    let sent = match state.shutdown.send(request).await {
        Ok(()) => accepted.await.ok(),
        Err(_) => None,
    };
    let ok = response(id, response::Result::Ok(v1::Empty {}));
    // `Ok` en file : l'écrivain le remet avant l'EOF, qui attend la phase `Closed`.
    let _ = timeout(SHUTDOWN_WRITE_TIMEOUT, conn.tx.send(ok)).await;
    if let Some(sent) = sent {
        let _ = sent.send(());
    }
}

impl State {
    /// Contexte des requêtes de worktrees ; même barrière d'écriture que les mutations.
    fn op_ctx(&self) -> OpCtx {
        OpCtx {
            projects: self.projects.clone(),
            terminals: self.terminals.clone(),
            writes: self.writes.clone(),
            settings: self.terminals.settings_path().to_path_buf(),
            agents: Some(self.agents.clone()),
        }
    }
}

fn status(state: &State) -> v1::Status {
    v1::Status {
        daemon_version: DAEMON_VERSION.into(),
        protocol_version: PROTOCOL_VERSION,
        pid: std::process::id(),
        host_id: state.host_id.clone(),
        started_at_ms: state.started_at_ms,
        pty_host_alive: *state.pty_host_alive.borrow(),
        resident_bytes: crate::memory::resident_bytes(),
        terminals_live: state.terminals.live_count(),
    }
}

pub(crate) fn response(id: u64, result: response::Result) -> Envelope {
    Envelope {
        kind: Some(Kind::Response(v1::Response {
            id,
            result: Some(result),
        })),
    }
}

/// Attend la phase `Closed` (ou la fin de `run`).
async fn closed(phase: &mut watch::Receiver<Phase>) {
    let _ = phase.wait_for(|p| *p == Phase::Closed).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_filter_events() {
        let layout = |name: &str| v1::Event {
            kind: Some(v1::event::Kind::LayoutChanged(v1::LayoutChanged {
                name: name.into(),
                ..Default::default()
            })),
        };
        let projects = v1::Event {
            kind: Some(v1::event::Kind::ProjectsChanged(v1::ProjectsChanged {
                revision: 1,
            })),
        };
        let progress = v1::Event {
            kind: Some(v1::event::Kind::OperationProgress(
                v1::OperationProgress::default(),
            )),
        };
        let done = v1::Event {
            kind: Some(v1::event::Kind::OperationDone(v1::OperationDone::default())),
        };
        let all = ClientCaps {
            layout_named: true,
            layout_workspace: true,
            project: true,
            worktree: true,
            layout_tabs: true,
            git: true,
            forge: true,
            upkeep: true,
            agent: true,
        };
        let none = ClientCaps::default();
        for event in [
            &projects,
            &layout("ws:x"),
            &layout("ui.sidebar"),
            &layout("floating"),
            &progress,
            &done,
        ] {
            assert!(all.forwards(event), "{event:?}");
            assert!(!none.forwards(event), "{event:?}");
        }
        let named = ClientCaps {
            layout_named: true,
            ..none
        };
        assert!(named.forwards(&layout("floating")));
        assert!(!named.forwards(&layout("ws:x")) && !named.forwards(&layout("ui.sidebar")));
        assert!(!named.forwards(&projects));
        let project = ClientCaps {
            project: true,
            layout_workspace: true,
            ..none
        };
        assert!(!project.forwards(&progress) && !project.forwards(&done));
        for caps in [all, none, named] {
            assert!(caps.forwards(&layout("main")));
        }
        let title = v1::Event {
            kind: Some(v1::event::Kind::TerminalTitle(v1::TerminalTitle::default())),
        };
        assert!(none.forwards(&title));
        // `ui.windows` : `layout.tabs.v1` seulement ; un document au-delà du niveau : jamais.
        let tree = |name: &str, tree_json: &str| v1::Event {
            kind: Some(v1::event::Kind::LayoutChanged(v1::LayoutChanged {
                name: name.into(),
                tree_json: tree_json.into(),
                ..Default::default()
            })),
        };
        let j3 = ClientCaps {
            layout_tabs: false,
            ..all
        };
        assert!(all.forwards(&layout("ui.windows")) && !j3.forwards(&layout("ui.windows")));
        let v2 = r#"{"tabs":[]}"#;
        for name in ["main", "ws:x"] {
            assert!(all.forwards(&tree(name, v2)) && !j3.forwards(&tree(name, v2)));
            assert!(j3.forwards(&tree(name, r#"{"terminal":"a"}"#)));
            assert!(!all.forwards(&tree(name, r#"{"v":3,"tabs":[]}"#)));
        }
        assert_eq!((all.layout_level(), j3.layout_level()), (2, 1));
    }

    /// `closing()` est prêt dès que `close` commence, alors qu'une entrée tient encore la barrière.
    #[tokio::test]
    async fn closing_ready_while_an_entry_holds_the_gate() {
        let gate = WriteGate::default();
        let held = gate.enter().await.unwrap();
        let closing = gate.closing();
        let close = tokio::spawn({
            let gate = gate.clone();
            async move { gate.close().await }
        });
        timeout(Duration::from_secs(5), closing).await.unwrap();
        assert!(!close.is_finished());
        drop(held);
        close.await.unwrap();
        timeout(Duration::from_secs(1), gate.closing())
            .await
            .unwrap();
    }

    /// Une mutation en cours retient l'arrêt ; une entrée qui arrive pendant l'attente, ou après, est
    /// refusée en `db`.
    #[tokio::test]
    async fn shutdown_waits_running_mutation_then_refuses() {
        let gate = Arc::new(WriteGate::default());
        let (release, released) = oneshot::channel::<()>();
        let running = tokio::spawn({
            let gate = gate.clone();
            async move { gate.run(async { released.await.ok() }).await }
        });
        tokio::task::yield_now().await;
        let close = tokio::spawn({
            let gate = gate.clone();
            async move { gate.close().await }
        });
        // Fil unique : la fermeture s'inscrit (écriture en attente) avant la reprise de ce test.
        tokio::task::yield_now().await;
        let late = tokio::spawn({
            let gate = gate.clone();
            async move { gate.run(async {}).await }
        });
        tokio::task::yield_now().await;
        assert!(!close.is_finished(), "l'arrêt attend la mutation en cours");
        release.send(()).unwrap();
        assert_eq!(running.await.unwrap().unwrap(), Some(()));
        close.await.unwrap();
        assert_eq!(late.await.unwrap().unwrap_err().code, "db");
        assert_eq!(gate.run(async {}).await.unwrap_err().code, "db");
    }

    /// Deux terminaux, un sorti : un seul vivant dans `Status`, et la mémoire du démon lue.
    #[tokio::test]
    async fn status_counts_live_terminals() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        for id in ["a", "b"] {
            crate::terminals::tests::add_live(&state.terminals, id);
        }
        crate::terminals::tests::set_exit(&state.terminals, "b", 0);
        let status = status(&state);
        assert_eq!(status.terminals_live, 1);
        assert!(status.resident_bytes > 0);
    }

    /// État du démon sans pty-host ni écoute, base sous `dir`.
    fn bare_state(dir: &Path) -> Arc<State> {
        let db = Arc::new(Mutex::new(db::open(&dir.join("nyris.db")).unwrap()));
        let terminals = Arc::new(crate::terminals::tests::bare().0);
        let projects = Projects::new(db.clone(), terminals.event_sender());
        let writes = WriteGate::default();
        let agents = crate::agents::Agents::new(
            terminals.clone(),
            db.clone(),
            dir,
            crate::agents::AgentHomes::default(),
            writes.clone(),
        );
        Arc::new(State {
            token: [0; 32],
            host_id: "h".into(),
            started_at_ms: 0,
            pty_host_alive: watch::channel(false).1,
            terminals,
            projects,
            agents,
            db,
            shutdown: mpsc::channel(1).0,
            writes,
            next_conn_id: AtomicU64::new(1),
        })
    }

    /// `ProjectCreate` de `parent/neuf` traité par `handle` ; sa réponse arrive sur le récepteur rendu.
    async fn create_request(
        state: &Arc<State>,
        parent: &Path,
    ) -> (
        impl std::future::Future<Output = ()> + Send + 'static,
        mpsc::Receiver<Envelope>,
    ) {
        let (tx, rx) = mpsc::channel(4);
        let conn = ConnHandle {
            tx,
            id: 1,
            kind: ClientKind::Cli,
            caps: ClientCaps::default(),
        };
        let permit = conn.tx.clone().reserve_owned().await.unwrap();
        let request = v1::Request {
            id: 9,
            method: Some(Method::ProjectCreate(v1::ProjectCreate {
                parent: parent.display().to_string(),
                name: "neuf".into(),
                kind: String::new(),
            })),
        };
        (handle(request, state.clone(), conn, permit), rx)
    }

    fn reply(envelope: Envelope) -> response::Result {
        match envelope.kind {
            Some(Kind::Response(v1::Response {
                id: 9,
                result: Some(r),
            })) => r,
            other => panic!("réponse attendue : {other:?}"),
        }
    }

    /// Laisse tourner les autres tâches jusqu'à ce qu'une requête tienne la barrière d'écriture.
    async fn until_gate_held(state: &State) -> bool {
        for _ in 0..1000 {
            if state.writes.0.try_write().is_err() {
                return true;
            }
            tokio::task::yield_now().await;
        }
        false
    }

    /// Dossier `parent/neuf` vide (clé de chemin stable) et son verrou d'écriture git, tenu : le
    /// `git init` de la création attend qu'on le lâche.
    async fn parked_target(dir: &Path) -> (PathBuf, tokio::sync::OwnedMutexGuard<()>) {
        crate::projects::git::set_env(crate::projects::test_git::isolated_env(dir));
        let parent = dir.join("parent");
        std::fs::create_dir_all(parent.join("neuf")).unwrap();
        let lock = crate::projects::git::write_lock(&parent.join("neuf")).await;
        (parent, lock)
    }

    /// Arrêt commencé : une mutation est refusée en `db`, sans rien créer.
    #[tokio::test]
    async fn mutation_refused_once_shutdown_started() {
        let dir = tempfile::tempdir().unwrap();
        crate::projects::git::set_env(crate::projects::test_git::isolated_env(dir.path()));
        let state = bare_state(dir.path());
        let parent = dir.path().join("parent");
        std::fs::create_dir(&parent).unwrap();
        state.writes.close().await;
        let (request, mut rx) = create_request(&state, &parent).await;
        request.await;
        match reply(rx.recv().await.unwrap()) {
            response::Result::Error(e) => assert_eq!(e.code, "db"),
            other => panic!("refus attendu : {other:?}"),
        }
        assert!(!parent.join("neuf").exists());
        assert!(state.projects.db().projects().unwrap().is_empty());
    }

    /// `ScanFolder` hors de `mutates()` : le parcours ne tient jamais la barrière d'écriture, l'ajout
    /// la prend à chaque écriture et va au bout sans son client (règle du contrôleur, tour de
    /// correction 1 de J3d T2, qui remplace ici l'assertion `mutates()` de C11). Arrêt commencé :
    /// refusé en `db` avant tout parcours, rien d'ajouté.
    #[tokio::test]
    async fn scan_refused_during_shutdown() {
        let dir = tempfile::tempdir().unwrap();
        crate::projects::git::set_env(crate::projects::test_git::isolated_env(dir.path()));
        crate::projects::test_git::repo(dir.path());
        let scan = scan_method(dir.path());
        assert!(!mutates(Some(&scan)));
        let state = bare_state(dir.path());
        state.writes.close().await;
        let (request, mut rx) = request_of(&state, scan).await;
        request.await;
        match reply(rx.recv().await.unwrap()) {
            response::Result::Error(e) => assert_eq!(e.code, "db"),
            other => panic!("refus attendu : {other:?}"),
        }
        assert!(state.projects.db().projects().unwrap().is_empty());
        assert!(state.projects.db().groups().unwrap().is_empty());
    }

    /// `ProjectClone` hors de `mutates()` : `place()` lance git, jamais sous la barrière d'écriture.
    /// Barrière tenue, un plan à blanc répond quand même ; arrêt des opérations commencé, un vrai
    /// clonage est refusé en `db`.
    #[tokio::test]
    async fn clone_request_does_not_hold_the_gate() {
        let dir = tempfile::tempdir().unwrap();
        crate::projects::git::set_env(crate::projects::test_git::isolated_env(dir.path()));
        let source = crate::projects::test_git::repo(dir.path());
        // `file:///C:/…` sous Windows, comme `clone::tests::file_url`.
        let source = source.to_str().unwrap().replace('\\', "/");
        let url = format!("file:///{}", source.trim_start_matches('/'));
        let clone = |dry_run| {
            Method::ProjectClone(v1::ProjectClone {
                url: url.clone(),
                parent: dir.path().join("p").display().to_string(),
                name: String::new(),
                dry_run,
            })
        };
        assert!(!mutates(Some(&clone(true))));
        let state = bare_state(dir.path());
        let held = state.writes.hold().await;
        let (request, mut rx) = request_of(&state, clone(true)).await;
        let answered = tokio::time::timeout(Duration::from_secs(10), request).await;
        assert!(answered.is_ok(), "plan bloqué par la barrière");
        match reply(rx.recv().await.unwrap()) {
            response::Result::ClonePlan(p) => assert_eq!(p.name, "repo"),
            other => panic!("plan attendu : {other:?}"),
        }
        drop(held);
        crate::projects::operations::shutdown(&state.op_ctx()).await;
        let (request, mut rx) = request_of(&state, clone(false)).await;
        request.await;
        match reply(rx.recv().await.unwrap()) {
            response::Result::Error(e) => assert_eq!(e.code, "db"),
            other => panic!("refus attendu : {other:?}"),
        }
    }

    /// `CleanupRun` hors de `mutates()` : `Ok` aussitôt ; lot en cours sur une réévaluation qui attend le
    /// verrou de l'espace, la barrière d'écriture se prend quand même (l'arrêt n'est jamais retenu).
    #[tokio::test]
    async fn cleanup_run_does_not_hold_the_gate() {
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let dir = dunce::canonicalize(dir.path()).unwrap();
        crate::projects::git::set_env(isolated_env(&dir));
        let repo = repo(&dir);
        let root = dir.join("espaces");
        let wt = root.join("w");
        sh_git(
            &repo,
            &["worktree", "add", "-q", "-b", "w", wt.to_str().unwrap()],
        );
        let state = bare_state(&dir);
        {
            let db = state.projects.db();
            db.project_upsert(&crate::db::ProjectRow {
                id: "p".into(),
                name: "P".into(),
                kind: "git".into(),
                ..Default::default()
            })
            .unwrap();
            db.checkout_upsert(&crate::db::CheckoutRow {
                id: "c".into(),
                project_id: "p".into(),
                host_id: "local".into(),
                path: repo.display().to_string(),
                worktree_root: Some(root.display().to_string()),
                ..Default::default()
            })
            .unwrap();
            db.workspace_upsert(&crate::db::WorkspaceRow {
                id: "w".into(),
                checkout_id: Some("c".into()),
                path: wt.display().to_string(),
                kind: "worktree".into(),
                instance_id: "w".into(),
                origin: "nyris".into(),
                ..Default::default()
            })
            .unwrap();
            crate::upkeep::cleanup::policy::Rules {
                merged: true,
                ..Default::default()
            }
            .store(&db)
            .unwrap();
        }
        let run = Method::CleanupRun(v1::CleanupRun {
            delete: vec![v1::CleanupTarget {
                workspace_id: "w".into(),
                fingerprint: "f".into(),
            }],
            ..Default::default()
        });
        assert!(!mutates(Some(&run)));
        let held = crate::projects::git::write_lock(&wt).await;
        let waiting = Arc::new(tokio::sync::Notify::new());
        *state.projects.operations.before_lock.lock().unwrap() = Some(waiting.clone());
        let mut events = state.projects.events();
        let (request, mut rx) = request_of(&state, run).await;
        tokio::time::timeout(Duration::from_secs(5), request)
            .await
            .expect("réponse avant le lot");
        assert!(matches!(
            reply(rx.recv().await.unwrap()),
            response::Result::CleanupStarted(s) if !s.batch_id.is_empty()
        ));
        // Le lot attend le verrou de l'espace, dans sa réévaluation.
        tokio::time::timeout(Duration::from_secs(20), waiting.notified())
            .await
            .expect("verrou de l'espace attendu");
        assert!(state.projects.db().workspace("w").unwrap().is_some());
        let gate = tokio::time::timeout(Duration::from_secs(1), state.writes.hold()).await;
        assert!(gate.is_ok(), "barrière retenue par le lot");
        drop(gate);
        // Arrêt pendant l'attente : le lot finit aussitôt (`select!` contre `closing()`), rien de supprimé.
        state.writes.close().await;
        let ended = async {
            loop {
                if let Some(v1::event::Kind::UpkeepChanged(u)) = events.recv().await.unwrap().kind
                    && !u.batch_id.is_empty()
                {
                    return;
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(4), ended)
            .await
            .expect("lot fini dans le budget");
        assert!(state.projects.db().workspace("w").unwrap().is_some());
        drop(held);
    }

    /// Lot de branches arrêté sur le `write_lock` de l'emplacement (signal `before_lock`) : la barrière se
    /// ferme, le lot finit dans le budget, aucune branche supprimée. Pendant, avec signal, de
    /// `shutdown_during_cleanup_run_returns_within_budget` (démon à part).
    #[tokio::test]
    async fn cleanup_branches_end_on_shutdown_while_waiting() {
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let dir = tempfile::tempdir().unwrap();
        let dir = dunce::canonicalize(dir.path()).unwrap();
        crate::projects::git::set_env(isolated_env(&dir));
        let repo = repo(&dir);
        sh_git(&repo, &["branch", "b1"]);
        sh_git(&repo, &["branch", "b2"]);
        let after = [
            "commit",
            "-q",
            "--allow-empty",
            "--no-verify",
            "-m",
            "après",
        ];
        sh_git(&repo, &after);
        let sha = |b: &str| {
            let out = std::process::Command::new("git")
                .envs(isolated_env(&dir))
                .args(["rev-parse", "--verify", "-q", &format!("refs/heads/{b}")])
                .current_dir(&repo)
                .output()
                .unwrap();
            String::from_utf8(out.stdout).unwrap().trim().to_owned()
        };
        let state = bare_state(&dir);
        {
            let db = state.projects.db();
            db.project_upsert(&crate::db::ProjectRow {
                id: "p".into(),
                name: "P".into(),
                kind: "git".into(),
                ..Default::default()
            })
            .unwrap();
            db.checkout_upsert(&crate::db::CheckoutRow {
                id: "c".into(),
                project_id: "p".into(),
                host_id: "local".into(),
                path: repo.display().to_string(),
                ..Default::default()
            })
            .unwrap();
            db.workspace_upsert(&crate::db::WorkspaceRow {
                id: "m".into(),
                checkout_id: Some("c".into()),
                path: repo.display().to_string(),
                kind: "main".into(),
                instance_id: "m".into(),
                origin: "nyris".into(),
                ..Default::default()
            })
            .unwrap();
        }
        let branches = ["b1", "b2"]
            .map(|b| v1::KeptBranch {
                project_id: "p".into(),
                branch: b.into(),
                sha: sha(b),
                proof: "base".into(),
            })
            .to_vec();
        let held = crate::projects::git::write_lock(&repo).await;
        let waiting = Arc::new(tokio::sync::Notify::new());
        *state.projects.operations.before_lock.lock().unwrap() = Some(waiting.clone());
        let mut events = state.projects.events();
        let run = Method::CleanupRun(v1::CleanupRun {
            branches,
            ..Default::default()
        });
        let (request, mut rx) = request_of(&state, run).await;
        timeout(Duration::from_secs(5), request)
            .await
            .expect("réponse avant le lot");
        let batch = match reply(rx.recv().await.unwrap()) {
            response::Result::CleanupStarted(s) => s.batch_id,
            other => panic!("CleanupStarted attendu : {other:?}"),
        };
        timeout(Duration::from_secs(20), waiting.notified())
            .await
            .expect("verrou de l'emplacement attendu");
        timeout(Duration::from_secs(4), state.writes.close())
            .await
            .expect("barrière fermée dans le budget");
        let ended = async {
            loop {
                if let Some(v1::event::Kind::UpkeepChanged(u)) = events.recv().await.unwrap().kind
                    && u.batch_id == batch
                {
                    return;
                }
            }
        };
        timeout(Duration::from_secs(4), ended)
            .await
            .expect("lot fini dans le budget");
        assert!(
            !sha("b1").is_empty() && !sha("b2").is_empty(),
            "aucune branche supprimée"
        );
        drop(held);
    }

    /// `RankUpdate` dans `mutates()` (C11) : arrêt commencé, refusé en `db`, aucun rang posé.
    #[tokio::test]
    async fn rank_update_refused_during_shutdown() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let project = uuid::Uuid::now_v7().to_string();
        state
            .projects
            .db()
            .project_upsert(&crate::db::ProjectRow {
                id: project.clone(),
                name: "P".into(),
                kind: "git".into(),
                badge_color: "#8b5cf6".into(),
                ..Default::default()
            })
            .unwrap();
        let method = Method::RankUpdate(v1::RankUpdate {
            ranks: vec![v1::Rank {
                kind: "project".into(),
                id: project.clone(),
                value: 5.,
            }],
        });
        assert!(mutates(Some(&method)));
        state.writes.close().await;
        let (request, mut rx) = request_of(&state, method).await;
        request.await;
        match reply(rx.recv().await.unwrap()) {
            response::Result::Error(e) => assert_eq!(e.code, "db"),
            other => panic!("refus attendu : {other:?}"),
        }
        let rows = state.projects.db().projects().unwrap();
        assert_eq!(rows[0].group_rank, None);
    }

    /// `GitChanged` ne part qu'aux clients `git.v1`.
    #[test]
    fn git_changed_only_to_git_clients() {
        let changed = v1::Event {
            kind: Some(v1::event::Kind::GitChanged(v1::GitChanged::default())),
        };
        let git = ClientCaps {
            git: true,
            ..ClientCaps::default()
        };
        assert!(git.forwards(&changed));
        let others = ClientCaps {
            layout_named: true,
            layout_workspace: true,
            project: true,
            worktree: true,
            layout_tabs: true,
            git: false,
            forge: true,
            upkeep: true,
            agent: true,
        };
        assert!(!others.forwards(&changed));
        assert!(ClientCaps::from_hello(&[nyris_protocol::CAP_GIT.into()]).git);
    }

    /// `GitChanged{review|checks}` ne part qu'aux clients `forge.v1` ; les autres genres, aux clients
    /// `git.v1`.
    #[test]
    fn review_changed_only_to_forge_clients() {
        let of = |kind: &str| v1::Event {
            kind: Some(v1::event::Kind::GitChanged(v1::GitChanged {
                kinds: vec![kind.into()],
                ..Default::default()
            })),
        };
        let git = ClientCaps {
            git: true,
            ..ClientCaps::default()
        };
        let forge = ClientCaps {
            git: true,
            forge: true,
            ..ClientCaps::default()
        };
        for kind in ["review", "checks"] {
            assert!(!git.forwards(&of(kind)), "{kind}");
            assert!(forge.forwards(&of(kind)), "{kind}");
        }
        assert!(git.forwards(&of("refs")) && forge.forwards(&of("refs")));
        assert!(ClientCaps::from_hello(&[nyris_protocol::CAP_FORGE.into()]).forge);
    }

    /// `forge.v1` est annoncé, `ForgeStatus` étant servi (tâche 3).
    #[tokio::test]
    async fn hello_announces_forge_cap() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let (_client, ack, _phase) = accepted(&state, &[]).await;
        assert!(
            ack.capabilities
                .iter()
                .any(|c| c == nyris_protocol::CAP_FORGE),
            "{:?}",
            ack.capabilities
        );
    }

    /// `ForgeStatus` est servi hors de la barrière d'écriture ; un projet inconnu est refusé avant tout appel
    /// (aucun `gh` lancé ici).
    #[tokio::test]
    async fn forge_status_served() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        // Lecture du cache seul (`cached`, étiquettes du graphe) : même refus.
        for cached in [false, true] {
            let method = Method::ForgeStatus(v1::ForgeStatus {
                project_id: "absent".into(),
                cached,
            });
            assert!(!mutates(Some(&method)));
            let (request, mut rx) = request_of(&state, method).await;
            request.await;
            assert_eq!(
                error_code(reply(rx.recv().await.unwrap())),
                "unknown_project",
                "cached {cached}"
            );
        }
    }

    /// `UpkeepChanged` ne part qu'aux clients `workspace.upkeep.v1`.
    #[test]
    fn upkeep_changed_only_to_upkeep_clients() {
        let changed = v1::Event {
            kind: Some(v1::event::Kind::UpkeepChanged(v1::UpkeepChanged::default())),
        };
        let upkeep = ClientCaps::from_hello(&[nyris_protocol::CAP_UPKEEP.into()]);
        assert!(upkeep.upkeep && upkeep.forwards(&changed));
        let others = ClientCaps {
            layout_named: true,
            layout_workspace: true,
            project: true,
            worktree: true,
            layout_tabs: true,
            git: true,
            forge: true,
            upkeep: false,
            agent: true,
        };
        assert!(!others.forwards(&changed));
    }

    /// `AgentChanged` ne part qu'aux clients `agent.v1`.
    #[test]
    fn agent_changed_only_to_agent_clients() {
        let changed = v1::Event {
            kind: Some(v1::event::Kind::AgentChanged(v1::AgentChanged {
                terminal_ids: vec!["t".into()],
            })),
        };
        let agent = ClientCaps::from_hello(&[nyris_protocol::CAP_AGENT.into()]);
        assert!(agent.agent && agent.forwards(&changed));
        let others = ClientCaps {
            layout_named: true,
            layout_workspace: true,
            project: true,
            worktree: true,
            layout_tabs: true,
            git: true,
            forge: true,
            upkeep: true,
            agent: false,
        };
        assert!(!others.forwards(&changed));
    }

    /// Requêtes 85 et 86 (catalogue), 87 (états, vides) servies ; 88 refusé pour un terminal inconnu ;
    /// `AgentHookEvent` seul passe par la barrière.
    #[tokio::test]
    async fn agent_requests_routed() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        for method in [
            Method::AgentCatalogGet(Default::default()),
            Method::AgentDetect(v1::AgentDetect { force: true }),
        ] {
            assert!(!mutates(Some(&method)));
            let (request, mut rx) = request_of(&state, method).await;
            request.await;
            match reply(rx.recv().await.unwrap()) {
                response::Result::AgentReply(v1::AgentReply {
                    kind: Some(v1::agent_reply::Kind::Catalog(c)),
                }) => assert_eq!(c.agents.len(), 47),
                other => panic!("catalogue attendu : {other:?}"),
            }
        }
        let states = Method::AgentStatesGet(Default::default());
        assert!(!mutates(Some(&states)));
        let (request, mut rx) = request_of(&state, states).await;
        request.await;
        assert!(matches!(
            reply(rx.recv().await.unwrap()),
            response::Result::AgentReply(v1::AgentReply {
                kind: Some(v1::agent_reply::Kind::States(s)),
            }) if s.items.is_empty()
        ));
        let hook = Method::AgentHookEvent(Default::default());
        assert!(mutates(Some(&hook)));
        let (request, mut rx) = request_of(&state, hook).await;
        request.await;
        assert_eq!(
            error_code(reply(rx.recv().await.unwrap())),
            "not_an_agent_terminal"
        );
    }

    /// Requêtes 89 à 93 (J6b) routées : 90 à 93 passent par la barrière d'écriture, 89 non ; 89 et 90
    /// servies (tâche 3) ; 91 (tâche 8), 92 et 93 (tâche 7) : `not_found` pour un terminal inconnu ou
    /// sans rien en attente.
    #[tokio::test]
    async fn j6b_requests_routed() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let get = Method::AgentIntegrationGet(Default::default());
        assert!(!mutates(Some(&get)));
        let (request, mut rx) = request_of(&state, get).await;
        request.await;
        let response::Result::AgentIntegrations(list) = reply(rx.recv().await.unwrap()) else {
            panic!("AgentIntegrations attendu")
        };
        let agents: Vec<&str> = list.items.iter().map(|i| i.agent.as_str()).collect();
        assert_eq!(agents, ["claude", "codex"]);
        let set = Method::AgentIntegrationSet(Default::default());
        assert!(mutates(Some(&set)));
        let (request, mut rx) = request_of(&state, set).await;
        request.await;
        assert_eq!(
            error_code(reply(rx.recv().await.unwrap())),
            "invalid_argument"
        );
        let writes = [
            (Method::AgentLaunchNow(Default::default()), "not_found"),
            (Method::AgentResume(Default::default()), "not_found"),
            (Method::AgentBannerDismiss(Default::default()), "not_found"),
        ];
        for (method, code) in writes {
            let name = format!("{method:?}");
            assert!(mutates(Some(&method)), "{name}");
            let (request, mut rx) = request_of(&state, method).await;
            request.await;
            assert_eq!(error_code(reply(rx.recv().await.unwrap())), code, "{name}");
        }
    }

    /// `AgentIntegrationsChanged` ne part qu'aux clients `agent.v1`.
    #[test]
    fn integrations_changed_only_to_agent_clients() {
        let changed = v1::Event {
            kind: Some(v1::event::Kind::AgentIntegrationsChanged(
                v1::AgentIntegrationsChanged {},
            )),
        };
        let agent = ClientCaps::from_hello(&[nyris_protocol::CAP_AGENT.into()]);
        assert!(agent.forwards(&changed));
        let others = ClientCaps::from_hello(&[
            nyris_protocol::CAP_PROJECT.into(),
            nyris_protocol::CAP_WORKTREE.into(),
            nyris_protocol::CAP_GIT.into(),
            nyris_protocol::CAP_FORGE.into(),
            nyris_protocol::CAP_UPKEEP.into(),
        ]);
        assert!(!others.forwards(&changed));
    }

    /// `agent.v1` est annoncé, les états se lisant (J6a).
    #[tokio::test]
    async fn capabilities_announce_agent() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let (_client, ack, _phase) = accepted(&state, &[]).await;
        assert!(
            ack.capabilities
                .iter()
                .any(|c| c == nyris_protocol::CAP_AGENT)
        );
    }

    /// `PortKill` et `SpaceScan` passent par la barrière d'écriture ; `PortsList` et `SpaceReportGet` non.
    #[test]
    fn port_kill_mutates() {
        assert!(mutates(Some(&Method::PortKill(Default::default()))));
        assert!(!mutates(Some(&Method::PortsList(Default::default()))));
        assert!(mutates(Some(&Method::SpaceScan(Default::default()))));
        assert!(!mutates(Some(&Method::SpaceReportGet(Default::default()))));
    }

    /// `GitWatch` et `GitStatusGet` sont servis, hors de la barrière d'écriture : un ensemble suivi
    /// accepté, un espace inconnu refusé.
    #[tokio::test]
    async fn git_watch_and_status_served() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        for (method, code) in [
            (Method::GitWatch(Default::default()), None),
            (
                Method::GitStatusGet(Default::default()),
                Some("unknown_workspace"),
            ),
        ] {
            assert!(!mutates(Some(&method)), "{method:?}");
            let (request, mut rx) = request_of(&state, method).await;
            request.await;
            match (reply(rx.recv().await.unwrap()), code) {
                (response::Result::Ok(_), None) => {}
                (response::Result::Error(e), Some(code)) => assert_eq!(e.code, code),
                (other, _) => panic!("{code:?} attendu : {other:?}"),
            }
        }
    }

    /// Méthodes 65 à 69 (J5c) : hors de la barrière d'écriture ; ouvrir pour un espace inconnu est refusé
    /// (`unknown_workspace`), un graphe inconnu a expiré (`not_found`, chercher aussi), un détail sans sha
    /// hexadécimal est refusé avant toute lecture (`invalid_argument`), un aperçu sans `ours` ni `theirs`
    /// aussi.
    #[tokio::test]
    async fn graph_requests_routed() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let methods = [
            (
                Method::GitGraphOpen(Default::default()),
                "unknown_workspace",
            ),
            (Method::GitGraphRows(Default::default()), "not_found"),
            (Method::GitGraphSearch(Default::default()), "not_found"),
            (Method::GitCommitGet(Default::default()), "invalid_argument"),
            (
                Method::GitMergePreview(Default::default()),
                "invalid_argument",
            ),
        ];
        for (method, code) in methods {
            assert!(!mutates(Some(&method)), "{method:?}");
            let (request, mut rx) = request_of(&state, method).await;
            request.await;
            assert_eq!(error_code(reply(rx.recv().await.unwrap())), code);
        }
    }

    /// `WorkItemSearch` (hors de la barrière) et `WorkspaceCreate` depuis une PR ou un ticket (sous elle,
    /// l'hébergeur lu dans la tâche) sont servis depuis T11 : plus aucun `unsupported`.
    #[tokio::test]
    async fn forge_requests_routed() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let methods = [
            (Method::WorkItemSearch(Default::default()), false),
            (
                Method::WorkspaceCreate(v1::WorkspaceCreate {
                    from_review: "github:412".into(),
                    ..Default::default()
                }),
                true,
            ),
            (
                Method::WorkspaceCreate(v1::WorkspaceCreate {
                    from_issue: "gitlab:45".into(),
                    ..Default::default()
                }),
                true,
            ),
        ];
        for (method, writes) in methods {
            assert_eq!(mutates(Some(&method)), writes, "{method:?}");
            let (request, mut rx) = request_of(&state, method).await;
            request.await;
            assert_ne!(error_code(reply(rx.recv().await.unwrap())), "unsupported");
        }
    }

    /// `ReviewAction` hors de `mutates()` (comme `ProjectClone`) : l'appel au faux `gh` en vol (bloqué), le
    /// côté écriture de la barrière s'obtient sous 1 s ; l'action finit ensuite.
    #[tokio::test]
    async fn review_action_does_not_hold_the_gate() {
        use crate::forge::review;
        let action = v1::ReviewAction {
            project_id: "p0".into(),
            number: 7,
            kind: v1::ReviewActionKind::Comment.into(),
            body: "Bonjour".into(),
            ..Default::default()
        };
        assert!(!mutates(Some(&Method::ReviewAction(action.clone()))));
        assert!(!mutates(Some(&Method::ReviewGet(Default::default()))));
        let e = review::tests::ready(serde_json::json!({ "wait_for": "suite" })).await;
        let writes = WriteGate::default();
        let ctx = review::tests::ctx_of(&e, writes.clone());
        let pending = tokio::spawn(async move { review::action(&ctx, action).await });
        let posted = || {
            e.calls()
                .iter()
                .any(|c| c["args"].to_string().contains("--method=POST"))
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !posted() {
            assert!(std::time::Instant::now() < deadline, "POST jamais lancé");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let held = tokio::time::timeout(Duration::from_secs(1), writes.hold()).await;
        assert!(held.is_ok(), "barrière tenue pendant l'appel");
        drop(held);
        std::fs::write(e.fake.path("suite"), "").unwrap();
        pending.await.unwrap().unwrap();
    }

    /// `ForgeRefresh` (bras 77) : servi hors de la barrière, rend aussitôt ; sans espace ni projet,
    /// `invalid_argument` ; inconnus, `unknown_workspace` / `unknown_project`.
    #[tokio::test]
    async fn forge_refresh_served() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let cases = [
            (v1::ForgeRefresh::default(), "invalid_argument"),
            (
                v1::ForgeRefresh {
                    workspace_id: "absent".into(),
                    ..Default::default()
                },
                "unknown_workspace",
            ),
            (
                v1::ForgeRefresh {
                    project_id: "absent".into(),
                    ..Default::default()
                },
                "unknown_project",
            ),
        ];
        for (req, code) in cases {
            let method = Method::ForgeRefresh(req);
            assert!(!mutates(Some(&method)));
            let (request, mut rx) = request_of(&state, method).await;
            request.await;
            assert_eq!(error_code(reply(rx.recv().await.unwrap())), code);
        }
    }

    /// `ForgeRefresh` d'un projet dont l'hébergeur n'est pas encore détecté : rend aussitôt, détecte, puis
    /// demande la relecture (jamais oubliée).
    #[tokio::test]
    async fn forge_refresh_before_detection_detects_then_refreshes() {
        let dir = tempfile::tempdir().unwrap();
        crate::projects::git::set_env(crate::projects::test_git::isolated_env(dir.path()));
        let state = bare_state(dir.path());
        let root = crate::projects::test_git::repo(dir.path());
        crate::projects::test_git::sh_git(
            &root,
            &[
                "config",
                "remote.origin.url",
                "https://github.com/o/refresh-first",
            ],
        );
        let project = uuid::Uuid::now_v7().to_string();
        {
            let db = state.projects.db();
            db.project_upsert(&crate::db::ProjectRow {
                id: project.clone(),
                name: "P".into(),
                kind: "git".into(),
                ..Default::default()
            })
            .unwrap();
            db.checkout_upsert(&crate::db::CheckoutRow {
                id: format!("c-{project}"),
                project_id: project.clone(),
                host_id: "local".into(),
                path: root.display().to_string(),
                ..Default::default()
            })
            .unwrap();
        }
        assert_eq!(state.projects.forge_of(&project), None);
        let req = v1::ForgeRefresh {
            project_id: project.clone(),
            ..Default::default()
        };
        let (request, mut rx) = request_of(&state, Method::ForgeRefresh(req)).await;
        request.await;
        assert!(matches!(
            reply(rx.recv().await.unwrap()),
            response::Result::Ok(_)
        ));
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut asked = false;
        while !asked {
            assert!(
                std::time::Instant::now() < deadline,
                "jamais détecté puis demandé"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
            asked = state.projects.forge_of(&project).is_some()
                && crate::forge::exec::forge().peek_refresh(&project);
        }
        assert_eq!(
            state.projects.forge_of(&project).unwrap().repo,
            "o/refresh-first"
        );
    }

    /// `GitUndo` est servi sous la barrière d'écriture : journal vide, `nothing_to_undo`.
    #[tokio::test]
    async fn git_undo_served() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let method = Method::GitUndo(Default::default());
        assert!(mutates(Some(&method)));
        let (request, mut rx) = request_of(&state, method).await;
        request.await;
        assert_eq!(
            error_code(reply(rx.recv().await.unwrap())),
            "nothing_to_undo"
        );
    }

    /// `GitStage`, `GitDiscard` et `GitCommit` sont servis sous la barrière d'écriture : un espace inconnu
    /// est refusé (`unknown_workspace`), un bloc compris (J5b, il passe par `gesture_guard`).
    #[tokio::test]
    async fn git_stage_discard_commit_served() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let paths = vec!["f".to_owned()];
        let hunk = Some(v1::HunkRef::default());
        let methods = [
            (
                Method::GitStage(v1::GitStage {
                    paths: paths.clone(),
                    ..Default::default()
                }),
                "unknown_workspace",
            ),
            (
                Method::GitDiscard(v1::GitDiscard {
                    paths: paths.clone(),
                    ..Default::default()
                }),
                "unknown_workspace",
            ),
            (
                Method::GitCommit(v1::GitCommit {
                    message: "m".into(),
                    ..Default::default()
                }),
                "unknown_workspace",
            ),
            (
                Method::GitStage(v1::GitStage {
                    paths: paths.clone(),
                    hunk: hunk.clone(),
                    ..Default::default()
                }),
                "unknown_workspace",
            ),
            (
                Method::GitDiscard(v1::GitDiscard {
                    paths,
                    hunk,
                    ..Default::default()
                }),
                "unknown_workspace",
            ),
        ];
        for (method, code) in methods {
            assert!(mutates(Some(&method)), "{method:?}");
            let (request, mut rx) = request_of(&state, method).await;
            request.await;
            assert_eq!(error_code(reply(rx.recv().await.unwrap())), code);
        }
    }

    /// Méthodes 52 (`GitRemoteOp`) et 53 (`GitRefOp`) de `git.v1` : servies, par la barrière d'écriture.
    #[tokio::test]
    async fn git_requests_routed() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let fetch = v1::GitRemoteOp {
            kind: v1::GitRemoteKind::Fetch.into(),
            ..Default::default()
        };
        let methods = [
            (Method::GitRemoteOp(Default::default()), "invalid_argument"),
            (Method::GitRemoteOp(fetch), "unknown_workspace"),
            (Method::GitRefOp(Default::default()), "invalid_argument"),
        ];
        for (method, code) in methods {
            assert!(mutates(Some(&method)), "{method:?}");
            let (request, mut rx) = request_of(&state, method).await;
            request.await;
            assert_eq!(error_code(reply(rx.recv().await.unwrap())), code);
        }
    }

    /// Méthodes 61 et 62 de J5b : servies (espace inconnu refusé) ; `ReviewNoteSet` et
    /// `GitConflictResolve` passent par la barrière d'écriture, les lectures non. Les lectures du diff
    /// (58 à 60) et `GitConflictGet` non plus.
    #[tokio::test]
    async fn j5b_requests_routed() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        for read in [
            Method::GitDiffList(Default::default()),
            Method::GitDiffFile(Default::default()),
            Method::GitBlobGet(Default::default()),
        ] {
            assert!(!mutates(Some(&read)), "{read:?}");
        }
        assert!(!mutates(Some(&Method::GitConflictGet(Default::default()))));
        assert!(mutates(Some(&Method::GitConflictResolve(
            Default::default()
        ))));
        let methods = [
            (Method::ReviewNoteList(Default::default()), false),
            (Method::ReviewNoteSet(Default::default()), true),
        ];
        for (method, writes) in methods {
            assert_eq!(mutates(Some(&method)), writes, "{method:?}");
            let (request, mut rx) = request_of(&state, method).await;
            request.await;
            assert_eq!(
                error_code(reply(rx.recv().await.unwrap())),
                "unknown_workspace"
            );
        }
    }

    /// `ReviewNoteSet` de `note` dans `w`, sa réponse.
    async fn note_set(state: &Arc<State>, set: v1::ReviewNoteSet) -> response::Result {
        let (request, mut rx) = request_of(state, Method::ReviewNoteSet(set)).await;
        request.await;
        reply(rx.recv().await.unwrap())
    }

    fn valid_note() -> v1::ReviewNote {
        v1::ReviewNote {
            path: "src/a.rs".into(),
            side: "new".into(),
            line_start: 40,
            line_end: 52,
            body: "  à revoir\n".into(),
            ..Default::default()
        }
    }

    /// Seul un préfixe de lecteur (lettre ASCII puis `:`) est refusé ; `1:x` ou `_:x` sont des noms
    /// Unix légaux.
    #[test]
    fn note_path_drive_only() {
        assert!(note_path_ok("1:x"));
        assert!(note_path_ok("_:b.txt"));
        assert!(!note_path_ok("C:x"));
        assert!(!note_path_ok("a:b.txt"));
    }

    /// Bras 62 : chaque règle refuse (`invalid_argument`), sans rien écrire ; une note valide est
    /// gardée (corps rogné, `diff`, `open`) et rendue avec la liste ; `GitChanged{notes}` part.
    #[tokio::test]
    async fn note_validation() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        add_workspace(&state, dir.path());
        let set = |note: v1::ReviewNote| v1::ReviewNoteSet {
            workspace_id: "w".into(),
            note: Some(note),
            ..Default::default()
        };
        let n = valid_note;
        let bad = [
            v1::ReviewNote {
                side: "both".into(),
                ..n()
            },
            v1::ReviewNote {
                line_start: 53,
                ..n()
            },
            v1::ReviewNote {
                line_start: 0,
                ..n()
            },
            v1::ReviewNote { line_end: 0, ..n() },
            v1::ReviewNote {
                body: " \n\t".into(),
                ..n()
            },
            v1::ReviewNote {
                body: "x".repeat(64 * 1024 + 1),
                ..n()
            },
            v1::ReviewNote {
                path: String::new(),
                ..n()
            },
            v1::ReviewNote {
                path: "/etc/passwd".into(),
                ..n()
            },
            v1::ReviewNote {
                path: "\\srv\\x".into(),
                ..n()
            },
            v1::ReviewNote {
                path: "C:/x".into(),
                ..n()
            },
            v1::ReviewNote {
                path: "a/../../x".into(),
                ..n()
            },
            v1::ReviewNote {
                path: "a\\..\\x".into(),
                ..n()
            },
            v1::ReviewNote {
                path: "a\0b".into(),
                ..n()
            },
            v1::ReviewNote {
                path: "a/".repeat(2049),
                ..n()
            },
            v1::ReviewNote {
                state: "done".into(),
                ..n()
            },
            v1::ReviewNote {
                source: "forge".into(),
                ..n()
            },
        ];
        for note in bad {
            let r = note_set(&state, set(note.clone())).await;
            assert_eq!(error_code(r), "invalid_argument", "{note:?}");
        }
        // Ni note ni `ids` ; état inconnu par `ids` ; note inconnue de l'espace.
        let empty = v1::ReviewNoteSet {
            workspace_id: "w".into(),
            ..Default::default()
        };
        assert_eq!(
            error_code(note_set(&state, empty).await),
            "invalid_argument"
        );
        let ids = v1::ReviewNoteSet {
            workspace_id: "w".into(),
            ids: vec!["x".into()],
            state: "done".into(),
            ..Default::default()
        };
        assert_eq!(error_code(note_set(&state, ids).await), "invalid_argument");
        let stranger = v1::ReviewNote {
            id: "inconnue".into(),
            ..n()
        };
        assert_eq!(
            error_code(note_set(&state, set(stranger)).await),
            "invalid_argument"
        );
        let unknown = v1::ReviewNoteSet {
            workspace_id: "z".into(),
            ..set(n())
        };
        assert_eq!(
            error_code(note_set(&state, unknown).await),
            "unknown_workspace"
        );
        assert!(state.projects.db().notes_list("w").unwrap().is_empty());
        let mut events = state.projects.events();
        // Tout le fichier : lignes 0 et 0.
        let file = v1::ReviewNote {
            line_start: 0,
            line_end: 0,
            ..n()
        };
        assert!(matches!(
            note_set(&state, set(file)).await,
            response::Result::ReviewNotes(_)
        ));
        let response::Result::ReviewNotes(list) = note_set(&state, set(n())).await else {
            panic!("liste attendue");
        };
        assert_eq!(list.workspace_id, "w");
        let got = &list.notes[1];
        assert_eq!(
            (got.body.as_str(), got.source.as_str(), got.state.as_str()),
            ("à revoir", "diff", "open")
        );
        assert_eq!((got.line_start, got.line_end), (40, 52));
        let changed = events.try_recv().unwrap();
        assert_eq!(
            changed.kind,
            Some(v1::event::Kind::GitChanged(v1::GitChanged {
                workspace_id: "w".into(),
                checkout_id: "c".into(),
                kinds: vec!["notes".into()],
            }))
        );
        // `ids` + `resolved`, puis suppression.
        let id = got.id.clone();
        let resolve = v1::ReviewNoteSet {
            workspace_id: "w".into(),
            ids: vec![id.clone()],
            state: "resolved".into(),
            ..Default::default()
        };
        let response::Result::ReviewNotes(list) = note_set(&state, resolve).await else {
            panic!("liste attendue");
        };
        assert_eq!(list.notes[1].state, "resolved");
        let delete = v1::ReviewNoteSet {
            workspace_id: "w".into(),
            note: Some(v1::ReviewNote {
                id,
                ..Default::default()
            }),
            delete: true,
            ..Default::default()
        };
        let response::Result::ReviewNotes(list) = note_set(&state, delete).await else {
            panic!("liste attendue");
        };
        assert_eq!(list.notes.len(), 1);
        let (request, mut rx) = request_of(
            &state,
            Method::ReviewNoteList(v1::ReviewNoteList {
                workspace_id: "w".into(),
            }),
        )
        .await;
        request.await;
        assert!(
            matches!(reply(rx.recv().await.unwrap()), response::Result::ReviewNotes(l) if l.notes.len() == 1)
        );
    }

    /// 200 notes ouvertes : la suivante est refusée (`invalid_argument`, « too many notes »).
    #[tokio::test]
    async fn notes_capped() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        add_workspace(&state, dir.path());
        let set = || v1::ReviewNoteSet {
            workspace_id: "w".into(),
            note: Some(valid_note()),
            ..Default::default()
        };
        for _ in 0..db::scm::NOTES_MAX {
            assert!(matches!(
                note_set(&state, set()).await,
                response::Result::ReviewNotes(_)
            ));
        }
        match note_set(&state, set()).await {
            response::Result::Error(e) => {
                assert_eq!(
                    (e.code.as_str(), e.message.as_str()),
                    ("invalid_argument", "too many notes")
                )
            }
            other => panic!("refus attendu : {other:?}"),
        }
        let ids = v1::ReviewNoteSet {
            workspace_id: "w".into(),
            ids: vec!["x".into(); db::scm::NOTES_MAX as usize + 1],
            state: "resolved".into(),
            ..Default::default()
        };
        assert_eq!(error_code(note_set(&state, ids).await), "invalid_argument");
    }

    /// `ScanFolder` de `root`, en groupe.
    fn scan_method(root: &Path) -> Method {
        Method::ScanFolder(v1::ScanFolder {
            path: root.display().to_string(),
            dry_run: false,
            as_group: true,
            group_id: String::new(),
        })
    }

    /// `method` traitée par `handle` ; sa réponse arrive sur le récepteur rendu.
    async fn request_of(
        state: &Arc<State>,
        method: Method,
    ) -> (
        impl std::future::Future<Output = ()> + Send + 'static,
        mpsc::Receiver<Envelope>,
    ) {
        let (tx, rx) = mpsc::channel(4);
        let conn = ConnHandle {
            tx,
            id: 1,
            kind: ClientKind::Cli,
            caps: ClientCaps::default(),
        };
        let permit = conn.tx.clone().reserve_owned().await.unwrap();
        let request = v1::Request {
            id: 9,
            method: Some(method),
        };
        (handle(request, state.clone(), conn, permit), rx)
    }

    /// Dépôts `root/a`, `root/b`, `root/c` ; le `git` des requêtes s'arrête dans `b` jusqu'à ce que
    /// `<dir>/bin/go` existe (rendu).
    #[cfg(unix)]
    fn parked_scan(dir: &Path) -> (PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let mut env = crate::projects::test_git::isolated_env(dir);
        let root = dir.join("travail");
        for name in ["a", "b", "c"] {
            std::fs::create_dir_all(root.join(name)).unwrap();
            crate::projects::test_git::sh_git(&root.join(name), &["init", "-q"]);
        }
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let real = std::process::Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap();
        let real = String::from_utf8(real.stdout).unwrap();
        let go = bin.join("go");
        let script = format!(
            "#!/bin/sh\ncase \"$(pwd -P)\" in */b) while [ ! -e '{}' ]; do sleep 0.05; done;; esac\nexec '{}' \"$@\"\n",
            go.display(),
            real.trim()
        );
        std::fs::write(bin.join("git"), script).unwrap();
        std::fs::set_permissions(bin.join("git"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        env.push(("PATH".into(), path));
        crate::projects::git::set_env(env);
        (root, go)
    }

    /// Attend que les projets en base vérifient `ok` (relus à chaque `ProjectsChanged`).
    #[cfg(unix)]
    async fn until_projects(state: &State, what: &str, ok: impl Fn(&[db::ProjectRow]) -> bool) {
        let mut events = state.projects.events();
        let met = timeout(Duration::from_secs(20), async {
            while !ok(&state.projects.db().projects().unwrap()) {
                let _ = events.recv().await;
            }
        });
        met.await.unwrap_or_else(|_| panic!("jamais : {what}"));
    }

    /// Le client part en plein ajout (`a` écrit, `b` en cours) : l'ajout va au bout, chaque projet
    /// rangé dans le groupe du dossier (règle du contrôleur, tour de correction 1 de J3d T2).
    #[cfg(unix)]
    #[tokio::test]
    async fn scan_outlives_its_requester() {
        let dir = tempfile::tempdir().unwrap();
        let (root, go) = parked_scan(dir.path());
        let state = bare_state(dir.path());
        let (request, _rx) = request_of(&state, scan_method(&root)).await;
        let requester = tokio::spawn(request);
        until_projects(&state, "a ajouté", |p| p.len() == 1).await;
        requester.abort();
        let _ = requester.await;
        std::fs::write(&go, "").unwrap();
        until_projects(&state, "a, b et c ajoutés", |p| p.len() == 3).await;
        let groups = state.projects.db().groups().unwrap();
        assert_eq!(groups.len(), 1);
        let projects = state.projects.db().projects().unwrap();
        assert!(
            projects
                .iter()
                .all(|p| p.group_id.as_deref() == Some(groups[0].id.as_str())),
            "{projects:?}"
        );
    }

    /// L'arrêt commence en plein ajout : l'étape 4 de `run` finit sans attendre le dépôt en cours,
    /// aucun projet hors du groupe ; le client reçoit ce qui est fait (`a`), `b` et `c` dits non
    /// ajoutés (règle du contrôleur, tour de correction 1 de J3d T2).
    #[cfg(unix)]
    #[tokio::test]
    async fn shutdown_mid_scan_stops_promptly() {
        let dir = tempfile::tempdir().unwrap();
        let (root, go) = parked_scan(dir.path());
        let state = bare_state(dir.path());
        let (request, mut rx) = request_of(&state, scan_method(&root)).await;
        let requester = tokio::spawn(request);
        until_projects(&state, "a ajouté", |p| p.len() == 1).await;
        let ctx = state.op_ctx();
        let stopped = timeout(Duration::from_secs(10), async {
            operations::shutdown(&ctx).await;
            state.writes.close().await;
            operations::abandon_launches(&ctx).await;
        })
        .await;
        // Le faux git rendu quoi qu'il arrive : aucun processus ne reste.
        std::fs::write(&go, "").unwrap();
        assert!(stopped.is_ok(), "arrêt retenu par le parcours");
        requester.await.unwrap();
        let done = match reply(rx.recv().await.unwrap()) {
            response::Result::FolderScan(done) => done,
            other => panic!("ajout partiel attendu : {other:?}"),
        };
        assert_eq!(done.added, [root.join("a").display().to_string()]);
        assert_eq!(done.warnings, ["b\tdb", "c\tdb"]);
        let projects = state.projects.db().projects().unwrap();
        assert_eq!(projects.len(), 1);
        assert!(projects[0].group_id.is_some(), "{projects:?}");
    }

    /// Le client part en pleine création : elle va au bout (dépôt et projet) et publie
    /// `ProjectsChanged`.
    #[tokio::test]
    async fn mutation_outlives_its_requester() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let (parent, lock) = parked_target(dir.path()).await;
        let mut events = state.projects.events();
        let (request, _rx) = create_request(&state, &parent).await;
        let requester = tokio::spawn(request);
        until_gate_held(&state).await;
        requester.abort();
        let _ = requester.await;
        drop(lock);
        let published = timeout(Duration::from_secs(20), async {
            loop {
                if let Ok(v1::Event {
                    kind: Some(v1::event::Kind::ProjectsChanged(_)),
                }) = events.recv().await
                {
                    return;
                }
            }
        })
        .await;
        assert!(published.is_ok(), "création interrompue avec son client");
        assert_eq!(state.projects.db().projects().unwrap().len(), 1);
        crate::projects::test_git::sh_git(&parent.join("neuf"), &["rev-parse", "HEAD"]);
    }

    /// L'arrêt (sa barrière, étape 4) attend la mutation en cours, qui répond.
    #[tokio::test]
    async fn shutdown_waits_for_running_mutation() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let (parent, lock) = parked_target(dir.path()).await;
        let (request, mut rx) = create_request(&state, &parent).await;
        let requester = tokio::spawn(request);
        assert!(
            until_gate_held(&state).await,
            "mutation hors de la barrière"
        );
        let close = tokio::spawn({
            let state = state.clone();
            async move { state.writes.close().await }
        });
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        assert!(!close.is_finished(), "l'arrêt n'attend pas la mutation");
        drop(lock);
        close.await.unwrap();
        assert!(requester.is_finished() || requester.await.is_ok());
        match reply(rx.recv().await.unwrap()) {
            response::Result::Created(c) => assert!(!c.already_known),
            other => panic!("création attendue : {other:?}"),
        }
    }

    /// Projet `p`, checkout `c` et espace `w` dans `path`.
    fn add_workspace(state: &State, path: &Path) {
        let db = state.projects.db();
        db.project_upsert(&db::ProjectRow {
            id: "p".into(),
            name: "p".into(),
            kind: "folder".into(),
            ..Default::default()
        })
        .unwrap();
        db.checkout_upsert(&db::CheckoutRow {
            id: "c".into(),
            project_id: "p".into(),
            host_id: "local".into(),
            path: path.display().to_string(),
            ..Default::default()
        })
        .unwrap();
        db.workspace_upsert(&db::WorkspaceRow {
            id: "w".into(),
            checkout_id: Some("c".into()),
            path: path.display().to_string(),
            kind: "folder".into(),
            instance_id: "i".into(),
            origin: "nyris".into(),
            ..Default::default()
        })
        .unwrap();
    }

    /// `WorkspaceActivate` achevé après le départ de son client : la connexion n'est pas inscrite
    /// active (elle ne le serait plus jamais retirée, et l'espace ne deviendrait plus non lu).
    #[tokio::test]
    async fn activate_after_disconnect_leaves_no_active_entry() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        add_workspace(&state, dir.path());
        let (tx, rx) = mpsc::channel(4);
        let conn = ConnHandle {
            tx,
            id: 5,
            kind: ClientKind::Cli,
            caps: ClientCaps::default(),
        };
        let permit = conn.tx.clone().reserve_owned().await.unwrap();
        // Client parti : l'écrivain a fermé sa file, puis `disconnected` est passé.
        drop(rx);
        state.projects.disconnected(5);
        let request = v1::Request {
            id: 9,
            method: Some(Method::WorkspaceActivate(v1::WorkspaceActivate {
                workspace_id: "w".into(),
            })),
        };
        handle(request, state.clone(), conn, permit).await;
        assert!(!state.projects.active.lock().unwrap().contains_key(&5));
    }

    /// Client accepté par `connection` sur `state`, avec les capacités `caps`, et son `HelloAck`. La
    /// phase rendue doit vivre autant que le client.
    async fn accepted(
        state: &Arc<State>,
        caps: &[&str],
    ) -> (tokio::io::DuplexStream, v1::HelloAck, watch::Sender<Phase>) {
        let (mut client, server) = tokio::io::duplex(1 << 16);
        let (phase, phase_rx) = watch::channel(Phase::Running);
        tokio::spawn(connection(Box::new(server), state.clone(), phase_rx));
        let hello = Kind::Hello(v1::Hello {
            protocol_version: PROTOCOL_VERSION,
            capabilities: caps.iter().map(|&c| c.into()).collect(),
            auth: Some(Auth::LocalToken(state.token.to_vec())),
            ..Default::default()
        });
        write_frame(&mut client, &Envelope { kind: Some(hello) })
            .await
            .unwrap();
        match read_frame::<_, Envelope>(&mut client).await.unwrap() {
            Some(Envelope {
                kind: Some(Kind::HelloAck(ack)),
            }) => (client, ack, phase),
            other => panic!("HelloAck attendu : {other:?}"),
        }
    }

    /// Réponse à la requête `id` (les événements intercalés sont sautés).
    async fn answer(client: &mut tokio::io::DuplexStream, id: u64) -> response::Result {
        loop {
            match read_frame::<_, Envelope>(client).await.unwrap() {
                Some(Envelope {
                    kind:
                        Some(Kind::Response(v1::Response {
                            id: got,
                            result: Some(r),
                        })),
                }) if got == id => return r,
                Some(Envelope {
                    kind: Some(Kind::Event(_)),
                }) => {}
                other => panic!("réponse {id} attendue : {other:?}"),
            }
        }
    }

    #[tokio::test]
    async fn hello_announces_worktree_cap() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let (_client, ack, _phase) = accepted(&state, &[]).await;
        assert!(
            ack.capabilities
                .iter()
                .any(|c| c == nyris_protocol::CAP_WORKTREE),
            "{:?}",
            ack.capabilities
        );
    }

    /// Chaque requête 33–44 a sa réponse (encore `unknown_method`, sauf l'annulation d'une opération
    /// inconnue : `not_found`, une URL vide : `invalid_url`, et ce qui vise un projet ou un espace inconnu :
    /// `unknown_*`), et la connexion sert encore.
    #[tokio::test]
    async fn worktree_requests_are_routed() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let (mut client, _ack, _phase) = accepted(&state, &[nyris_protocol::CAP_WORKTREE]).await;
        let methods = [
            Method::OperationCancel(v1::OperationCancel::default()),
            Method::WorkspaceCreate(v1::WorkspaceCreate::default()),
            Method::WorkspaceCreatePreview(v1::WorkspaceCreatePreview::default()),
            Method::RefSearch(v1::RefSearch::default()),
            Method::WorkspaceDeleteCheck(v1::WorkspaceDeleteCheck::default()),
            Method::WorkspaceDelete(v1::WorkspaceDelete::default()),
            Method::BranchDelete(v1::BranchDelete::default()),
            Method::ProjectClone(v1::ProjectClone::default()),
            Method::ProjectSettingsGet(v1::ProjectSettingsGet::default()),
            Method::ProjectSettingsSet(v1::ProjectSettingsSet::default()),
            Method::HookTrust(v1::HookTrust::default()),
            Method::SetupRun(v1::SetupRun::default()),
        ];
        for (id, method) in (33..).zip(methods) {
            let request = Kind::Request(v1::Request {
                id,
                method: Some(method),
            });
            write_frame(
                &mut client,
                &Envelope {
                    kind: Some(request),
                },
            )
            .await
            .unwrap();
            let want = match id {
                33 => "not_found",
                34..=36 | 39 | 41..=43 => "unknown_project",
                37 | 38 | 44 => "unknown_workspace",
                40 => "invalid_url",
                _ => "unknown_method",
            };
            match answer(&mut client, id).await {
                response::Result::Error(e) => assert_eq!(e.code, want, "requête {id}"),
                other => panic!("requête {id} : erreur attendue, {other:?}"),
            }
        }
        let status = Kind::Request(v1::Request {
            id: 99,
            method: Some(Method::GetStatus(v1::GetStatus {})),
        });
        write_frame(&mut client, &Envelope { kind: Some(status) })
            .await
            .unwrap();
        assert!(matches!(
            answer(&mut client, 99).await,
            response::Result::Status(_)
        ));
    }

    /// Progression et fin d'une opération : seulement au client qui annonce les worktrees.
    #[tokio::test]
    async fn operation_events_need_worktree_cap() {
        use nyris_protocol::{CAP_PROJECT, CAP_WORKTREE};
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let (mut old, _, _old_phase) = accepted(&state, &[CAP_PROJECT]).await;
        let (mut new, _, _new_phase) = accepted(&state, &[CAP_PROJECT, CAP_WORKTREE]).await;
        let op = projects::operations::start(&state.projects, v1::Operation::default()).unwrap();
        op.progress("Création", None, "");
        op.done(Ok(v1::OperationResult::default()));
        for (client, want) in [(&mut old, [0, 0]), (&mut new, [1, 1])] {
            let (mut seen, mut changes) = ([0, 0], 0);
            // Début et fin : la seconde annonce suit `OperationDone`.
            while changes < 2 {
                match read_frame::<_, Envelope>(client).await.unwrap() {
                    Some(Envelope {
                        kind: Some(Kind::Event(event)),
                    }) => match event.kind {
                        Some(v1::event::Kind::OperationProgress(_)) => seen[0] += 1,
                        Some(v1::event::Kind::OperationDone(_)) => seen[1] += 1,
                        Some(v1::event::Kind::ProjectsChanged(_)) => changes += 1,
                        _ => {}
                    },
                    other => panic!("évènement attendu : {other:?}"),
                }
            }
            assert_eq!(seen, want);
        }
    }

    /// Envoie `LayoutSet` et rend sa réponse ; les `LayoutChanged` lus en chemin vont dans `seen`.
    async fn layout_set(
        client: &mut tokio::io::DuplexStream,
        id: u64,
        set: v1::LayoutSet,
        seen: &mut Vec<v1::LayoutChanged>,
    ) -> response::Result {
        let request = Kind::Request(v1::Request {
            id,
            method: Some(Method::LayoutSet(set)),
        });
        write_frame(
            client,
            &Envelope {
                kind: Some(request),
            },
        )
        .await
        .unwrap();
        loop {
            match read_frame::<_, Envelope>(client).await.unwrap() {
                Some(Envelope {
                    kind:
                        Some(Kind::Response(v1::Response {
                            id: got,
                            result: Some(r),
                        })),
                }) if got == id => return r,
                Some(Envelope {
                    kind: Some(Kind::Event(event)),
                }) => {
                    if let Some(v1::event::Kind::LayoutChanged(l)) = event.kind {
                        seen.push(l);
                    }
                }
                other => panic!("réponse {id} attendue : {other:?}"),
            }
        }
    }

    /// Lit les événements jusqu'au `LayoutChanged` de `name` (déjà dans `seen` ou à venir).
    async fn until_changed(
        client: &mut tokio::io::DuplexStream,
        name: &str,
        seen: &mut Vec<v1::LayoutChanged>,
    ) {
        while !seen.iter().any(|l| l.name == name) {
            if let Some(Envelope {
                kind: Some(Kind::Event(event)),
            }) = read_frame::<_, Envelope>(client).await.unwrap()
                && let Some(v1::event::Kind::LayoutChanged(l)) = event.kind
            {
                seen.push(l);
            }
        }
    }

    fn set(name: &str, tree: &str, expected: Option<u64>) -> v1::LayoutSet {
        v1::LayoutSet {
            tree_json: tree.into(),
            expected_version: expected,
            name: name.into(),
        }
    }

    fn error_code(result: response::Result) -> String {
        match result {
            response::Result::Error(e) => e.code,
            other => panic!("erreur attendue : {other:?}"),
        }
    }

    /// Capacités d'une app J3 : tout sauf `layout.tabs.v1`.
    const J3_CAPS: &[&str] = &[
        nyris_protocol::CAP_LAYOUT_NAMED,
        nyris_protocol::CAP_PROJECT,
        nyris_protocol::CAP_LAYOUT_WORKSPACE,
        nyris_protocol::CAP_WORKTREE,
    ];

    #[tokio::test]
    async fn hello_announces_tabs_cap() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let (_client, ack, _phase) = accepted(&state, &[]).await;
        assert!(
            ack.capabilities
                .iter()
                .any(|c| c == nyris_protocol::CAP_LAYOUT_TABS),
            "{:?}",
            ack.capabilities
        );
    }

    /// `git.v1` est annoncé, le statut étant servi (tâche 4).
    #[tokio::test]
    async fn hello_announces_git_cap() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let (_client, ack, _phase) = accepted(&state, &[]).await;
        assert!(
            ack.capabilities
                .iter()
                .any(|c| c == nyris_protocol::CAP_GIT),
            "{:?}",
            ack.capabilities
        );
    }

    /// `workspace.upkeep.v1` est annoncé, les ports étant servis (J5e, tâche 2).
    #[tokio::test]
    async fn hello_announces_upkeep_cap() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let (_client, ack, _phase) = accepted(&state, &[]).await;
        assert!(
            ack.capabilities
                .iter()
                .any(|c| c == nyris_protocol::CAP_UPKEEP),
            "{:?}",
            ack.capabilities
        );
    }

    /// Un client sans `layout.tabs.v1` n'écrase pas un document d'onglets (`conflict` d'abord), n'en
    /// reçoit pas le `LayoutChanged`, et écrit toujours un arbre nu.
    #[tokio::test]
    async fn level_one_client_cannot_overwrite_tabs() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        add_workspace(&state, dir.path());
        let mut tabs_caps = J3_CAPS.to_vec();
        tabs_caps.push(nyris_protocol::CAP_LAYOUT_TABS);
        let (mut new, _, _new_phase) = accepted(&state, &tabs_caps).await;
        let (mut old, _, _old_phase) = accepted(&state, J3_CAPS).await;
        let v2 = r#"{"v":2,"tabs":[{"id":"t-1","tree":{"terminal":"a"}}],"active":"t-1"}"#;
        let bare = r#"{"terminal":"a"}"#;
        let (mut new_seen, mut old_seen) = (Vec::new(), Vec::new());
        // Une réponse d'abord : `serve` est abonné aux événements avant de lire une requête, l'absence
        // vérifiée plus bas n'est donc pas due à un abonnement tardif.
        layout_set(&mut old, 0, set("floating", bare, None), &mut old_seen).await;
        let v = match layout_set(&mut new, 1, set("main", v2, None), &mut new_seen).await {
            response::Result::Layout(l) => l.version,
            other => panic!("écriture attendue : {other:?}"),
        };
        let stale = layout_set(&mut old, 1, set("", bare, Some(v - 1)), &mut old_seen).await;
        assert_eq!(error_code(stale), "conflict");
        for (id, expected) in [(2, Some(v)), (3, None)] {
            let refused = layout_set(&mut old, id, set("", bare, expected), &mut old_seen).await;
            assert_eq!(
                error_code(refused),
                "layout_too_new",
                "expected {expected:?}"
            );
        }
        assert_eq!(
            state.projects.db().layout_get(MAIN).unwrap(),
            (v2.to_string(), v)
        );
        match layout_set(&mut old, 4, set("ws:w", bare, None), &mut old_seen).await {
            response::Result::Layout(l) => assert_eq!(l.name, "ws:w"),
            other => panic!("arbre nu accepté attendu : {other:?}"),
        }
        // Événements dans l'ordre des écritures : celui de `ws:w` suit celui du v2.
        until_changed(&mut old, "ws:w", &mut old_seen).await;
        assert!(old_seen.iter().all(|l| l.name != MAIN), "{old_seen:?}");
    }

    /// Un client de niveau 2 n'écrase pas un document v3.
    #[tokio::test]
    async fn level_two_refuses_v3() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let v3 = r#"{"v":3,"tabs":[]}"#;
        let v = state
            .projects
            .db()
            .layout_set(MAIN, v3, None)
            .unwrap()
            .unwrap();
        let (mut client, _, _phase) = accepted(&state, &[nyris_protocol::CAP_LAYOUT_TABS]).await;
        let refused = layout_set(&mut client, 1, set("main", "{}", Some(v)), &mut Vec::new()).await;
        assert_eq!(error_code(refused), "layout_too_new");
        assert_eq!(
            state.projects.db().layout_get(MAIN).unwrap(),
            (v3.to_string(), v)
        );
    }

    /// `"v": null` vaut absent : un arbre nu qui le porte reste écrivable et poussé, même sans
    /// `layout.tabs.v1`.
    #[tokio::test]
    async fn null_version_stays_writable() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let (mut writer, _, _writer_phase) = accepted(&state, J3_CAPS).await;
        let (mut reader, _, _reader_phase) = accepted(&state, J3_CAPS).await;
        let mut reader_seen = Vec::new();
        // Abonné avant l'écriture (voir `level_one_client_cannot_overwrite_tabs`).
        layout_set(
            &mut reader,
            0,
            set("floating", "{}", None),
            &mut reader_seen,
        )
        .await;
        let null = r#"{"v":null,"terminal":"a"}"#;
        let mut seen = Vec::new();
        for (id, expected) in [(1, None), (2, Some(1))] {
            let written = layout_set(&mut writer, id, set("main", null, expected), &mut seen).await;
            assert!(
                matches!(written, response::Result::Layout(_)),
                "{written:?}"
            );
        }
        until_changed(&mut reader, MAIN, &mut reader_seen).await;
        assert!(
            reader_seen
                .iter()
                .any(|l| l.name == MAIN && l.tree_json == null)
        );
    }

    /// `ui.windows` est un nom accepté, et son `LayoutChanged` ne part qu'aux clients `layout.tabs.v1`.
    #[tokio::test]
    async fn windows_layout_accepted_and_filtered() {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_state(dir.path());
        let (mut tabs, _, _tabs_phase) = accepted(
            &state,
            &[
                nyris_protocol::CAP_LAYOUT_WORKSPACE,
                nyris_protocol::CAP_LAYOUT_TABS,
            ],
        )
        .await;
        let (mut ws, _, _ws_phase) =
            accepted(&state, &[nyris_protocol::CAP_LAYOUT_WORKSPACE]).await;
        let (mut tabs_seen, mut ws_seen) = (Vec::new(), Vec::new());
        // Abonné avant l'écriture (voir `level_one_client_cannot_overwrite_tabs`).
        layout_set(&mut ws, 0, set("floating", "{}", None), &mut ws_seen).await;
        let doc = r#"{"windows":[]}"#;
        match layout_set(&mut tabs, 1, set("ui.windows", doc, None), &mut tabs_seen).await {
            response::Result::Layout(l) => assert_eq!(l.name, "ui.windows"),
            other => panic!("écriture attendue : {other:?}"),
        }
        until_changed(&mut tabs, "ui.windows", &mut tabs_seen).await;
        // Repère : `ui.sidebar`, poussé aux deux, suit `ui.windows`.
        let sidebar = layout_set(&mut tabs, 2, set("ui.sidebar", "{}", None), &mut tabs_seen).await;
        assert!(
            matches!(sidebar, response::Result::Layout(_)),
            "{sidebar:?}"
        );
        until_changed(&mut ws, "ui.sidebar", &mut ws_seen).await;
        assert!(
            ws_seen.iter().all(|l| l.name != "ui.windows"),
            "{ws_seen:?}"
        );
    }

    #[test]
    fn oversized_envelopes_never_reach_the_socket() {
        let huge = vec![0u8; MAX_FRAME_LEN + 1];
        let rows = v1::Rows {
            rows: vec![v1::Row {
                runs: vec![v1::StyleRun {
                    widths: huge.clone(),
                    ..Default::default()
                }],
                wrapped: false,
                ..Default::default()
            }],
            ..Default::default()
        };
        let too_big = response(7, response::Result::Rows(rows));
        match fit(too_big).and_then(|e| e.kind) {
            Some(Kind::Response(v1::Response {
                id: 7,
                result: Some(response::Result::Error(e)),
            })) => assert_eq!(e.code, "too_large"),
            other => panic!("erreur attendue : {other:?}"),
        }
        let stream = Envelope {
            kind: Some(Kind::StreamData(v1::StreamData {
                stream_id: 1,
                seq: 0,
                data: huge,
            })),
        };
        assert!(fit(stream).is_none());
        let small = response(1, response::Result::Ok(v1::Empty {}));
        assert_eq!(fit(small.clone()), Some(small));
    }
}
