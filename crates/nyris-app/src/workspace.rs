//! Espace de travail : les panneaux de terminal, rangés selon la disposition enregistrée par le
//! démon (`nyris_runtime::layout`). L'app rouverte retrouve ses panneaux où elle les avait laissés.
//!
//! Toute modification (insertion, retrait, panneau actif, fin de glissement d'un séparateur) est
//! écrite au démon, une écriture à la fois et dans l'ordre. Le démon renvoie chaque écriture à
//! toutes les connexions (`LayoutChanged`) : les nôtres, reconnues dans la file `written`, sont
//! ignorées ; les autres (`nyris term new`, une autre fenêtre) sont accordées à la liste des
//! terminaux.
//!
//! Chaque écriture porte la version de la disposition sur laquelle elle se fonde ; l'écrivain enchaîne
//! la suivante sur la version rendue. Une écriture d'ailleurs passée entre-temps la fait refuser
//! (`conflict`) : nos écritures en file, périmées, sont jetées, la disposition relue et accordée aux
//! terminaux (le panneau ajouté ailleurs, vivant, revient), puis réécrite.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use gpui::{
    AnyElement, App, ClipboardItem, Context, Entity, EventEmitter, IntoElement, ParentElement,
    Render, SharedString, Styled, Subscription, Task, WeakEntity, Window, div, prelude::*, px,
};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::resizable::{ResizableState, h_resizable, resizable_panel, v_resizable};
use nyris_protocol::v1;
use nyris_protocol::v1::event::Kind;
use nyris_runtime::client::{ClientError, Connection};
use nyris_runtime::layout::{self, Axis, Node};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use crate::gpui_tokio::{JoinError, Tokio};
use crate::menus::{AppSettings, save_settings, show_toast};
use crate::settings::TerminalSettings;
use crate::terminal::clipboard::{ContextSource, context_text};
use crate::terminal::close_guard;
use crate::terminal::link::{Link, Started, spawn_link, started};
use crate::terminal::model::sanitize_title;
use crate::terminal::view::{TerminalEvent, TerminalView, offline_hint};

/// Panneau qui n'a pas le focus (habitude Orca).
const INACTIVE_OPACITY: f32 = 0.9;
/// Tous les panneaux, connexion perdue : l'écran reste, il ne vit plus.
const DISCONNECTED_OPACITY: f32 = 0.5;
/// Taille d'un terminal créé sans panneau actif pour la donner.
const DEFAULT_SIZE: (u16, u16) = (80, 24);
/// Panneau actif changé à la souris (clic, survol) : écrit au démon après ce délai sans autre
/// changement ; un balayage de la souris sur les panneaux n'écrit qu'une fois.
const ACTIVE_SAVE_DELAY: Duration = Duration::from_millis(300);

/// Canal de l'écrivain des dispositions, sa tâche Tokio et celle qui relit la disposition après un
/// refus (arrêtées avec lui).
type Writer = (
    UnboundedSender<String>,
    Task<Result<(), JoinError>>,
    Task<()>,
);

/// Une de nos dispositions dont l'écho n'est pas revenu ; `done` : le démon l'a enregistrée.
struct Pending {
    json: String,
    done: bool,
}

/// File partagée avec l'écrivain, qui marque chaque écriture faite et retire celles refusées.
type Written = Arc<Mutex<VecDeque<Pending>>>;

fn lock(written: &Written) -> MutexGuard<'_, VecDeque<Pending>> {
    written.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Workspace {
    /// Disposition tenue (`layout::MAIN`, `layout::FLOATING`, `ws:<id>`) : lue, écrite et suivie
    /// sous ce nom.
    layout: SharedString,
    /// Dossier de l'espace (`ws:<id>`) : celui d'un terminal créé sans panneau actif ; vide pour la
    /// principale et le flottant.
    dir: String,
    tree: Option<Node>,
    panes: HashMap<String, Entity<TerminalView>>,
    conn: Option<Arc<Connection>>,
    /// Un état par scission, par chemin de nœud ; vidé à chaque changement de structure (un chemin
    /// ne désigne plus le même nœud).
    splits: HashMap<Vec<usize>, Entity<ResizableState>>,
    /// Nos dispositions écrites, dans l'ordre, dont l'écho n'est pas encore revenu : deux écritures
    /// rapides X puis Y ne font pas prendre l'écho de X pour un changement venu d'ailleurs.
    written: Written,
    /// Version de la disposition du démon la plus récente connue (lue, écrite, ou reçue) : celle sur
    /// laquelle se fonde la prochaine écriture. Propre à la connexion.
    version: Arc<AtomicU64>,
    /// Écrivain de la connexion : une tâche Tokio qui envoie les dispositions une à une.
    writer: Option<Writer>,
    /// Première ouverture faite : un arbre vide montre ensuite l'état vide au lieu d'ouvrir un
    /// terminal.
    launched: bool,
    /// Le premier chargement donne le focus au panneau actif (lancement de l'app) ; faux pour un
    /// espace monté sans focus (retour à `main` quand l'espace affiché disparaît).
    launch_focus: bool,
    subscriptions: HashMap<String, Subscription>,
    /// Panneaux dont le shell est attendu (`wait_started`) sur la connexion actuelle : jamais deux
    /// attentes pour le même.
    waiting: HashSet<String>,
    /// Panneaux dont la fermeture attend la sonde du démon : un second « Fermer » est ignoré.
    probing: HashSet<String>,
    /// Panneau rendu actif à la souris et son écriture différée (`ACTIVE_SAVE_DELAY`) ; seule une
    /// écriture envoyée de l'arbre l'efface.
    active_save: Option<(String, Task<()>)>,
    /// Caché (terminal flottant) : aucune vue, rien de relu ; l'arbre, la connexion et l'écrivain
    /// restent.
    parked: bool,
    /// Terminaux demandés au démon, pas encore placés : un panneau arrive. Tant qu'il y en a, le
    /// lancement n'en demande pas un autre et l'arbre vidé n'annonce pas `Emptied`.
    creating: usize,
}

/// Dernier panneau retiré (fermé, sorti, oublié) : le terminal flottant se cache.
pub struct Emptied;

impl EventEmitter<Emptied> for Workspace {}

/// L'espace tenu n'existe plus chez le démon (`unknown_workspace` à la création d'un terminal) : la
/// coquille revient à la principale.
pub struct SpaceGone;

impl EventEmitter<SpaceGone> for Workspace {}

impl Default for Workspace {
    fn default() -> Self {
        Self::new()
    }
}

impl Workspace {
    /// Disposition principale.
    pub fn new() -> Self {
        Self::with_layout(layout::MAIN.into(), String::new())
    }

    /// Terminal flottant : ses terminaux sont créés `background` (la principale ne les adopte pas) et
    /// il n'adopte aucun terminal. À n'ouvrir que si le démon annonce `CAP_LAYOUT_NAMED` : un ancien
    /// démon écrirait sa disposition sur la principale.
    pub fn floating() -> Self {
        Self::with_layout(layout::FLOATING.into(), String::new())
    }

    /// Espace d'un projet : disposition `layout` (`ws:<id>`), terminaux créés dans cet espace
    /// (`background` : un client J2 ne les adopte jamais), dans `dir` sans panneau actif.
    pub fn for_space(layout: SharedString, dir: String) -> Self {
        Self::with_layout(layout, dir)
    }

    /// `launch_focus` : son premier chargement prend le focus (oui par défaut).
    pub fn launch_focus(mut self, focus: bool) -> Self {
        self.launch_focus = focus;
        self
    }

    fn with_layout(layout: SharedString, dir: String) -> Self {
        Self {
            layout,
            dir,
            tree: None,
            panes: HashMap::new(),
            conn: None,
            splits: HashMap::new(),
            written: Written::default(),
            version: Arc::default(),
            writer: None,
            launched: false,
            launch_focus: true,
            subscriptions: HashMap::new(),
            waiting: HashSet::new(),
            probing: HashSet::new(),
            active_save: None,
            parked: false,
            creating: 0,
        }
    }

    /// Caché : vues lâchées (flux détachés, rien de peint ni gardé côté app), les terminaux tournent
    /// dans le démon. L'arbre, la connexion et l'écrivain restent : un terminal en cours de création
    /// y arrive, et l'affichage suivant relit tout. Stationnement des terminaux cachés (J2).
    pub fn park(&mut self, cx: &mut Context<Self>) {
        self.parked = true;
        // Réaffiché comme au lancement : disposition vide (ou ne gardant que des terminaux sortis
        // avec 0) → un terminal neuf.
        self.launched = false;
        self.panes.clear();
        self.subscriptions.clear();
        self.splits.clear();
        self.waiting.clear();
        cx.notify();
    }

    /// Réaffiché : terminaux et disposition relus, vues recréées et rattachées (instantané neuf),
    /// focus au panneau actif ; disposition vide : un terminal neuf, dans le dossier personnel.
    pub fn unpark(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        self.parked = false;
        self.load(None, true, window, cx)
    }

    pub fn connection(&self) -> Option<Arc<Connection>> {
        self.conn.clone()
    }

    pub fn layout(&self) -> &SharedString {
        &self.layout
    }

    /// `f` sur la vue du panneau actif ; rien sans panneau.
    pub fn on_active(
        &self,
        window: &mut Window,
        cx: &mut App,
        f: impl FnOnce(&mut TerminalView, &mut Window, &mut Context<TerminalView>),
    ) {
        if let Some(view) = self.active_view() {
            view.update(cx, |v, cx| f(v, window, cx));
        }
    }

    /// `f` sur le panneau actif, seulement si c'est sa propre vue qui a le focus : un champ du
    /// panneau (sous le contexte `Terminal`) garde ses touches, la copie, le collage et la sélection
    /// ne visent pas le shell à sa place.
    pub fn on_focused(
        &self,
        window: &Window,
        cx: &mut App,
        f: impl FnOnce(&mut TerminalView, &mut Context<TerminalView>),
    ) {
        if let Some(view) = self.active_view()
            && view.read(cx).focus_handle().is_focused(window)
        {
            view.update(cx, f);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tree.is_none()
    }

    /// Un terminal demandé au démon, pas encore arrivé.
    #[cfg(all(test, unix))]
    pub(crate) fn creating(&self) -> bool {
        self.creating > 0
    }

    /// Connecté, premier chargement pas encore fait : ni panneau ni état vide à montrer.
    pub fn is_loading(&self) -> bool {
        self.conn.is_some() && !self.launched && !self.parked
    }

    pub fn active_view(&self) -> Option<Entity<TerminalView>> {
        let id = self.tree.as_ref()?.active()?;
        self.panes.get(id).cloned()
    }

    /// Titre du panneau actif (fenêtre, barre de titre) : choisi, sinon celui du programme.
    pub fn active_title(&self, cx: &App) -> Option<String> {
        let view = self.active_view()?.read(cx);
        let title = view
            .pane_title
            .clone()
            .or_else(|| view.model.title.clone())?;
        (!title.is_empty()).then_some(title)
    }

    /// Focus au panneau actif ; faux s'il n'y en a pas.
    pub fn focus_active(&self, window: &mut Window, cx: &mut App) -> bool {
        let Some(view) = self.active_view() else {
            return false;
        };
        let handle = view.read(cx).focus_handle().clone();
        window.focus(&handle, cx);
        true
    }

    /// Connexion (re)faite : disposition et terminaux relus, vues créées ou rattachées. `focus` :
    /// focus au panneau actif (lancement, « Réessayer ») ; sinon (reconnexion automatique) il ne
    /// suit le panneau actif que s'il était dans un terminal, jamais pris à un champ ou un
    /// dialogue. La tâche rendue finit une fois tout accordé.
    pub fn connected(
        &mut self,
        conn: Arc<Connection>,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        // Liens d'une connexion précédente (« Réessayer » alors qu'elle vivait) lâchés : toutes les
        // vues se rattachent à celle-ci.
        self.disconnected(cx);
        let (tx, mut rx) = unbounded_channel::<String>();
        let (reload_tx, mut reload_rx) = unbounded_channel::<()>();
        let writer = conn.clone();
        // File et version neuves : l'écrivain d'avant, arrêté, n'y touche plus.
        self.written = Written::default();
        self.version = Arc::default();
        let (written, version) = (self.written.clone(), self.version.clone());
        let name = self.layout.clone();
        let task = Tokio::spawn(cx, async move {
            while let Some(json) = rx.recv().await {
                // Lue à l'envoi : la suivante de deux écritures rapides se fonde sur la première.
                let expected = version.load(Ordering::SeqCst);
                match writer.layout_set_in(&name, &json, Some(expected)).await {
                    Ok(written_version) => {
                        version.fetch_max(written_version, Ordering::SeqCst);
                        settle(&written, &json, true);
                    }
                    Err(ClientError::Daemon(e)) if e.code == "conflict" => {
                        tracing::debug!("disposition refusée (version {expected}) : relue");
                        // Écrite ailleurs entre-temps : nos écritures en file se fondent sur un arbre
                        // périmé, jetées (sous le verrou de `save` : aucune n'est inscrite sans être
                        // vidée) ; la disposition est relue, accordée, puis réécrite.
                        let mut queue = lock(&written);
                        while rx.try_recv().is_ok() {}
                        queue.retain(|p| p.done);
                        drop(queue);
                        let _ = reload_tx.send(());
                    }
                    Err(e) => {
                        tracing::warn!("disposition non enregistrée : {e}");
                        settle(&written, &json, false);
                    }
                }
            }
        });
        let reload = cx.spawn_in(window, async move |this, cx| {
            while reload_rx.recv().await.is_some() {
                // Refus arrivés pendant la relecture précédente : une seule relecture pour tous.
                while reload_rx.try_recv().is_ok() {}
                let Ok(load) =
                    this.update_in(cx, |ws, window, cx| ws.load(None, false, window, cx))
                else {
                    return;
                };
                load.await;
            }
        });
        self.writer = Some((tx, task, reload));
        self.conn = Some(conn);
        self.load(None, focus, window, cx)
    }

    /// Connexion perdue : liens lâchés, écrans gardés et atténués jusqu'à la reconnexion.
    pub fn disconnected(&mut self, cx: &mut Context<Self>) {
        self.conn = None;
        self.writer = None;
        self.waiting.clear();
        lock(&self.written).clear();
        for view in self.panes.values() {
            view.update(cx, |v, cx| v.relink(None, cx));
        }
        cx.notify();
    }

    /// Événements perdus : terminaux et disposition relus. Les échos perdus avec eux ne reviendront
    /// pas : nos écritures déjà faites ne sont plus attendues.
    pub fn resync(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        lock(&self.written).retain(|p| !p.done);
        self.load(None, false, window, cx)
    }

    /// Un événement du démon ; rend le chargement qu'il lance (la boucle des événements l'attend).
    pub fn on_event(
        &mut self,
        event: v1::Event,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Task<()>> {
        match event.kind? {
            Kind::TerminalExited(exit) => {
                let view = self.panes.get(&exit.terminal_id)?.clone();
                if exit.code == Some(0) {
                    // Sorti proprement : le démon l'oublie, puis le panneau se ferme.
                    return Some(self.forget_exited(exit.terminal_id, window, cx));
                }
                view.update(cx, |v, cx| v.set_exited(exit.code, cx));
                None
            }
            Kind::TerminalTitle(t) => {
                let view = self.panes.get(&t.terminal_id)?;
                view.update(cx, |v, cx| {
                    v.model.title = t.title.as_deref().map(sanitize_title);
                    cx.notify();
                });
                None
            }
            Kind::TerminalCwd(c) => {
                let view = self.panes.get(&c.terminal_id)?;
                // L'en-tête peut montrer le dossier.
                view.update(cx, |v, cx| {
                    v.cwd = Some(c.cwd);
                    cx.notify();
                });
                None
            }
            Kind::TerminalBell(b) => {
                self.panes
                    .get(&b.terminal_id)?
                    .update(cx, |v, cx| v.ring(cx));
                None
            }
            Kind::LayoutChanged(changed) => {
                // Une autre disposition (vide : `main`, d'un ancien démon).
                let name = if changed.name.is_empty() {
                    layout::MAIN
                } else {
                    &changed.name
                };
                if name != self.layout.as_ref() {
                    return None;
                }
                if own_echo(&mut lock(&self.written), &changed.tree_json)
                    || changed.tree_json == self.json()
                {
                    // Notre écho, ou notre arbre : sa version est la nôtre, même avant la réponse
                    // de l'écrivain.
                    self.version.fetch_max(changed.version, Ordering::SeqCst);
                    return None;
                }
                // Venue d'ailleurs : sa version n'est adoptée qu'avec l'arbre, par `load` juste
                // avant `apply` ; d'ici là, une écriture de l'app se fonde sur l'ancienne et est
                // refusée au lieu d'écraser cet arbre.
                let layout = v1::Layout {
                    tree_json: changed.tree_json,
                    version: changed.version,
                    name: changed.name,
                };
                Some(self.load(Some(layout), false, window, cx))
            }
            _ => None,
        }
    }

    /// Nouveau terminal après le panneau actif, le long de `axis` : dossier et taille du panneau
    /// actif, sinon le dossier de l'espace (vide : celui que choisit le démon, le dossier personnel
    /// pour la principale) et 80 × 24.
    pub fn new_terminal(&mut self, axis: Axis, window: &mut Window, cx: &mut Context<Self>) {
        self.create_terminal(axis, true, window, cx);
    }

    /// `new_terminal` ; `focus` : le panneau neuf prend le focus (faux pour le terminal du lancement
    /// d'un espace monté sans focus).
    fn create_terminal(
        &mut self,
        axis: Axis,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(conn) = self.conn.clone() else {
            offline_hint(cx);
            return;
        };
        let (cwd, (cols, rows)) = match self.active_view() {
            Some(view) => {
                let view = view.read(cx);
                (view.cwd.clone().unwrap_or_default(), view.grid_size())
            }
            None => (self.dir.clone(), DEFAULT_SIZE),
        };
        let (cols, rows) = if cols == 0 || rows == 0 {
            DEFAULT_SIZE
        } else {
            (cols, rows)
        };
        let workspace_id = layout::layout_workspace_id(&self.layout)
            .unwrap_or_default()
            .to_owned();
        // Flottant ou espace : jamais adopté par la principale d'un client J2.
        let background = self.layout == layout::FLOATING || !workspace_id.is_empty();
        self.creating += 1;
        let create = Tokio::spawn(cx, async move {
            conn.terminal_create(v1::TerminalCreate {
                cwd,
                cols: cols.into(),
                rows: rows.into(),
                background,
                workspace_id,
                ..Default::default()
            })
            .await
        });
        cx.spawn_in(window, async move |this, cx| {
            let (error, gone) = match create.await {
                Ok(Ok(id)) => {
                    this.update_in(cx, |ws, window, cx| {
                        ws.creating -= 1;
                        ws.insert(id, axis, focus, window, cx)
                    })
                    .ok();
                    return;
                }
                Ok(Err(e)) => {
                    let gone =
                        matches!(&e, ClientError::Daemon(e) if e.code == "unknown_workspace");
                    (e.to_string(), gone)
                }
                Err(e) => (e.to_string(), false),
            };
            tracing::error!("nouveau terminal : {error}");
            this.update(cx, |ws, cx| {
                ws.creating -= 1;
                // Plus rien à attendre et plus aucun panneau : vide.
                if ws.tree.is_none() && ws.creating == 0 {
                    cx.emit(Emptied);
                }
                if gone {
                    cx.emit(SpaceGone);
                }
            })
            .ok();
            // Espace disparu : la coquille revient à la principale, sans toast d'erreur.
            if gone {
                return;
            }
            cx.update(|_, cx| {
                show_toast(Notification::error(error).title("Terminal non créé"), cx)
            })
            .ok();
        })
        .detach();
    }

    /// Ferme le panneau actif : son terminal est tué, le précédent prend le focus. Un terminal vivant
    /// est d'abord sondé (`close_guard`) : un programme en cours, ou pas de réponse, demande
    /// confirmation.
    pub fn close_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.tree.as_ref().and_then(Node::active).map(str::to_owned) else {
            return;
        };
        let Some(conn) = self.conn.clone() else {
            offline_hint(cx);
            return;
        };
        let exited = self
            .panes
            .get(&id)
            .is_some_and(|v| v.read(cx).model.exited.is_some());
        if exited || !close_guard::enabled(cx) {
            self.close_pane(&id, window, cx);
            return;
        }
        if !self.probing.insert(id.clone()) {
            return;
        }
        let probe = close_guard::probe(conn, id.clone(), cx);
        cx.spawn_in(window, async move |this, cx| {
            let state = probe.await;
            this.update_in(cx, |ws, window, cx| {
                ws.probing.remove(&id);
                // Panneau parti entre-temps (sorti, retiré ailleurs) : rien à fermer.
                if !ws.panes.contains_key(&id) {
                    return;
                }
                if state == v1::ProbeState::Idle {
                    ws.close_pane(&id, window, cx);
                    return;
                }
                // Le focus a changé de panneau pendant la sonde : le dialogue nomme celui qui sera fermé.
                let active = ws.tree.as_ref().and_then(Node::active) == Some(id.as_str());
                let other = (!active).then(|| {
                    ws.panes[&id]
                        .read(cx)
                        .model
                        .title
                        .clone()
                        .unwrap_or_default()
                });
                let heading = close_guard::heading(other.as_deref());
                let this = cx.weak_entity();
                close_guard::confirm(heading, window, cx, move |window, cx| {
                    this.update(cx, |ws, cx| {
                        if ws.panes.contains_key(&id) {
                            ws.close_pane(&id, window, cx);
                            ws.focus_active(window, cx);
                        }
                    })
                    .ok();
                });
            })
            .ok();
        })
        .detach();
    }

    /// Tue le terminal `id` et retire son panneau. Sans démon, le terminal survivrait au panneau : rien
    /// n'est fermé.
    fn close_pane(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.conn.is_none() {
            offline_hint(cx);
            return;
        }
        self.kill(id, cx);
        self.remove_pane(id, window, cx);
    }

    /// Panneau suivant ou précédent, dans l'ordre de l'arbre, en boucle.
    pub fn focus_pane(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tree) = &mut self.tree else {
            return;
        };
        let order: Vec<String> = tree.panes().into_iter().map(str::to_owned).collect();
        let n = order.len();
        let at = tree
            .active()
            .and_then(|a| order.iter().position(|p| p == a))
            .unwrap_or(0);
        let next = if forward {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        };
        if tree.active() != Some(order[next].as_str()) && tree.set_active(&order[next]) {
            self.save();
        }
        self.focus_active(window, cx);
        cx.notify();
    }

