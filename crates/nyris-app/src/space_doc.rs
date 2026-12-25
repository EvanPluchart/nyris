//! Document d'un espace (`main`, `ws:<id>`, `floating`) : la disposition enregistrée par le démon
//! (`nyris_runtime::layout`), dont il est le seul écrivain dans l'app. Sans fenêtre : les vues
//! (`Workspace`) l'observent et s'accordent à son arbre.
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

use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use gpui::{Context, EventEmitter, SharedString, Task};
use gpui_kit::component::notification::Notification;
use nyris_protocol::v1;
use nyris_protocol::v1::event::Kind;
use nyris_runtime::client::{ClientError, Connection};
use nyris_runtime::layout::{self, Axis, Node};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use crate::gpui_tokio::{JoinError, Tokio};
use crate::menus::show_toast;

/// Taille d'un terminal créé sans panneau actif pour la donner.
pub(crate) const DEFAULT_SIZE: (u16, u16) = (80, 24);
/// Panneau actif changé à la souris (clic, survol) : écrit au démon après ce délai sans autre
/// changement ; un balayage de la souris sur les panneaux n'écrit qu'une fois.
pub(crate) const ACTIVE_SAVE_DELAY: Duration = Duration::from_millis(300);

/// Canal de l'écrivain des dispositions, sa tâche Tokio et celle qui relit la disposition après un
/// refus (arrêtées avec lui).
pub(crate) type Writer = (
    UnboundedSender<String>,
    Task<Result<(), JoinError>>,
    Task<()>,
);

/// Une de nos dispositions dont l'écho n'est pas revenu ; `done` : le démon l'a enregistrée.
pub(crate) struct Pending {
    pub(crate) json: String,
    pub(crate) done: bool,
}

/// File partagée avec l'écrivain, qui marque chaque écriture faite et retire celles refusées.
pub(crate) type Written = Arc<Mutex<VecDeque<Pending>>>;

pub(crate) fn lock(written: &Written) -> MutexGuard<'_, VecDeque<Pending>> {
    written.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Dernier chargement accordé, lu par les vues : un rechargement (focus, champ) se distingue d'une
/// autre modification.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Loaded {
    /// Chargements accordés depuis la création.
    pub(crate) count: u64,
    /// Le panneau actif prend le focus (lancement, « Réessayer », réaffichage).
    pub(crate) focus: bool,
    /// Un terminal neuf est demandé (lancement sur un arbre vide) : c'est lui qui prendra le focus.
    pub(crate) created: bool,
}

pub(crate) enum DocEvent {
    /// Terminal créé et placé ; `focus` : son panneau prend le focus.
    Inserted { pane: String, focus: bool },
    /// Dernier panneau retiré (fermé, sorti, oublié) : le terminal flottant se cache.
    Emptied,
    /// L'espace tenu n'existe plus chez le démon (`unknown_workspace` à la création d'un terminal) :
    /// la coquille revient à la principale.
    SpaceGone,
}

impl EventEmitter<DocEvent> for SpaceDoc {}

