//! Liaison unique de l'app au démon (`Link`, entité globale sans fenêtre) : connexion, reconnexion,
//! état du démon, projets et documents des espaces (`SpaceDoc`), toast « Démon trop ancien » et
//! « Redémarrer le démon ». Les vues (coquille, espaces de travail) s'y abonnent (`LinkEvent`).
//!
//! (Nom distinct de `terminal::link`, le flux d'un terminal.)

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext as _, AsyncApp, Context, Entity, EventEmitter, FutureExt as _, Global,
    InteractiveElement as _, SharedString, Subscription, Task, WeakEntity,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::notification::Notification;
use nyris_protocol::v1;
use nyris_runtime::Paths;
use nyris_runtime::client::{ClientError, ClosedReason, Connection};
use nyris_runtime::layout;
use tokio::sync::broadcast;
use tokio::time::timeout;

use crate::agent_badge::AgentStates;
use crate::daemon_state::{DaemonState, reconnects_after, set_pty_host_alive};
use crate::gpui_tokio::Tokio;
use crate::menus::show_toast;
use crate::parking::{Policy, TabKey};
use crate::sidebar::model::{self, ProjectsModel};
use crate::source_control::model::ScModel;
use crate::space_doc::SpaceDoc;
use crate::status_bar::{Item, STATUS_POLL, StatusPrefs};
use crate::windows::WindowSet;

/// Attente des documents lus pour la palette ⌘J (`Link::load_docs`) avant de la montrer.
pub(crate) const PALETTE_LOAD_WAIT: Duration = Duration::from_millis(300);
/// Délai accordé à `status()` (R22) ; la connexion est abandonnée s'il expire. Aussi l'attente des
/// projets à la connexion.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
/// Reconnexion automatique : premier essai après 500 ms, délai doublé jusqu'à 10 s (valeurs du
/// démon envers le pty-host).
const RECONNECT_EVERY: Duration = Duration::from_millis(500);
const RECONNECT_MAX: Duration = Duration::from_secs(10);
/// Connexion restée ouverte ce temps : le délai repart de 500 ms. Un démon qui tombe juste après la
/// poignée de main ne fait pas boucler les essais toutes les 500 ms.
pub(crate) const RECONNECT_STABLE: Duration = Duration::from_secs(10);

/// Délai avant le prochain essai de reconnexion, `prev` étant celui du précédent.
pub(crate) fn next_delay(prev: Option<Duration>) -> Duration {
    prev.map_or(RECONNECT_EVERY, |d| (d * 2).min(RECONNECT_MAX))
}

/// Ce que la boucle de la connexion relaie.
// Un à la fois, aussitôt consommé : une boîte ajouterait une allocation par événement pour rien.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, PartialEq)]
pub(crate) enum Pumped {
    Event(v1::Event),
    /// Événements perdus (abonné en retard) : état, terminaux et disposition relus.
    Resync,
}

/// `None` : connexion fermée.
pub(crate) async fn next_event(rx: &mut broadcast::Receiver<v1::Event>) -> Option<Pumped> {
    Some(match rx.recv().await {
        Ok(event) => Pumped::Event(event),
        Err(broadcast::error::RecvError::Lagged(n)) => {
            tracing::warn!("{n} événements du démon perdus : resynchronisation");
            Pumped::Resync
        }
        Err(broadcast::error::RecvError::Closed) => return None,
    })
}

/// Connexion au démon. L'app le lance au besoin ; les tests, jamais (`test_support` lance le sien,
/// aucun démon détaché ne doit leur survivre).
async fn open_connection(paths: &Paths) -> Result<Connection, ClientError> {
    #[cfg(not(test))]
    return nyris_runtime::client::ensure_daemon(paths, v1::ClientKind::Desktop).await;
    #[cfg(test)]
    return nyris_runtime::client::connect(paths, v1::ClientKind::Desktop).await;
}

/// La disposition `name` existe chez ce démon : `main` toujours, le flottant avec les dispositions
/// nommées, celle d'un espace avec les projets. Un ancien démon lirait et écrirait `main` à la place
/// des autres.
fn serves(conn: &Connection, name: &str) -> bool {
    if name == layout::MAIN {
        true
    } else if name == layout::FLOATING {
        conn.supports(nyris_protocol::CAP_LAYOUT_NAMED)
    } else {
        model::supported(conn)
    }
}

/// Sortes de vue dont une feuille, onglet caché compris, rend son espace « montré » pour la veille git
/// (`GitWatch`, spec J5 §5.3), dans toute fenêtre ouverte (`Link::git_watch_union`), en plus du panneau
/// « Modifications » ouvert.
pub(crate) const WATCHED_VIEWS: &[&str] = &["diff", "conflict", "graph", "review"];

/// Texte du toast « Démon trop ancien » d'un démon sans `git.v1` (barre de droite absente).
pub(crate) const NO_GIT: &str = "Démon trop ancien : git indisponible";
/// Démon sans `agent.v1` (J6a) : pastilles d'agents masquées (spec J6 §3).
pub(crate) const NO_AGENT: &str = "Démon trop ancien : états des agents indisponibles";
/// Démon sans `workspace.upkeep.v1` (J5e) : ni panneau Ports ni compteurs.
pub(crate) const NO_UPKEEP: &str = "Démon trop ancien : ports indisponibles";