    /// Champ de renommage du panneau actif. Sans démon, le titre ne pourrait pas s'enregistrer : un
    /// avis à la place.
    pub fn rename_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.active_view() else {
            return;
        };
        if self.conn.is_none() {
            offline_hint(cx);
            return;
        }
        view.update(cx, |v, cx| v.start_rename(window, cx));
    }

    /// Retire le titre choisi du panneau actif.
    pub fn clear_active_title(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.tree.as_ref().and_then(Node::active).map(str::to_owned) else {
            return;
        };
        if self.conn.is_none() {
            offline_hint(cx);
            return;
        }
        self.set_title(&id, None, cx);
    }

    /// Titre choisi du panneau `id` posé (ou retiré) et la disposition écrite, s'il change.
    fn set_title(&mut self, id: &str, title: Option<String>, cx: &mut Context<Self>) {
        if let Some(tree) = &mut self.tree
            && tree.set_pane_title(id, title)
        {
            self.save();
            self.sync_headers(cx);
            cx.notify();
        }
    }

    /// Titre choisi et en-tête (au moins deux panneaux) de chaque vue, depuis l'arbre.
    fn sync_headers(&self, cx: &mut App) {
        let Some(tree) = &self.tree else {
            return;
        };
        let multi = tree.panes().len() >= 2;
        for (id, view) in &self.panes {
            let title = tree.pane_title(id);
            view.update(cx, |v, cx| {
                if v.pane_title != title || v.multi_pane != multi {
                    v.pane_title = title;
                    v.multi_pane = multi;
                    cx.notify();
                }
            });
        }
    }

    /// Taille de police : `step` points de plus (bornée à 6–72), ou rétablie (`None` : clé retirée).
    /// Enregistrée si le fichier des réglages était valide au lancement ; tous les panneaux
    /// remesurent leur cellule (le focalisé renvoie sa grille).
    pub fn change_font_size(
        &mut self,
        step: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = cx.global_mut::<AppSettings>();
        let current = state.settings.terminal().0.font_size;
        let size = step.map(|step| (current + step).clamp(6.0, 72.0));
        // Taille inchangée (borne atteinte, ou déjà celle par défaut) : rien à réécrire.
        if size.unwrap_or(TerminalSettings::default().font_size) == current {
            return;
        }
        state.settings.set_terminal_font_size(size);
        let failed = state
            .path
            .clone()
            .and_then(|path| save_settings(&path, |s| s.set_terminal_font_size(size)).err());
        if let Some(message) = failed {
            tracing::error!("{message}");
            show_toast(
                Notification::error(message).title("Taille de police non enregistrée"),
                cx,
            );
        }
        self.reload_settings(window, cx);
    }

    /// Réglages du terminal en mémoire (`AppSettings`) repris par tous les panneaux (police,
    /// cellule, palette), après une modification.
    pub fn reload_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = cx.global::<AppSettings>().settings.terminal().0;
        for view in self.panes.values() {
            view.update(cx, |v, cx| v.set_settings(settings.clone(), window, cx));
        }
    }

    /// Sélection du panneau actif, sinon sortie de la dernière commande, sinon écran visible (avec un
    /// avis) : au presse-papiers. Sans démon, seule la sélection se copie.
    pub fn copy_context(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.active_view() else {
            return;
        };
        // Par la copie de la vue : « Tout sélectionner » y charge d'abord l'historique manquant.
        if view.read(cx).selected_text().is_some() {
            view.update(cx, |v, cx| v.copy(cx));
            return;
        }
        let view = view.read(cx);
        let Some(conn) = self.conn.clone() else {
            offline_hint(cx);
            return;
        };
        let id = view.terminal_id.clone();
        let screen = view.model.visible_text();
        let last = Tokio::spawn(cx, async move { conn.terminal_last_output(&id).await });
        cx.spawn(async move |_, cx| {
            let last = match last.await {
                Ok(Ok(last)) => Some(last),
                Ok(Err(e)) => {
                    tracing::warn!("sortie de la dernière commande : {e}");
                    None
                }
                Err(e) => {
                    tracing::warn!("sortie de la dernière commande : {e}");
                    None
                }
            };
            let (text, source) = context_text(None, last, screen);
            cx.update(|cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                if source == ContextSource::Screen {
                    struct ScreenCopied;
                    show_toast(
                        Notification::info(
                            "Sortie de la dernière commande indisponible : écran copié.",
                        )
                        .id::<ScreenCopied>(),
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    /// Relit les terminaux, et la disposition sauf si `layout` est donnée, puis accorde l'arbre.
    fn load(
        &mut self,
        layout: Option<v1::Layout>,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let Some(conn) = self.conn.clone().filter(|_| !self.parked) else {
            return Task::ready(());
        };
        let name = self.layout.clone();
        let fetch = Tokio::spawn(cx, async move {
            let layout = match layout {
                Some(layout) => layout,
                None => conn.layout_get_in(&name).await?,
            };
            Ok::<_, ClientError>((layout, conn.terminal_list().await?))
        });
        cx.spawn_in(window, async move |this, cx| match fetch.await {
            Ok(Ok((layout, list))) => {
                this.update_in(cx, |ws, window, cx| {
                    // Caché entre-temps : l'affichage suivant relira.
                    if ws.parked {
                        return;
                    }
                    // Plus ancienne que la version connue (relue avant une écriture, ou événement
                    // dépassé) : son arbre n'est pas repris ; le nôtre est accordé à la liste.
                    let json = if layout.version < ws.version.load(Ordering::SeqCst) {
                        ws.json()
                    } else {
                        ws.version.fetch_max(layout.version, Ordering::SeqCst);
                        layout.tree_json
                    };
                    ws.apply(&json, &list, focus, window, cx)
                })
                .ok();
            }
            Ok(Err(e)) => tracing::warn!("terminaux et disposition non relus : {e}"),
            Err(e) => tracing::warn!("terminaux et disposition non relus : {e}"),
        })
    }

    /// Accorde la disposition `json` à la liste des terminaux du démon.
    fn apply(
        &mut self,
        json: &str,
        list: &[v1::TerminalInfo],
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut unreadable = false;
        // Lue pendant que nos écritures sont en route (venue d'ailleurs, ou relue) : elles passeront
        // après elle chez le démon, c'est notre arbre qui reste (complété des terminaux ajoutés).
        let base = if !lock(&self.written).is_empty() {
            self.tree.clone()
        } else {
            layout::parse(json).unwrap_or_else(|e| {
                tracing::warn!("{e}");
                unreadable = true;
                None
            })
        };
        // Sortis avec 0 : leur panneau reste (à sa place, même vue) jusqu'à la réponse du démon, qui
        // l'oublie (le panneau se ferme alors) ou répond qu'un autre client l'a relancé. Code masqué
        // pour `reconcile`, qui sinon retirerait le panneau.
        let held: Vec<v1::TerminalInfo> = layout::terminals_for(&self.layout, list)
            .map(|t| {
                let mut t = t.clone();
                if exited_zero(&t) {
                    t.exit_code = None;
                }
                t
            })
            .collect();
        // Espace dont tous les panneaux ont perdu leur terminal hors de l'écran (mis en veille, J3d) :
        // son état vide, pas de terminal du lancement.
        let slept = base.is_some() && layout::layout_workspace_id(&self.layout).is_some();
        let (mut tree, _) = layout::reconcile(base, &held);
        let slept = slept && tree.is_none();
        // Panneau rendu actif à la souris, pas encore écrit : il le reste dans l'arbre relu (la
        // structure d'un autre client est gardée), écrit plus bas s'il diffère.
        if let (Some(tree), Some((id, _))) = (&mut tree, &self.active_save) {
            tree.set_active(id);
        }
        // Ce qui s'écrit : l'arbre rapproché, sans l'actif d'un champ ci-dessous.
        let to_write = tree.as_ref().map(layout::to_json).unwrap_or_default();
        // Le focus est dans un champ d'un panneau (recherche, renommage, menu) : ce panneau reste
        // actif, sinon ⌘W, la recherche et le titre viseraient un autre panneau que celui du champ.
        // Le focus suit le panneau actif, il n'est jamais pris à un champ : c'est l'actif qui suit.
        // État local de la vue, jamais écrit pour lui-même : deux fenêtres avec chacune un champ
        // ouvert se renverraient sinon la disposition sans fin.
        let field = self.panes.iter().find(|(_, v)| {
            let handle = v.read(cx).focus_handle();
            handle.contains_focused(window, cx) && !handle.is_focused(window)
        });
        if let (Some(tree), Some((id, _))) = (&mut tree, field) {
            tree.set_active(id);
        }
        let finished: Vec<String> = tree
            .as_ref()
            .map(|t| t.panes())
            .unwrap_or_default()
            .into_iter()
            .filter(|id| list.iter().any(|t| t.terminal_id == *id && exited_zero(t)))
            .map(str::to_owned)
            .collect();
        for id in &finished {
            self.forget_exited(id.clone(), window, cx).detach();
        }
        let launching = !self.launched;
        self.launched = true;
        // Le focus était dans un panneau : il suit le panneau actif, qui a pu changer (`nyris term
        // new` rend le sien actif). Sinon frappe, ⌘W et titre viseraient deux panneaux différents.
        let in_pane = self
            .panes
            .values()
            .any(|v| v.read(cx).focus_handle().is_focused(window));
        self.set_tree(tree, window, cx);
        // Panneaux neufs ou déjà connus (reconnexion pendant une restauration) : tous attendus.
        let unstarted: Vec<String> = unstarted(list, &self.waiting)
            .into_iter()
            .map(str::to_owned)
            .collect();
        for id in unstarted {
            self.wait_started(id, cx);
        }
        for info in list {
            // Lancé : une chute à pid 0 plus tard (relance, restauration) sera de nouveau attendue.
            if info.pid != 0 {
                self.waiting.remove(&info.terminal_id);
            }
            let Some(view) = self.panes.get(&info.terminal_id) else {
                continue;
            };
            view.update(cx, |v, cx| {
                if info.exited {
                    // Sorti avec 0 : pas de bandeau, le panneau se ferme à la réponse du démon.
                    if !exited_zero(info) && v.model.exited != Some(info.exit_code) {
                        v.set_exited(info.exit_code, cx);
                    }
                } else if v.model.exited.is_some() && info.pid != 0 {
                    // Relancé ailleurs pendant une coupure, ou relance différée enfin aboutie.
                    v.set_alive(cx);
                }
                if !info.cwd.is_empty() {
                    v.cwd = Some(info.cwd.clone());
                }
            });
        }
        // Une disposition illisible n'est jamais écrasée d'office : la prochaine modification
        // l'écrira.
        if !unreadable && to_write != json {
            self.save_json(to_write);
        }
        let only_finished = self
            .tree
            .as_ref()
            .is_none_or(|t| t.panes().iter().all(|p| finished.iter().any(|f| f == p)));
        // Un terminal déjà demandé (montré, caché, remontré avant sa création) : c'est lui qui arrive.
        if launching && only_finished && self.creating == 0 && !slept {
            // Au lancement, jamais d'écran vide : un terminal (spec §2, objectif 3), même si les
            // seuls panneaux, sortis avec 0, vont se fermer.
            self.create_terminal(Axis::H, focus || self.launch_focus, window, cx);
        } else if focus || in_pane || (launching && self.launch_focus) {
            // Premier chargement depuis le lancement, même fait par une reconnexion automatique
            // (connexion du lancement perdue avant) : le panneau actif prend le focus.
            self.focus_active(window, cx);
        }
    }

    /// Remplace l'arbre : vues retirées lâchées, nouvelles créées et liées, gardées sans lien
    /// (reconnexion) rattachées ; états des scissions jetés.
    fn set_tree(&mut self, tree: Option<Node>, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<String> = tree
            .as_ref()
            .map(|t| t.panes().into_iter().map(str::to_owned).collect())
            .unwrap_or_default();
        let mut refocus = false;
        self.panes.retain(|id, view| {
            let keep = ids.contains(id);
            if !keep {
                refocus |= view.read(cx).focus_handle().is_focused(window);
            }
            keep
        });
        self.subscriptions.retain(|id, _| ids.contains(id));
        if let Some(conn) = self.conn.clone().filter(|_| !self.parked) {
            for id in &ids {
                match self.panes.get(id) {
                    None => {
                        let link = spawn_link(conn.clone(), id.clone(), cx);
                        self.add_view(id.clone(), link, window, cx);
                    }
                    Some(view) if !view.read(cx).is_linked() => {
                        let link = spawn_link(conn.clone(), id.clone(), cx);
                        view.update(cx, |v, cx| v.relink(Some(link), cx));
                    }
                    Some(_) => {}
                }
            }
        }
        self.tree = tree;
        self.splits.clear();
        self.sync_headers(cx);
        if refocus {
            self.focus_active(window, cx);
        }
        cx.notify();
    }

    fn add_view(&mut self, id: String, link: Link, window: &mut Window, cx: &mut Context<Self>) {
        let settings = cx
            .try_global::<AppSettings>()
            .map(|s| s.settings.terminal().0)
            .unwrap_or_default();
        let workspace_id = layout::layout_workspace_id(&self.layout).unwrap_or_default();
        let workspace_id = workspace_id.to_owned();
        let view = cx.new(|cx| {
            let mut view = TerminalView::new(id.clone(), link, &settings, window, cx);
            view.workspace_id = workspace_id;
            view
        });
        let pane = id.clone();
        let subscription = cx.subscribe_in(&view, window, move |ws, _, event, window, cx| {
            ws.view_event(&pane, event, window, cx)
        });
        self.subscriptions.insert(id.clone(), subscription);
        self.panes.insert(id, view);
    }

    fn view_event(
        &mut self,
        id: &str,
        event: &TerminalEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TerminalEvent::Focused => {
                if let Some(tree) = &mut self.tree
                    && tree.active() != Some(id)
                    && tree.set_active(id)
                {
                    let task = cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(ACTIVE_SAVE_DELAY).await;
                        this.update(cx, |ws, _| ws.save()).ok();
                    });
                    self.active_save = Some((id.to_owned(), task));
                    cx.notify();
                }
            }
            TerminalEvent::Forgotten => self.remove_pane(id, window, cx),
            TerminalEvent::Renamed(title) => self.set_title(id, title.clone(), cx),
            TerminalEvent::Hovered => {
                // Le focus est dans un autre terminal, pas dans un champ de texte (recherche,
                // renommage, dialogue, palette) : il suit la souris.
                let in_terminal = self
                    .panes
                    .values()
                    .any(|v| v.read(cx).focus_handle().is_focused(window));
                if in_terminal && let Some(view) = self.panes.get(id) {
                    view.update(cx, |v, cx| v.take_focus(window, cx));
                }
            }
        }
    }

    /// Terminal créé par `new_terminal` : placé après le panneau actif, focalisé si `focus`.
    fn insert(
        &mut self,
        id: String,
        axis: Axis,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tree = match self.tree.clone() {
            // Déjà ajouté par une resynchronisation venue entre-temps : il devient actif.
            Some(mut tree) if tree.panes().contains(&id.as_str()) => {
                tree.set_active(&id);
                tree
            }
            Some(mut tree) => match tree.active().map(str::to_owned) {
                Some(active) => {
                    tree.insert(&active, &id, axis);
                    tree
                }
                None => layout::add_pane(Some(tree), &id),
            },
            None => layout::add_pane(None, &id),
        };
        self.set_tree(Some(tree), window, cx);
        self.save();
        if focus {
            self.focus_active(window, cx);
        }
    }

    /// Retire le panneau `id` (rien s'il est absent) ; le focus suit le nouveau panneau actif.
    fn remove_pane(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut tree) = self.tree.clone() else {
            return;
        };
        let Some(active) = tree.remove(id) else {
            return;
        };
        let emptied = active.is_none();
        self.set_tree(active.map(|_| tree), window, cx);
        self.save();
        // Un terminal en route va remplir l'arbre (lancement qui oublie les terminaux sortis) : pas vide.
        if emptied && self.creating == 0 {
            cx.emit(Emptied);
        }
    }

    /// Fin de glissement d'un séparateur : tailles de la scission `path` enregistrées.
    fn resized(&mut self, path: &[usize], sizes: Vec<f32>) {
        let Some(Node::Split {
            children,
            sizes: saved,
            ..
        }) = self.tree.as_mut().and_then(|t| node_at(t, path))
        else {
            return;
        };
        if sizes.len() == children.len() && saved.as_ref() != Some(&sizes) {
            *saved = Some(sizes);
            self.save();
        }
    }

    /// Shell d'un panneau pas encore lancé (lancement refusé, différé par le pty-host, restauration
    /// en cours) : même attente bornée qu'une relance, puis le bandeau s'il ne démarre pas. Connexion
    /// perdue entre-temps : rien, la reconnexion attend à nouveau.
    fn wait_started(&mut self, id: String, cx: &mut Context<Self>) {
        let (Some(conn), Some(view)) = (self.conn.clone(), self.panes.get(&id)) else {
            return;
        };
        // Relance en cours : son lien attend déjà le shell, et donnera le bandeau.
        if view.read(cx).is_relaunching() {
            return;
        }
        let view = view.downgrade();
        self.waiting.insert(id.clone());
        let wait = {
            let (conn, id) = (conn.clone(), id.clone());
            Tokio::spawn(cx, async move { started(&conn, &id).await })
        };
        cx.spawn(async move |this, cx| {
            let outcome = wait.await;
            this.update(cx, |ws, cx| {
                // Attente d'une connexion précédente : celle de la connexion actuelle décide.
                if !ws.conn.as_ref().is_some_and(|c| Arc::ptr_eq(c, &conn)) {
                    return;
                }
                match outcome {
                    // Gardé dans `waiting` jusqu'à la déconnexion : jamais réattendu, le bandeau ne
                    // revient pas sur une relance en cours ; `apply` l'efface s'il démarre.
                    Ok(Started::Failed(error)) => {
                        view.update(cx, |v, cx| v.set_start_failed(error, cx)).ok();
                    }
                    // La déconnexion vide `waiting`, la reconnexion attend à nouveau.
                    Ok(Started::Lost) => {}
                    // Lancé : un bandeau d'une connexion précédente s'efface.
                    Ok(Started::Ok) => {
                        ws.waiting.remove(&id);
                        view.update(cx, |v, cx| {
                            if v.model.exited.is_some() {
                                v.set_alive(cx);
                            }
                        })
                        .ok();
                    }
                    _ => {
                        ws.waiting.remove(&id);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn json(&self) -> String {
        self.tree.as_ref().map(layout::to_json).unwrap_or_default()
    }

    /// Écrit l'arbre au démon (après les écritures précédentes) et attend son écho.
    fn save(&mut self) {
        let json = self.json();
        self.save_json(json);
    }

    /// Écrit `json` au démon (après les écritures précédentes) et attend son écho.
    fn save_json(&mut self, json: String) {
        let Some((tx, ..)) = &self.writer else {
            return;
        };
        // Inscrite avant l'envoi : l'écrivain la trouve toujours.
        let mut written = lock(&self.written);
        written.push_back(Pending {
            json: json.clone(),
            done: false,
        });
        if tx.send(json).is_err() {
            written.pop_back();
            return;
        }
        drop(written);
        // Tout l'arbre est parti : l'écriture différée du panneau actif n'a plus lieu d'être. Sans
        // écrivain (coupure), elle attend la reconnexion, dont `apply` la reprend.
        self.active_save = None;
    }

    /// Tue (ou fait oublier, s'il est sorti) le terminal `id`, sans attendre.
    fn kill(&self, id: &str, cx: &mut Context<Self>) {
        let Some(conn) = self.conn.clone() else {
            return;
        };
        let id = id.to_owned();
        Tokio::spawn(cx, async move {
            if let Err(e) = conn.terminal_kill(&id).await {
                tracing::warn!("terminal {id} non tué : {e}");
            }
        })
        .detach();
    }

    /// Terminal sorti avec 0 : le démon l'oublie, puis son panneau se ferme (s'il en a encore un).
    /// Relancé entre-temps par un autre client (`not_exited`) : rien de tué, terminaux et disposition
    /// relus ; le panneau reste à sa place, avec sa vue.
    fn forget_exited(&self, id: String, window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        let Some(conn) = self.conn.clone() else {
            return Task::ready(());
        };
        let kill = {
            let id = id.clone();
            Tokio::spawn(cx, async move { conn.terminal_kill_exited(&id).await })
        };
        cx.spawn_in(window, async move |this, cx| {
            let relaunched = match kill.await {
                Ok(Err(ClientError::Daemon(e))) if e.code == "not_exited" => true,
                Ok(Ok(())) => false,
                Ok(Err(e)) => {
                    tracing::warn!("terminal {id} non oublié : {e}");
                    false
                }
                Err(e) => {
                    tracing::warn!("terminal {id} non oublié : {e}");
                    false
                }
            };
            let load = this.update_in(cx, |ws, window, cx| {
                if relaunched {
                    return Some(ws.load(None, false, window, cx));
                }
                ws.remove_pane(&id, window, cx);
                None
            });
            if let Ok(Some(load)) = load {
                load.await;
            }
        })
    }

    /// Connexion posée sans chargement (tests : faux démon).
    #[cfg(test)]
    pub(crate) fn set_connection(&mut self, conn: Arc<Connection>) {
        self.conn = Some(conn);
    }

    /// Panneaux sans démon (tests) : vues à liens factices, dont les bouts rendus (par panneau).
    #[cfg(test)]
    pub(crate) fn show_offline(
        &mut self,
        tree: Node,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> HashMap<String, TestLinkEnds> {
        let mut ends = HashMap::new();
        for id in tree.panes() {
            let (link, out, inbound) = crate::terminal::link::test_link();
            self.add_view(id.to_owned(), link, window, cx);
            ends.insert(id.to_owned(), (out, inbound));
        }
        self.tree = Some(tree);
        self.sync_headers(cx);
        cx.notify();
        ends
    }
}

/// Bouts d'un lien factice : ce que la vue envoie, et de quoi la nourrir.
#[cfg(test)]
pub(crate) type TestLinkEnds = (
    tokio::sync::mpsc::UnboundedReceiver<crate::terminal::link::Outbound>,
    async_channel::Sender<crate::terminal::link::Inbound>,
);

/// `json` est l'écho d'une de nos écritures : retirée, avec celles d'avant (écrites avant elle,
/// leur écho est passé ou perdu).
fn own_echo(written: &mut VecDeque<Pending>, json: &str) -> bool {
    match written.iter().position(|w| w.json == json) {
        Some(at) => {
            written.drain(..=at);
            true
        }
        None => false,
    }
}

/// Écriture `json` finie : faite, elle attend son écho ; refusée, elle n'en aura jamais et ne retient
/// plus les dispositions venues d'ailleurs. Absente : son écho est déjà passé.
fn settle(written: &Written, json: &str, ok: bool) {
    let mut written = lock(written);
    let Some(at) = written.iter().position(|p| !p.done && p.json == json) else {
        return;
    };
    if ok {
        written[at].done = true;
    } else {
        written.remove(at);
    }
}

fn exited_zero(t: &v1::TerminalInfo) -> bool {
    t.exited && t.exit_code == Some(0)
}

/// Terminaux de `list` vivants mais sans shell (PID 0), panneau neuf ou déjà connu, sauf ceux déjà
/// attendus (`waiting`).
fn unstarted<'a>(list: &'a [v1::TerminalInfo], waiting: &HashSet<String>) -> Vec<&'a str> {
    list.iter()
        .filter(|t| !t.exited && t.pid == 0 && !waiting.contains(&t.terminal_id))
        .map(|t| t.terminal_id.as_str())
        .collect()
}

fn node_at<'a>(node: &'a mut Node, path: &[usize]) -> Option<&'a mut Node> {
    match path.split_first() {
        None => Some(node),
        Some((i, rest)) => match node {
            Node::Split { children, .. } => node_at(children.get_mut(*i)?, rest),
            Node::Pane { .. } => None,
        },
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let weak = cx.entity().downgrade();
        let content = match &self.tree {
            Some(tree) => render_node(tree, Vec::new(), &self.panes, &mut self.splits, &weak, cx),
            None => div().into_any_element(),
        };
        div()
            .size_full()
            .when(self.conn.is_none(), |d| d.opacity(DISCONNECTED_OPACITY))
            .child(content)
    }
}

fn render_node(
    node: &Node,
    path: Vec<usize>,
    panes: &HashMap<String, Entity<TerminalView>>,
    splits: &mut HashMap<Vec<usize>, Entity<ResizableState>>,
    weak: &WeakEntity<Workspace>,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    match node {
        Node::Pane {
            terminal, active, ..
        } => div()
            .size_full()
            .when(!active, |d| d.opacity(INACTIVE_OPACITY))
            .children(panes.get(terminal).cloned())
            .into_any_element(),
        Node::Split { axis, children, .. } => {
            let state = splits
                .entry(path.clone())
                .or_insert_with(|| cx.new(|_| ResizableState::default()))
                .clone();
            let id = SharedString::from(format!("split-{path:?}"));
            let group = match axis {
                Axis::H => h_resizable(id),
                Axis::V => v_resizable(id),
            };
            let sizes = node.valid_sizes();
            let (owner, at) = (weak.clone(), path.clone());
            let mut group = group.with_state(&state).on_resize(move |state, _, cx| {
                let sizes = state
                    .read(cx)
                    .sizes()
                    .iter()
                    .map(|s| f32::from(*s))
                    .collect();
                owner.update(cx, |ws, _| ws.resized(&at, sizes)).ok();
            });
            for (i, child) in children.iter().enumerate() {
                let mut child_path = path.clone();
                child_path.push(i);
                let mut panel = resizable_panel()
                    .child(render_node(child, child_path, panes, splits, weak, cx));
                if let Some(sizes) = sizes {
                    panel = panel.size(px(sizes[i]));
                }
                group = group.child(panel);
            }
            group.into_any_element()
        }
    }
}

#[cfg(test)]
mod echo_tests {
    use super::*;

    /// Deux écritures rapides X puis Y : l'écho de X, arrivé après l'envoi de Y, est reconnu comme
    /// le nôtre (pas de retour à X) ; celui de Y aussi ; une disposition d'ailleurs ne l'est pas.
    #[test]
    fn quick_writes_echo_as_own() {
        let mut written = queue(&["X", "Y"]);
        assert!(own_echo(&mut written, "X"));
        assert!(!own_echo(&mut written, "Z"), "venue d'ailleurs");
        assert!(own_echo(&mut written, "Y"));
        assert!(written.is_empty());
        // Écho de X perdu (abonné en retard) : celui de Y retire X aussi.
        let mut written = queue(&["X", "Y"]);
        assert!(own_echo(&mut written, "Y"));
        assert!(written.is_empty());
    }

    fn queue(jsons: &[&str]) -> VecDeque<Pending> {
        jsons
            .iter()
            .map(|j| Pending {
                json: (*j).to_owned(),
                done: false,
            })
            .collect()
    }

    /// Écriture refusée : retirée, elle ne retient plus rien. Faite : gardée jusqu'à son écho, ou
    /// jusqu'à une resynchronisation (échos perdus).
    #[test]
    fn failed_write_leaves_the_queue() {
        let written: Written = Arc::new(Mutex::new(queue(&["X", "Y", "Z"])));
        settle(&written, "X", true);
        settle(&written, "Y", false);
        let left = |w: &Written| lock(w).iter().map(|p| p.json.clone()).collect::<Vec<_>>();
        assert_eq!(left(&written), ["X", "Z"]);
        // Écho de X déjà passé : rien à marquer.
        lock(&written).pop_front();
        settle(&written, "X", true);
        assert_eq!(left(&written), ["Z"]);
        settle(&written, "Z", true);
        lock(&written).retain(|p| !p.done);
        assert!(lock(&written).is_empty());
    }

    /// Un terminal vivant sans PID attend son shell, panneau neuf ou déjà connu (reconnexion pendant
    /// une restauration, report 2), jamais deux fois : celui déjà attendu est sauté.
    #[test]
    fn unstarted_includes_known_panes_once() {
        let info = |id: &str, pid, exited| v1::TerminalInfo {
            terminal_id: id.into(),
            pid,
            exited,
            ..Default::default()
        };
        let list = [
            info("a", 0, false),
            info("b", 42, false),
            info("c", 0, true),
            info("d", 0, false),
        ];
        let mut waiting = HashSet::new();
        assert_eq!(unstarted(&list, &waiting), ["a", "d"]);
        waiting.insert("d".to_owned());
        assert_eq!(unstarted(&list, &waiting), ["a"]);
        waiting.insert("a".to_owned());
        assert!(unstarted(&list, &waiting).is_empty());
    }
}

#[cfg(all(test, unix))]
pub(crate) mod harness {
    //! La vraie fenêtre (coquille, espace de travail) sur un vrai démon : aide des tests au démon
    //! réel, réexportée par `test_support`. Module enfant : il lit les champs privés de `Workspace`.

    use std::future::Future;
    use std::time::{Duration, Instant};

    use gpui::{TestAppContext, VisualTestContext, size};
    use gpui_kit::component::Root;
    use nyris_ui::ThemeChoice;

    use super::*;
    use crate::keymap::install_defaults;
    use crate::settings::Settings;
    use crate::shell::Shell;
    use crate::test_support::Daemon;

    pub(crate) const WAIT: Duration = Duration::from_secs(20);

    /// La vraie fenêtre (coquille, espace de travail) sur un vrai démon.
    pub(crate) struct Harness<'a> {
        pub(crate) daemon: Daemon,
        /// Connexion du test, comme celle d'un autre client (CLI).
        pub(crate) conn: Arc<Connection>,
        /// La coquille ; `None` pour un espace de travail ouvert seul.
        pub(crate) shell: Option<Entity<Shell>>,
        /// Espace visé par les aides ; `None` : celui que la coquille montre, relu à chaque appel
        /// (il change quand on change d'espace).
        pub(crate) target: Option<Entity<Workspace>>,
        pub(crate) cx: &'a mut VisualTestContext,
    }

    pub(crate) fn block<R>(cx: &TestAppContext, f: impl Future<Output = R>) -> R {
        cx.update(|cx| Tokio::handle(cx)).block_on(f)
    }

    /// App prête (thème, raccourcis, Tokio) et démon lancé ; `None` si ses binaires manquent.
    pub(crate) fn init(cx: &mut TestAppContext) -> Option<(Daemon, Arc<Connection>)> {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        cx.update(|cx| {
            crate::gpui_tokio::init(cx);
            nyris_ui::init(cx, ThemeChoice::Dark, &dir.path().join("themes"));
            cx.set_global(AppSettings {
                settings: Settings::default(),
                path: None,
            });
            install_defaults(cx);
        });
        let daemon = block(cx, Daemon::start())?;
        let conn = block(cx, daemon.connect());
        Some((daemon, conn))
    }

    /// Ouvre la fenêtre : la coquille se connecte au démon du test.
    pub(crate) fn open(
        cx: &mut TestAppContext,
        daemon: Daemon,
        conn: Arc<Connection>,
    ) -> Harness<'_> {
        open_shell(cx, daemon, conn).0
    }

    /// `open`, et la coquille.
    pub(crate) fn open_shell(
        cx: &mut TestAppContext,
        daemon: Daemon,
        conn: Arc<Connection>,
    ) -> (Harness<'_>, Entity<Shell>) {
        let paths = daemon.paths.clone();
        let mut shell = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| Shell::new(paths, window, cx));
            shell = Some(view.clone());
            Root::new(view, window, cx)
        });
        cx.simulate_resize(size(px(1200.), px(800.)));
        cx.update(|window, _| window.activate_window());
        let shell = shell.unwrap();
        (
            Harness {
                daemon,
                conn,
                shell: Some(shell.clone()),
                target: None,
                cx,
            },
            shell,
        )
    }

    pub(crate) fn frame(cx: &mut VisualTestContext) {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    /// Attend `cond`, en laissant tourner la fenêtre et passer le temps (E/S du démon, délais).
    pub(crate) fn wait(h: &mut Harness, what: &str, mut cond: impl FnMut(&mut Harness) -> bool) {
        let deadline = Instant::now() + WAIT;
        loop {
            frame(h.cx);
            if cond(h) {
                return;
            }
            if Instant::now() >= deadline {
                let (panes, list) = (h.panes(), h.list());
                panic!("jamais : {what} ; panneaux {panes:?} ; démon {list:#?}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    impl Harness<'_> {
        /// Espace visé : `target`, sinon celui que la coquille montre.
        pub(crate) fn ws(&mut self) -> Entity<Workspace> {
            if let Some(ws) = &self.target {
                return ws.clone();
            }
            let shell = self.shell.clone().expect("coquille ou espace visé");
            shell.read_with(self.cx, |s, _| s.workspace.clone())
        }

        pub(crate) fn block<R>(&mut self, f: impl Future<Output = R>) -> R {
            self.cx.update(|_, cx| Tokio::handle(cx)).block_on(f)
        }

        pub(crate) fn panes(&mut self) -> Vec<String> {
            self.ws().read_with(self.cx, |ws, _| {
                ws.tree
                    .as_ref()
                    .map(|t| t.panes().into_iter().map(str::to_owned).collect())
                    .unwrap_or_default()
            })
        }

        pub(crate) fn active(&mut self) -> Option<String> {
            self.ws().read_with(self.cx, |ws, _| {
                ws.tree.as_ref().and_then(|t| t.active()).map(str::to_owned)
            })
        }

        pub(crate) fn view(&mut self, id: &str) -> Entity<TerminalView> {
            self.ws().read_with(self.cx, |ws, _| ws.panes[id].clone())
        }

        pub(crate) fn focused(&mut self, id: &str) -> bool {
            let view = self.view(id);
            self.cx
                .update(|window, cx| view.read(cx).focus_handle().is_focused(window))
        }

        pub(crate) fn text(&mut self, id: &str) -> Vec<String> {
            self.view(id)
                .read_with(self.cx, |v, _| v.model.visible_text())
        }

        /// Invite du shell affichée : ce qui est tapé ensuite n'arrive pas sur sa ligne.
        pub(crate) fn ready(&mut self, id: &str) {
            wait(self, "invite", |h| {
                let text = h.text(id);
                let last = text.iter().rfind(|l| !l.is_empty());
                last.is_some_and(|l| l.ends_with(['$', '#', '%', '>']))
            });
        }

        pub(crate) fn type_in(&mut self, id: &str, bytes: &[u8]) {
            let view = self.view(id);
            view.update(self.cx, |v, cx| v.send(bytes.to_vec(), cx));
        }

        pub(crate) fn list(&mut self) -> Vec<v1::TerminalInfo> {
            let conn = self.conn.clone();
            self.block(async move { conn.terminal_list().await.unwrap() })
        }

        /// Disposition `name` du démon.
        pub(crate) fn stored(&mut self, name: &str) -> Option<Node> {
            let (conn, name) = (self.conn.clone(), name.to_owned());
            let json =
                self.block(async move { conn.layout_get_in(&name).await.unwrap().tree_json });
            layout::parse(&json).unwrap()
        }

        /// Arbre de l'app, écrit au démon et sans écriture en route.
        pub(crate) fn settled(&mut self) -> bool {
            let (tree, idle, name) = self.ws().read_with(self.cx, |ws, _| {
                (
                    ws.tree.clone(),
                    lock(&ws.written).is_empty(),
                    ws.layout.clone(),
                )
            });
            idle && self.stored(&name) == tree
        }

        pub(crate) fn known(&mut self, id: &str) -> bool {
            self.list().iter().any(|t| t.terminal_id == id)
        }

        pub(crate) fn has_banner(&mut self) -> bool {
            self.cx.debug_bounds("exit-banner").is_some()
        }

        pub(crate) fn dialog(&mut self) -> bool {
            use gpui_kit::component::WindowExt as _;
            self.cx.update(|window, cx| window.has_active_dialog(cx))
        }

        pub(crate) fn probe(&mut self, id: &str) -> v1::ProbeState {
            let (conn, id) = (self.conn.clone(), id.to_owned());
            self.block(async move { conn.terminal_probe(&id).await.unwrap() })
        }

        pub(crate) fn click(&mut self, selector: &'static str) {
            let bounds = self.cx.debug_bounds(selector).expect(selector);
            self.cx
                .simulate_click(bounds.center(), gpui::Modifiers::default());
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::time::{Duration, Instant};

    use gpui::TestAppContext;
    use gpui_kit::component::Root;

    use super::harness::{Harness, WAIT, block, frame, init, open, open_shell, wait};
    use super::*;
    use crate::commands::{
        ClearPaneTitle, ClosePane, CopyTerminalContext, FocusNextPane, NewTerminal, RetryDaemon,
        SplitDown, TerminalPaste, ToggleFloatingTerminal,
    };
    use crate::keymap::app_key;
    use crate::shell::Shell;

    fn pane(id: &str, active: bool) -> serde_json::Value {
        if active {
            serde_json::json!({"terminal": id, "active": true})
        } else {
            serde_json::json!({"terminal": id})
        }
    }

    /// Démon neuf, aucune disposition : au lancement, un terminal, focalisé, et la disposition
    /// enregistrée.
    #[gpui::test]
    fn empty_layout_at_launch_opens_a_terminal(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let id = h.panes()[0].clone();
        wait(&mut h, "panneau focalisé", |h| h.focused(&id));
        h.ready(&id);
        wait(&mut h, "disposition enregistrée", |h| h.settled());
        assert_eq!(h.active().as_deref(), Some(id.as_str()));
    }

    /// Disposition `h` de trois terminaux, le deuxième actif : le premier sorti avec 3 (bandeau), le
    /// troisième avec 0 (retiré, oublié du démon). L'app rouvre sur les deux premiers, le second
    /// focalisé.
    #[gpui::test]
    fn opens_on_last_layout(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let ids = block(cx, async {
            let mut ids = Vec::new();
            for _ in 0..3 {
                ids.push(conn.terminal_create(Default::default()).await.unwrap());
            }
            conn.terminal_input(&ids[0], b"exit 3\r").await.unwrap();
            conn.terminal_input(&ids[2], b"exit 0\r").await.unwrap();
            let deadline = Instant::now() + WAIT;
            loop {
                let list = conn.terminal_list().await.unwrap();
                let exited = |id: &str| list.iter().any(|t| t.terminal_id == id && t.exited);
                if exited(&ids[0]) && exited(&ids[2]) {
                    break;
                }
                assert!(Instant::now() < deadline, "les shells ne sortent pas");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let tree = serde_json::json!({"split": "h", "children": [
                pane(&ids[0], false), pane(&ids[1], true), pane(&ids[2], false),
            ]});
            conn.layout_set(&tree.to_string(), None).await.unwrap();
            ids
        });
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "deux panneaux", |h| h.panes() == ids[..2]);
        assert_eq!(h.active().as_deref(), Some(ids[1].as_str()));
        wait(&mut h, "second focalisé", |h| h.focused(&ids[1]));
        let first = h.view(&ids[0]);
        let exited = first.read_with(h.cx, |v, _| v.model.exited);
        assert_eq!(exited, Some(Some(3)), "sortie relue au démon");
        assert!(h.has_banner());
        wait(&mut h, "sorti avec 0 oublié", |h| !h.known(&ids[2]));
        wait(&mut h, "disposition sans lui", |h| h.settled());
    }

    /// Nouveau terminal, scission en bas, fermeture : la disposition du démon suit, le terminal
    /// fermé est oublié.
    #[gpui::test]
    fn split_and_close_update_layout(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "focalisé", |h| h.focused(&a));
        h.cx.dispatch_action(NewTerminal);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        let b = h.panes()[1].clone();
        wait(&mut h, "le nouveau focalisé", |h| h.focused(&b));
        h.cx.dispatch_action(SplitDown);
        wait(&mut h, "trois panneaux", |h| h.panes().len() == 3);
        let c = h.panes()[2].clone();
        wait(&mut h, "le dernier focalisé", |h| h.focused(&c));
        let expected = serde_json::json!({"split": "h", "children": [
            pane(&a, false),
            {"split": "v", "children": [pane(&b, false), pane(&c, true)]},
        ]});
        wait(&mut h, "disposition écrite", |h| h.settled());
        assert_eq!(
            h.stored(layout::MAIN),
            layout::parse(&expected.to_string()).unwrap()
        );
        h.cx.dispatch_action(ClosePane);
        wait(&mut h, "panneau fermé", |h| {
            h.panes() == [a.clone(), b.clone()]
        });
        assert_eq!(h.active(), Some(b.clone()));
        wait(&mut h, "focus au précédent", |h| h.focused(&b));
        wait(&mut h, "disposition écrite", |h| h.settled());
        let expected = serde_json::json!({"split": "h", "children": [
            pane(&a, false), pane(&b, true),
        ]});
        assert_eq!(
            h.stored(layout::MAIN),
            layout::parse(&expected.to_string()).unwrap()
        );
        wait(&mut h, "terminal fermé oublié", |h| !h.known(&c));
    }

    /// « Scinder à droite » du menu du clic droit : l'action de l'app, avec le dossier et la taille
    /// du panneau cliqué (la vue n'est plus en cours de mise à jour quand elle part).
    #[gpui::test]
    fn context_menu_split_adds_pane(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "focalisé", |h| h.focused(&a));
        let view = h.view(&a);
        h.cx.update(|window, cx| {
            let settings = crate::settings::TerminalSettings {
                right_click_paste: false,
                ..Default::default()
            };
            view.update(cx, |v, cx| v.set_settings(settings, window, cx));
        });
        let center = gpui::point(px(600.), px(400.));
        let none = gpui::Modifiers::default();
        h.cx.simulate_mouse_down(center, gpui::MouseButton::Right, none);
        h.cx.simulate_mouse_up(center, gpui::MouseButton::Right, none);
        frame(h.cx);
        let item = h.cx.debug_bounds("menu-split-right").expect("menu ouvert");
        h.cx.simulate_click(item.center(), none);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        let b = h.panes()[1].clone();
        wait(&mut h, "le nouveau focalisé", |h| h.focused(&b));
    }

    /// « Renommer le panneau… » du menu du clic droit : champ dans l'en-tête (montré le temps du
    /// renommage, seul panneau), Entrée écrit le titre dans la disposition du démon ; relue, la
    /// disposition le rend. « Effacer le titre du panneau » (palette) le retire.
    #[gpui::test]
    fn rename_saves_title_in_layout(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "focalisé", |h| h.focused(&a));
        wait(&mut h, "disposition écrite", |h| h.settled());
        let leak =
            |what: &str| -> &'static str { Box::leak(format!("{what}-{a}").into_boxed_str()) };
        let (header, field) = (leak("pane-header"), leak("pane-rename"));
        assert!(
            h.cx.debug_bounds(header).is_none(),
            "un panneau : pas d'en-tête"
        );
        let center = gpui::point(px(600.), px(400.));
        let none = gpui::Modifiers::default();
        h.cx.simulate_mouse_down(center, gpui::MouseButton::Right, none);
        h.cx.simulate_mouse_up(center, gpui::MouseButton::Right, none);
        frame(h.cx);
        assert!(
            h.cx.debug_bounds("menu-clear-title").is_none(),
            "pas de titre : rien à effacer"
        );
        let item = h.cx.debug_bounds("menu-rename").expect("menu ouvert");
        h.cx.simulate_click(item.center(), none);
        frame(h.cx);
        assert!(
            h.cx.debug_bounds(header).is_some(),
            "en-tête le temps du renommage"
        );
        assert!(h.cx.debug_bounds(field).is_some());
        h.cx.simulate_keystrokes("b u i l d enter");
        frame(h.cx);
        assert!(
            h.cx.debug_bounds(header).is_none(),
            "renommé : en-tête caché"
        );
        let title = |h: &mut Harness| h.ws().read_with(h.cx, |ws, cx| ws.active_title(cx));
        assert_eq!(title(&mut h).as_deref(), Some("build"));
        wait(&mut h, "titre écrit", |h| h.settled());
        let stored = h.stored(layout::MAIN).unwrap();
        assert_eq!(stored.pane_title(&a).as_deref(), Some("build"));
        // Oublié par l'app, relu au démon.
        h.ws().update(h.cx, |ws, cx| {
            ws.tree.as_mut().unwrap().set_pane_title(&a, None);
            ws.sync_headers(cx);
        });
        assert_ne!(title(&mut h).as_deref(), Some("build"));
        h.ws()
            .update_in(h.cx, |ws, window, cx| ws.resync(window, cx))
            .detach();
        wait(&mut h, "titre relu", |h| {
            title(h).as_deref() == Some("build")
        });
        let view = h.view(&a);
        let shown = view.read_with(h.cx, |v, _| v.header_title());
        assert_eq!(shown, "build");
        h.cx.dispatch_action(ClearPaneTitle);
        wait(&mut h, "titre retiré", |h| {
            h.settled() && h.stored(layout::MAIN).unwrap().pane_title(&a).is_none()
        });
        assert_ne!(title(&mut h).as_deref(), Some("build"));
        // Depuis la palette : le champ s'ouvre et garde le focus après sa fermeture.
        h.cx.simulate_keystrokes(&app_key("k"));
        frame(h.cx);
        h.cx.simulate_input("renommer");
        frame(h.cx);
        h.cx.simulate_keystrokes("enter");
        frame(h.cx);
        assert!(
            h.cx.debug_bounds(field).is_some(),
            "champ ouvert depuis la palette"
        );
        assert!(!h.focused(&a), "le champ a le focus");
        h.cx.simulate_keystrokes("t e s t enter");
        frame(h.cx);
        assert_eq!(title(&mut h).as_deref(), Some("test"));
        assert!(h.focused(&a));
    }

    /// ⌘D : le premier panneau, qui perd le focus et la moitié de sa largeur, redimensionne son
    /// terminal (le démon renvoie ses images à la nouvelle largeur).
    #[gpui::test]
    fn split_resizes_the_first_pane(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.ready(&a);
        // Le délai du redimensionnement court sur l'horloge simulée de gpui.
        let cols = |h: &mut Harness| {
            h.cx.executor().advance_clock(Duration::from_millis(60));
            let view = h.view(&a);
            view.read_with(h.cx, |v, _| (v.model.cols, v.grid_size().0))
        };
        wait(&mut h, "taille pleine reçue", |h| {
            let (model, grid) = cols(h);
            model == grid
        });
        let full = cols(&mut h).0;
        h.cx.dispatch_action(NewTerminal);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        wait(&mut h, "premier panneau à sa nouvelle largeur", |h| {
            let (model, grid) = cols(h);
            model == grid && model < full
        });
    }

    /// `exit 0` : panneau retiré ; `exit 3` : bandeau, Entrée relance un shell qui répond.
    #[gpui::test]
    fn exit_zero_closes_pane_nonzero_keeps_banner(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.cx.dispatch_action(NewTerminal);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        let b = h.panes()[1].clone();
        h.ready(&a);
        h.ready(&b);
        h.type_in(&a, b"exit 0\r");
        wait(&mut h, "panneau sorti avec 0 retiré", |h| {
            h.panes() == [b.clone()]
        });
        wait(&mut h, "terminal oublié", |h| !h.known(&a));
        wait(&mut h, "focus au restant", |h| h.focused(&b));
        h.type_in(&b, b"exit 3\r");
        wait(&mut h, "bandeau", |h| h.has_banner());
        let view = h.view(&b);
        assert_eq!(view.read_with(h.cx, |v, _| v.model.exited), Some(Some(3)));
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "relancé", |h| !h.has_banner());
        let live = h
            .list()
            .into_iter()
            .find(|t| t.terminal_id == b)
            .is_some_and(|t| !t.exited && t.pid != 0);
        assert!(live, "shell relancé avec un PID");
        h.type_in(&b, b"echo ap\"\"res\r");
        wait(&mut h, "le shell relancé répond", |h| {
            h.text(&b).iter().any(|l| l.ends_with("apres"))
        });
    }

    /// Une autre connexion ajoute un terminal à la disposition (`nyris term new`) : l'app l'affiche
    /// sans relance.
    #[gpui::test]
    fn layout_changed_event_updates_panes(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "disposition écrite", |h| h.settled());
        let conn = h.conn.clone();
        let x = h.block(async move {
            let x = conn.terminal_create(Default::default()).await.unwrap();
            let tree = layout::parse(&conn.layout_get().await.unwrap().tree_json).unwrap();
            let tree = layout::to_json(&layout::add_pane(tree, &x));
            conn.layout_set(&tree, None).await.unwrap();
            x
        });
        wait(&mut h, "deux panneaux", |h| {
            h.panes() == [a.clone(), x.clone()]
        });
        assert_eq!(h.active(), Some(x.clone()));
        // Le focus suit le panneau actif : la frappe, ⌘W et le titre visent le même panneau.
        wait(&mut h, "nouveau focalisé", |h| h.focused(&x));
        h.ready(&x);
    }

    /// Terminal du flottant (`background`, dans la disposition `floating`) : la principale ignore
    /// l'écriture du flottant et n'adopte jamais son terminal, même en relisant la liste quand une
    /// autre connexion lui ajoute un panneau.
    #[gpui::test]
    fn main_ignores_floating_terminals(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "disposition écrite", |h| h.settled());
        let conn = h.conn.clone();
        let (f, floating) = h.block(async move {
            let create = v1::TerminalCreate {
                background: true,
                ..Default::default()
            };
            let f = conn.terminal_create(create).await.unwrap();
            let tree = layout::to_json(&layout::add_pane(None, &f));
            let version = conn
                .layout_set_in(layout::FLOATING, &tree, None)
                .await
                .unwrap();
            (
                f,
                v1::LayoutChanged {
                    tree_json: tree,
                    version: version + 100,
                    name: layout::FLOATING.into(),
                },
            )
        });
        let event = v1::Event {
            kind: Some(Kind::LayoutChanged(floating)),
        };
        let load = h
            .ws()
            .update_in(h.cx, |ws, window, cx| ws.on_event(event, window, cx));
        assert!(load.is_none(), "disposition du flottant ignorée");
        let conn = h.conn.clone();
        let x = h.block(async move {
            let x = conn.terminal_create(Default::default()).await.unwrap();
            let tree = layout::parse(&conn.layout_get().await.unwrap().tree_json).unwrap();
            let tree = layout::to_json(&layout::add_pane(tree, &x));
            conn.layout_set(&tree, None).await.unwrap();
            x
        });
        wait(&mut h, "deux panneaux", |h| {
            h.panes() == [a.clone(), x.clone()]
        });
        wait(&mut h, "disposition écrite", |h| h.settled());
        assert!(!h.panes().contains(&f));
        assert!(h.list().iter().any(|t| t.terminal_id == f && !t.exited));
    }

    /// Flottant ouvert sur un démon sans disposition : son terminal est créé `background` et écrit
    /// sous `floating` ; la principale reste vide.
    #[gpui::test]
    fn floating_terminals_are_background(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let floating_conn = block(cx, daemon.connect());
        let mut ws = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|_| Workspace::floating());
            ws = Some(view.clone());
            Root::new(view, window, cx)
        });
        let ws = ws.unwrap();
        ws.update_in(cx, |ws, window, cx| {
            ws.connected(floating_conn, true, window, cx).detach()
        });
        let mut h = Harness {
            daemon,
            conn,
            shell: None,
            target: Some(ws),
            cx,
        };
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let f = h.panes()[0].clone();
        let conn = h.conn.clone();
        wait(&mut h, "disposition du flottant écrite", |h| {
            let conn = conn.clone();
            let json = h.block(async move {
                conn.layout_get_in(layout::FLOATING)
                    .await
                    .unwrap()
                    .tree_json
            });
            layout::parse(&json)
                .unwrap()
                .is_some_and(|t| t.panes() == [f.as_str()])
        });
        let info = h.list().into_iter().find(|t| t.terminal_id == f).unwrap();
        assert!(info.background, "terminal du flottant en arrière-plan");
        assert_eq!(h.stored(layout::MAIN), None, "principale intacte");
    }

    /// Disposition `floating` du démon.
    fn floating_stored(h: &mut Harness) -> Option<Node> {
        let conn = h.conn.clone();
        let json = h.block(async move {
            conn.layout_get_in(layout::FLOATING)
                .await
                .unwrap()
                .tree_json
        });
        layout::parse(&json).unwrap()
    }

    fn floating_shown(shell: &Entity<Shell>, h: &mut Harness) -> bool {
        shell.read_with(h.cx, |s, cx| s.floating.read(cx).visible)
    }

    /// Coquille connectée, un panneau principal focalisé ; le flottant devient l'espace visé (les
    /// aides du harnais le visent), la principale est rendue à part.
    fn with_floating(h: &mut Harness, shell: &Entity<Shell>) -> (Entity<Workspace>, String) {
        wait(h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(h, "focalisé", |h| h.focused(&a));
        wait(h, "disposition écrite", |h| h.settled());
        let floating = shell.read_with(h.cx, |s, cx| s.floating_ws(cx));
        let main = h.ws();
        h.target = Some(floating);
        (main, a)
    }

    /// ⌘⌥A : un terminal neuf (en arrière-plan, sous `floating`), focalisé ; caché puis remontré :
    /// le même, jamais un second.
    #[gpui::test]
    fn toggle_floating_creates_terminal_once(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        let (main, a) = with_floating(&mut h, &shell);
        h.cx.dispatch_action(ToggleFloatingTerminal);
        wait(&mut h, "un panneau flottant", |h| h.panes().len() == 1);
        let f = h.panes()[0].clone();
        wait(&mut h, "panneau flottant focalisé", |h| h.focused(&f));
        wait(&mut h, "disposition du flottant écrite", |h| {
            floating_stored(h).is_some_and(|t| t.panes() == [f.as_str()])
        });
        let info = h.list().into_iter().find(|t| t.terminal_id == f).unwrap();
        assert!(info.background, "terminal du flottant en arrière-plan");
        h.cx.dispatch_action(ToggleFloatingTerminal);
        frame(h.cx);
        assert!(!floating_shown(&shell, &mut h));
        h.cx.dispatch_action(ToggleFloatingTerminal);
        wait(&mut h, "panneau flottant rattaché", |h| {
            h.ws().read_with(h.cx, |ws, cx| {
                ws.panes.get(&f).is_some_and(|v| v.read(cx).is_linked())
            })
        });
        wait(&mut h, "refocalisé", |h| h.focused(&f));
        assert_eq!(h.panes(), [f.as_str()]);
        let floating: Vec<_> = h.list().into_iter().filter(|t| t.background).collect();
        assert_eq!(
            floating.len(),
            1,
            "un seul terminal flottant : {floating:#?}"
        );
        assert_eq!(floating_stored(&mut h).unwrap().panes(), [f.as_str()]);
        let main_panes = main.read_with(h.cx, |ws, _| ws.panes.keys().cloned().collect::<Vec<_>>());
        assert_eq!(main_panes, [a], "la principale n'a rien adopté");
    }

    /// Flottant montré, focus passé à la barre d'état (F6) : ⌘T crée dans le flottant (terminal en
    /// arrière-plan), jamais un terminal principal sous le panneau.
    #[gpui::test]
    fn new_terminal_from_region_goes_to_floating(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        let (main, a) = with_floating(&mut h, &shell);
        h.cx.dispatch_action(ToggleFloatingTerminal);
        wait(&mut h, "un panneau flottant", |h| h.panes().len() == 1);
        let f = h.panes()[0].clone();
        wait(&mut h, "panneau flottant focalisé", |h| h.focused(&f));
        h.cx.simulate_keystrokes("f6");
        frame(h.cx);
        assert!(!h.focused(&f), "focus passé à une région");
        h.cx.dispatch_action(NewTerminal);
        wait(&mut h, "second panneau flottant", |h| h.panes().len() == 2);
        let new = h.panes().into_iter().find(|p| *p != f).unwrap();
        let info = h.list().into_iter().find(|t| t.terminal_id == new).unwrap();
        assert!(info.background, "créé dans le flottant");
        let main_panes = main.read_with(h.cx, |ws, _| ws.panes.keys().cloned().collect::<Vec<_>>());
        assert_eq!(main_panes, [a], "rien de créé sous le panneau");
        let all = h.list();
        assert_eq!(all.len(), 3, "a, f et le nouveau : {all:#?}");
    }

    /// Caché : plus aucune vue ni lien (rien de peint ni de gardé), le terminal vit dans le démon et
    /// le focus revient à la principale ; remontré, l'écran revient de l'instantané. Dernier panneau
    /// fermé : le flottant se cache.
    #[gpui::test]
    fn hiding_floating_detaches_views(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        let (main, a) = with_floating(&mut h, &shell);
        h.cx.dispatch_action(ToggleFloatingTerminal);
        wait(&mut h, "un panneau flottant", |h| h.panes().len() == 1);
        let f = h.panes()[0].clone();
        h.ready(&f);
        h.type_in(&f, b"echo fl\"\"ot\r");
        wait(&mut h, "sortie", |h| {
            h.text(&f).iter().any(|l| l.ends_with("flot"))
        });
        let view = h.view(&f).downgrade();
        h.cx.dispatch_action(ToggleFloatingTerminal);
        frame(h.cx);
        assert!(view.upgrade().is_none(), "vue lâchée, lien avec elle");
        assert!(h.ws().read_with(h.cx, |ws, _| ws.panes.is_empty()));
        assert!(
            h.cx.debug_bounds("floating-terminal").is_none(),
            "rien de peint"
        );
        assert!(
            h.list().iter().any(|t| t.terminal_id == f && !t.exited),
            "terminal vivant dans le démon"
        );
        let a_view = main.read_with(h.cx, |ws, _| ws.panes[&a].clone());
        assert!(
            h.cx.update(|window, cx| a_view.read(cx).focus_handle().is_focused(window)),
            "focus rendu à la principale"
        );
        h.cx.dispatch_action(ToggleFloatingTerminal);
        wait(&mut h, "écran revenu de l'instantané", |h| {
            h.ws().read_with(h.cx, |ws, _| ws.panes.contains_key(&f))
                && h.text(&f).iter().any(|l| l.ends_with("flot"))
        });
        wait(&mut h, "refocalisé", |h| h.focused(&f));
        // Le dernier panneau fermé (shell sorti avec 0) : caché, focus à la principale.
        h.type_in(&f, b"exit\r");
        wait(&mut h, "flottant caché", |h| !floating_shown(&shell, h));
        assert!(h.ws().read_with(h.cx, |ws, _| ws.panes.is_empty()));
        assert!(
            h.cx.update(|window, cx| a_view.read(cx).focus_handle().is_focused(window)),
            "focus rendu à la principale"
        );
    }

    /// Montré, caché, remontré avant que le premier terminal ne soit créé : un seul terminal, montré.
    #[gpui::test]
    fn quick_toggles_create_one_terminal(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        with_floating(&mut h, &shell);
        for _ in 0..3 {
            h.cx.dispatch_action(ToggleFloatingTerminal);
        }
        wait(&mut h, "un panneau flottant rattaché", |h| {
            h.ws().read_with(h.cx, |ws, cx| {
                ws.panes.len() == 1 && ws.panes.values().all(|v| v.read(cx).is_linked())
            })
        });
        assert!(floating_shown(&shell, &mut h));
        let f = h.panes()[0].clone();
        wait(&mut h, "disposition du flottant écrite", |h| {
            floating_stored(h).is_some_and(|t| t.panes() == [f.as_str()])
        });
        let floating: Vec<_> = h.list().into_iter().filter(|t| t.background).collect();
        assert_eq!(floating.len(), 1, "{floating:#?}");
    }

    /// Le shell du flottant sort avec 0 pendant qu'il est caché : remontré, un terminal neuf le
    /// remplace, le panneau reste montré (l'oubli du terminal sorti, plus rapide que la création, ne
    /// le cache pas), et l'ancien est oublié du démon.
    #[gpui::test]
    fn floating_exited_while_hidden_reopens(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        with_floating(&mut h, &shell);
        h.cx.dispatch_action(ToggleFloatingTerminal);
        wait(&mut h, "un panneau flottant", |h| h.panes().len() == 1);
        let f = h.panes()[0].clone();
        h.ready(&f);
        h.type_in(&f, b"sleep 1; exit\r");
        h.cx.dispatch_action(ToggleFloatingTerminal);
        frame(h.cx);
        assert!(!floating_shown(&shell, &mut h));
        wait(&mut h, "sorti avec 0", |h| {
            h.list()
                .iter()
                .any(|t| t.terminal_id == f && t.exited && t.exit_code == Some(0))
        });
        h.cx.dispatch_action(ToggleFloatingTerminal);
        wait(&mut h, "terminal neuf rattaché", |h| {
            h.ws().read_with(h.cx, |ws, cx| {
                ws.panes.len() == 1
                    && !ws.panes.contains_key(&f)
                    && ws.panes.values().all(|v| v.read(cx).is_linked())
            })
        });
        assert!(floating_shown(&shell, &mut h), "le panneau reste montré");
        let g = h.panes()[0].clone();
        wait(&mut h, "refocalisé", |h| h.focused(&g));
        wait(&mut h, "l'ancien oublié", |h| !h.known(&f));
        let floating: Vec<_> = h.list().into_iter().filter(|t| t.background).collect();
        assert_eq!(floating.len(), 1, "{floating:#?}");
    }

    /// Événements, resynchronisation, coupure et reconnexion atteignent aussi le flottant : une
    /// disposition `floating` écrite ailleurs y paraît ; démon arrêté, ses vues perdent leur lien ;
    /// relancé, elles se rattachent seules.
    #[gpui::test]
    fn floating_follows_reconnect_and_events(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let (mut h, shell) = open_shell(cx, daemon, conn);
        let (main, a) = with_floating(&mut h, &shell);
        h.cx.dispatch_action(ToggleFloatingTerminal);
        wait(&mut h, "un panneau flottant", |h| h.panes().len() == 1);
        let f = h.panes()[0].clone();
        wait(&mut h, "disposition du flottant écrite", |h| {
            floating_stored(h).is_some_and(|t| t.panes() == [f.as_str()])
        });
        // Un autre client ajoute un terminal au flottant.
        let conn = h.conn.clone();
        let g = h.block(async move {
            let create = v1::TerminalCreate {
                background: true,
                ..Default::default()
            };
            let g = conn.terminal_create(create).await.unwrap();
            let tree = layout::parse(
                &conn
                    .layout_get_in(layout::FLOATING)
                    .await
                    .unwrap()
                    .tree_json,
            )
            .unwrap();
            let tree = layout::to_json(&layout::add_pane(tree, &g));
            conn.layout_set_in(layout::FLOATING, &tree, None)
                .await
                .unwrap();
            g
        });
        wait(&mut h, "panneau ajouté ailleurs", |h| {
            h.panes() == [f.clone(), g.clone()]
        });
        assert_eq!(
            main.read_with(h.cx, |ws, _| ws.panes.keys().cloned().collect::<Vec<_>>()),
            [a.as_str()]
        );
        go_offline(&mut h);
        wait(&mut h, "vues du flottant sans lien", |h| {
            h.ws().read_with(h.cx, |ws, cx| {
                ws.panes.values().all(|v| !v.read(cx).is_linked())
            })
        });
        come_back(&mut h);
        assert_eq!(h.panes(), [f.clone(), g.clone()]);
        assert!(floating_shown(&shell, &mut h));
        h.ready(&g);
        h.type_in(&g, b"echo re\"\"tour\r");
        wait(&mut h, "shell du flottant joignable", |h| {
            h.text(&g).iter().any(|l| l.ends_with("retour"))
        });
        let main_linked = main.read_with(h.cx, |ws, cx| {
            ws.conn.is_some() && ws.panes.values().all(|v| v.read(cx).is_linked())
        });
        assert!(main_linked, "la principale aussi");
    }

    /// Démon arrêté : panneaux gardés, sans lien ; relancé puis « Réessayer » : mêmes panneaux,
    /// écrans restaurés, shells joignables.
    #[gpui::test]
    fn reconnect_reattaches_panes(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.cx.dispatch_action(NewTerminal);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        let b = h.panes()[1].clone();
        h.ready(&a);
        h.type_in(&a, b"echo ma\"\"rque\r");
        wait(&mut h, "sortie", |h| {
            h.text(&a).iter().any(|l| l.ends_with("marque"))
        });
        wait(&mut h, "disposition écrite", |h| h.settled());
        h.daemon.stop_daemon();
        wait(&mut h, "déconnecté", |h| {
            h.ws().read_with(h.cx, |ws, cx| {
                ws.conn.is_none() && ws.panes.values().all(|v| !v.read(cx).is_linked())
            })
        });
        assert_eq!(h.panes(), [a.clone(), b.clone()], "écrans gardés");
        assert!(
            h.cx.debug_bounds("reconnect-banner").is_some(),
            "bandeau « reconnexion »"
        );
        // Sans démon, ni fermeture ni création : un avis au lieu d'une perte silencieuse.
        h.cx.dispatch_action(ClosePane);
        h.cx.dispatch_action(NewTerminal);
        h.cx.run_until_parked();
        assert_eq!(h.panes(), [a.clone(), b.clone()], "rien fait sans démon");
        // Écran vidé pendant la coupure : la réattache le rend depuis l'instantané du démon.
        let view = h.view(&a);
        view.update(h.cx, |v, _| {
            v.model = crate::terminal::model::ScreenModel::from_snapshot(&Default::default())
        });
        let rt = h.cx.update(|_, cx| Tokio::handle(cx));
        rt.block_on(h.daemon.start_daemon());
        h.conn = rt.block_on(h.daemon.connect());
        h.cx.dispatch_action(RetryDaemon);
        wait(&mut h, "reconnecté", |h| {
            h.ws().read_with(h.cx, |ws, cx| {
                ws.conn.is_some() && ws.panes.values().all(|v| v.read(cx).is_linked())
            })
        });
        assert_eq!(h.panes(), [a.clone(), b.clone()]);
        wait(&mut h, "bandeau « reconnexion » retiré", |h| {
            h.cx.debug_bounds("reconnect-banner").is_none()
        });
        wait(&mut h, "écran restauré", |h| {
            h.text(&a).iter().any(|l| l.ends_with("marque"))
        });
        h.type_in(&a, b"echo ap\"\"res\r");
        wait(&mut h, "shell joignable", |h| {
            h.text(&a).iter().any(|l| l.ends_with("apres"))
        });
    }

    /// Démon tué : la coquille attend la reconnexion (bandeau « Reconnexion… »).
    fn go_offline(h: &mut Harness) {
        h.daemon.stop_daemon();
        wait(h, "déconnecté", |h| {
            h.ws().read_with(h.cx, |ws, _| ws.conn.is_none())
        });
    }

    /// Démon relancé : la coquille se reconnecte seule (minuteur, sans « Réessayer »).
    fn come_back(h: &mut Harness) {
        let rt = h.cx.update(|_, cx| Tokio::handle(cx));
        rt.block_on(h.daemon.start_daemon());
        h.conn = rt.block_on(h.daemon.connect());
        // Plus long que tout délai de la file (500 ms, puis 1 s après une reconnexion récente).
        h.cx.executor().advance_clock(Duration::from_secs(2));
        wait(h, "reconnecté", |h| {
            h.ws().read_with(h.cx, |ws, cx| {
                ws.conn.is_some() && ws.panes.values().all(|v| v.read(cx).is_linked())
            })
        });
    }

    /// Reconnexion automatique : le focus reste au champ qui l'avait (I1). La barre de recherche
    /// garde sa frappe, rien n'atteint le shell ; le champ de renommage n'est ni enregistré à
    /// moitié ni fermé.
    #[gpui::test]
    fn auto_reconnect_keeps_field_focus(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "focalisé", |h| h.focused(&a));
        h.ready(&a);
        wait(&mut h, "disposition écrite", |h| h.settled());

        let view = h.view(&a);
        // Barre ouverte pendant la coupure, frappe avant et après la reconnexion.
        go_offline(&mut h);
        h.cx.simulate_keystrokes(&app_key("f"));
        h.cx.simulate_keystrokes("a b");
        come_back(&mut h);
        h.cx.simulate_keystrokes("c d");
        frame(h.cx);
        assert_eq!(
            view.read_with(h.cx, |v, cx| v.search_text(cx)).as_deref(),
            Some("abcd"),
            "frappe gardée au champ"
        );
        assert!(!h.focused(&a), "le terminal n'a pas pris le focus");
        h.cx.simulate_keystrokes("escape");
        // File d'entrée ordonnée : un « cd » parti au shell aurait précédé cette commande.
        h.ready(&a);
        h.type_in(&a, b"echo fi\"\"n\r");
        wait(&mut h, "rien au shell avant la commande", |h| {
            h.text(&a).iter().any(|l| l.ends_with("fin"))
        });

        h.ws()
            .update_in(h.cx, |ws, window, cx| ws.rename_active(window, cx));
        h.cx.simulate_keystrokes("x y");
        go_offline(&mut h);
        come_back(&mut h);
        h.cx.simulate_keystrokes("z");
        frame(h.cx);
        assert_eq!(
            view.read_with(h.cx, |v, cx| v.rename_text(cx)).as_deref(),
            Some("xyz"),
            "champ ouvert, frappe gardée"
        );
        let title = h
            .ws()
            .read_with(h.cx, |ws, _| ws.tree.as_ref()?.pane_title(&a));
        assert_eq!(title, None, "rien enregistré à moitié");
    }

    /// Dernier panneau fermé : état vide avec l'indication de « Nouveau terminal », dont le
    /// raccourci rouvre un terminal.
    #[gpui::test]
    fn closing_last_pane_shows_empty_state(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "focalisé", |h| h.focused(&a));
        // Un seul panneau : passer au suivant ne change rien, donc n'écrit rien.
        wait(&mut h, "disposition écrite", |h| h.settled());
        h.cx.dispatch_action(FocusNextPane);
        assert!(
            h.ws().read_with(h.cx, |ws, _| lock(&ws.written).is_empty()),
            "écriture sans changement"
        );
        h.cx.dispatch_action(ClosePane);
        wait(&mut h, "état vide", |h| {
            h.panes().is_empty() && h.cx.debug_bounds("main-hint-new-terminal").is_some()
        });
        wait(&mut h, "disposition vide écrite", |h| h.settled());
        wait(&mut h, "terminal oublié", |h| !h.known(&a));
        h.cx.simulate_keystrokes(&app_key("t"));
        wait(&mut h, "rouvert au raccourci", |h| h.panes().len() == 1);
    }

    /// Deux changements de panneau actif d'affilée (deux écritures) : l'écho du premier ne ramène
    /// pas l'arbre en arrière.
    #[gpui::test]
    fn quick_writes_do_not_revert(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        h.cx.dispatch_action(NewTerminal);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        let b = h.panes()[1].clone();
        wait(&mut h, "disposition écrite", |h| h.settled());
        let ws = h.ws();
        h.cx.update(|window, cx| {
            ws.update(cx, |ws, cx| {
                ws.focus_pane(false, window, cx);
                ws.focus_pane(true, window, cx);
            })
        });
        wait(&mut h, "échos revenus", |h| h.settled());
        assert_eq!(
            h.active(),
            Some(b.clone()),
            "pas de retour à l'écriture d'avant"
        );
        assert_eq!(h.stored(layout::MAIN).unwrap().active(), Some(b.as_str()));
    }

    /// `nyris term new` écrit sa disposition pendant que l'app insère un panneau, avant qu'elle ait
    /// vu cette écriture : la sienne, fondée sur la version d'avant, est refusée ; l'app relit la
    /// disposition et l'accorde aux terminaux. Les trois panneaux restent, dans l'ordre du démon puis
    /// le sien (sans version, l'app aurait écrasé l'arbre de la CLI : `[a, b, x]`).
    #[gpui::test]
    fn layout_conflict_reloads_and_keeps_new_pane(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "disposition écrite", |h| h.settled());
        let conn = h.conn.clone();
        let (b, x) = h.block(async move {
            let b = conn.terminal_create(Default::default()).await.unwrap();
            let x = conn.terminal_create(Default::default()).await.unwrap();
            (b, x)
        });
        let (ws, conn, id) = (h.ws(), h.conn.clone(), b.clone());
        // Un seul tour de l'app : son `LayoutChanged` attend, l'écrivain envoie l'arbre périmé.
        h.cx.update(|window, cx| {
            let rt = Tokio::handle(cx);
            rt.block_on(async {
                let seen = conn.layout_get().await.unwrap();
                let tree = layout::parse(&seen.tree_json).unwrap();
                let tree = layout::to_json(&layout::add_pane(tree, &x));
                conn.layout_set(&tree, Some(seen.version)).await.unwrap();
            });
            ws.update(cx, |ws, cx| ws.insert(id, Axis::H, true, window, cx));
            let written = ws.read(cx).written.clone();
            rt.block_on(async {
                while lock(&written).iter().any(|p| !p.done) {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            });
        });
        wait(&mut h, "trois panneaux, écrits", |h| {
            h.panes() == [a.clone(), x.clone(), b.clone()] && h.settled()
        });
    }

    /// `TerminalExited` 0 reçu alors qu'un autre client a déjà relancé le shell : rien de tué, le
    /// panneau reste, lié.
    #[gpui::test]
    fn exit_zero_close_spares_relaunched_shell(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.ready(&a);
        let exited = v1::Event {
            kind: Some(Kind::TerminalExited(v1::TerminalExited {
                terminal_id: a.clone(),
                code: Some(0),
            })),
        };
        let ws = h.ws();
        let task =
            h.cx.update(|window, cx| ws.update(cx, |ws, cx| ws.on_event(exited, window, cx)))
                .expect("tâche de l'oubli");
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = done.clone();
        h.cx.spawn(async move |_| {
            task.await;
            flag.store(true, Ordering::SeqCst);
        })
        .detach();
        wait(&mut h, "réponse du démon", |_| {
            done.load(Ordering::SeqCst)
        });
        assert_eq!(h.panes(), std::slice::from_ref(&a), "panneau gardé");
        assert!(h.view(&a).read_with(h.cx, |v, _| v.is_linked()));
        let alive = h
            .list()
            .iter()
            .any(|t| t.terminal_id == a && !t.exited && t.pid != 0);
        assert!(alive, "shell épargné");
        h.type_in(&a, b"echo vi\"\"vant\r");
        wait(&mut h, "le shell répond", |h| {
            h.text(&a).iter().any(|l| l.ends_with("vivant"))
        });
    }

    /// Liste relue où un terminal est sorti avec 0, relancé depuis par un autre client : son panneau ne
    /// part jamais (même place, même vue), aucun arbre sans lui n'est écrit, et le shell vit.
    #[gpui::test]
    fn exit_zero_in_list_spares_relaunched_shell(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.cx.dispatch_action(NewTerminal);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        let b = h.panes()[1].clone();
        h.ready(&a);
        wait(&mut h, "disposition écrite", |h| h.settled());
        let before = h.ws().read_with(h.cx, |ws, _| ws.tree.clone());
        let view = h.view(&a).entity_id();
        let mut events = h.conn.events();
        let mut list = h.list();
        for t in list.iter_mut().filter(|t| t.terminal_id == a) {
            t.exited = true;
            t.exit_code = Some(0);
        }
        let ws = h.ws();
        let (tree, queued) = h.cx.update(|window, cx| {
            ws.update(cx, |ws, cx| {
                let json = ws.json();
                ws.apply(&json, &list, false, window, cx);
                (ws.tree.clone(), !lock(&ws.written).is_empty())
            })
        });
        assert_eq!(tree, before, "panneau gardé à sa place");
        assert!(!queued, "aucune écriture sans lui");
        // Le shell répond : la demande d'oubli, partie avant, a eu sa réponse.
        h.type_in(&a, b"echo vi\"\"vant\r");
        wait(&mut h, "le shell répond", |h| {
            h.text(&a).iter().any(|l| l.ends_with("vivant"))
        });
        wait(&mut h, "disposition écrite", |h| h.settled());
        assert_eq!(h.panes(), [a.clone(), b.clone()]);
        assert_eq!(h.view(&a).entity_id(), view, "même vue");
        assert!(!h.has_banner());
        let alive = h
            .list()
            .iter()
            .any(|t| t.terminal_id == a && !t.exited && t.pid != 0);
        assert!(alive, "shell épargné");
        while let Ok(event) = events.try_recv() {
            if let Some(Kind::LayoutChanged(l)) = event.kind {
                let tree = layout::parse(&l.tree_json).unwrap();
                assert!(
                    tree.is_some_and(|t| t.panes().contains(&a.as_str())),
                    "arbre sans lui écrit : {}",
                    l.tree_json
                );
            }
        }
    }

    /// Disposition relue plus ancienne que la version connue (événement dépassé) : son arbre n'est
    /// pas repris, le nôtre reste.
    #[gpui::test]
    fn stale_loaded_layout_is_ignored(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.cx.dispatch_action(SplitDown);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        let b = h.panes()[1].clone();
        wait(&mut h, "disposition écrite", |h| h.settled());
        let ours = h.ws().read_with(h.cx, |ws, _| ws.tree.clone());
        let stale = v1::Layout {
            tree_json:
                serde_json::json!({"split": "h", "children": [pane(&a, false), pane(&b, true)]})
                    .to_string(),
            version: 0,
            ..Default::default()
        };
        let ws = h.ws();
        let load = h
            .cx
            .update(|window, cx| ws.update(cx, |ws, cx| ws.load(Some(stale), false, window, cx)));
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = done.clone();
        h.cx.spawn(async move |_| {
            load.await;
            flag.store(true, Ordering::SeqCst);
        })
        .detach();
        wait(&mut h, "relu", |_| done.load(Ordering::SeqCst));
        wait(&mut h, "disposition écrite", |h| h.settled());
        assert_eq!(h.ws().read_with(h.cx, |ws, _| ws.tree.clone()), ours);
        assert_eq!(h.stored(layout::MAIN), ours);
    }

    /// `LayoutChanged` d'ailleurs reçu, son accord pas encore fait : une écriture de l'app dans
    /// l'intervalle se fonde toujours sur la version d'avant, refusée, au lieu d'écraser l'arbre venu
    /// d'ailleurs.
    #[gpui::test]
    fn foreign_event_before_apply_still_conflicts(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "disposition écrite", |h| h.settled());
        let conn = h.conn.clone();
        let (b, x, foreign) = h.block(async move {
            let b = conn.terminal_create(Default::default()).await.unwrap();
            let x = conn.terminal_create(Default::default()).await.unwrap();
            let seen = conn.layout_get().await.unwrap();
            let tree = layout::parse(&seen.tree_json).unwrap();
            let tree_json = layout::to_json(&layout::add_pane(tree, &x));
            let version = conn
                .layout_set(&tree_json, Some(seen.version))
                .await
                .unwrap();
            let foreign = v1::Layout {
                tree_json,
                version,
                name: layout::MAIN.into(),
            };
            (b, x, foreign)
        });
        let (ws, conn, id) = (h.ws(), h.conn.clone(), b.clone());
        let changed = v1::Event {
            kind: Some(Kind::LayoutChanged(v1::LayoutChanged {
                tree_json: foreign.tree_json.clone(),
                version: foreign.version,
                ..Default::default()
            })),
        };
        let stored = h.cx.update(|window, cx| {
            let rt = Tokio::handle(cx);
            ws.update(cx, |ws, cx| {
                if let Some(load) = ws.on_event(changed, window, cx) {
                    load.detach();
                }
                ws.insert(id, Axis::H, true, window, cx);
            });
            let written = ws.read(cx).written.clone();
            rt.block_on(async {
                while lock(&written).iter().any(|p| !p.done) {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                conn.layout_get().await.unwrap()
            })
        });
        assert_eq!(stored, foreign, "écriture de l'app refusée");
        wait(&mut h, "trois panneaux, écrits", |h| {
            h.panes() == [a.clone(), x.clone(), b.clone()] && h.settled()
        });
    }

    fn clipboard(h: &mut Harness) -> String {
        h.cx.read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default()
    }

    /// Collage de 96 Kio sur 8 000 lignes (plus d'un morceau de 64 KiB) dans `cat > fichier` : le
    /// fichier reçoit chaque ligne une fois, dans l'ordre.
    #[gpui::test]
    fn large_paste_reaches_the_shell_once(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "focalisé", |h| h.focused(&a));
        h.ready(&a);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("colle.txt");
        // « pret » affiché : le shell a quitté sa ligne de commande, `cat` lit la suite.
        let command = format!("echo pr\"\"et; cat > '{}'\r", file.display());
        h.type_in(&a, command.as_bytes());
        wait(&mut h, "cat lancé", |h| {
            h.text(&a).iter().any(|l| l.ends_with("pret"))
        });
        let text: String = (0..8000).map(|i| format!("ligne {i:05}\n")).collect();
        assert!(text.len() > 64 * 1024);
        h.cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
        h.cx.dispatch_action(TerminalPaste);
        wait(&mut h, "fichier complet", |_| {
            std::fs::metadata(&file).is_ok_and(|m| m.len() >= text.len() as u64)
        });
        h.type_in(&a, b"\x04");
        h.ready(&a);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }

    /// `sh` sans intégration : pas de sortie de la dernière commande, l'écran visible est copié, avec
    /// un avis ; une sélection passe avant.
    #[gpui::test]
    fn copy_context_falls_back_to_screen(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.ready(&a);
        h.type_in(&a, b"echo ec\"\"ran\r");
        wait(&mut h, "sortie", |h| {
            h.text(&a).iter().any(|l| l.ends_with("ecran"))
        });
        h.cx.dispatch_action(CopyTerminalContext);
        wait(&mut h, "écran copié", |h| clipboard(h).contains("ecran"));
        h.cx.update(|window, cx| {
            use gpui_kit::component::WindowExt as _;
            assert_eq!(window.notifications(cx).len(), 1, "avis");
        });
        let view = h.view(&a);
        view.update(h.cx, |v, cx| v.select_all(cx));
        let selected = view.read_with(h.cx, |v, _| v.selected_text()).unwrap();
        h.cx.dispatch_action(CopyTerminalContext);
        wait(&mut h, "sélection copiée", |h| clipboard(h) == selected);
    }

    /// Terminal tué par un autre client : son panneau se ferme.
    #[gpui::test]
    fn forgotten_terminal_closes_pane(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.cx.dispatch_action(NewTerminal);
        wait(&mut h, "deux panneaux", |h| h.panes().len() == 2);
        let b = h.panes()[1].clone();
        h.ready(&b);
        let conn = h.conn.clone();
        let id = b.clone();
        h.block(async move { conn.terminal_kill(&id).await.unwrap() });
        wait(&mut h, "panneau fermé", |h| h.panes() == [a.clone()]);
        wait(&mut h, "disposition écrite", |h| h.settled());
    }

    /// Programme au premier plan (`sleep`, vraie sonde du démon) : fermer demande confirmation ;
    /// « Annuler » garde le panneau et son terminal, et rend le focus au panneau.
    #[gpui::test]
    fn close_busy_pane_asks(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(&mut h, "focalisé", |h| h.focused(&a));
        h.ready(&a);
        h.type_in(&a, b"sleep 30\r");
        wait(&mut h, "sleep au premier plan", |h| {
            h.probe(&a) == v1::ProbeState::Busy
        });
        h.cx.dispatch_action(ClosePane);
        wait(&mut h, "dialogue", |h| h.dialog());
        assert_eq!(h.panes(), [a.as_str()], "rien fermé sans réponse");
        h.click("close-running-cancel");
        wait(&mut h, "dialogue fermé", |h| !h.dialog());
        assert_eq!(h.panes(), [a.as_str()], "annulé : panneau gardé");
        assert!(h.known(&a), "annulé : terminal gardé");
        wait(&mut h, "focus rendu au panneau", |h| h.focused(&a));
    }

    /// Shell à son invite (vraie sonde) : sondé, puis fermé sans dialogue.
    #[gpui::test]
    fn close_idle_pane_no_dialog(cx: &mut TestAppContext) {
        use crate::terminal::close_guard::tests::PROBES;
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let mut h = open(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        h.ready(&a);
        h.cx.dispatch_action(ClosePane);
        wait(&mut h, "fermé", |h| h.panes().is_empty());
        assert!(!h.dialog(), "au repos : pas de dialogue");
        assert_eq!(PROBES.with(|n| n.get()), 1, "sondé");
        wait(&mut h, "terminal oublié", |h| !h.known(&a));
    }
}