pub(crate) struct SpaceDoc {
    /// Disposition tenue (`layout::MAIN`, `layout::FLOATING`, `ws:<id>`) : lue, écrite et suivie
    /// sous ce nom.
    pub(crate) name: SharedString,
    /// Dossier de l'espace (`ws:<id>`) : celui d'un terminal créé sans panneau actif ; vide pour la
    /// principale et le flottant.
    dir: String,
    pub(crate) tree: Option<Node>,
    pub(crate) conn: Option<Arc<Connection>>,
    /// Nos dispositions écrites, dans l'ordre, dont l'écho n'est pas encore revenu : deux écritures
    /// rapides X puis Y ne font pas prendre l'écho de X pour un changement venu d'ailleurs.
    pub(crate) written: Written,
    /// Version de la disposition du démon la plus récente connue (lue, écrite, ou reçue) : celle sur
    /// laquelle se fonde la prochaine écriture. Propre à la connexion.
    version: Arc<AtomicU64>,
    /// Écrivain de la connexion : une tâche Tokio qui envoie les dispositions une à une.
    pub(crate) writer: Option<Writer>,
    /// Première ouverture faite : un arbre vide montre ensuite l'état vide au lieu d'ouvrir un
    /// terminal.
    pub(crate) launched: bool,
    /// Le premier chargement donne le focus au panneau actif (lancement de l'app) ; faux pour un
    /// espace monté sans focus (retour à `main` quand l'espace affiché disparaît).
    launch_focus: bool,
    /// Panneau rendu actif à la souris et son écriture différée (`ACTIVE_SAVE_DELAY`) ; seule une
    /// écriture envoyée de l'arbre l'efface.
    active_save: Option<(String, Task<()>)>,
    /// Caché (terminal flottant) : rien de relu ; l'arbre, la connexion et l'écrivain restent.
    parked: bool,
    /// Terminaux demandés au démon, pas encore placés : un panneau arrive. Tant qu'il y en a, le
    /// lancement n'en demande pas un autre et l'arbre vidé n'annonce pas `Emptied`.
    pub(crate) creating: usize,
    /// Terminaux du démon au dernier chargement : les vues y lisent sortie, relance, dossier et shell
    /// attendu.
    pub(crate) list: Vec<v1::TerminalInfo>,
    pub(crate) loaded: Loaded,
}

impl SpaceDoc {
    /// Disposition principale.
    pub(crate) fn main() -> Self {
        Self::new(layout::MAIN.into(), String::new())
    }

    /// Terminal flottant : ses terminaux sont créés `background` (la principale ne les adopte pas) et
    /// il n'adopte aucun terminal. À n'ouvrir que si le démon annonce `CAP_LAYOUT_NAMED` : un ancien
    /// démon écrirait sa disposition sur la principale.
    pub(crate) fn floating() -> Self {
        Self::new(layout::FLOATING.into(), String::new())
    }

    /// Espace `name` (`ws:<id>` : terminaux créés dans cet espace, `background` pour qu'un client J2
    /// ne les adopte jamais, dans `dir` sans panneau actif).
    pub(crate) fn new(name: SharedString, dir: String) -> Self {
        Self {
            name,
            dir,
            tree: None,
            conn: None,
            written: Written::default(),
            version: Arc::default(),
            writer: None,
            launched: false,
            launch_focus: true,
            active_save: None,
            parked: false,
            creating: 0,
            list: Vec::new(),
            loaded: Loaded::default(),
        }
    }

    /// `launch_focus` : son premier chargement prend le focus (oui par défaut).
    pub(crate) fn launch_focus(mut self, focus: bool) -> Self {
        self.launch_focus = focus;
        self
    }

    /// Caché : rien n'est relu ; réaffiché comme au lancement (disposition vide, ou ne gardant que des
    /// terminaux sortis avec 0 → un terminal neuf).
    pub(crate) fn park(&mut self) {
        self.parked = true;
        self.launched = false;
    }

    /// Réaffiché : terminaux et disposition relus ; disposition vide : un terminal neuf.
    pub(crate) fn unpark(&mut self, cx: &mut Context<Self>) -> Task<()> {
        self.parked = false;
        self.load(None, true, cx)
    }

    /// Connexion (re)faite : disposition et terminaux relus. `focus` : le panneau actif prend le
    /// focus une fois chargé. La tâche rendue finit une fois tout accordé.
    pub(crate) fn connected(
        &mut self,
        conn: Arc<Connection>,
        focus: bool,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        self.disconnected(cx);
        let (tx, mut rx) = unbounded_channel::<String>();
        let (reload_tx, mut reload_rx) = unbounded_channel::<()>();
        let writer = conn.clone();
        // File et version neuves : l'écrivain d'avant, arrêté, n'y touche plus.
        self.written = Written::default();
        self.version = Arc::default();
        let (written, version) = (self.written.clone(), self.version.clone());
        let name = self.name.clone();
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
        let reload = cx.spawn(async move |this, cx| {
            while reload_rx.recv().await.is_some() {
                // Refus arrivés pendant la relecture précédente : une seule relecture pour tous.
                while reload_rx.try_recv().is_ok() {}
                let Ok(load) = this.update(cx, |doc, cx| doc.load(None, false, cx)) else {
                    return;
                };
                load.await;
            }
        });
        self.writer = Some((tx, task, reload));
        self.conn = Some(conn);
        self.load(None, focus, cx)
    }