#[cfg(test)]
thread_local! {
    /// Textes des toasts « Démon trop ancien » montrés.
    pub(crate) static OLD_DAEMON_TOASTS: std::cell::RefCell<Vec<String>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Toast « Démon trop ancien » (`text`), avec « Redémarrer le démon » : à chaque connexion à un
/// démon sans `layout.tabs.v1`, `git.v1` ou `agent.v1`, et à chaque geste qu'il fait refuser. Un seul à la
/// fois (même identifiant).
pub(crate) fn old_daemon_toast(text: &str, cx: &mut App) {
    struct OldDaemon;
    #[cfg(test)]
    OLD_DAEMON_TOASTS.with(|t| t.borrow_mut().push(text.to_owned()));
    let toast = Notification::warning(text.to_owned())
        .id::<OldDaemon>()
        .action(|_, _, cx| {
            let note = cx.entity().downgrade();
            Button::new("restart-daemon")
                .label("Redémarrer le démon")
                .debug_selector(|| "restart-daemon".into())
                .on_click(move |_, window, cx| {
                    if let Some(link) = Link::global(cx) {
                        link.update(cx, |l, cx| l.restart_daemon(cx));
                    }
                    note.update(cx, |n, cx| n.dismiss(window, cx)).ok();
                })
        });
    show_toast(toast, cx);
}

/// Coquille d'une fenêtre et ses onglets cachés, depuis quand.
pub(crate) type HiddenTabs = (WeakEntity<crate::shell::Shell>, Vec<(TabKey, Instant)>);

/// `Link` de l'app.
pub(crate) struct LinkHandle(Entity<Link>);

impl Global for LinkHandle {}

/// Ce que la liaison annonce aux vues.
// `Event` porte un `v1::Event` entier (le plus gros) : émis une fois par événement du démon, jamais
// gardé ; une boîte n'y gagnerait rien.
#[allow(clippy::large_enum_variant)]
pub(crate) enum LinkEvent {
    /// Connexion faite, projets relus (ou leur délai passé) : la coquille branche l'espace à montrer
    /// (`Link::offered`), puis les autres documents se connectent. `focus` : son panneau actif prend
    /// le focus (lancement, « Réessayer »).
    Connected {
        focus: bool,
    },
    Disconnected,
    /// Événement du démon, déjà passé aux documents et aux projets : la part des vues.
    Event(v1::Event),
}

impl EventEmitter<LinkEvent> for Link {}

pub(crate) struct Link {
    paths: Paths,
    pub(crate) daemon: DaemonState,
    conn: Option<Arc<Connection>>,
    /// Connexion en cours, gardée jusqu'à sa fermeture ; la remplacer annule la précédente.
    connecting: Task<()>,
    /// Prochain essai de reconnexion (minuteur) ; le remplacer l'annule.
    reconnect: Task<()>,
    /// Connexion perdue sans arrêt annoncé : chaque essai en échec en programme un autre.
    reconnecting: bool,
    /// Délai du dernier essai programmé ; `None` après 10 s de connexion ou « Réessayer ».
    pub(crate) delay: Option<Duration>,
    /// Remet `delay` à zéro après 10 s de connexion ; annulé à la fermeture.
    stable: Task<()>,
    /// « Redémarrer le démon » : l'arrêt annoncé qui suit est suivi d'une reconnexion.
    restarting: bool,
    pub(crate) projects: Entity<ProjectsModel>,
    /// États des agents (J6a), relus à la connexion et à chaque `AgentChanged`.
    pub(crate) agents: Entity<AgentStates>,
    /// Documents des espaces, par disposition, gardés une fois créés.
    docs: HashMap<SharedString, Entity<SpaceDoc>>,
    /// Chargements lancés hors de la boucle (document demandé, connecté), attendus avant l'événement
    /// suivant.
    pending: Vec<Task<()>>,
    /// Espace que rend le démon à la connexion ; `Err` : projets pas relus à temps.
    pub(crate) offered: Result<Option<String>, ()>,
    /// `LinkEvent::Connected` émis pour la connexion en cours (projets relus) : une fenêtre ouverte
    /// ensuite se branche tout de suite. `conn` posée ne suffit pas : les projets se relisent encore.
    ready: bool,
    /// Fenêtres de l'app, document `ui.windows`.
    pub(crate) windows: WindowSet,
    /// Fenêtre qui montre le terminal flottant (un seul document `floating`, une seule fenêtre).
    pub(crate) floating_in: Option<String>,
    /// Règle de stationnement des onglets cachés de l'app (`tabs.park_after_s`, spec J4 §5.5).
    pub(crate) park_policy: Policy,
    /// La minuterie de stationnement de l'app, posée à la prochaine échéance (`park_at`).
    pub(crate) park_timer: Task<()>,
    pub(crate) park_at: Option<Instant>,
    /// Onglets cachés de chaque fenêtre, et depuis quand (`Shell::hidden_tabs`), avec sa coquille
    /// (suivie ou non : toute coquille stationne).
    pub(crate) hidden: HashMap<String, HiddenTabs>,
    /// Statut git de chaque espace montré par un panneau « Modifications » ouvert (gardé ensuite :
    /// son brouillon de message reste).
    pub(crate) scm: HashMap<String, Entity<ScModel>>,
    /// Union envoyée par le dernier `GitWatch` de cette connexion ; `None` : rien encore envoyé.
    pub(crate) git_watched: Option<Vec<String>>,
    /// `selected` et `visible` du dernier `GitWatch` (cadence des hébergeurs, J5d) : un changement
    /// seul de l'un d'eux renvoie le message, sans relire aucun statut.
    pub(crate) watch_focus: (String, Vec<String>),
    /// Dernier envoi de `GitWatch` : le suivant l'attend.
    pub(crate) git_watch: Task<()>,
    /// Git du démon trop ancien (refus `git_too_old` d'un `GitWatch` de cette connexion) : son texte,
    /// dit une fois en toast et dans les panneaux.
    pub(crate) git_too_old: Option<String>,
    /// Relevé des ressources (`GetStatus` toutes les 5 s), tant que connecté et « Ressources »
    /// montré (`sync_status_poll`) ; le lâcher annule la requête en vol.
    status_poll: Option<Task<()>>,
    _quit: Subscription,
    /// Préférences de la barre d'état changées : le relevé suit.
    _prefs: Subscription,
    /// États des agents relus : leurs titres de session vont à chaque document (titres d'onglet).
    _agent_titles: Subscription,
}

impl Link {
    /// La liaison de l'app, créée au premier appel.
    pub(crate) fn install(paths: Paths, cx: &mut App) -> Entity<Link> {
        if let Some(link) = cx.try_global::<LinkHandle>() {
            return link.0.clone();
        }
        let link = cx.new(|cx| {
            let projects = cx.new(|_| ProjectsModel::new());
            model::set_current(&projects, cx);
            let agents = AgentStates::install(cx);
            crate::agents::Catalog::install(cx);
            let agent_titles = cx.observe(&agents, |link: &mut Link, agents, cx| {
                let titles = agents.read(cx).titles();
                for doc in link.docs.values() {
                    doc.update(cx, |d, cx| d.set_agent_titles(titles.clone(), cx));
                }
            });
            Link {
                paths,
                daemon: DaemonState::Connecting,
                conn: None,
                connecting: Task::ready(()),
                reconnect: Task::ready(()),
                reconnecting: false,
                delay: None,
                stable: Task::ready(()),
                restarting: false,
                projects,
                agents,
                docs: HashMap::new(),
                pending: Vec::new(),
                offered: Ok(None),
                ready: false,
                windows: WindowSet::default(),
                floating_in: None,
                park_policy: cx
                    .try_global::<crate::menus::AppSettings>()
                    .map(|s| Policy::from_settings(&s.settings))
                    .unwrap_or_default(),
                park_timer: Task::ready(()),
                park_at: None,
                hidden: HashMap::new(),
                scm: HashMap::new(),
                git_watched: None,
                watch_focus: Default::default(),
                git_watch: Task::ready(()),
                git_too_old: None,
                status_poll: None,
                // Sortie de l'app : les écritures retenues partent, attendues dans le délai de gpui.
                _quit: cx.on_app_quit(Self::flush_all),
                _prefs: cx.observe_global::<StatusPrefs>(Self::sync_status_poll),
                _agent_titles: agent_titles,
            }
        });
        cx.set_global(LinkHandle(link.clone()));
        crate::space::cleanup_dialog::watch(&link, cx);
        link
    }

    /// La liaison de l'app ; `None` avant `install` (tests sans coquille).
    pub(crate) fn global(cx: &App) -> Option<Entity<Link>> {
        cx.try_global::<LinkHandle>().map(|link| link.0.clone())
    }

    pub(crate) fn connection(&self) -> Option<Arc<Connection>> {
        self.conn.clone()
    }

    /// Connectée, projets relus, `LinkEvent::Connected` déjà émis.
    pub(crate) fn ready(&self) -> bool {
        self.ready
    }

    pub(crate) fn paths(&self) -> &Paths {
        &self.paths
    }

    /// Connexion posée sans rien charger (tests : faux démon).
    #[cfg(test)]
    pub(crate) fn set_connection(&mut self, conn: Arc<Connection>) {
        self.conn = Some(conn);
    }

    /// Hors ligne sans rien fermer (tests).
    #[cfg(test)]
    pub(crate) fn drop_connection(&mut self) {
        self.conn = None;
    }

    /// Relevé des ressources : lancé si connecté à un démon `layout.tabs.v1` (un plus ancien ne compte
    /// pas ses terminaux : « Ressources » n'y est jamais montré) et « Ressources » montré dans la
    /// barre (préférences posées au lancement, absentes des tests qui ne les posent pas), lâché
    /// sinon ; déjà lancé, il continue. Une requête (abandonnée après `REQUEST_TIMEOUT`), puis 5 s
    /// d'attente : jamais deux en vol. La réponse remplace le `Status` de l'état connecté.
    pub(crate) fn sync_status_poll(&mut self, cx: &mut Context<Self>) {
        let wanted = self
            .conn
            .as_ref()
            .is_some_and(|c| c.supports(nyris_protocol::CAP_LAYOUT_TABS))
            && cx
                .try_global::<StatusPrefs>()
                .is_some_and(|p| p.0.visible && p.0.shows(Item::Resources));
        if !wanted {
            self.status_poll = None;
            return;
        }
        if self.status_poll.is_some() {
            return;
        }
        let executor = cx.background_executor().clone();
        self.status_poll = Some(cx.spawn(async move |this, cx| {
            loop {
                let Ok(Some(conn)) = this.update(cx, |link, _| link.conn.clone()) else {
                    return;
                };
                // Sans réponse à temps, la requête est lâchée (son `Task` abandonné) et le tour
                // suivant la refait : les chiffres ne restent pas figés.
                let reply = Tokio::spawn(cx, async move { conn.status().await })
                    .with_timeout(REQUEST_TIMEOUT, &executor)
                    .await;
                match reply {
                    Err(_) => tracing::warn!(
                        "relevé de l'état du démon : sans réponse après {} s",
                        REQUEST_TIMEOUT.as_secs()
                    ),
                    Ok(Ok(Ok(status))) => {
                        this.update(cx, |link, cx| {
                            if let DaemonState::Connected(_) = link.daemon {
                                link.daemon = DaemonState::Connected(status);
                                cx.notify();
                            }
                        })
                        .ok();
                    }
                    Ok(Ok(Err(e))) => tracing::warn!("relevé de l'état du démon : {e}"),
                    Ok(Err(e)) => tracing::warn!("relevé de l'état du démon : {e}"),
                }
                cx.background_executor().timer(STATUS_POLL).await;
            }
        }));
    }

    /// Document `name` à montrer (créé dans `dir`, puis gardé ; réaffiché s'il était caché) ;
    /// connecté : relu (connecté d'abord s'il ne l'est pas encore), `focus` à son panneau actif une
    /// fois chargé.
    pub(crate) fn doc(
        &mut self,
        name: &str,
        dir: &str,
        focus: bool,
        cx: &mut Context<Self>,
    ) -> Entity<SpaceDoc> {
        let doc = self.doc_entry(name, dir, focus, cx);
        doc.update(cx, |doc, _| doc.unhide(focus));
        if let Some(conn) = self.conn.clone() {
            self.attach(&doc, &conn, focus, cx);
        }
        doc
    }

    /// Document `name` du registre, créé au besoin (`focus` à son premier chargement), sans être
    /// réaffiché ni relu : la connexion ou le montage le chargeront.
    pub(crate) fn doc_entry(
        &mut self,
        name: &str,
        dir: &str,
        focus: bool,
        cx: &mut Context<Self>,
    ) -> Entity<SpaceDoc> {
        let titles = self.agents.read(cx).titles();
        self.docs
            .entry(SharedString::from(name.to_owned()))
            .or_insert_with(|| {
                cx.new(|cx| {
                    let mut doc =
                        SpaceDoc::new(name.to_owned().into(), dir.to_owned()).launch_focus(focus);
                    doc.set_agent_titles(titles, cx);
                    doc
                })
            })
            .clone()
    }

    /// Documents du registre, par disposition (palette ⌘J), en lecture seule.
    pub(crate) fn docs(&self) -> impl Iterator<Item = (&SharedString, &Entity<SpaceDoc>)> {
        self.docs.iter()
    }

    /// Documents des espaces `spaces` (`(disposition, dossier)`) absents du registre, créés comme
    /// par `doc` mais sans être montrés (`SpaceDoc::quiet` : ni terminal ouvert, ni toast) ; leurs
    /// chargements lancés ensemble, la tâche finie quand tous ont fini. Déjà présents : rien (ni
    /// réaffichés, ni relus). Hors ligne : finie tout de suite, la connexion les chargera. Ils restent
    /// ensuite au registre et suivent le démon comme les autres.
    pub(crate) fn load_docs(
        &mut self,
        spaces: &[(String, String)],
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let conn = self.conn.clone();
        let before = self.pending.len();
        for (name, dir) in spaces {
            let name = SharedString::from(name.clone());
            if self.docs.contains_key(&name) {
                continue;
            }
            let titles = self.agents.read(cx).titles();
            let doc = cx.new(|cx| {
                let mut doc = SpaceDoc::new(name.clone(), dir.clone()).quiet();
                doc.set_agent_titles(titles, cx);
                doc
            });
            self.docs.insert(name, doc.clone());
            if let Some(conn) = &conn {
                self.attach(&doc, conn, false, cx);
            }
        }
        if self.pending.len() == before {
            return Task::ready(());
        }
        // Attendus aussi par la boucle des événements (une seule tâche pour les deux) ; la tâche
        // rendue suit leur fin, ou leur abandon à la fermeture.
        let loads: Vec<_> = self.pending.drain(before..).collect();
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        self.pending.push(cx.spawn(async move |_, _| {
            for load in loads {
                load.await;
            }
            drop(tx);
        }));
        cx.background_spawn(async move {
            rx.await.ok();
        })
    }

    /// `doc` sur `conn` : relu s'il y est déjà, connecté sinon ; disposition inconnue de ce démon :
    /// déconnecté. Le chargement est attendu avant l'événement suivant.
    fn attach(
        &mut self,
        doc: &Entity<SpaceDoc>,
        conn: &Arc<Connection>,
        focus: bool,
        cx: &mut Context<Self>,
    ) {
        let (served, same) = {
            let doc = doc.read(cx);
            let same = doc.conn.as_ref().is_some_and(|c| Arc::ptr_eq(c, conn));
            (serves(conn, &doc.name), same)
        };
        if !served {
            doc.update(cx, |d, cx| d.disconnected(cx));
            return;
        }
        let load = doc.update(cx, |d, cx| {
            if same {
                d.load(None, focus, cx)
            } else {
                d.connected(conn.clone(), focus, cx)
            }
        });
        self.pending.push(load);
    }

    /// Sortie de l'app : écritures retenues de tous les documents, puis `ui.windows`, envoyées et
    /// attendues (spec §5.4 : le dernier changement d'onglet part avant).
    pub(crate) fn flush_all(&mut self, cx: &mut Context<Self>) -> impl Future<Output = ()> + use<> {
        let flushes: Vec<_> = self
            .docs
            .values()
            .filter_map(|doc| doc.update(cx, |doc, cx| doc.flush(cx)))
            .collect();
        self.flush_windows(flushes, cx)
    }

    /// « Réessayer » : essai tout de suite, délai remis à 500 ms.
    pub(crate) fn retry(&mut self, cx: &mut Context<Self>) {
        self.reconnect = Task::ready(());
        self.delay = None;
        self.connect(true, cx);
    }

    /// « Redémarrer le démon » : arrêt demandé sur une connexion à part (`shutdown` la consomme) ; la
    /// connexion de l'app, fermée par l'arrêt, se refait (le démon relancé par `ensure_daemon`).
    pub(crate) fn restart_daemon(&mut self, cx: &mut Context<Self>) {
        self.restarting = true;
        let paths = self.paths.clone();
        let stop = Tokio::spawn(cx, async move {
            let conn = nyris_runtime::client::connect(&paths, v1::ClientKind::Desktop).await?;
            conn.shutdown().await
        });
        cx.spawn(async move |this, cx| {
            let error = match stop.await {
                Ok(Ok(())) => return,
                Ok(Err(e)) => e.to_string(),
                Err(e) => e.to_string(),
            };
            tracing::error!("démon non arrêté : {error}");
            this.update(cx, |link, _| link.restarting = false).ok();
            cx.update(|cx| show_toast(Notification::error(error).title("Démon non redémarré"), cx));
        })
        .detach();
    }

    /// Prochain essai dans un délai doublé à chaque échec (minuteur GPUI) ; `error` : la cause,
    /// affichée.
    fn schedule_reconnect(&mut self, error: Option<String>, cx: &mut Context<Self>) {
        let delay = next_delay(self.delay);
        self.delay = Some(delay);
        self.daemon = DaemonState::Retrying { delay, error };
        cx.notify();
        self.reconnect = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            this.update(cx, |link, cx| link.connect(false, cx)).ok();
        });
    }

    /// Essai en échec : un autre est programmé pendant une reconnexion ; au lancement, ou après un
    /// arrêt annoncé, l'échec reste affiché avec « Réessayer ».
    fn failed(&mut self, error: String, cx: &mut Context<Self>) {
        if self.reconnecting {
            self.schedule_reconnect(Some(error), cx);
        } else {
            self.daemon = DaemonState::Failed(error);
            cx.notify();
        }
    }

    /// Démarre le démon au besoin, lit son état, branche projets et documents, puis garde la
    /// connexion jusqu'à sa fermeture en relayant les événements du démon. `focus` : le panneau actif
    /// prend le focus une fois connecté (lancement, « Réessayer »), pas sur une reconnexion
    /// automatique.
    pub(crate) fn connect(&mut self, focus: bool, cx: &mut Context<Self>) {
        self.daemon = DaemonState::Connecting;
        cx.notify();
        let paths = self.paths.clone();
        let open = Tokio::spawn(cx, async move {
            let conn = open_connection(&paths).await.map_err(|e| e.to_string())?;
            // Abonné avant `status()` : aucun événement n'échappe (pty-host, disposition…).
            let events = conn.events();
            match timeout(REQUEST_TIMEOUT, conn.status()).await {
                Ok(status) => status
                    .map(|s| (s, Arc::new(conn), events))
                    .map_err(|e| e.to_string()),
                Err(_) => Err(format!(
                    "le démon ne répond pas après {} s",
                    REQUEST_TIMEOUT.as_secs()
                )),
            }
        });
        self.connecting = cx.spawn(async move |this, cx| {
            let error = match open.await {
                Ok(Ok((status, conn, events))) => {
                    tracing::info!(pid = status.pid, "connecté au démon");
                    this.update(cx, |link, cx| {
                        link.reconnecting = false;
                        link.daemon = DaemonState::Connected(status);
                        link.stable = cx.spawn(async move |this, cx| {
                            cx.background_executor().timer(RECONNECT_STABLE).await;
                            this.update(cx, |link, _| link.delay = None).ok();
                        });
                        cx.notify();
                    })
                    .ok();
                    run_connection(this, conn, events, focus, cx).await;
                    return;
                }
                Ok(Err(e)) => {
                    tracing::error!("connexion au démon : {e}");
                    e
                }
                Err(e) => {
                    tracing::error!("tâche de connexion : {e}");
                    e.to_string()
                }
            };
            this.update(cx, |link, cx| link.failed(error, cx)).ok();
        });
    }

    /// Connexion faite : projets relus d'abord (5 s au plus), pour que la coquille sache quel espace
    /// brancher (`LinkEvent::Connected`) ; puis les autres documents s'y rattachent. Démon sans
    /// `layout.tabs.v1` : le toast « Démon trop ancien » de J4 ; sinon, sans `git.v1` : celui de git ;
    /// sinon, sans `agent.v1` : celui des agents. Un seul à la fois.
    /// Rend les chargements, que la boucle attend.
    pub(crate) fn connected(
        &mut self,
        conn: Arc<Connection>,
        focus: bool,
        cx: &mut Context<Self>,
    ) -> Vec<Task<()>> {
        self.conn = Some(conn.clone());
        self.ready = false;
        self.restarting = false;
        self.sync_status_poll(cx);
        if !conn.supports(nyris_protocol::CAP_LAYOUT_TABS) {
            old_daemon_toast(crate::space_doc::ReadOnly::OldDaemon.text(), cx);
        } else if !conn.supports(nyris_protocol::CAP_GIT) {
            old_daemon_toast(NO_GIT, cx);
        } else if !conn.supports(nyris_protocol::CAP_AGENT) {
            old_daemon_toast(NO_AGENT, cx);
        }
        for model in self.scm.values() {
            model.update(cx, |m, cx| m.reconnected(cx));
        }
        let agents_conn = conn.clone();
        self.agents.update(cx, |m, cx| m.connected(agents_conn, cx));
        if let Some(catalog) = crate::agents::Catalog::global(cx) {
            let conn = conn.clone();
            catalog.update(cx, |m, cx| m.connected(conn, cx));
        }
        // Chaque connexion reçoit son `GitWatch`, même vide (sa réponse dit un git trop ancien) ;
        // chaque espace suivi est relu.
        self.git_watched = None;
        self.git_too_old = None;
        self.sync_git_watch(cx);
        // Leur relecture continue au-delà du délai : seule l'attente s'arrête.
        let projects = self
            .projects
            .update(cx, |m, cx| m.connected(conn.clone(), cx));
        let (tx, rx) = tokio::sync::oneshot::channel();
        cx.spawn(async move |_, _| {
            let _ = tx.send(projects.await);
        })
        .detach();
        let executor = cx.background_executor().clone();
        vec![cx.spawn(async move |this, cx| {
            // `Err` : projets pas relus à temps.
            let offered = match rx.with_timeout(REQUEST_TIMEOUT, &executor).await {
                Ok(offered) => Ok(offered.ok().flatten()),
                Err(_) => {
                    tracing::warn!("projets non relus après {} s", REQUEST_TIMEOUT.as_secs());
                    Err(())
                }
            };
            // Deux mises à jour : la coquille reçoit l'événement à la fin de la première, et a
            // branché son espace avant la seconde.
            let emitted = this.update(cx, |link, cx| {
                link.offered = offered;
                link.ready = true;
                link.windows_ready(cx);
                cx.emit(LinkEvent::Connected { focus });
            });
            if emitted.is_err() {
                return;
            }
            let Ok(loads) = this.update(cx, |link, cx| {
                let docs: Vec<_> = link.docs.values().cloned().collect();
                for doc in docs {
                    let on = doc
                        .read(cx)
                        .conn
                        .as_ref()
                        .is_some_and(|c| Arc::ptr_eq(c, &conn));
                    if !on {
                        link.attach(&doc, &conn, false, cx);
                    }
                }
                std::mem::take(&mut link.pending)
            }) else {
                return;
            };
            for load in loads {
                load.await;
            }
        })]
    }

    /// Un événement relayé, aux documents et aux projets, puis aux vues ; rend les chargements qu'il
    /// lance, que la boucle attend.
    fn pumped(
        &mut self,
        pumped: Pumped,
        conn: &Arc<Connection>,
        cx: &mut Context<Self>,
    ) -> Vec<Task<()>> {
        let docs: Vec<_> = self.docs.values().cloned().collect();
        match pumped {
            Pumped::Event(v1::Event {
                kind: Some(v1::event::Kind::PtyHostState(state)),
            }) => {
                if set_pty_host_alive(&mut self.daemon, state.alive) {
                    cx.notify();
                }
                Vec::new()
            }
            Pumped::Event(event) => {
                self.git_changed(&event, conn, cx);
                self.agents.update(cx, |m, cx| m.on_event(&event, cx));
                let mut loads: Vec<Task<()>> = docs
                    .iter()
                    .filter_map(|doc| doc.update(cx, |doc, cx| doc.on_event(&event, cx)))
                    .collect();
                loads.extend(self.projects.update(cx, |m, cx| m.on_event(&event, cx)));
                cx.emit(LinkEvent::Event(event));
                loads
            }
            Pumped::Resync => {
                let mut loads: Vec<Task<()>> = docs
                    .iter()
                    .map(|doc| doc.update(cx, |doc, cx| doc.resync(cx)))
                    .collect();
                loads.push(self.projects.update(cx, |m, cx| m.resync(cx)));
                // Des `AgentChanged` ont pu se perdre.
                self.agents.update(cx, |m, cx| m.refresh(cx));
                let conn = conn.clone();
                let status = Tokio::spawn(cx, async move { conn.status().await });
                vec![cx.spawn(async move |this, cx| {
                    match status.await {
                        Ok(Ok(status)) => {
                            this.update(cx, |link, cx| {
                                link.daemon = DaemonState::Connected(status);
                                cx.notify();
                            })
                            .ok();
                        }
                        Ok(Err(e)) => tracing::warn!("état du démon : {e}"),
                        Err(e) => tracing::warn!("état du démon : {e}"),
                    }
                    for load in loads {
                        load.await;
                    }
                })]
            }
        }
    }

    /// `GitChanged { status | refs }` d'un espace suivi : son statut relu.
    pub(crate) fn git_changed(
        &mut self,
        event: &v1::Event,
        conn: &Arc<Connection>,
        cx: &mut Context<Self>,
    ) {
        let Some(v1::event::Kind::GitChanged(changed)) = &event.kind else {
            return;
        };
        let watched = self
            .git_watched
            .as_ref()
            .is_some_and(|w| w.contains(&changed.workspace_id));
        if !watched || !changed.kinds.iter().any(|k| k == "status" || k == "refs") {
            return;
        }
        if let Some(model) = self.scm.get(&changed.workspace_id) {
            model.update(cx, |m, cx| m.refresh(conn.clone(), cx));
        }
    }

    /// Connexion fermée : documents et projets hors ligne (écrans gardés) ; nouvel essai, sauf après
    /// un arrêt annoncé (hors « Redémarrer le démon »).
    pub(crate) fn closed(
        &mut self,
        reconnect: bool,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.conn = None;
        self.ready = false;
        self.git_watched = None;
        self.git_too_old = None;
        for model in self.scm.values() {
            model.update(cx, |m, cx| m.disconnected(cx));
        }
        self.sync_status_poll(cx);
        self.pending.clear();
        for doc in self.docs.values() {
            doc.update(cx, |doc, cx| doc.disconnected(cx));
        }
        self.projects.update(cx, |m, cx| m.disconnected(cx));
        self.agents.update(cx, |m, cx| m.disconnected(cx));
        if let Some(catalog) = crate::agents::Catalog::global(cx) {
            catalog.update(cx, |m, cx| m.disconnected(cx));
        }
        self.stable = Task::ready(());
        let reconnect = reconnect || std::mem::take(&mut self.restarting);
        self.reconnecting = reconnect;
        if reconnect {
            self.schedule_reconnect(error, cx);
        } else {
            self.daemon = DaemonState::Stopped;
            cx.notify();
        }
        cx.emit(LinkEvent::Disconnected);
    }
}