/// Un espace par projet (`ws:<id>`), le dernier rouvert, et le retour à `main` : vraie coquille, vrai
/// démon, un dépôt ajouté par la connexion du test.
#[cfg(all(test, unix))]
mod space_tests {
    use std::collections::HashSet;
    use std::path::Path;

    use gpui::TestAppContext;

    use super::harness::{Harness, init, open_shell, wait};
    use super::*;
    use crate::shell::Shell;
    use crate::test_support::git_repo;

    /// Le dépôt `repo` ajouté par la connexion du test : son projet, son espace `main` et le dossier
    /// de celui-ci.
    fn add_project(h: &mut Harness, repo: &Path) -> (String, String, String) {
        let (conn, repo) = (h.conn.clone(), repo.to_str().unwrap().to_owned());
        h.block(async move {
            let project = conn.project_add(&repo, false).await.unwrap().id;
            let snapshot = conn.project_list().await.unwrap();
            let ws = snapshot
                .workspaces
                .iter()
                .find(|w| w.project_id == project)
                .unwrap();
            (project, ws.id.clone(), ws.path.clone())
        })
    }

    fn shell(h: &Harness) -> Entity<Shell> {
        h.shell.clone().unwrap()
    }

    /// Attend que la coquille connaisse l'espace `id` (instantané relu), puis l'active, focus au
    /// panneau actif.
    fn activate(h: &mut Harness, id: &str) {
        activate_with(h, id, true);
    }