    /// Connexion perdue : écrivain arrêté ; les vues gardent leurs écrans jusqu'à la reconnexion.
    pub(crate) fn disconnected(&mut self, cx: &mut Context<Self>) {
        self.conn = None;
        self.writer = None;
        lock(&self.written).clear();
        cx.notify();
    }

    /// Événements perdus : terminaux et disposition relus. Les échos perdus avec eux ne reviendront
    /// pas : nos écritures déjà faites ne sont plus attendues.
    pub(crate) fn resync(&mut self, cx: &mut Context<Self>) -> Task<()> {
        lock(&self.written).retain(|p| !p.done);
        self.load(None, false, cx)
    }

    /// Un événement du démon ; rend le chargement qu'il lance (la boucle des événements l'attend).
    pub(crate) fn on_event(
        &mut self,
        event: &v1::Event,
        cx: &mut Context<Self>,
    ) -> Option<Task<()>> {
        match event.kind.as_ref()? {
            Kind::TerminalExited(exit) if exit.code == Some(0) => {
                // Sorti proprement : le démon l'oublie, puis le panneau se ferme. Caché : relu au
                // réaffichage.
                let known = !self.parked
                    && self
                        .tree
                        .as_ref()
                        .is_some_and(|t| t.panes().contains(&exit.terminal_id.as_str()));
                known.then(|| self.forget_exited(exit.terminal_id.clone(), cx))
            }
            Kind::LayoutChanged(changed) => {
                // Une autre disposition (vide : `main`, d'un ancien démon).
                let name = if changed.name.is_empty() {
                    layout::MAIN
                } else {
                    &changed.name
                };
                if name != self.name.as_ref() {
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
                    tree_json: changed.tree_json.clone(),
                    version: changed.version,
                    name: changed.name.clone(),
                };
                Some(self.load(Some(layout), false, cx))
            }
            _ => None,
        }
    }