/// Branche projets et documents sur `conn`, puis relaie les événements jusqu'à la fermeture. Chaque
/// chargement (ouverture, resynchronisation, disposition venue d'ailleurs, document demandé) finit
/// avant que l'événement suivant ne s'applique ; ceux qui arrivent entre-temps attendent dans le
/// canal.
async fn run_connection(
    this: WeakEntity<Link>,
    conn: Arc<Connection>,
    mut events: broadcast::Receiver<v1::Event>,
    focus: bool,
    cx: &mut AsyncApp,
) {
    // Une tâche Tokio relaie les événements jusqu'à la fermeture ; annuler cette tâche-ci
    // l'abandonne. La connexion se ferme avec sa dernière référence (documents et vues, lâchés à la
    // connexion suivante).
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let watched = conn.clone();
    let watch = Tokio::spawn(cx, async move {
        loop {
            tokio::select! {
                reason = watched.closed() => return reason,
                pumped = next_event(&mut events) => match pumped {
                    None => return watched.closed().await,
                    Some(pumped) => {
                        let _ = tx.send(pumped);
                    }
                },
            }
        }
    });
    let loads = this.update(cx, |link, cx| link.connected(conn.clone(), focus, cx));
    for load in loads.unwrap_or_default() {
        load.await;
    }
    // Fin du relais (l'émetteur part avec la tâche Tokio) : la connexion est fermée.
    while let Some(pumped) = rx.recv().await {
        let Ok(loads) = this.update(cx, |link, cx| {
            let mut loads = std::mem::take(&mut link.pending);
            loads.extend(link.pumped(pumped, &conn, cx));
            loads
        }) else {
            return;
        };
        for load in loads {
            load.await;
        }
    }
    let (reconnect, error) = match watch.await {
        Ok(reason) => {
            tracing::info!("connexion au démon fermée ({reason:?})");
            let reconnect = reconnects_after(&reason);
            let error = match reason {
                ClosedReason::Error(e) => Some(e),
                _ => None,
            };
            (reconnect, error)
        }
        Err(e) => {
            tracing::error!("tâche de surveillance de la connexion : {e}");
            (true, Some(e.to_string()))
        }
    };
    this.update(cx, |link, cx| link.closed(reconnect, error, cx))
        .ok();
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use gpui::TestAppContext;
    use gpui_kit::component::WindowExt as _;
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;
    use nyris_runtime::layout;
    use tokio::sync::broadcast;

    use super::*;
    use crate::gpui_tokio::Tokio;
    use crate::space_doc::ReadOnly;

    /// Attend `cond`, E/S réelles, sans avancer l'horloge.
    pub(crate) fn until(
        cx: &mut TestAppContext,
        what: &str,
        mut cond: impl FnMut(&mut TestAppContext) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            cx.run_until_parked();
            if cond(cx) {
                return;
            }
            assert!(Instant::now() < deadline, "jamais : {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub(crate) fn connected(link: &Entity<Link>, cx: &mut TestAppContext) -> bool {
        link.read_with(cx, |l, _| matches!(l.daemon, DaemonState::Connected(_)))
    }

    fn same(a: &Option<Arc<Connection>>, b: &Arc<Connection>) -> bool {
        a.as_ref().is_some_and(|a| Arc::ptr_eq(a, b))
    }

    /// Résultat de `task`, attendu (E/S réelles).
    pub(crate) fn wait<R: 'static>(cx: &mut TestAppContext, task: Task<R>) -> R {
        let out = Rc::new(RefCell::new(None));
        let slot = out.clone();
        cx.update(|cx| {
            cx.spawn(async move |_| {
                *slot.borrow_mut() = Some(task.await);
            })
            .detach()
        });
        until(cx, "tâche finie", |_| out.borrow().is_some());
        out.take().unwrap()
    }

    /// Faux démon qui annonce `capabilities` et répond `answer` ; son dossier, à garder.
    pub(crate) fn fake(
        cx: &mut TestAppContext,
        capabilities: &[&str],
        answer: impl Fn(Option<&Method>) -> response::Result + Send + 'static,
    ) -> (Arc<Connection>, tempfile::TempDir) {
        fake_streaming(cx, capabilities, Default::default(), answer)
    }

    /// `fake`, qui envoie à l'attache d'un terminal de `snapshots` son instantané.
    pub(crate) fn fake_streaming(
        cx: &mut TestAppContext,
        capabilities: &[&str],
        snapshots: crate::test_support::Snapshots,
        answer: impl Fn(Option<&Method>) -> response::Result + Send + 'static,
    ) -> (Arc<Connection>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let conn =
            cx.update(|cx| Tokio::handle(cx))
                .block_on(crate::test_support::fake_daemon_streaming(
                    paths,
                    capabilities,
                    snapshots,
                    answer,
                ));
        (Arc::new(conn), dir)
    }

    pub(crate) fn layout_reply(name: &str, json: &str) -> response::Result {
        response::Result::Layout(v1::Layout {
            tree_json: json.into(),
            version: 1,
            name: name.into(),
        })
    }

    /// Un abonné en retard (file du `broadcast` débordée) : resynchronisation, puis la suite.
    #[tokio::test]
    async fn lagged_becomes_resync() {
        let (tx, mut rx) = broadcast::channel(1);
        let event = |alive| v1::Event {
            kind: Some(v1::event::Kind::PtyHostState(v1::PtyHostState { alive })),
        };
        tx.send(event(false)).unwrap();
        tx.send(event(true)).unwrap();
        assert_eq!(next_event(&mut rx).await, Some(Pumped::Resync));
        assert_eq!(next_event(&mut rx).await, Some(Pumped::Event(event(true))));
        drop(tx);
        assert_eq!(next_event(&mut rx).await, None);
    }

    #[test]
    fn reconnect_delay_doubles_to_ten_seconds() {
        let mut delay = None;
        let seen: Vec<u64> = (0..7)
            .map(|_| {
                let d = next_delay(delay);
                delay = Some(d);
                d.as_millis() as u64
            })
            .collect();
        assert_eq!(seen, [500, 1000, 2000, 4000, 8000, 10_000, 10_000]);
    }

    /// Projets et documents passent par la même connexion ; un document demandé deux fois est la
    /// même entité.
    #[gpui::test]
    fn one_connection_for_projects_and_docs(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        cx.update(crate::gpui_tokio::init);
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let log = seen.clone();
        let caps = [
            nyris_protocol::CAP_PROJECT,
            nyris_protocol::CAP_LAYOUT_NAMED,
            nyris_protocol::CAP_LAYOUT_WORKSPACE,
            nyris_protocol::CAP_LAYOUT_TABS,
        ];
        let (conn, dir) = fake(cx, &caps, move |method| {
            let mut log = log.lock().unwrap();
            match method {
                Some(Method::ProjectList(_)) => {
                    log.push("ProjectList".into());
                    response::Result::ProjectSnapshot(Default::default())
                }
                Some(Method::LayoutGet(get)) if get.name == layout::SIDEBAR => {
                    layout_reply(&get.name, r#"{"version":1}"#)
                }
                Some(Method::LayoutGet(get)) => {
                    log.push(format!("LayoutGet:{}", get.name));
                    layout_reply(&get.name, "")
                }
                Some(Method::TerminalList(_)) => response::Result::Terminals(Default::default()),
                _ => response::Result::Error(v1::Error {
                    code: "unknown_method".into(),
                    message: String::new(),
                }),
            }
        });
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let link = cx.update(|cx| Link::install(paths, cx));
        let (a, b) = link.update(cx, |l, cx| {
            (
                l.doc(layout::MAIN, "", false, cx),
                l.doc(layout::MAIN, "", false, cx),
            )
        });
        assert_eq!(a.entity_id(), b.entity_id(), "même document");
        link.update(cx, |l, cx| {
            for load in l.connected(conn.clone(), false, cx) {
                load.detach();
            }
        });
        until(cx, "projets et main relus", |_| {
            let seen = seen.lock().unwrap();
            seen.iter().any(|s| s == "ProjectList")
                && seen
                    .iter()
                    .any(|s| s == &format!("LayoutGet:{}", layout::MAIN))
        });
        assert!(link.read_with(cx, |l, _| same(&l.connection(), &conn)));
        let projects = link.read_with(cx, |l, _| l.projects.clone());
        assert!(projects.read_with(cx, |m, _| same(&m.conn(), &conn)));
        assert!(a.read_with(cx, |d, _| same(&d.conn, &conn)));
    }

    /// Document v2 sur un démon sans `layout.tabs.v1` : un seul toast à la connexion (celui de la
    /// liaison, avec « Redémarrer le démon »), aucun de plus au `LayoutChanged` suivant ; un geste
    /// refusé le remontre.
    #[gpui::test]
    fn old_daemon_toast_once_per_connection(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        cx.update(crate::gpui_tokio::init);
        const V2: &str =
            r#"{"v":2,"tabs":[{"id":"t-a","tree":{"terminal":"a","active":true}}],"active":"t-a"}"#;
        let caps = [
            nyris_protocol::CAP_PROJECT,
            nyris_protocol::CAP_LAYOUT_NAMED,
            nyris_protocol::CAP_LAYOUT_WORKSPACE,
        ];
        let (conn, _dir) = fake(cx, &caps, |method| match method {
            Some(Method::ProjectList(_)) => response::Result::ProjectSnapshot(Default::default()),
            Some(Method::LayoutGet(get)) if get.name == layout::SIDEBAR => {
                layout_reply(&get.name, r#"{"version":1}"#)
            }
            Some(Method::LayoutGet(get)) => layout_reply(&get.name, V2),
            Some(Method::WorkspaceActivate(_)) => response::Result::Ok(v1::Empty {}),
            Some(Method::TerminalList(_)) => response::Result::Terminals(v1::Terminals {
                items: vec![v1::TerminalInfo {
                    terminal_id: "a".into(),
                    pid: 1,
                    ..Default::default()
                }],
            }),
            _ => response::Result::Error(v1::Error {
                code: "unknown_method".into(),
                message: String::new(),
            }),
        });
        let (shell, cx) = crate::shell::tests::setup(cx, "[]");
        let link = cx.update(|_, cx| Link::global(cx)).unwrap();
        let space = link.update(cx, |l, cx| l.doc("ws:w1", "/tmp", false, cx));
        link.update(cx, |l, cx| {
            for load in l.connected(conn.clone(), false, cx) {
                load.detach();
            }
        });
        let main = shell.read_with(cx, |s, cx| {
            s.workspace.as_ref().unwrap().read(cx).doc.clone()
        });
        let read_only = |doc: &Entity<SpaceDoc>, cx: &mut gpui::VisualTestContext| {
            doc.read_with(cx, |d, _| d.read_only())
        };
        let deadline = Instant::now() + Duration::from_secs(20);
        while read_only(&main, cx).is_none() || read_only(&space, cx).is_none() {
            assert!(Instant::now() < deadline, "jamais : documents chargés");
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(read_only(&main, cx), Some(ReadOnly::OldDaemon));
        cx.run_until_parked();
        let toasts = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| window.notifications(cx).len())
        };
        assert_eq!(toasts(cx), 1, "un seul toast à la connexion");
        // Sans `layout.tabs.v1` ni `git.v1` : le texte de J4, prioritaire (celui des documents refusés
        // aussi, sous le même identifiant).
        OLD_DAEMON_TOASTS.with(|t| {
            let texts = t.borrow();
            assert!(!texts.is_empty());
            assert!(
                texts.iter().all(|t| t == ReadOnly::OldDaemon.text()),
                "{texts:?}"
            );
        });
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("restart-daemon").is_some(),
            "celui de la liaison, avec « Redémarrer le démon »"
        );
        // Disposition venue d'ailleurs : relue, sans nouveau toast.
        let loads = main.read_with(cx, |d, _| d.loaded.count);
        let changed = v1::Event {
            kind: Some(v1::event::Kind::LayoutChanged(v1::LayoutChanged {
                name: layout::MAIN.into(),
                tree_json: V2.replace("t-a", "t-b"),
                version: 2,
            })),
        };
        if let Some(load) = main.update(cx, |d, cx| d.on_event(&changed, cx)) {
            load.detach();
        }
        let deadline = Instant::now() + Duration::from_secs(20);
        while main.read_with(cx, |d, _| d.loaded.count) == loads {
            assert!(Instant::now() < deadline, "jamais : relu");
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(20));
        }
        cx.run_until_parked();
        assert_eq!(toasts(cx), 1, "aucun toast de plus");
        // Geste refusé : le toast revient.
        cx.update(|window, cx| window.clear_notifications(cx));
        // Fin de la transition de sortie.
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(toasts(cx), 0);
        let ws = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        ws.update(cx, |ws, cx| ws.new_terminal(layout::Axis::H, cx));
        cx.run_until_parked();
        assert_eq!(toasts(cx), 1, "geste refusé");
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert!(cx.debug_bounds("restart-daemon").is_some());
    }

    /// Arbre nu sur un démon sans `layout.tabs.v1` : rien en lecture seule, mais le toast de la
    /// liaison paraît quand même à la connexion, avec « Redémarrer le démon ».
    #[gpui::test]
    fn old_daemon_toast_on_bare_layout(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        cx.update(crate::gpui_tokio::init);
        let (conn, _dir) = fake(cx, &["mux.v1"], |method| match method {
            Some(Method::LayoutGet(get)) => {
                layout_reply(&get.name, r#"{"terminal":"a","active":true}"#)
            }
            Some(Method::TerminalList(_)) => response::Result::Terminals(v1::Terminals {
                items: vec![v1::TerminalInfo {
                    terminal_id: "a".into(),
                    pid: 1,
                    ..Default::default()
                }],
            }),
            _ => response::Result::Error(v1::Error {
                code: "unknown_method".into(),
                message: String::new(),
            }),
        });
        let (shell, cx) = crate::shell::tests::setup(cx, "[]");
        let link = cx.update(|_, cx| Link::global(cx)).unwrap();
        link.update(cx, |l, cx| {
            for load in l.connected(conn.clone(), false, cx) {
                load.detach();
            }
        });
        let main = shell.read_with(cx, |s, cx| {
            s.workspace.as_ref().unwrap().read(cx).doc.clone()
        });
        let deadline = Instant::now() + Duration::from_secs(20);
        while main.read_with(cx, |d, _| d.loaded.count) == 0 {
            assert!(Instant::now() < deadline, "jamais : main chargée");
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(main.read_with(cx, |d, _| d.read_only()), None);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        // D'autres toasts peuvent paraître (démon sans projets) : seul celui-ci compte.
        assert!(cx.debug_bounds("restart-daemon").is_some());
    }

    /// Capacités d'un démon J4 (sans `git.v1`).
    pub(crate) const J4: [&str; 4] = [
        nyris_protocol::CAP_PROJECT,
        nyris_protocol::CAP_LAYOUT_NAMED,
        nyris_protocol::CAP_LAYOUT_WORKSPACE,
        nyris_protocol::CAP_LAYOUT_TABS,
    ];

    /// Capacités d'un démon J5 : `J4` et `git.v1`.
    pub(crate) const J5: [&str; 5] = [
        nyris_protocol::CAP_PROJECT,
        nyris_protocol::CAP_LAYOUT_NAMED,
        nyris_protocol::CAP_LAYOUT_WORKSPACE,
        nyris_protocol::CAP_LAYOUT_TABS,
        nyris_protocol::CAP_GIT,
    ];

    /// `Fake::windows_get` : `LayoutGet` d'`ui.windows` répondu tout de suite, retenu jusqu'au
    /// retour à `ANSWER` (la connexion attend), ou jamais répondu.
    pub(crate) const ANSWER: u8 = 0;
    pub(crate) const HOLD: u8 = 1;
    pub(crate) const NEVER: u8 = 2;

    /// Faux démon J5 qui garde ses dispositions (version comprise, `conflict` sur une version
    /// périmée) et ses terminaux, et note chaque requête : `LayoutGet:<nom>`, `LayoutSet:<nom>`, ou
    /// le nom de la méthode. Instantané : `plan::fixture()`. Il répond aussi aux connexions que la
    /// liaison ouvre par `paths()`.
    pub(crate) struct Fake {
        pub(crate) conn: Arc<Connection>,
        pub(crate) asked: Arc<Mutex<Vec<String>>>,
        pub(crate) docs: Arc<Mutex<HashMap<String, (String, u64)>>>,
        pub(crate) terminals: Arc<Mutex<Vec<v1::TerminalInfo>>>,
        pub(crate) windows_get: Arc<std::sync::atomic::AtomicU8>,
        /// Chaque requête reçue, entière.
        pub(crate) methods: Arc<Mutex<Vec<Method>>>,
        /// Réponses à donner, par méthode (`GitCommit`…), dans l'ordre, avant celles par défaut.
        pub(crate) replies:
            Arc<Mutex<HashMap<String, std::collections::VecDeque<response::Result>>>>,
        /// Réponse calculée sur la requête (un `GitDiffFile` par chemin…), après `replies`.
        #[allow(clippy::type_complexity)]
        pub(crate) answer:
            Arc<Mutex<Option<Box<dyn Fn(&Method) -> Option<response::Result> + Send>>>>,
        /// Méthodes retenues : leur réponse attend qu'on les retire.
        pub(crate) held: Arc<Mutex<std::collections::HashSet<String>>>,
        /// Statut git rendu par `GitStatusGet`, par espace (défaut : vide, à son nom).
        pub(crate) statuses: Arc<Mutex<HashMap<String, v1::GitStatus>>>,
        /// Instantané rendu par `ProjectList` (défaut : `plan::fixture()`).
        pub(crate) snapshot: Arc<Mutex<Option<v1::ProjectSnapshot>>>,
        /// Instantané envoyé à l'attache, par terminal (défaut : flux vide).
        pub(crate) attach: crate::test_support::Snapshots,
        pub(crate) _dir: tempfile::TempDir,
    }

    impl Fake {
        pub(crate) fn new(
            cx: &mut TestAppContext,
            docs: &[(&str, &str)],
            terminals: Vec<v1::TerminalInfo>,
        ) -> Self {
            Self::with(cx, &J5, docs, terminals)
        }

        /// `new`, capacités `caps`.
        pub(crate) fn with(
            cx: &mut TestAppContext,
            caps: &[&str],
            docs: &[(&str, &str)],
            terminals: Vec<v1::TerminalInfo>,
        ) -> Self {
            use std::sync::atomic::Ordering::SeqCst;
            cx.executor().allow_parking();
            cx.update(crate::gpui_tokio::init);
            let asked = Arc::new(Mutex::new(Vec::new()));
            let docs = Arc::new(Mutex::new(
                docs.iter()
                    .map(|(n, j)| ((*n).to_owned(), ((*j).to_owned(), 1)))
                    .collect::<HashMap<_, _>>(),
            ));
            let terminals = Arc::new(Mutex::new(terminals));
            let windows_get = Arc::new(std::sync::atomic::AtomicU8::new(ANSWER));
            let (log, stored, alive) = (asked.clone(), docs.clone(), terminals.clone());
            let gate = windows_get.clone();
            let methods = Arc::new(Mutex::new(Vec::new()));
            let replies = Arc::new(Mutex::new(HashMap::new()));
            let held = Arc::new(Mutex::new(std::collections::HashSet::new()));
            let statuses = Arc::new(Mutex::new(HashMap::new()));
            let snapshot: Arc<Mutex<Option<v1::ProjectSnapshot>>> = Arc::new(Mutex::new(None));
            let (full, scripted, holding, git, snap) = (
                methods.clone(),
                replies.clone(),
                held.clone(),
                statuses.clone(),
                snapshot.clone(),
            );
            let started = std::sync::atomic::AtomicU32::new(0);
            #[allow(clippy::type_complexity)]
            let answer: Arc<
                Mutex<Option<Box<dyn Fn(&Method) -> Option<response::Result> + Send>>>,
            > = Arc::new(Mutex::new(None));
            let computed = answer.clone();
            let attach = crate::test_support::Snapshots::default();
            let (conn, dir) = fake_streaming(cx, caps, attach.clone(), move |method| {
                let Some(method) = method else {
                    return response::Result::Ok(v1::Empty {});
                };
                let noted = match method {
                    Method::LayoutGet(get) => format!("LayoutGet:{}", get.name),
                    Method::LayoutSet(set) => format!("LayoutSet:{}", set.name),
                    other => format!("{other:?}")
                        .split('(')
                        .next()
                        .unwrap_or_default()
                        .to_owned(),
                };
                log.lock().unwrap().push(noted.clone());
                full.lock().unwrap().push(method.clone());
                while holding.lock().unwrap().contains(&noted) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                let reply = scripted
                    .lock()
                    .unwrap()
                    .get_mut(&noted)
                    .and_then(|q: &mut std::collections::VecDeque<_>| q.pop_front());
                if let Some(reply) = reply {
                    return reply;
                }
                if let Some(reply) = computed.lock().unwrap().as_ref().and_then(|f| f(method)) {
                    return reply;
                }
                match method {
                    Method::GitStatusGet(get) => {
                        let known = git.lock().unwrap().get(&get.workspace_id).cloned();
                        return response::Result::GitStatus(known.unwrap_or(v1::GitStatus {
                            workspace_id: get.workspace_id.clone(),
                            ..Default::default()
                        }));
                    }
                    Method::GitCommit(_) | Method::GitRemoteOp(_) | Method::GitRefOp(_) => {
                        let n = started.fetch_add(1, SeqCst) + 1;
                        return response::Result::OperationStarted(v1::OperationStarted {
                            op_id: format!("op-{n}"),
                        });
                    }
                    Method::GitUndo(_) => {
                        return response::Result::UndoPlan(v1::UndoPlan::default());
                    }
                    Method::ReviewNoteList(list) => {
                        return response::Result::ReviewNotes(v1::ReviewNotes {
                            workspace_id: list.workspace_id.clone(),
                            ..Default::default()
                        });
                    }
                    _ => {}
                }
                if matches!(method, Method::LayoutGet(get) if get.name == layout::WINDOWS) {
                    while gate.load(SeqCst) == HOLD {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    if gate.load(SeqCst) == NEVER {
                        return response::Result::Error(v1::Error {
                            code: crate::test_support::NO_REPLY.into(),
                            message: String::new(),
                        });
                    }
                }
                let mut stored = stored.lock().unwrap();
                match method {
                    Method::GetStatus(_) => response::Result::Status(v1::Status {
                        pid: 1,
                        pty_host_alive: true,
                        ..Default::default()
                    }),
                    Method::ProjectList(_) => response::Result::ProjectSnapshot(
                        snap.lock()
                            .unwrap()
                            .clone()
                            .unwrap_or_else(crate::sidebar::plan::fixture),
                    ),
                    Method::LayoutGet(get) => {
                        let (json, version) = stored.get(&get.name).cloned().unwrap_or_default();
                        response::Result::Layout(v1::Layout {
                            tree_json: json,
                            version,
                            name: get.name.clone(),
                        })
                    }
                    Method::LayoutSet(set) => {
                        let entry = stored.entry(set.name.clone()).or_default();
                        if set.expected_version.is_some_and(|v| v != entry.1) {
                            return response::Result::Error(v1::Error {
                                code: "conflict".into(),
                                message: String::new(),
                            });
                        }
                        *entry = (set.tree_json.clone(), entry.1 + 1);
                        response::Result::Layout(v1::Layout {
                            tree_json: set.tree_json.clone(),
                            version: entry.1,
                            name: set.name.clone(),
                        })
                    }
                    Method::TerminalList(_) => response::Result::Terminals(v1::Terminals {
                        items: alive.lock().unwrap().clone(),
                    }),
                    // Flux ouvert (vide) : sa vue le lâche par `TerminalDetach`.
                    Method::TerminalAttach(a) => {
                        response::Result::TerminalAttached(v1::TerminalAttached {
                            stream_id: a.stream_id,
                        })
                    }
                    _ => response::Result::Ok(v1::Empty {}),
                }
            });
            Fake {
                conn,
                asked,
                docs,
                terminals,
                windows_get,
                methods,
                replies,
                answer,
                held,
                statuses,
                snapshot,
                attach,
                _dir: dir,
            }
        }

        /// Dossiers du faux démon : la liaison s'y connecte.
        pub(crate) fn paths(&self) -> Paths {
            Paths::from_home(self._dir.path().join("home")).unwrap()
        }

        /// `reply` à la prochaine requête `method` (nom de la méthode).
        pub(crate) fn reply(&self, method: &str, reply: response::Result) {
            let mut replies = self.replies.lock().unwrap();
            replies
                .entry(method.to_owned())
                .or_default()
                .push_back(reply);
        }

        /// Requêtes reçues retenues par `keep`.
        pub(crate) fn sent<T>(&self, keep: impl Fn(&Method) -> Option<T>) -> Vec<T> {
            self.methods
                .lock()
                .unwrap()
                .iter()
                .filter_map(keep)
                .collect()
        }

        pub(crate) fn asked(&self, what: &str) -> usize {
            self.asked
                .lock()
                .unwrap()
                .iter()
                .filter(|a| *a == what)
                .count()
        }

        /// Liaison de l'app, branchée sur ce faux démon sans rien charger.
        pub(crate) fn link(&self, cx: &mut TestAppContext) -> Entity<Link> {
            let paths = Paths::from_home(self._dir.path().join("home")).unwrap();
            let link = cx.update(|cx| match Link::global(cx) {
                Some(link) => link,
                None => Link::install(paths, cx),
            });
            link.update(cx, |l, _| l.set_connection(self.conn.clone()));
            link
        }
    }

    /// Terminal vivant de l'espace `space`.
    pub(crate) fn in_space(id: &str, space: &str) -> v1::TerminalInfo {
        v1::TerminalInfo {
            terminal_id: id.into(),
            workspace_id: space.into(),
            background: true,
            pid: 1,
            ..Default::default()
        }
    }

    /// `(nom, dossier)` des dispositions `names`.
    pub(crate) fn spaces(names: &[&str]) -> Vec<(String, String)> {
        names
            .iter()
            .map(|n| ((*n).to_owned(), format!("/r/{n}")))
            .collect()
    }

    /// Document `name` du registre.
    pub(crate) fn registered(
        link: &Entity<Link>,
        name: &str,
        cx: &mut TestAppContext,
    ) -> Entity<SpaceDoc> {
        link.read_with(cx, |l, _| {
            l.docs()
                .find(|(n, _)| n.as_ref() == name)
                .map(|(_, d)| d.clone())
                .expect(name)
        })
    }

    /// Faux démon qui compte `GetStatus` : sa `n`-ième réponse dit `n` terminaux vivants ; sans
    /// `reply`, il ne répond jamais. Capacités `caps` (`J5` d'ordinaire). Projets et dispositions
    /// vides.
    pub(crate) fn status_fake(
        cx: &mut TestAppContext,
        caps: &[&str],
        reply: bool,
    ) -> (
        Arc<Connection>,
        tempfile::TempDir,
        Arc<std::sync::atomic::AtomicU32>,
    ) {
        use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
        cx.executor().allow_parking();
        cx.update(crate::gpui_tokio::init);
        let asked = Arc::new(AtomicU32::new(0));
        let count = asked.clone();
        let (conn, dir) = fake(cx, caps, move |method| match method {
            Some(Method::GetStatus(_)) => {
                let n = count.fetch_add(1, SeqCst) + 1;
                if !reply {
                    return response::Result::Error(v1::Error {
                        code: crate::test_support::NO_REPLY.into(),
                        message: String::new(),
                    });
                }
                response::Result::Status(v1::Status {
                    pid: 1,
                    pty_host_alive: true,
                    terminals_live: n,
                    ..Default::default()
                })
            }
            Some(Method::ProjectList(_)) => response::Result::ProjectSnapshot(Default::default()),
            Some(Method::LayoutGet(get)) if get.name == layout::SIDEBAR => {
                layout_reply(&get.name, r#"{"version":1}"#)
            }
            Some(Method::LayoutGet(get)) => layout_reply(&get.name, ""),
            Some(Method::TerminalList(_)) => response::Result::Terminals(Default::default()),
            _ => response::Result::Ok(v1::Empty {}),
        });
        (conn, dir, asked)
    }

    /// Une requête de plus sur `conn`, sa réponse attendue : celles envoyées avant elle sont toutes
    /// arrivées au faux démon (il les lit dans l'ordre).
    pub(crate) fn barrier(cx: &mut TestAppContext, conn: &Arc<Connection>) {
        let conn = conn.clone();
        let task = cx.update(|cx| {
            Tokio::spawn(cx, async move {
                conn.request(Method::TerminalList(v1::TerminalList {}))
                    .await
            })
        });
        wait(cx, task).unwrap().unwrap();
    }

    /// Terminaux vivants du dernier `Status` relevé ; `None` hors connexion.
    fn live(link: &Entity<Link>, cx: &mut TestAppContext) -> Option<u32> {
        link.read_with(cx, |l, _| match &l.daemon {
            DaemonState::Connected(s) => Some(s.terminals_live),
            _ => None,
        })
    }

    /// Liaison connectée à `conn`, préférences par défaut posées.
    fn polled_link(
        cx: &mut TestAppContext,
        conn: &Arc<Connection>,
        dir: &tempfile::TempDir,
    ) -> Entity<Link> {
        use crate::status_bar::{Prefs, StatusPrefs};
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let link = cx.update(|cx| Link::install(paths, cx));
        cx.update(|cx| cx.set_global(StatusPrefs(Prefs::default())));
        link.update(cx, |l, cx| {
            l.daemon = DaemonState::Connected(v1::Status::default());
            for load in l.connected(conn.clone(), false, cx) {
                load.detach();
            }
        });
        link
    }

    /// Barre et « Ressources » montrées : un `GetStatus` tout de suite, puis toutes les 5 s, sa
    /// réponse posée dans l'état du démon. Barre masquée, ou « Ressources » seul masqué : plus
    /// aucun ; de nouveau montrée : reprise. (Un pas de 5 s à la fois : le minuteur suivant n'est
    /// armé qu'à la réponse, venue par de vraies E/S.)
    #[gpui::test]
    fn status_polled_every_5s_while_visible(cx: &mut TestAppContext) {
        use std::sync::atomic::Ordering::SeqCst;

        use crate::status_bar::{Prefs, STATUS_POLL, StatusPrefs};
        let (conn, dir, asked) = status_fake(cx, &J5, true);
        let link = polled_link(cx, &conn, &dir);
        until(cx, "premier relevé posé", |cx| live(&link, cx) == Some(1));
        for n in 2..=3 {
            cx.executor().advance_clock(STATUS_POLL);
            until(cx, "relevé suivant posé", |cx| live(&link, cx) == Some(n));
        }
        let set = |prefs: Prefs, cx: &mut TestAppContext| {
            cx.update(|cx| cx.set_global(StatusPrefs(prefs)));
            cx.run_until_parked();
        };
        let quiet = |cx: &mut TestAppContext| {
            let before = asked.load(SeqCst);
            cx.executor().advance_clock(Duration::from_secs(20));
            cx.run_until_parked();
            barrier(cx, &conn);
            assert_eq!(asked.load(SeqCst), before, "aucun relevé");
        };
        set(
            Prefs {
                visible: false,
                ..Prefs::default()
            },
            cx,
        );
        quiet(cx);
        set(Prefs::default(), cx);
        until(cx, "reprise", |cx| live(&link, cx) == Some(4));
        set(
            Prefs {
                visible: true,
                hidden: vec!["resources".into()],
            },
            cx,
        );
        quiet(cx);
    }

    /// `GetStatus` sans réponse : abandonné après `REQUEST_TIMEOUT` (les chiffres ne restent pas
    /// figés jusqu'à la déconnexion), le suivant part au tour d'après ; jamais deux en vol.
    #[gpui::test]
    fn slow_status_times_out_then_polls_again(cx: &mut TestAppContext) {
        use std::sync::atomic::Ordering::SeqCst;

        use crate::status_bar::STATUS_POLL;
        let (conn, dir, asked) = status_fake(cx, &J5, false);
        let _link = polled_link(cx, &conn, &dir);
        until(cx, "premier relevé demandé", |_| asked.load(SeqCst) == 1);
        let settle = |cx: &mut TestAppContext| {
            cx.run_until_parked();
            barrier(cx, &conn);
        };
        // Délai écoulé : abandon, puis l'attente du tour suivant ; rien de plus en vol.
        cx.executor().advance_clock(REQUEST_TIMEOUT);
        settle(cx);
        assert_eq!(asked.load(SeqCst), 1);
        cx.executor().advance_clock(STATUS_POLL);
        until(cx, "relevé suivant demandé", |_| asked.load(SeqCst) == 2);
        cx.executor().advance_clock(Duration::from_secs(2));
        settle(cx);
        assert_eq!(asked.load(SeqCst), 2);
    }

    /// Démon sans `layout.tabs.v1` : « Ressources » n'est jamais montré, donc jamais relevé.
    #[gpui::test]
    fn old_daemon_not_polled(cx: &mut TestAppContext) {
        use std::sync::atomic::Ordering::SeqCst;
        let (conn, dir, asked) = status_fake(cx, &J4[..3], true);
        let _link = polled_link(cx, &conn, &dir);
        cx.run_until_parked();
        for _ in 0..3 {
            cx.executor().advance_clock(crate::status_bar::STATUS_POLL);
            cx.run_until_parked();
        }
        barrier(cx, &conn);
        assert_eq!(asked.load(SeqCst), 0);
    }

    /// Un onglet, terminal `x` (espace `b`), sans orphelin.
    pub(crate) const CLEAN_B: &str =
        r#"{"v":2,"tabs":[{"id":"t-x","tree":{"terminal":"x","active":true}}],"active":"t-x"}"#;

    /// `main` et `ws:a` déjà au registre : seuls `ws:b` et `ws:c` sont lus, une fois ; un second
    /// appel ne demande rien. Espaces vides : aucun terminal ouvert.
    #[gpui::test]
    fn load_docs_reads_each_missing_doc_once(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[], Vec::new());
        let link = fake.link(cx);
        link.update(cx, |l, cx| {
            l.drop_connection();
            l.doc(layout::MAIN, "", false, cx);
            l.doc("ws:a", "/r/a", false, cx);
            l.set_connection(fake.conn.clone());
        });
        let all = spaces(&[layout::MAIN, "ws:a", "ws:b", "ws:c"]);
        let load = link.update(cx, |l, cx| l.load_docs(&all, cx));
        wait(cx, load);
        cx.run_until_parked();
        let mut gets: Vec<String> = fake
            .asked
            .lock()
            .unwrap()
            .iter()
            .filter(|a| a.starts_with("LayoutGet"))
            .cloned()
            .collect();
        gets.sort();
        assert_eq!(gets, ["LayoutGet:ws:b", "LayoutGet:ws:c"]);
        assert_eq!(fake.asked("TerminalCreate"), 0, "aucun terminal ouvert");
        let before = fake.asked.lock().unwrap().len();
        let load = link.update(cx, |l, cx| l.load_docs(&all, cx));
        wait(cx, load);
        cx.run_until_parked();
        assert_eq!(fake.asked.lock().unwrap().len(), before, "aucune requête");
        let mut names: Vec<String> =
            link.read_with(cx, |l, _| l.docs().map(|(n, _)| n.to_string()).collect());
        names.sort();
        assert_eq!(names, [layout::MAIN, "ws:a", "ws:b", "ws:c"]);
    }

    /// Deux documents lus sans orphelin (l'un vide) : rien d'écrit, aucun terminal ouvert.
    #[gpui::test]
    fn palette_load_writes_nothing_for_clean_docs(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[("ws:b", CLEAN_B)], vec![in_space("x", "b")]);
        let link = fake.link(cx);
        let load = link.update(cx, |l, cx| l.load_docs(&spaces(&["ws:b", "ws:c"]), cx));
        wait(cx, load);
        cx.run_until_parked();
        assert_eq!(fake.asked("LayoutSet:ws:b"), 0);
        assert_eq!(fake.asked("LayoutSet:ws:c"), 0);
        assert_eq!(fake.asked("TerminalCreate"), 0);
        let b = registered(&link, "ws:b", cx);
        assert_eq!(
            b.read_with(cx, |d, _| d.doc.as_ref().unwrap().tabs.len()),
            1
        );
    }

    /// Document plus récent lu pour la palette : aucun toast ; l'espace affiché, le toast « version
    /// plus récente » paraît. Un espace vide lu pour la palette ouvre son terminal à l'affichage.
    #[gpui::test]
    fn palette_load_shows_no_read_only_toast(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[("ws:w2", r#"{"v":3,"tabs":[]}"#)], Vec::new());
        let (shell, cx) = crate::shell::tests::setup(cx, "[]");
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| {
            m.set_snapshot(crate::sidebar::plan::fixture(), cx)
        });
        let link = fake.link(cx);
        let load = link.update(cx, |l, cx| l.load_docs(&spaces(&["ws:w2", "ws:w10"]), cx));
        wait(cx, load);
        cx.run_until_parked();
        let toasts = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| window.notifications(cx).len())
        };
        let w2 = registered(&link, "ws:w2", cx);
        assert_eq!(
            w2.read_with(cx, |d, _| d.read_only()),
            Some(ReadOnly::TooNew)
        );
        assert_eq!(toasts(cx), 0, "lu sans être montré : aucun toast");
        assert_eq!(fake.asked("TerminalCreate"), 0, "ni terminal");
        let loads = w2.read_with(cx, |d, _| d.loaded.count);
        shell.update_in(cx, |s, window, cx| {
            s.activate_workspace("w2", false, window, cx)
        });
        until(cx, "w2 relu", |cx| {
            w2.read_with(cx, |d, _| d.loaded.count) > loads
        });
        cx.run_until_parked();
        assert_eq!(toasts(cx), 1, "montré : le toast");
        assert!(ReadOnly::TooNew.text().contains("version plus récente"));
        // Jamais d'écran vide : l'espace vide, montré, ouvre un terminal.
        shell.update_in(cx, |s, window, cx| {
            s.activate_workspace("w10", false, window, cx)
        });
        until(cx, "terminal demandé", |_| {
            fake.asked("TerminalCreate") == 1
        });
    }

    /// Document lu pour la palette : il suit `LayoutChanged` comme les autres.
    #[gpui::test]
    fn loaded_doc_follows_layout_changed(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[("ws:b", CLEAN_B)], vec![in_space("x", "b")]);
        let link = fake.link(cx);
        let load = link.update(cx, |l, cx| l.load_docs(&spaces(&["ws:b"]), cx));
        wait(cx, load);
        let b = registered(&link, "ws:b", cx);
        let tabs = |cx: &mut TestAppContext| {
            b.read_with(cx, |d, _| d.doc.as_ref().map_or(0, |d| d.tabs.len()))
        };
        assert_eq!(tabs(cx), 1);
        fake.terminals.lock().unwrap().push(in_space("y", "b"));
        let changed = v1::Event {
            kind: Some(v1::event::Kind::LayoutChanged(v1::LayoutChanged {
                name: "ws:b".into(),
                tree_json: CLEAN_B.replace(
                    r#"],"active""#,
                    r#",{"id":"t-y","tree":{"terminal":"y","active":true}}],"active""#,
                ),
                version: 2,
            })),
        };
        let conn = fake.conn.clone();
        let loads = link.update(cx, |l, cx| l.pumped(Pumped::Event(changed), &conn, cx));
        for load in loads {
            wait(cx, load);
        }
        assert_eq!(tabs(cx), 2);
    }

    /// Panneau « Modifications » fermé partout : un onglet `graph` ouvert rend son espace suivi
    /// (`GitWatch`) ; fermé, plus rien.
    #[gpui::test]
    fn graph_tab_marks_space_shown(cx: &mut TestAppContext) {
        use crate::windows::tests::{first, launched, show};
        let fake = crate::source_control::tests::git_fake(cx);
        let link = launched(cx, &fake);
        let win = first(cx, &link);
        show(cx, &win, "lab");
        let last = |fake: &Fake| {
            fake.sent(|m| match m {
                Method::GitWatch(w) => Some(w.workspace_ids.clone()),
                _ => None,
            })
            .last()
            .cloned()
        };
        until(cx, "aucun", |_| last(&fake) == Some(Vec::new()));
        cx.update(|cx| crate::graph::open_graph_for("lab", cx));
        until(cx, "lab suivi", |_| last(&fake) == Some(vec!["lab".into()]));
        let doc = registered(&link, "ws:lab", cx);
        let leaf = doc.read_with(cx, |d, _| {
            let d = d.doc.as_ref().unwrap();
            d.tabs
                .iter()
                .flat_map(|t| t.tree.leaf_ids())
                .find(|l| l.starts_with("v-"))
                .unwrap()
                .to_owned()
        });
        doc.update(cx, |d, cx| d.close_view(&leaf, cx));
        until(cx, "plus suivi", |_| last(&fake) == Some(Vec::new()));
    }

    /// Derniers `selected` et `visible` envoyés par `GitWatch`.
    fn watch_focus(fake: &Fake) -> Option<(String, Vec<String>)> {
        fake.sent(|m| match m {
            Method::GitWatch(w) => Some((w.selected.clone(), w.visible.clone())),
            _ => None,
        })
        .last()
        .cloned()
    }

    /// Barre de droite fermée : passer d'un espace à l'autre renvoie `GitWatch`, `selected` sur le
    /// nouvel espace (cadence des hébergeurs, J5d).
    #[gpui::test]
    fn watch_sends_selected_without_panel(cx: &mut TestAppContext) {
        use crate::windows::tests::{first, launched, show};
        let fake = crate::source_control::tests::git_fake(cx);
        let link = launched(cx, &fake);
        let win = first(cx, &link);
        show(cx, &win, "lab");
        let lab = Some(("lab".to_owned(), vec!["lab".to_owned()]));
        until(cx, "lab choisi", |_| watch_focus(&fake) == lab);
        show(cx, &win, "api");
        let api = Some(("api".to_owned(), vec!["api".to_owned()]));
        until(cx, "api choisi", |_| watch_focus(&fake) == api);
        let open = win
            .2
            .read_with(cx, |s, cx| s.right_bar.as_ref().map(|b| b.read(cx).open));
        assert_eq!(open, Some(false), "barre de droite fermée");
    }

    /// Deux fenêtres sur deux espaces : `visible` porte les deux ; le focus passe de l'une à l'autre,
    /// `selected` suit.
    #[gpui::test]
    fn watch_selected_follows_focused_window(cx: &mut TestAppContext) {
        use crate::windows::tests::{first, launched, new_win, show};
        let fake = crate::source_control::tests::git_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        let b = new_win(cx, &link);
        show(cx, &b, "api");
        let both = vec!["api".to_owned(), "lab".to_owned()];
        cx.update(|cx| crate::windows::focus_window(&b.0, cx));
        until(cx, "api choisi", |_| {
            watch_focus(&fake) == Some(("api".into(), both.clone()))
        });
        cx.update(|cx| crate::windows::focus_window(&a.0, cx));
        until(cx, "lab choisi", |_| {
            watch_focus(&fake) == Some(("lab".into(), both.clone()))
        });
    }
}