    fn activate_with(h: &mut Harness, id: &str, focus: bool) {
        let shell = shell(h);
        if !id.is_empty() {
            wait(h, "espace dans l'instantané", |h| {
                shell.read_with(h.cx, |s, cx| {
                    s.projects
                        .read(cx)
                        .snapshot()
                        .is_some_and(|snap| snap.workspaces.iter().any(|w| w.id == id))
                })
            });
        }
        shell.update_in(h.cx, |s, window, cx| {
            s.activate_workspace(id, focus, window, cx)
        });
    }

    fn space(h: &mut Harness) -> String {
        shell(h).read_with(h.cx, |s, cx| s.current_space(cx))
    }

    fn ids(h: &mut Harness) -> HashSet<String> {
        h.list().into_iter().map(|t| t.terminal_id).collect()
    }

    fn in_space(h: &mut Harness, w: &str) -> HashSet<String> {
        h.list()
            .into_iter()
            .filter(|t| t.workspace_id == w)
            .map(|t| t.terminal_id)
            .collect()
    }

    fn canonical(path: &str) -> std::path::PathBuf {
        std::fs::canonicalize(path).unwrap()
    }

    /// Coquille ouverte sur `main`, un panneau écrit ; rend son terminal.
    fn main_pane(h: &mut Harness) -> String {
        wait(h, "un panneau", |h| h.panes().len() == 1);
        let a = h.panes()[0].clone();
        wait(h, "disposition écrite", |h| h.settled());
        a
    }