    /// Nouveau terminal après le panneau actif, le long de `axis`, dans `cwd` (vide : le dossier de
    /// l'espace, sinon celui que choisit le démon, le dossier personnel pour la principale), à la
    /// taille `size`. `focus` : le panneau neuf prend le focus.
    pub(crate) fn create(
        &mut self,
        axis: Axis,
        focus: bool,
        cwd: String,
        (cols, rows): (u16, u16),
        cx: &mut Context<Self>,
    ) {
        let Some(conn) = self.conn.clone() else {
            return;
        };
        let cwd = if cwd.is_empty() {
            self.dir.clone()
        } else {
            cwd
        };
        let (cols, rows) = if cols == 0 || rows == 0 {
            DEFAULT_SIZE
        } else {
            (cols, rows)
        };
        let workspace_id = layout::layout_workspace_id(&self.name)
            .unwrap_or_default()
            .to_owned();
        // Flottant ou espace : jamais adopté par la principale d'un client J2.
        let background = self.name == layout::FLOATING || !workspace_id.is_empty();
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
        cx.spawn(async move |this, cx| {
            let (error, gone) = match create.await {
                Ok(Ok(id)) => {
                    this.update(cx, |doc, cx| {
                        doc.creating -= 1;
                        doc.insert(id, axis, focus, cx)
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
            this.update(cx, |doc, cx| {
                doc.creating -= 1;
                // Plus rien à attendre et plus aucun panneau : vide.
                if doc.tree.is_none() && doc.creating == 0 {
                    cx.emit(DocEvent::Emptied);
                }
                if gone {
                    cx.emit(DocEvent::SpaceGone);
                }
            })
            .ok();
            // Espace disparu : la coquille revient à la principale, sans toast d'erreur.
            if gone {
                return;
            }
            cx.update(|cx| show_toast(Notification::error(error).title("Terminal non créé"), cx));
        })
        .detach();
    }

    /// Tue le terminal `id` et retire son panneau, une écriture.
    pub(crate) fn close_pane(&mut self, id: &str, cx: &mut Context<Self>) {
        self.kill(id, cx);
        self.remove_pane(id, cx);
    }

    /// `f` sur l'arbre ; écrit s'il rend vrai.
    pub(crate) fn update(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Node) -> bool,
    ) -> bool {
        let Some(tree) = &mut self.tree else {
            return false;
        };
        if !f(tree) {
            return false;
        }
        self.save();
        cx.notify();
        true
    }

    /// Panneau `id` rendu actif à la souris : écrit après `ACTIVE_SAVE_DELAY` sans autre changement.
    pub(crate) fn activate_pane(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(tree) = &mut self.tree else {
            return;
        };
        if tree.active() == Some(id) || !tree.set_active(id) {
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ACTIVE_SAVE_DELAY).await;
            this.update(cx, |doc, _| doc.save()).ok();
        });
        self.active_save = Some((id.to_owned(), task));
        cx.notify();
    }

    /// Panneau d'un champ qui a le focus (recherche, renommage, menu) : actif ici, jamais écrit pour
    /// lui-même ; sinon ⌘W, la recherche et le titre viseraient un autre panneau que celui du champ.
    pub(crate) fn set_active_local(&mut self, pane: &str) {
        if let Some(tree) = &mut self.tree {
            tree.set_active(pane);
        }
    }

    /// Relit les terminaux, et la disposition sauf si `layout` est donnée, puis accorde l'arbre.
    pub(crate) fn load(
        &mut self,
        layout: Option<v1::Layout>,
        focus: bool,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let Some(conn) = self.conn.clone().filter(|_| !self.parked) else {
            return Task::ready(());
        };
        let name = self.name.clone();
        let fetch = Tokio::spawn(cx, async move {
            let layout = match layout {
                Some(layout) => layout,
                None => conn.layout_get_in(&name).await?,
            };
            Ok::<_, ClientError>((layout, conn.terminal_list().await?))
        });
        cx.spawn(async move |this, cx| match fetch.await {
            Ok(Ok((layout, list))) => {
                this.update(cx, |doc, cx| {
                    // Caché entre-temps : l'affichage suivant relira.
                    if doc.parked {
                        return;
                    }
                    // Plus ancienne que la version connue (relue avant une écriture, ou événement
                    // dépassé) : son arbre n'est pas repris ; le nôtre est accordé à la liste.
                    let json = if layout.version < doc.version.load(Ordering::SeqCst) {
                        doc.json()
                    } else {
                        doc.version.fetch_max(layout.version, Ordering::SeqCst);
                        layout.tree_json
                    };
                    doc.apply(&json, &list, focus, cx)
                })
                .ok();
            }
            Ok(Err(e)) => tracing::warn!("terminaux et disposition non relus : {e}"),
            Err(e) => tracing::warn!("terminaux et disposition non relus : {e}"),
        })
    }

    /// Accorde la disposition `json` à la liste des terminaux du démon.
    pub(crate) fn apply(
        &mut self,
        json: &str,
        list: &[v1::TerminalInfo],
        focus: bool,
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
        let held: Vec<v1::TerminalInfo> = layout::terminals_for(&self.name, list)
            .map(|t| {
                let mut t = t.clone();
                if exited_zero(&t) {
                    t.exit_code = None;
                }
                t
            })
            .collect();
        let (mut tree, _) = layout::reconcile(base, &held);
        // Panneau rendu actif à la souris, pas encore écrit : il le reste dans l'arbre relu (la
        // structure d'un autre client est gardée), écrit plus bas s'il diffère.
        if let (Some(tree), Some((id, _))) = (&mut tree, &self.active_save) {
            tree.set_active(id);
        }
        // Ce qui s'écrit : l'arbre rapproché ; l'actif d'un champ (`set_active_local`) n'y est pas.
        let to_write = tree.as_ref().map(layout::to_json).unwrap_or_default();
        let finished: Vec<String> = tree
            .as_ref()
            .map(|t| t.panes())
            .unwrap_or_default()
            .into_iter()
            .filter(|id| list.iter().any(|t| t.terminal_id == *id && exited_zero(t)))
            .map(str::to_owned)
            .collect();
        for id in &finished {
            self.forget_exited(id.clone(), cx).detach();
        }
        let launching = !self.launched;
        self.launched = true;
        self.tree = tree;
        self.list = list.to_vec();
        // Une disposition illisible n'est jamais écrasée d'office : la prochaine modification
        // l'écrira.
        if !unreadable && to_write != json {
            self.save_json(to_write);
        }
        let only_finished = self
            .tree
            .as_ref()
            .is_none_or(|t| t.panes().iter().all(|p| finished.iter().any(|f| f == p)));
        let focus = focus || (launching && self.launch_focus);
        // Un terminal déjà demandé (montré, caché, remontré avant sa création) : c'est lui qui arrive.
        let create = launching && only_finished && self.creating == 0;
        self.loaded = Loaded {
            count: self.loaded.count + 1,
            focus,
            created: create,
        };
        if create {
            // Au lancement, jamais d'écran vide : un terminal (spec §2, objectif 3), même si les
            // seuls panneaux, sortis avec 0, vont se fermer ; dans le dossier du panneau actif.
            let cwd = self
                .tree
                .as_ref()
                .and_then(Node::active)
                .and_then(|a| list.iter().find(|t| t.terminal_id == a))
                .map(|t| t.cwd.clone())
                .unwrap_or_default();
            self.create(Axis::H, focus, cwd, DEFAULT_SIZE, cx);
        }
        cx.notify();
    }

    /// Terminal créé par `create` : placé après le panneau actif, focalisé si `focus`.
    pub(crate) fn insert(&mut self, id: String, axis: Axis, focus: bool, cx: &mut Context<Self>) {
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
        self.tree = Some(tree);
        self.save();
        cx.notify();
        cx.emit(DocEvent::Inserted { pane: id, focus });
    }

    /// Retire le panneau `id` (rien s'il est absent).
    pub(crate) fn remove_pane(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(mut tree) = self.tree.clone() else {
            return;
        };
        let Some(active) = tree.remove(id) else {
            return;
        };
        let emptied = active.is_none();
        self.tree = active.map(|_| tree);
        self.save();
        cx.notify();
        // Un terminal en route va remplir l'arbre (lancement qui oublie les terminaux sortis) : pas vide.
        if emptied && self.creating == 0 {
            cx.emit(DocEvent::Emptied);
        }
    }

    /// Fin de glissement d'un séparateur : tailles de la scission `path` enregistrées.
    pub(crate) fn resized(&mut self, path: &[usize], sizes: Vec<f32>, cx: &mut Context<Self>) {
        self.update(cx, |tree| {
            let Some(Node::Split {
                children,
                sizes: saved,
                ..
            }) = node_at(tree, path)
            else {
                return false;
            };
            if sizes.len() != children.len() || saved.as_ref() == Some(&sizes) {
                return false;
            }
            *saved = Some(sizes);
            true
        });
    }

    pub(crate) fn json(&self) -> String {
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
    fn forget_exited(&self, id: String, cx: &mut Context<Self>) -> Task<()> {
        let Some(conn) = self.conn.clone() else {
            return Task::ready(());
        };
        let kill = {
            let id = id.clone();
            Tokio::spawn(cx, async move { conn.terminal_kill_exited(&id).await })
        };
        cx.spawn(async move |this, cx| {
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
            let load = this.update(cx, |doc, cx| {
                if relaunched {
                    return Some(doc.load(None, false, cx));
                }
                doc.remove_pane(&id, cx);
                None
            });
            if let Ok(Some(load)) = load {
                load.await;
            }
        })
    }
}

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

pub(crate) fn exited_zero(t: &v1::TerminalInfo) -> bool {
    t.exited && t.exit_code == Some(0)
}

/// Terminaux de `list` vivants mais sans shell (PID 0), panneau neuf ou déjà connu, sauf ceux déjà
/// attendus (`waiting`).
pub(crate) fn unstarted<'a>(
    list: &'a [v1::TerminalInfo],
    waiting: &HashSet<String>,
) -> Vec<&'a str> {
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