#[cfg(all(test, unix))]
pub(crate) mod daemon_tests {
    use std::time::{Duration, Instant};

    use gpui::TestAppContext;
    use nyris_runtime::layout;

    use super::tests::connected;
    use super::*;
    use crate::gpui_tokio::Tokio;
    use crate::test_support::init;

    fn until(
        cx: &mut TestAppContext,
        what: &str,
        mut cond: impl FnMut(&mut TestAppContext) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            cx.run_until_parked();
            if cond(cx) {
                return;
            }
            assert!(Instant::now() < deadline, "jamais : {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub(crate) fn retrying(link: &Entity<Link>, cx: &mut TestAppContext) -> bool {
        link.read_with(cx, |l, _| matches!(l.daemon, DaemonState::Retrying { .. }))
    }

    /// Connexion perdue puis refaite (premier essai après `RECONNECT_EVERY`) : chaque document du
    /// registre est relu sur la nouvelle connexion.
    #[gpui::test]
    fn reconnect_reloads_every_doc(cx: &mut TestAppContext) {
        let Some((mut daemon, _conn)) = init(cx) else {
            return;
        };
        let link = cx.update(|cx| Link::install(daemon.paths.clone(), cx));
        let docs = link.update(cx, |l, cx| {
            [
                l.doc(layout::MAIN, "", false, cx),
                l.doc(layout::FLOATING, "", false, cx),
            ]
        });
        docs[1].update(cx, |d, cx| d.unpark(cx)).detach();
        link.update(cx, |l, cx| l.connect(false, cx));
        let loaded = |cx: &mut TestAppContext| {
            docs.iter()
                .map(|d| d.read_with(cx, |d, _| d.loaded.count))
                .collect::<Vec<_>>()
        };
        until(cx, "connecté, documents chargés", |cx| {
            connected(&link, cx) && loaded(cx).iter().all(|n| *n > 0)
        });
        let before = loaded(cx);
        daemon.stop_daemon();
        until(cx, "connexion perdue", |cx| retrying(&link, cx));
        let rt = cx.update(|cx| Tokio::handle(cx));
        rt.block_on(daemon.start_daemon());
        cx.executor().advance_clock(Duration::from_millis(500));
        until(cx, "reconnecté, chaque document relu", |cx| {
            connected(&link, cx) && loaded(cx).iter().zip(&before).all(|(now, was)| now > was)
        });
        let conn = link.read_with(cx, |l, _| l.connection()).unwrap();
        for doc in &docs {
            assert!(doc.read_with(cx, |d, _| {
                d.conn.as_ref().is_some_and(|c| Arc::ptr_eq(c, &conn))
            }));
        }
    }

    /// « Redémarrer le démon » : le démon reçoit `Shutdown` et sort ; relancé, la liaison se
    /// reconnecte d'elle-même (sans « Réessayer »), et les terminaux vivants sont les mêmes.
    #[gpui::test]
    fn restart_button_relaunches_daemon(cx: &mut TestAppContext) {
        let Some((mut daemon, conn)) = init(cx) else {
            return;
        };
        let rt = cx.update(|cx| Tokio::handle(cx));
        let id = rt
            .block_on(conn.terminal_create(Default::default()))
            .unwrap();
        let link = cx.update(|cx| Link::install(daemon.paths.clone(), cx));
        link.update(cx, |l, cx| l.connect(false, cx));
        until(cx, "connecté", |cx| connected(&link, cx));
        link.update(cx, |l, cx| l.restart_daemon(cx));
        let reason = rt.block_on(conn.closed());
        assert!(
            !crate::daemon_state::reconnects_after(&reason),
            "arrêt annoncé : {reason:?}"
        );
        until(cx, "nouvel essai programmé", |cx| retrying(&link, cx));
        // `ensure_daemon` est coupé sous test : le test relance le démon à sa place.
        daemon.stop_daemon();
        rt.block_on(daemon.start_daemon());
        cx.executor().advance_clock(Duration::from_millis(500));
        until(cx, "reconnecté", |cx| connected(&link, cx));
        let now = link.read_with(cx, |l, _| l.connection()).unwrap();
        let list = rt.block_on(now.terminal_list()).unwrap();
        assert!(
            list.iter().any(|t| t.terminal_id == id && !t.exited),
            "{list:#?}"
        );
    }
}