    /// Activer `W` : un terminal de `W`, dans le dossier du dépôt, rangé sous `ws:W` ; `main` revient
    /// avec son panneau ; `W` réactivé retrouve le sien, sans en créer.
    #[gpui::test]
    fn switching_spaces_keeps_each_layout(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, _) = open_shell(cx, daemon, conn);
        let a = main_pane(&mut h);
        let (_, w, path) = add_project(&mut h, &repo);
        activate(&mut h, &w);
        assert_eq!(space(&mut h), w);
        wait(&mut h, "un panneau dans W", |h| h.panes().len() == 1);
        let t = h.panes()[0].clone();
        wait(&mut h, "focalisé", |h| h.focused(&t));
        let info = h.list().into_iter().find(|i| i.terminal_id == t).unwrap();
        assert_eq!(info.workspace_id, w);
        assert!(info.background, "jamais adopté par un client J2");
        assert_eq!(canonical(&info.cwd), canonical(&path));
        assert_eq!(canonical(&path), canonical(repo.to_str().unwrap()));
        wait(&mut h, "ws:W écrite", |h| h.settled());
        let layout = layout::workspace_layout(&w);
        assert_eq!(h.stored(&layout).unwrap().panes(), [t.as_str()]);
        assert_eq!(h.stored(layout::MAIN).unwrap().panes(), [a.as_str()]);
        let known = ids(&mut h);
        activate(&mut h, "");
        assert_eq!(space(&mut h), "");
        wait(&mut h, "panneau de main", |h| h.panes() == [a.clone()]);
        activate(&mut h, &w);
        wait(&mut h, "panneau de W", |h| h.panes() == [t.clone()]);
        wait(&mut h, "ws:W écrite", |h| h.settled());
        assert_eq!(ids(&mut h), known, "aucun terminal créé");
    }

    /// `W` actif, la fenêtre fermée : une nouvelle coquille rouvre `W`, avec ses panneaux.
    #[gpui::test]
    fn relaunch_opens_last_active_workspace(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, _) = open_shell(cx, daemon, conn);
        main_pane(&mut h);
        let (_, w, _) = add_project(&mut h, &repo);
        activate(&mut h, &w);
        wait(&mut h, "un panneau dans W", |h| h.panes().len() == 1);
        wait(&mut h, "ws:W écrite", |h| h.settled());
        let panes = h.panes();
        let conn = h.conn.clone();
        wait(&mut h, "W actif chez le démon", |h| {
            let conn = conn.clone();
            h.block(async move { conn.project_list().await.unwrap().active_workspace_id }) == w
        });
        h.cx.update(|window, _| window.remove_window());
        h.cx.run_until_parked();
        let Harness { daemon, conn, .. } = h;
        let (mut h, _) = open_shell(cx, daemon, conn);
        wait(&mut h, "W rouvert", |h| space(h) == w && h.panes() == panes);
        // Lancement dans un espace de projet : son premier panneau prend le focus resté libre.
        wait(&mut h, "panneau de W focalisé", |h| h.focused(&panes[0]));
    }

    /// `W` quitté pour `main` pendant que son terminal du lancement se crée : la coquille finit sur
    /// `main` et ses panneaux ; le terminal de `W` arrivé après n'est jamais rangé sous `main`, et
    /// `ws:W` ne tient que des terminaux de `W`.
    #[gpui::test]
    fn rapid_switch_settles_on_last(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, _) = open_shell(cx, daemon, conn);
        let a = main_pane(&mut h);
        let (_, w, _) = add_project(&mut h, &repo);
        activate(&mut h, &w);
        assert_eq!(space(&mut h), w);
        wait(&mut h, "terminal du lancement de W demandé", |h| {
            h.ws().read_with(h.cx, |ws, _| ws.launched)
        });
        activate(&mut h, "");
        assert_eq!(space(&mut h), "");
        wait(&mut h, "terminal de W créé", |h| {
            !in_space(h, &w).is_empty()
        });
        wait(&mut h, "panneaux de main", |h| h.panes() == [a.clone()]);
        wait(&mut h, "main écrite", |h| h.settled());
        assert_eq!(h.stored(layout::MAIN).unwrap().panes(), [a.as_str()]);
        let conn = h.conn.clone();
        wait(&mut h, "main active chez le démon", |h| {
            let conn = conn.clone();
            h.block(async move { conn.project_list().await.unwrap().active_workspace_id })
                .is_empty()
        });
        assert_eq!(space(&mut h), "");
        let of_w = in_space(&mut h, &w);
        if let Some(tree) = h.stored(&layout::workspace_layout(&w)) {
            assert!(tree.panes().iter().all(|p| of_w.contains(*p)), "{tree:?}");
        }
    }

    /// Focus hors de la zone principale (F6 vers la barre d'état) : un `W` neuf activé sans focus
    /// ouvre son terminal sans le lui prendre.
    #[gpui::test]
    fn unfocused_activation_keeps_focus_out(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, _) = open_shell(cx, daemon, conn);
        let a = main_pane(&mut h);
        wait(&mut h, "focalisé", |h| h.focused(&a));
        h.cx.dispatch_action(crate::commands::FocusNextRegion);
        assert!(!h.focused(&a), "focus parti de la zone principale");
        let (_, w, _) = add_project(&mut h, &repo);
        activate_with(&mut h, &w, false);
        wait(&mut h, "un panneau dans W", |h| h.panes().len() == 1);
        let t = h.panes()[0].clone();
        wait(&mut h, "ws:W écrite", |h| h.settled());
        assert!(!h.focused(&t), "focus laissé hors de W");
    }

    /// Flottant montré : un `W` neuf activé avec focus ouvre son terminal sous le flottant, qui garde
    /// le focus.
    #[gpui::test]
    fn activation_under_floating_keeps_floating_focus(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, _) = open_shell(cx, daemon, conn);
        main_pane(&mut h);
        let floating = shell(&h).read_with(h.cx, |s, cx| s.floating_ws(cx));
        h.cx.dispatch_action(crate::commands::ToggleFloatingTerminal);
        h.target = Some(floating);
        wait(&mut h, "un panneau flottant", |h| h.panes().len() == 1);
        let f = h.panes()[0].clone();
        wait(&mut h, "flottant focalisé", |h| h.focused(&f));
        h.target = None;
        let (_, w, _) = add_project(&mut h, &repo);
        activate(&mut h, &w);
        wait(&mut h, "un panneau dans W", |h| h.panes().len() == 1);
        let t = h.panes()[0].clone();
        wait(&mut h, "ws:W écrite", |h| h.settled());
        assert!(!h.focused(&t), "jamais sous le flottant");
        h.target = Some(shell(&h).read_with(h.cx, |s, cx| s.floating_ws(cx)));
        assert!(h.focused(&f), "le flottant garde le focus");
    }

    /// Dernier panneau fermé, focus dedans : la liste de la barre, qui montre un projet, prend le
    /// focus (spec J3 §6) ; Fin puis Entrée y activent `W`, dont le panneau prend le focus. Barre
    /// masquée (⌘B) : le focus revient à la racine, comme avant.
    #[gpui::test]
    fn closing_last_pane_focuses_sidebar(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, shell) = open_shell(cx, daemon, conn);
        let a = main_pane(&mut h);
        let (_, w, _) = add_project(&mut h, &repo);
        let sidebar = shell.read_with(h.cx, |s, _| s.sidebar.clone());
        wait(&mut h, "projet dans la barre", |h| {
            sidebar.read_with(h.cx, |v, cx| v.shows_projects(cx))
        });
        wait(&mut h, "focalisé", |h| h.focused(&a));
        h.cx.dispatch_action(crate::commands::ClosePane);
        let list = |h: &mut Harness| {
            h.cx.update(|window, cx| sidebar.read(cx).focus_handle().is_focused(window))
        };
        wait(&mut h, "focus à la liste", |h| {
            h.panes().is_empty() && list(h)
        });
        // ⌘T depuis la liste : le panneau neuf prend le focus ; refermé, il le rend à la liste.
        h.cx.simulate_keystrokes(&crate::keymap::app_key("t"));
        wait(&mut h, "panneau neuf focalisé", |h| {
            let panes = h.panes();
            panes.len() == 1 && h.focused(&panes[0])
        });
        wait(&mut h, "main écrite", |h| h.settled());
        h.cx.dispatch_action(crate::commands::ClosePane);
        wait(&mut h, "focus rendu à la liste", |h| {
            h.panes().is_empty() && list(h)
        });

        h.cx.simulate_keystrokes("end");
        let selected = sidebar.read_with(h.cx, |v, _| v.selected.clone());
        assert_eq!(selected, Some(format!("ws:{w}")));
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "panneau de W focalisé", |h| {
            let panes = h.panes();
            space(h) == w && panes.len() == 1 && h.focused(&panes[0])
        });

        h.cx.dispatch_action(crate::commands::ToggleSidebar);
        wait(&mut h, "ws:W écrite", |h| h.settled());
        h.cx.dispatch_action(crate::commands::ClosePane);
        let root = |h: &mut Harness| {
            h.cx.update(|window, cx| shell.read(cx).focus_handle.is_focused(window))
        };
        wait(&mut h, "focus à la racine", |h| {
            h.panes().is_empty() && root(h)
        });
        assert!(!list(&mut h));
    }

    /// `W` actif, son projet retiré par un autre client : retour à `main`, sans terminal créé dans
    /// `W`.
    #[gpui::test]
    fn removed_active_workspace_falls_back_to_main(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, _) = open_shell(cx, daemon, conn);
        let a = main_pane(&mut h);
        let (project, w, _) = add_project(&mut h, &repo);
        activate(&mut h, &w);
        assert_eq!(space(&mut h), w);
        wait(&mut h, "un panneau dans W", |h| h.panes().len() == 1);
        wait(&mut h, "ws:W écrite", |h| h.settled());
        let before = in_space(&mut h, &w);
        let conn = h.conn.clone();
        h.block(async move { conn.project_remove(&project).await.unwrap() });
        wait(&mut h, "retour à main", |h| {
            space(h).is_empty() && h.panes() == [a.clone()]
        });
        wait(&mut h, "main écrite", |h| h.settled());
        assert!(in_space(&mut h, &w).is_subset(&before), "rien créé dans W");
    }

    /// Un terminal créé dans `W` n'apparaît jamais dans `main`, même relue.
    #[gpui::test]
    fn main_ignores_workspace_terminals(cx: &mut TestAppContext) {
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let (mut h, _) = open_shell(cx, daemon, conn);
        let a = main_pane(&mut h);
        let (_, w, _) = add_project(&mut h, &repo);
        let conn = h.conn.clone();
        let (u, x) = h.block(async move {
            let create = v1::TerminalCreate {
                workspace_id: w,
                ..Default::default()
            };
            let u = conn.terminal_create(create).await.unwrap();
            let x = conn.terminal_create(Default::default()).await.unwrap();
            let tree = layout::parse(&conn.layout_get().await.unwrap().tree_json).unwrap();
            let tree = layout::to_json(&layout::add_pane(tree, &x));
            conn.layout_set(&tree, None).await.unwrap();
            (u, x)
        });
        wait(&mut h, "deux panneaux", |h| {
            h.panes() == [a.clone(), x.clone()]
        });
        wait(&mut h, "main écrite", |h| h.settled());
        assert!(!h.panes().contains(&u));
        assert!(
            !h.stored(layout::MAIN)
                .unwrap()
                .panes()
                .contains(&u.as_str())
        );
    }
}

/// Fermeture gardée sans démon réel, sur tous les systèmes : panneaux à liens factices (`show_offline`),
/// connexion à un faux démon qui répond `Ok` à tout et note les terminaux tués, sonde imposée
/// (`close_guard::tests::FAKE`).
#[cfg(test)]
pub(crate) mod close_tests {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use gpui::{Modifiers, Pixels, TestAppContext, VisualTestContext, point};
    use gpui_kit::component::{Root, WindowExt as _};
    use nyris_protocol::v1::envelope::Kind as Frame;
    use nyris_protocol::v1::{Envelope, request::Method, response};
    use nyris_protocol::{PROTOCOL_VERSION, read_frame, write_frame};
    use nyris_runtime::{Paths, endpoint, token};
    use nyris_ui::ThemeChoice;

    use super::*;
    use crate::terminal::close_guard::PROBE_TIMEOUT;
    use crate::terminal::close_guard::tests::{ASKED, FAKE, PROBES};

    pub(crate) type Killed = Arc<Mutex<Vec<String>>>;

    pub(super) struct Setup<'a> {
        pub(super) ws: Entity<Workspace>,
        killed: Killed,
        pub(super) cx: &'a mut VisualTestContext,
        /// Bouts des liens factices, gardés : les vues restent liées.
        pub(super) ends: HashMap<String, TestLinkEnds>,
        _dir: tempfile::TempDir,
    }

    /// Faux démon : une connexion, poignée de main, puis `Ok` à toute requête (terminaux tués notés).
    pub(crate) async fn fake_daemon(paths: Paths, killed: Killed) -> Connection {
        fake_daemon_with(paths, killed, &["mux.v1"]).await
    }

    /// `fake_daemon` qui annonce `capabilities`.
    pub(crate) async fn fake_daemon_with(
        paths: Paths,
        killed: Killed,
        capabilities: &[&str],
    ) -> Connection {
        fake_daemon_answering(paths, capabilities, move |method| {
            if let Some(Method::TerminalKill(kill)) = method {
                killed.lock().unwrap().push(kill.terminal_id.clone());
            }
            response::Result::Ok(v1::Empty {})
        })
        .await
    }

    /// Faux démon qui annonce `capabilities`, puis répond `answer(méthode)` à chaque requête.
    pub(crate) async fn fake_daemon_answering(
        paths: Paths,
        capabilities: &[&str],
        answer: impl Fn(Option<&Method>) -> response::Result + Send + 'static,
    ) -> Connection {
        let capabilities: Vec<String> = capabilities.iter().map(|c| (*c).into()).collect();
        let mut listener = endpoint::publish(&paths.endpoint().unwrap(), &paths.lock_path())
            .await
            .unwrap();
        token::create(&paths.token_path()).unwrap();
        tokio::spawn(async move {
            let mut s = listener.accept().await.unwrap();
            let _hello = read_frame::<_, Envelope>(&mut s).await;
            let ack = Frame::HelloAck(v1::HelloAck {
                protocol_version: PROTOCOL_VERSION,
                capabilities,
                ..Default::default()
            });
            write_frame(&mut s, &Envelope { kind: Some(ack) })
                .await
                .unwrap();
            while let Ok(Some(Envelope {
                kind: Some(Frame::Request(req)),
            })) = read_frame::<_, Envelope>(&mut s).await
            {
                let reply = Frame::Response(v1::Response {
                    id: req.id,
                    result: Some(answer(req.method.as_ref())),
                });
                if write_frame(&mut s, &Envelope { kind: Some(reply) })
                    .await
                    .is_err()
                {
                    return;
                }
            }
        });
        nyris_runtime::client::connect(&paths, v1::ClientKind::Desktop)
            .await
            .unwrap()
    }

    /// Panneaux `a` et `b` (`b` actif, focalisé), reliés au faux démon.
    pub(super) fn setup(cx: &mut TestAppContext, settings: Option<PathBuf>) -> Setup<'_> {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        let loaded = settings.as_deref().map(|p| match crate::settings::load(p) {
            crate::settings::Loaded::Ok(s) => s,
            other => panic!("réglages attendus : {other:?}"),
        });
        cx.update(|cx| {
            crate::gpui_tokio::init(cx);
            nyris_ui::init(cx, ThemeChoice::Dark, &dir.path().join("themes"));
            cx.set_global(AppSettings {
                settings: loaded.unwrap_or_default(),
                path: settings,
            });
        });
        let killed = Killed::default();
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let conn = cx
            .update(|cx| Tokio::handle(cx))
            .block_on(fake_daemon(paths, killed.clone()));
        let mut ws = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|_| Workspace::new());
            ws = Some(view.clone());
            Root::new(view, window, cx)
        });
        let ws = ws.unwrap();
        let tree = layout::parse(
            r#"{"split":"h","children":[{"terminal":"a"},{"terminal":"b","active":true}]}"#,
        )
        .unwrap()
        .unwrap();
        let ends = ws.update_in(cx, |ws, window, cx| {
            let ends = ws.show_offline(tree, window, cx);
            ws.conn = Some(Arc::new(conn));
            ws.focus_active(window, cx);
            ends
        });
        cx.run_until_parked();
        Setup {
            ws,
            killed,
            cx,
            ends,
            _dir: dir,
        }
    }

    impl Setup<'_> {
        fn close(&mut self) {
            self.ws
                .update_in(self.cx, |ws, window, cx| ws.close_active(window, cx));
        }

        fn panes(&mut self) -> Vec<String> {
            self.ws.read_with(self.cx, |ws, _| {
                ws.tree
                    .as_ref()
                    .map(|t| t.panes().into_iter().map(str::to_owned).collect())
                    .unwrap_or_default()
            })
        }

        pub(super) fn focused(&mut self, id: &str) -> bool {
            let view = self.ws.read_with(self.cx, |ws, _| ws.panes[id].clone());
            self.cx
                .update(|window, cx| view.read(cx).focus_handle().is_focused(window))
        }

        fn dialog(&mut self) -> bool {
            self.cx.run_until_parked();
            self.cx.update(|window, cx| window.has_active_dialog(cx))
        }

        fn click(&mut self, at: gpui::Point<Pixels>) {
            self.cx.simulate_click(at, Modifiers::default());
            self.cx.run_until_parked();
        }

        /// Attend que le faux démon ait reçu l'ordre de tuer `id` (E/S Tokio réelles).
        fn wait_killed(&mut self, id: &str) {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !self.killed.lock().unwrap().iter().any(|k| k == id) {
                assert!(Instant::now() < deadline, "{id} jamais tué");
                self.cx.run_until_parked();
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    /// Sonde sans réponse : rien avant 4 s, puis le dialogue ; un second « Fermer » pendant la sonde n'en
    /// lance pas d'autre. Entrée : fermé quand même, le panneau restant reprend le focus.
    #[gpui::test]
    fn probe_timeout_asks(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        FAKE.with(|f| *f.borrow_mut() = Some(None));
        s.close();
        s.close();
        assert_eq!(PROBES.with(|n| n.get()), 1, "une sonde à la fois");
        s.cx.executor()
            .advance_clock(PROBE_TIMEOUT - Duration::from_millis(1));
        assert!(!s.dialog(), "délai pas écoulé");
        assert_eq!(s.panes(), ["a", "b"]);
        s.cx.executor().advance_clock(Duration::from_millis(1));
        assert!(s.dialog(), "dialogue après le délai");
        assert_eq!(
            ASKED.with(|a| a.borrow().clone()).as_deref(),
            Some("Un programme tourne dans ce terminal.")
        );
        assert_eq!(s.panes(), ["a", "b"]);
        s.cx.simulate_keystrokes("enter");
        assert!(!s.dialog());
        assert_eq!(s.panes(), ["a"], "fermé quand même");
        assert!(s.focused("a"), "focus au panneau restant");
        s.wait_killed("b");
    }

    /// Entrée sur « Annuler » focalisé annule : le programme tourne encore.
    #[gpui::test]
    fn enter_on_cancel_keeps_the_pane(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        FAKE.with(|f| *f.borrow_mut() = Some(Some(v1::ProbeState::Busy)));
        s.close();
        assert!(s.dialog());
        crate::sidebar::new_workspace::tests::press(s.cx, "tab");
        crate::sidebar::new_workspace::tests::press(s.cx, "enter");
        assert!(!s.dialog(), "annulé");
        assert_eq!(s.panes(), ["a", "b"]);
    }

    /// « Ne plus demander » cochée, puis « Fermer quand même » : `terminal.confirm_close_running` à faux
    /// dans `settings.json`, autres clés gardées ; le panneau suivant se ferme sans sonde.
    #[gpui::test]
    fn dont_ask_again_saves_setting(cx: &mut TestAppContext) {
        let files = tempfile::tempdir().unwrap();
        let file = files.path().join("settings.json");
        std::fs::write(
            &file,
            r#"{"theme":"dark","terminal":{"font_size":15},"editeur":{"x":1}}"#,
        )
        .unwrap();
        let mut s = setup(cx, Some(file.clone()));
        FAKE.with(|f| *f.borrow_mut() = Some(Some(v1::ProbeState::Busy)));
        s.close();
        assert!(s.dialog());
        let row = s.cx.debug_bounds("close-running-dont-ask").unwrap();
        // La case, au début de la ligne.
        s.click(point(row.origin.x + px(8.), row.center().y));
        let confirm = s.cx.debug_bounds("close-running-confirm").unwrap();
        s.click(confirm.center());
        assert_eq!(s.panes(), ["a"], "fermé");
        let saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(saved["terminal"]["confirm_close_running"], false, "{saved}");
        assert_eq!(saved["terminal"]["font_size"], 15, "{saved}");
        assert_eq!(saved["editeur"]["x"], 1, "{saved}");
        assert_eq!(saved["theme"], "dark", "{saved}");
        // Plus demandé : le dernier panneau se ferme sans sonde ni dialogue.
        s.close();
        assert!(s.panes().is_empty());
        assert!(!s.dialog());
        assert_eq!(PROBES.with(|n| n.get()), 1, "une seule sonde");
    }

    /// Le focus passe à un autre panneau pendant la sonde : le dialogue nomme le panneau sondé (son
    /// titre), et « Fermer quand même » ferme celui-là, pas l'actif.
    #[gpui::test]
    fn background_pane_is_named(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.ws.update(s.cx, |ws, cx| {
            ws.panes["b"].update(cx, |v, _| v.model.title = Some("build".into()))
        });
        FAKE.with(|f| *f.borrow_mut() = Some(None));
        s.close();
        s.ws.update_in(s.cx, |ws, window, cx| ws.focus_pane(false, window, cx));
        assert!(s.focused("a"));
        s.cx.executor().advance_clock(PROBE_TIMEOUT);
        assert!(s.dialog());
        assert_eq!(
            ASKED.with(|a| a.borrow().clone()).as_deref(),
            Some("Un programme tourne dans « build ».")
        );
        let confirm = s.cx.debug_bounds("close-running-confirm").unwrap();
        s.click(confirm.center());
        assert_eq!(s.panes(), ["a"], "le panneau sondé est fermé");
        assert!(s.focused("a"));
        s.wait_killed("b");
    }

    /// Connexion du lancement perdue avant le premier chargement : celui de la reconnexion
    /// automatique (sans `focus`) donne quand même le focus au panneau actif. Les suivants ne le
    /// prennent jamais à un champ.
    #[gpui::test]
    fn first_load_after_dropped_launch_focuses_pane(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.cx.update(|window, _| window.activate_window());
        s.cx.update(|window, cx| window.blur(cx));
        s.cx.run_until_parked();
        assert!(!s.focused("b"));
        let info = |id: &str| v1::TerminalInfo {
            terminal_id: id.into(),
            pid: 42,
            ..Default::default()
        };
        let list = [info("a"), info("b")];
        let apply = |s: &mut Setup| {
            s.ws.update_in(s.cx, |ws, window, cx| {
                let json = ws.json();
                ws.apply(&json, &list, false, window, cx)
            });
            s.cx.run_until_parked();
        };
        apply(&mut s);
        assert!(
            s.focused("b"),
            "premier chargement : focus au panneau actif"
        );
        let b = s.ws.read_with(s.cx, |ws, _| ws.panes["b"].clone());
        b.update_in(s.cx, |v, window, cx| v.open_search(window, cx));
        apply(&mut s);
        assert!(
            !s.focused("b"),
            "reconnexion suivante : le champ garde le focus"
        );
    }

    /// Une disposition venue d'ailleurs rend « a » actif pendant que le focus est dans le champ de
    /// recherche de « b » : « b » reste actif (⌘W, la recherche et le titre visent le panneau du
    /// champ) et le champ garde le focus. Focus dans le terminal même : il suit l'actif venu
    /// d'ailleurs.
    #[gpui::test]
    fn external_layout_keeps_field_pane_active(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.cx.update(|window, _| window.activate_window());
        let info = |id: &str| v1::TerminalInfo {
            terminal_id: id.into(),
            pid: 42,
            ..Default::default()
        };
        let list = [info("a"), info("b")];
        let a_active =
            r#"{"split":"h","children":[{"terminal":"a","active":true},{"terminal":"b"}]}"#;
        let apply = |s: &mut Setup| {
            s.ws.update_in(s.cx, |ws, window, cx| {
                ws.apply(a_active, &list, false, window, cx)
            });
            s.cx.update(|window, _| window.refresh());
            s.cx.run_until_parked();
        };
        let active = |s: &mut Setup| {
            s.ws.read_with(s.cx, |ws, _| {
                ws.tree.as_ref().and_then(|t| t.active()).map(str::to_owned)
            })
        };
        // Premier chargement (celui du lancement) passé.
        s.ws.update_in(s.cx, |ws, window, cx| {
            let json = ws.json();
            ws.apply(&json, &list, false, window, cx)
        });
        let b = s.ws.read_with(s.cx, |ws, _| ws.panes["b"].clone());
        b.update_in(s.cx, |v, window, cx| v.open_search(window, cx));
        s.cx.update(|window, _| window.refresh());
        s.cx.run_until_parked();
        apply(&mut s);
        assert_eq!(
            active(&mut s).as_deref(),
            Some("b"),
            "le panneau du champ reste actif"
        );
        s.cx.update(|window, cx| {
            let handle = b.read(cx).focus_handle();
            assert!(handle.contains_focused(window, cx) && !handle.is_focused(window));
        });
        assert!(b.read_with(s.cx, |v, cx| v.search_text(cx)).is_some());
        // Focus dans le terminal « b » : l'actif d'ailleurs gagne, le focus le suit.
        s.ws.update_in(s.cx, |ws, window, cx| ws.focus_active(window, cx));
        apply(&mut s);
        assert_eq!(active(&mut s).as_deref(), Some("a"));
        assert!(s.focused("a"), "le focus suit le panneau actif");
    }
}

/// Titres, focus qui suit la souris, sonnerie : deux panneaux sur le faux démon, tous systèmes.
#[cfg(test)]
mod pane_tests {
    use std::time::Duration;

    use gpui::{Modifiers, MouseButton, TestAppContext, point};

    use super::close_tests::{Setup, setup};
    use super::*;
    use crate::keymap::install_defaults;
    use crate::terminal::header::{BELL_EVERY, BELL_FLASH};
    use crate::terminal::link::Outbound;

    /// Sélecteur de test d'un élément de la vue `id`.
    fn selector(what: &str, id: &str) -> &'static str {
        Box::leak(format!("{what}-{id}").into_boxed_str())
    }

    impl Setup<'_> {
        fn view(&mut self, id: &str) -> Entity<TerminalView> {
            self.ws.read_with(self.cx, |ws, _| ws.panes[id].clone())
        }

        fn frame(&mut self) {
            self.cx.update(|window, _| window.refresh());
            self.cx.run_until_parked();
        }

        fn shown(&mut self, what: &str, id: &str) -> bool {
            self.frame();
            self.cx.debug_bounds(selector(what, id)).is_some()
        }

        fn active(&mut self) -> Option<String> {
            self.ws.read_with(self.cx, |ws, _| {
                ws.tree.as_ref().and_then(Node::active).map(str::to_owned)
            })
        }

        fn title(&mut self, id: &str) -> Option<String> {
            self.ws
                .read_with(self.cx, |ws, _| ws.tree.as_ref()?.pane_title(id))
        }

        /// Octets partis vers le shell de `id` depuis le dernier appel.
        fn typed(&mut self, id: &str) -> Vec<u8> {
            self.cx.run_until_parked();
            let (out, _) = self.ends.get_mut(id).unwrap();
            let mut bytes = Vec::new();
            while let Ok(msg) = out.try_recv() {
                if let Outbound::Input(b) = msg {
                    bytes.extend(b);
                }
            }
            bytes
        }

        fn ring(&mut self, id: &str) {
            let event = v1::Event {
                kind: Some(Kind::TerminalBell(v1::TerminalBell {
                    terminal_id: id.into(),
                })),
            };
            self.ws
                .update_in(self.cx, |ws, window, cx| ws.on_event(event, window, cx));
        }

        /// Pointeur au centre du panneau `id`, bouton `button` tenu.
        fn hover(&mut self, id: &str, button: Option<MouseButton>) {
            self.frame();
            let bounds = self.cx.debug_bounds(selector("terminal", id)).unwrap();
            // Deux mouvements : le premier peut seulement entrer dans la fenêtre.
            for dx in [0., 1.] {
                let at = point(bounds.center().x + px(dx), bounds.center().y);
                self.cx
                    .simulate_mouse_move(at, button, Modifiers::default());
            }
        }
    }

    /// Champ de renommage (deux panneaux, `b` actif) : frappe, collages (raccourci de la plateforme,
    /// ⌘V / Ctrl+V, ceux du terminal sous Linux et Windows), Entrée et Échap restent au champ ;
    /// aucun octet ne part au shell. Entrée enregistre le titre, Échap annule.
    #[gpui::test]
    fn rename_typing_never_reaches_shell(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.cx.update(|window, cx| {
            install_defaults(cx);
            window.activate_window();
            cx.write_to_clipboard(ClipboardItem::new_string("colle".into()));
        });
        s.typed("a");
        s.typed("b");
        s.ws.update_in(s.cx, |ws, window, cx| ws.rename_active(window, cx));
        assert!(s.shown("pane-rename", "b"), "champ dans l'en-tête");
        assert!(!s.focused("b"), "le champ a le focus, pas le terminal");
        s.cx.simulate_keystrokes("x y");
        s.cx.simulate_keystrokes("secondary-v");
        let paste = if cfg!(target_os = "macos") {
            &["cmd-v"][..]
        } else {
            &["ctrl-shift-v", "shift-insert"][..]
        };
        for keys in paste {
            s.cx.simulate_keystrokes(keys);
        }
        let text = s.view("b").read_with(s.cx, |v, cx| v.rename_text(cx));
        let text = text.expect("champ ouvert");
        assert!(
            text.starts_with("xycolle"),
            "frappe et collage au champ : {text}"
        );
        assert_eq!(
            text.matches("colle").count(),
            1 + paste.len(),
            "chaque collage au champ : {text}"
        );
        s.cx.simulate_keystrokes("enter");
        assert!(!s.shown("pane-rename", "b"), "Entrée ferme le champ");
        assert_eq!(s.title("b").as_deref(), Some(text.as_str()), "titre posé");
        assert!(s.focused("b"), "focus rendu au terminal");
        // Échap : rien ne change.
        s.ws.update_in(s.cx, |ws, window, cx| ws.rename_active(window, cx));
        assert!(s.shown("pane-rename", "b"));
        s.cx.simulate_keystrokes("z escape");
        assert!(!s.shown("pane-rename", "b"), "Échap ferme le champ");
        assert_eq!(s.title("b").as_deref(), Some(text.as_str()), "Échap annule");
        assert!(s.focused("b"));
        assert_eq!(s.typed("b"), b"", "rien au shell");
        assert_eq!(s.typed("a"), b"");
        // Le terminal reçoit de nouveau ses touches.
        s.cx.simulate_keystrokes("q");
        assert_eq!(s.typed("b"), b"q");
    }

    /// Clic dans le champ de renommage : le champ garde le focus (le terminal ne le prend pas) et le
    /// renommage continue ; clic sur la grille : le terminal reprend le focus, le titre tapé est
    /// enregistré (Orca).
    #[gpui::test]
    fn click_in_rename_field_keeps_it(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.cx.update(|window, cx| {
            install_defaults(cx);
            window.activate_window();
        });
        s.ws.update_in(s.cx, |ws, window, cx| ws.rename_active(window, cx));
        assert!(s.shown("pane-rename", "b"));
        let field = s.cx.debug_bounds(selector("pane-rename", "b")).unwrap();
        s.cx.simulate_click(field.center(), Modifiers::default());
        assert!(s.shown("pane-rename", "b"), "champ toujours ouvert");
        assert!(!s.focused("b"), "le champ garde le focus");
        s.cx.simulate_keystrokes("x");
        let text = s.view("b").read_with(s.cx, |v, cx| v.rename_text(cx));
        let text = text.filter(|t| t.contains('x')).expect("frappe au champ");
        let grid = s.cx.debug_bounds(selector("terminal", "b")).unwrap();
        s.cx.simulate_click(grid.center(), Modifiers::default());
        assert!(s.focused("b"), "clic sur la grille : le terminal");
        assert!(!s.shown("pane-rename", "b"), "champ fermé");
        assert_eq!(s.title("b"), Some(text), "titre enregistré");
        assert_eq!(s.typed("b"), b"");
    }

    /// Titres d'une disposition écrite par un autre client (contrôles, bidi, trop longs) et dossier
    /// courant piégé : nettoyés, coupés, dans l'en-tête comme dans le titre de la fenêtre.
    #[gpui::test]
    fn stored_titles_are_sanitized(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        let long = "é".repeat(5000);
        let json = serde_json::json!({"split": "h", "children": [
            {"terminal": "a", "title": "\u{7}\u{202e}"},
            {"terminal": "b", "active": true, "title": "\u{202e}abc\u{1b}x"},
        ]});
        s.ws.update_in(s.cx, |ws, window, cx| {
            let tree = layout::parse(&json.to_string()).unwrap();
            ws.set_tree(tree, window, cx);
            ws.panes["a"].update(cx, |v, _| v.cwd = Some("/tmp/\u{202e}evil\u{1b}".into()));
        });
        let title = |s: &mut Setup| s.ws.read_with(s.cx, |ws, cx| ws.active_title(cx));
        let header = |s: &mut Setup, id: &str| s.view(id).read_with(s.cx, |v, _| v.header_title());
        assert_eq!(title(&mut s).as_deref(), Some("abcx"));
        assert_eq!(header(&mut s, "b"), "abcx");
        // Titre vide une fois nettoyé : aucun ; le dossier, nettoyé, le remplace.
        assert_eq!(header(&mut s, "a"), "evil");
        s.ws.update(s.cx, |ws, cx| {
            ws.panes["a"].update(cx, |v, _| v.cwd = Some("/tmp/\u{7}\u{202e}".into()))
        });
        assert_eq!(
            header(&mut s, "a"),
            "Terminal",
            "dossier vide une fois nettoyé"
        );
        let json = serde_json::json!({"terminal": "b", "active": true, "title": long});
        s.ws.update_in(s.cx, |ws, window, cx| {
            ws.set_tree(layout::parse(&json.to_string()).unwrap(), window, cx)
        });
        let capped = "é".repeat(layout::MAX_PANE_TITLE);
        assert_eq!(title(&mut s), Some(capped.clone()));
        assert_eq!(header(&mut s, "b"), capped);
    }

    /// Seul panneau, programme qui reçoit la souris (vim, htop) : le champ de renommage est au-dessus
    /// de la grille ; un clic dedans le garde ouvert et focalisé, sans rapport de souris ni sélection.
    #[gpui::test]
    fn single_pane_rename_field_is_on_top(cx: &mut TestAppContext) {
        use crate::terminal::link::Inbound;
        use nyris_protocol::term::modes;
        use nyris_runtime::client::TerminalUpdate;

        let mut s = setup(cx, None);
        s.cx.update(|window, cx| {
            install_defaults(cx);
            window.activate_window();
        });
        s.ws.update_in(s.cx, |ws, window, cx| {
            let tree = layout::parse(r#"{"terminal":"b","active":true}"#).unwrap();
            ws.set_tree(tree, window, cx);
            ws.focus_active(window, cx);
        });
        let snapshot = v1::TerminalSnapshot {
            cols: 80,
            rows: 24,
            primary: Some(v1::TerminalGrid::default()),
            alt: Some(v1::TerminalGrid::default()),
            modes: modes::MOUSE_REPORT_CLICK | modes::SGR_MOUSE,
            ..Default::default()
        };
        let (_, inbound) = &s.ends["b"];
        inbound
            .try_send(Inbound::Update(TerminalUpdate::Snapshot(Box::new(
                snapshot,
            ))))
            .unwrap();
        s.frame();
        s.typed("b");
        s.ws.update_in(s.cx, |ws, window, cx| ws.rename_active(window, cx));
        assert!(s.shown("pane-rename", "b"));
        let field = s.cx.debug_bounds(selector("pane-rename", "b")).unwrap();
        s.cx.simulate_click(field.center(), Modifiers::default());
        assert!(s.shown("pane-rename", "b"), "champ toujours ouvert");
        assert!(!s.focused("b"), "le champ garde le focus");
        assert_eq!(s.typed("b"), b"", "aucun rapport de souris au programme");
        let selected = s.view("b").read_with(s.cx, |v, _| v.selection.is_some());
        assert!(!selected, "aucune sélection");
        s.cx.simulate_keystrokes("x");
        let text = s.view("b").read_with(s.cx, |v, cx| v.rename_text(cx));
        assert!(text.is_some_and(|t| t.contains('x')), "frappe au champ");
    }

    /// Seul panneau : le champ de renommage passe par-dessus l'écran ; ouvert puis validé, la grille
    /// ne change pas (aucun redimensionnement, aucun SIGWINCH au programme).
    #[gpui::test]
    fn single_pane_rename_does_not_resize(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.cx.update(|window, cx| {
            install_defaults(cx);
            window.activate_window();
        });
        let json = r#"{"terminal":"b","active":true}"#;
        s.ws.update_in(s.cx, |ws, window, cx| {
            ws.set_tree(layout::parse(json).unwrap(), window, cx);
            ws.focus_active(window, cx);
        });
        let settle = |s: &mut Setup| {
            for _ in 0..3 {
                s.frame();
                s.cx.executor().advance_clock(Duration::from_millis(100));
            }
            s.cx.run_until_parked();
        };
        let resizes = |s: &mut Setup| {
            let (out, _) = s.ends.get_mut("b").unwrap();
            let mut n = 0;
            while let Ok(msg) = out.try_recv() {
                n += usize::from(matches!(msg, Outbound::Resize(..)));
            }
            n
        };
        settle(&mut s);
        resizes(&mut s);
        s.ws.update_in(s.cx, |ws, window, cx| ws.rename_active(window, cx));
        assert!(s.shown("pane-rename", "b"));
        settle(&mut s);
        s.cx.simulate_keystrokes("o k enter");
        settle(&mut s);
        assert_eq!(s.title("b").as_deref(), Some("ok"));
        assert_eq!(resizes(&mut s), 0, "grille inchangée");
    }

    /// Titre de la fenêtre : titre choisi, sinon celui du programme. En-tête (deux panneaux) : titre
    /// choisi, sinon celui du programme, sinon le nom du dossier courant.
    #[gpui::test]
    fn window_title_prefers_custom_title(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.ws.update(s.cx, |ws, cx| {
            ws.panes["b"].update(cx, |v, _| v.model.title = Some("vim".into()));
            ws.panes["a"].update(cx, |v, _| v.cwd = Some("/tmp/projet".into()));
        });
        let title = |s: &mut Setup| s.ws.read_with(s.cx, |ws, cx| ws.active_title(cx));
        assert_eq!(title(&mut s).as_deref(), Some("vim"));
        s.ws.update(s.cx, |ws, cx| ws.set_title("b", Some("build".into()), cx));
        assert_eq!(title(&mut s).as_deref(), Some("build"));
        let header = |s: &mut Setup, id: &str| s.view(id).read_with(s.cx, |v, _| v.header_title());
        assert_eq!(header(&mut s, "b"), "build");
        assert_eq!(header(&mut s, "a"), "projet");
        assert!(s.shown("pane-header", "a") && s.shown("pane-header", "b"));
        // Titre retiré : celui du programme revient.
        s.ws.update(s.cx, |ws, cx| ws.clear_active_title(cx));
        assert_eq!(title(&mut s).as_deref(), Some("vim"));
        assert_eq!(header(&mut s, "b"), "vim");
    }

    /// Réglages par défaut : survoler un autre panneau ne déplace pas le focus.
    #[gpui::test]
    fn focus_follows_mouse_off_by_default(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.cx.update(|window, _| window.activate_window());
        assert!(s.focused("b"));
        s.hover("a", None);
        assert!(s.focused("b"), "le focus reste");
        assert_eq!(s.active().as_deref(), Some("b"));
    }

    /// `terminal.focus_follows_mouse` : le panneau survolé prend le focus et devient actif, sauf
    /// bouton tenu, fenêtre inactive ou champ de texte focalisé.
    #[gpui::test]
    fn hover_focuses_when_enabled(cx: &mut TestAppContext) {
        let files = tempfile::tempdir().unwrap();
        let file = files.path().join("settings.json");
        std::fs::write(&file, r#"{"terminal":{"focus_follows_mouse":true}}"#).unwrap();
        let mut s = setup(cx, Some(file));
        s.cx.update(|window, _| window.activate_window());
        assert!(s.focused("b"));
        s.hover("a", Some(MouseButton::Left));
        assert!(s.focused("b"), "bouton tenu : pas de focus");
        s.cx.deactivate_window();
        s.hover("a", None);
        assert!(s.focused("b"), "fenêtre inactive : pas de focus");
        s.cx.update(|window, _| window.activate_window());
        let b = s.view("b");
        b.update_in(s.cx, |v, window, cx| v.open_search(window, cx));
        s.hover("a", None);
        assert!(!s.focused("a"), "champ de recherche focalisé : il le garde");
        b.update_in(s.cx, |v, window, cx| v.close_search(window, cx));
        assert!(s.focused("b"));
        s.hover("a", None);
        assert!(s.focused("a"), "survol : focus");
        assert_eq!(s.active().as_deref(), Some("a"), "panneau actif");
    }

    /// Souris balayée sur trois panneaux : chaque passage les rend actifs aussitôt, mais une seule
    /// écriture de la disposition part, `ACTIVE_SAVE_DELAY` après le dernier.
    #[gpui::test]
    fn hover_sweep_writes_layout_once(cx: &mut TestAppContext) {
        let files = tempfile::tempdir().unwrap();
        let file = files.path().join("settings.json");
        std::fs::write(&file, r#"{"terminal":{"focus_follows_mouse":true}}"#).unwrap();
        let mut s = setup(cx, Some(file));
        let tree = layout::parse(
            r#"{"split":"h","children":[{"terminal":"a"},{"terminal":"b","active":true},{"terminal":"c"}]}"#,
        )
        .unwrap()
        .unwrap();
        let (tx, mut rx) = unbounded_channel();
        s.ends = s.ws.update_in(s.cx, |ws, window, cx| {
            let ends = ws.show_offline(tree, window, cx);
            ws.focus_active(window, cx);
            ws.writer = Some((tx, Task::ready(Ok(())), Task::ready(())));
            ends
        });
        s.cx.update(|window, _| window.activate_window());
        s.cx.run_until_parked();
        assert!(s.focused("b"));
        for id in ["a", "b", "c"] {
            s.hover(id, None);
            s.cx.run_until_parked();
            assert_eq!(s.active().as_deref(), Some(id), "actif aussitôt");
        }
        let mut writes = || std::iter::from_fn(|| rx.try_recv().ok()).collect::<Vec<_>>();
        assert!(writes().is_empty(), "rien écrit pendant le balayage");
        s.cx.executor().advance_clock(ACTIVE_SAVE_DELAY);
        s.cx.run_until_parked();
        let written = writes();
        assert_eq!(written.len(), 1, "une écriture : {written:?}");
        let stored = layout::parse(&written[0]).unwrap().unwrap();
        assert_eq!(stored.active(), Some("c"));
        // Écho revenu.
        s.ws.update(s.cx, |ws, _| lock(&ws.written).clear());
        // Disposition relue pendant le délai (resynchronisation, reconnexion) : l'écriture en attente
        // part aussitôt, le panneau survolé reste actif.
        s.hover("a", None);
        s.cx.run_until_parked();
        let list = ["a", "b", "c"].map(|id| v1::TerminalInfo {
            terminal_id: id.into(),
            pid: 42,
            ..Default::default()
        });
        s.ws.update_in(s.cx, |ws, window, cx| {
            ws.apply(&written[0], &list, false, window, cx)
        });
        s.cx.run_until_parked();
        assert_eq!(s.active().as_deref(), Some("a"));
        assert!(s.focused("a"));
        let flushed = writes();
        assert_eq!(flushed.len(), 1, "écrite aussitôt : {flushed:?}");
        s.cx.executor().advance_clock(ACTIVE_SAVE_DELAY);
        s.cx.run_until_parked();
        assert!(writes().is_empty(), "pas une seconde fois");
    }

    /// Trois panneaux (`b` actif, focalisé), focus qui suit la souris, écrivain de test : ses
    /// écritures arrivent sur le canal rendu.
    fn hover_setup(
        cx: &mut TestAppContext,
    ) -> (
        Setup<'_>,
        tokio::sync::mpsc::UnboundedReceiver<String>,
        tempfile::TempDir,
    ) {
        let files = tempfile::tempdir().unwrap();
        let file = files.path().join("settings.json");
        std::fs::write(&file, r#"{"terminal":{"focus_follows_mouse":true}}"#).unwrap();
        let mut s = setup(cx, Some(file));
        let tree = layout::parse(THREE).unwrap().unwrap();
        let (tx, rx) = unbounded_channel();
        s.ends = s.ws.update_in(s.cx, |ws, window, cx| {
            let ends = ws.show_offline(tree, window, cx);
            ws.focus_active(window, cx);
            ws.writer = Some((tx, Task::ready(Ok(())), Task::ready(())));
            ends
        });
        s.cx.update(|window, _| window.activate_window());
        s.cx.run_until_parked();
        assert!(s.focused("b"));
        (s, rx, files)
    }

    const THREE: &str = r#"{"split":"h","children":[{"terminal":"a"},{"terminal":"b","active":true},{"terminal":"c"}]}"#;

    fn alive(ids: &[&str]) -> Vec<v1::TerminalInfo> {
        ids.iter()
            .map(|id| v1::TerminalInfo {
                terminal_id: (*id).into(),
                pid: 42,
                ..Default::default()
            })
            .collect()
    }

    fn drain(rx: &mut tokio::sync::mpsc::UnboundedReceiver<String>) -> Vec<String> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    impl Setup<'_> {
        fn apply(&mut self, json: &str, list: &[v1::TerminalInfo]) {
            self.ws.update_in(self.cx, |ws, window, cx| {
                ws.apply(json, list, false, window, cx)
            });
            self.cx.run_until_parked();
        }
    }

    /// Disposition d'un autre client reçue pendant le délai : sa structure (scission, ordre,
    /// tailles, panneau retiré) reste ; seul le panneau survolé y devient actif, écrit une fois.
    #[gpui::test]
    fn hover_save_keeps_foreign_layout(cx: &mut TestAppContext) {
        let (mut s, mut rx, _files) = hover_setup(cx);
        s.hover("a", None);
        s.cx.run_until_parked();
        assert_eq!(s.active().as_deref(), Some("a"));
        let foreign = r#"{"split":"v","children":[{"terminal":"c","active":true},{"terminal":"a"}],"sizes":[100.0,300.0]}"#;
        s.apply(foreign, &alive(&["a", "c"]));
        let expected = layout::parse(
            r#"{"split":"v","children":[{"terminal":"c"},{"terminal":"a","active":true}],"sizes":[100.0,300.0]}"#,
        )
        .unwrap();
        let tree = s.ws.read_with(s.cx, |ws, _| ws.tree.clone());
        assert_eq!(
            tree, expected,
            "structure de l'autre client, panneau survolé actif"
        );
        assert!(s.focused("a"));
        let written = drain(&mut rx);
        assert_eq!(written.len(), 1, "{written:?}");
        assert_eq!(layout::parse(&written[0]).unwrap(), expected);
        s.cx.executor().advance_clock(ACTIVE_SAVE_DELAY);
        s.cx.run_until_parked();
        assert!(drain(&mut rx).is_empty(), "pas une seconde fois");
    }

    /// Champ ouvert dans « b » ; un autre client rend « a » actif : « b » reste actif ici, sans rien
    /// écrire (deux fenêtres avec chacune un champ ouvert ne se renvoient pas la disposition). Une
    /// structure changée par le rapprochement s'écrit, avec l'actif reçu, pas l'actif local.
    #[gpui::test]
    fn field_override_is_never_written(cx: &mut TestAppContext) {
        let (mut s, mut rx, _files) = hover_setup(cx);
        // Premier chargement (celui du lancement) passé.
        s.apply(THREE, &alive(&["a", "b", "c"]));
        drain(&mut rx);
        let b = s.view("b");
        b.update_in(s.cx, |v, window, cx| v.open_search(window, cx));
        s.frame();
        let a_active = r#"{"split":"h","children":[{"terminal":"a","active":true},{"terminal":"b"},{"terminal":"c"}]}"#;
        s.apply(a_active, &alive(&["a", "b", "c"]));
        assert_eq!(
            s.active().as_deref(),
            Some("b"),
            "le panneau du champ reste actif"
        );
        assert!(drain(&mut rx).is_empty(), "rien d'écrit pour l'actif local");
        s.apply(a_active, &alive(&["a", "b"]));
        assert_eq!(s.active().as_deref(), Some("b"));
        let written = drain(&mut rx);
        assert_eq!(written.len(), 1, "{written:?}");
        let tree = layout::parse(&written[0]).unwrap().unwrap();
        assert_eq!(tree.panes(), ["a", "b"]);
        assert_eq!(tree.active(), Some("a"), "l'actif reçu, pas l'actif local");
    }

    /// Relecture plus ancienne que la version connue (`load` rend alors notre arbre) pendant le
    /// délai : rien n'est perdu, l'écriture part au terme du délai.
    #[gpui::test]
    fn hover_save_survives_stale_reload(cx: &mut TestAppContext) {
        let (mut s, mut rx, _files) = hover_setup(cx);
        s.hover("a", None);
        s.cx.run_until_parked();
        let ours = s.ws.read_with(s.cx, |ws, _| ws.json());
        s.apply(&ours, &alive(&["a", "b", "c"]));
        assert!(drain(&mut rx).is_empty());
        s.cx.executor().advance_clock(ACTIVE_SAVE_DELAY);
        s.cx.run_until_parked();
        let written = drain(&mut rx);
        assert_eq!(written.len(), 1, "{written:?}");
        assert_eq!(
            layout::parse(&written[0]).unwrap().unwrap().active(),
            Some("a")
        );
    }

    /// Délai écoulé pendant une coupure : le changement attend la reconnexion, dont le chargement
    /// l'écrit au lieu de rendre l'ancien panneau actif.
    #[gpui::test]
    fn hover_save_survives_disconnect(cx: &mut TestAppContext) {
        let (mut s, mut rx, _files) = hover_setup(cx);
        s.hover("a", None);
        s.cx.run_until_parked();
        s.ws.update(s.cx, |ws, cx| ws.disconnected(cx));
        s.cx.executor().advance_clock(ACTIVE_SAVE_DELAY);
        s.cx.run_until_parked();
        assert!(drain(&mut rx).is_empty());
        let (tx, mut rx) = unbounded_channel();
        s.ws.update(s.cx, |ws, _| {
            ws.writer = Some((tx, Task::ready(Ok(())), Task::ready(())))
        });
        s.apply(THREE, &alive(&["a", "b", "c"]));
        assert_eq!(s.active().as_deref(), Some("a"));
        assert!(s.focused("a"));
        let written = drain(&mut rx);
        assert_eq!(written.len(), 1, "{written:?}");
        assert_eq!(
            layout::parse(&written[0]).unwrap().unwrap().active(),
            Some("a")
        );
    }

    /// Sonnerie : bord du panneau à la couleur d'accent pendant 1,5 s, sans changer la grille.
    #[gpui::test]
    fn bell_flashes_pane_rim(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.frame();
        let grid = s.view("a").read_with(s.cx, |v, _| v.grid_size());
        assert!(!s.shown("bell-rim", "a"));
        s.ring("a");
        assert!(s.shown("bell-rim", "a"), "bord allumé");
        assert!(!s.shown("bell-rim", "b"), "seulement le panneau qui sonne");
        assert_eq!(s.view("a").read_with(s.cx, |v, _| v.grid_size()), grid);
        s.cx.executor()
            .advance_clock(BELL_FLASH - Duration::from_millis(1));
        assert!(s.shown("bell-rim", "a"));
        s.cx.executor().advance_clock(Duration::from_millis(1));
        assert!(!s.shown("bell-rim", "a"), "éteint après 1,5 s");
    }

    /// Une sonnerie au plus par seconde : une seconde, 0,5 s après, ne prolonge pas le flash ; une
    /// sonnerie une seconde après la première le rallume.
    #[gpui::test]
    fn bell_throttled(cx: &mut TestAppContext) {
        let mut s = setup(cx, None);
        s.ring("a");
        assert!(s.shown("bell-rim", "a"));
        s.cx.executor().advance_clock(BELL_EVERY / 2);
        s.ring("a");
        s.cx.executor().advance_clock(BELL_FLASH - BELL_EVERY / 2);
        assert!(!s.shown("bell-rim", "a"), "la seconde n'a pas compté");
        s.ring("a");
        assert!(s.shown("bell-rim", "a"), "une seconde passée : rallumé");
    }

    /// Réglages des tests de commandes rapides : menu au clic droit partout (Windows colle par
    /// défaut) et `quick` en `quick_commands`.
    fn quick_settings(dir: &std::path::Path, quick: &str) -> std::path::PathBuf {
        let path = dir.join("settings.json");
        let json =
            format!(r#"{{"terminal":{{"right_click_paste":false}},"quick_commands":{quick}}}"#);
        std::fs::write(&path, json).unwrap();
        path
    }

    const QUICK: &str = r#"[{"label":"Statut","command":"git status"},
        {"label":"Build","command":"cd src\nmake"},
        {"label":"Insérer","command":"echo ","append_enter":false}]"#;

    impl Setup<'_> {
        fn click_on(&mut self, selector: &'static str) {
            self.frame();
            let bounds = self.cx.debug_bounds(selector).expect(selector);
            self.cx
                .simulate_click(bounds.center(), Modifiers::default());
            self.frame();
        }

        fn right_click(&mut self, id: &str) {
            self.frame();
            let at = self
                .cx
                .debug_bounds(selector("terminal", id))
                .unwrap()
                .center();
            self.cx
                .simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
            self.cx
                .simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
            self.frame();
        }

        fn menu_open(&mut self) -> bool {
            self.frame();
            self.cx.debug_bounds("terminal-menu").is_some()
        }
    }

    /// `OpenQuickCommands` (palette) : menu des commandes rapides seules, en haut du panneau actif ;
    /// Échap le ferme sans rien envoyer ; une entrée part au panneau actif, brute (lignes jointes,
    /// Entrée finale), et lui rend le focus. En mode sélection, refusée.
    #[gpui::test]
    fn quick_command_sent_to_active_pane(cx: &mut TestAppContext) {
        use gpui_kit::component::WindowExt as _;
        let dir = tempfile::tempdir().unwrap();
        let mut s = setup(cx, Some(quick_settings(dir.path(), QUICK)));
        s.cx.update(|window, _| window.activate_window());
        s.typed("a");
        s.typed("b");
        let b = s.view("b");
        b.update_in(s.cx, |v, window, cx| v.open_quick_commands(window, cx));
        assert!(s.menu_open());
        let menu = s.cx.debug_bounds("terminal-menu").unwrap();
        let pane = s.cx.debug_bounds(selector("terminal", "b")).unwrap();
        assert!(
            pane.contains(&menu.origin) && menu.top() < pane.top() + px(40.),
            "en haut du panneau actif : {menu:?} dans {pane:?}"
        );
        assert!(s.cx.debug_bounds("menu-copy").is_none(), "commandes seules");
        assert!(s.cx.debug_bounds("menu-quick-empty").is_none());
        s.cx.simulate_keystrokes("escape");
        assert!(!s.menu_open(), "Échap ferme");
        assert!(s.focused("b"), "focus rendu au terminal");
        assert_eq!(s.typed("b"), b"");

        b.update_in(s.cx, |v, window, cx| v.open_quick_commands(window, cx));
        s.click_on("menu-quick-1");
        assert!(!s.menu_open());
        assert_eq!(s.typed("b"), b"cd src; make\r");
        assert_eq!(s.typed("a"), b"");
        assert!(s.focused("b"));
        b.update_in(s.cx, |v, window, cx| v.open_quick_commands(window, cx));
        s.click_on("menu-quick-2");
        assert_eq!(s.typed("b"), b"echo", "sans Entrée");

        // Mode sélection : rien ne part.
        b.update_in(s.cx, |v, window, cx| v.open_quick_commands(window, cx));
        b.update(s.cx, |v, cx| v.select_mode(cx));
        s.click_on("menu-quick-0");
        assert_eq!(s.typed("b"), b"", "refusée en mode sélection");
        let toasts = s.cx.update(|window, cx| window.notifications(cx).len());
        assert_eq!(toasts, 1, "un avis le dit");
    }

    /// Clic droit sur `a` (`b` actif) : la section des commandes rapides suit les actions du
    /// terminal, et l'entrée choisie part au panneau cliqué.
    #[gpui::test]
    fn context_menu_quick_command_goes_to_clicked_pane(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut s = setup(cx, Some(quick_settings(dir.path(), QUICK)));
        s.cx.update(|window, _| window.activate_window());
        s.typed("a");
        s.typed("b");
        s.right_click("a");
        assert!(s.cx.debug_bounds("menu-copy").is_some(), "menu du terminal");
        s.click_on("menu-quick-0");
        assert!(!s.menu_open());
        assert_eq!(s.typed("a"), b"git status\r");
        assert_eq!(s.typed("b"), b"");
        assert!(s.focused("a"));
    }

    /// Aucune commande rapide : pas de section au clic droit ; au menu de la palette, l'entrée
    /// « modifier les réglages » crée `settings.json` (`{}`) s'il manque et l'ouvre dans l'éditeur du
    /// système (différée : la vue est en pleine mise à jour), puis ferme le menu.
    #[gpui::test]
    fn quick_commands_empty_entry_opens_settings(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let mut s = setup(cx, Some(quick_settings(dir.path(), "[]")));
        s.cx.update(|window, _| window.activate_window());
        // Fichier absent (chemin de `Paths`, pas `AppSettings.path`).
        let file = dir.path().join("neuf").join("settings.json");
        let path = file.clone();
        s.cx.update(|_, cx| cx.set_global(crate::settings::SettingsPath(path)));
        s.typed("b");
        s.right_click("b");
        assert!(s.cx.debug_bounds("menu-copy").is_some(), "menu du terminal");
        assert!(
            s.cx.debug_bounds("menu-quick-empty").is_none(),
            "pas au clic droit"
        );
        assert!(s.cx.debug_bounds("menu-quick-list").is_none());
        s.cx.simulate_keystrokes("escape");
        let b = s.view("b");
        b.update_in(s.cx, |v, window, cx| v.open_quick_commands(window, cx));
        s.click_on("menu-quick-empty");
        assert!(!s.menu_open());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{}\n", "créé");
        assert_eq!(s.cx.opened_path(), Some(file.clone()), "ouvert");
        // Présent (même invalide) : jamais réécrit.
        std::fs::write(&file, "{ invalide").unwrap();
        b.update_in(s.cx, |v, window, cx| v.open_quick_commands(window, cx));
        s.click_on("menu-quick-empty");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ invalide");
        assert_eq!(s.typed("b"), b"");
    }

    /// `settings.json` relu à chaque ouverture : une commande ajoutée après le lancement apparaît
    /// (palette et clic droit) ; fichier invalide : la dernière liste lue reste ; une entrée ignorée
    /// fait un toast, pas remontré tant que les avertissements ne changent pas.
    #[gpui::test]
    fn quick_commands_reread_on_open(cx: &mut TestAppContext) {
        use gpui_kit::component::WindowExt as _;
        let dir = tempfile::tempdir().unwrap();
        let file = quick_settings(dir.path(), "[]");
        let mut s = setup(cx, Some(file.clone()));
        s.cx.update(|window, _| window.activate_window());
        let path = file.clone();
        s.cx.update(|_, cx| cx.set_global(crate::settings::SettingsPath(path)));
        let b = s.view("b");
        let open = |s: &mut Setup, b: &Entity<TerminalView>| {
            b.update_in(s.cx, |v, window, cx| v.open_quick_commands(window, cx));
            s.frame();
        };
        open(&mut s, &b);
        assert!(s.cx.debug_bounds("menu-quick-empty").is_some());
        s.cx.simulate_keystrokes("escape");
        quick_settings(dir.path(), r#"[{"label":"Ajoutée","command":"make"}]"#);
        open(&mut s, &b);
        assert!(s.cx.debug_bounds("menu-quick-empty").is_none());
        s.click_on("menu-quick-0");
        s.typed("a");
        assert_eq!(s.typed("b"), b"make\r", "sans redémarrer");
        s.right_click("a");
        s.click_on("menu-quick-0");
        assert_eq!(s.typed("a"), b"make\r", "clic droit aussi");

        std::fs::write(&file, "{ invalide").unwrap();
        open(&mut s, &b);
        assert!(
            s.cx.debug_bounds("menu-quick-0").is_some(),
            "dernière liste gardée"
        );
        s.cx.simulate_keystrokes("escape");

        let toasts = |s: &mut Setup| s.cx.update(|window, cx| window.notifications(cx).len());
        assert_eq!(toasts(&mut s), 0);
        quick_settings(dir.path(), r#"[{"label":"A","command":"a"},{"label":"B"}]"#);
        open(&mut s, &b);
        assert_eq!(toasts(&mut s), 1, "entrée ignorée signalée");
        assert!(s.cx.debug_bounds("menu-quick-1").is_none());
        s.cx.simulate_keystrokes("escape");
        s.cx.update(|window, cx| window.clear_notifications(cx));
        // Fermeture animée : le toast quitte la liste à la fin.
        s.cx.executor().advance_clock(Duration::from_secs(5));
        s.frame();
        assert_eq!(toasts(&mut s), 0, "toast fermé");
        open(&mut s, &b);
        assert_eq!(toasts(&mut s), 0, "mêmes avertissements : pas remontrés");
    }
}
