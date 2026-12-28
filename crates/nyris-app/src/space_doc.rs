//! Document d'un espace (`main`, `ws:<id>`, `floating`) : la disposition enregistrée par le démon,
//! onglets v2 (`nyris_runtime::tabs`) ou arbre nu (`nyris_runtime::layout`), dont il est le seul
//! écrivain dans l'app. Sans fenêtre : les vues (`TabArea`) l'observent et montrent son onglet
//! actif.
//!
//! Toute modification (insertion, retrait, panneau ou onglet actif, fin de glissement d'un
//! séparateur) est écrite au démon, une écriture à la fois et dans l'ordre. Le démon renvoie chaque
//! écriture à toutes les connexions (`LayoutChanged`) : les nôtres, reconnues dans la file `written`,
//! sont ignorées ; les autres (`nyris term new`, une autre fenêtre) sont accordées à la liste des
//! terminaux.
//!
//! Chaque écriture porte la version du document sur laquelle elle se fonde ; l'écrivain enchaîne la
//! suivante sur la version rendue. Une écriture d'ailleurs passée entre-temps la fait refuser
//! (`conflict`) : nos écritures en file, périmées, sont jetées, le document relu et accordé aux
//! terminaux (le panneau ajouté ailleurs, vivant, revient), puis réécrit.
//!
//! Format (spec J4 §5.2, §5.3) : onglets v2 si le démon annonce `layout.tabs.v1` (un arbre nu lu
//! n'est réécrit en v2 qu'à une vraie modification) ; sinon, et toujours pour le flottant, arbre nu.
//! Un document qu'on ne sait pas écrire (plus récent, illisible, v2 sur un démon sans la capacité)
//! est en lecture seule : montré, jamais écrit, même au geste.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use gpui::{App, Context, EventEmitter, SharedString, Task};
use gpui_kit::component::notification::Notification;
use nyris_protocol::v1;
use nyris_protocol::v1::event::Kind;
use nyris_runtime::client::{ClientError, Connection};
use nyris_runtime::layout::{self, Axis, LayoutError, Node};
use nyris_runtime::tabs::{self, Doc, Tab};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use crate::gpui_tokio::{JoinError, Tokio};
use crate::menus::show_toast;
use crate::tab_title::{TitleInput, titles};
use crate::terminal::model::sanitize_title;

/// Taille d'un terminal créé sans panneau actif pour la donner.
pub(crate) const DEFAULT_SIZE: (u16, u16) = (80, 24);
/// Panneau ou onglet rendu actif (clic, survol, changement d'onglet) : écrit au démon après ce délai
/// sans autre changement ; un balayage de la souris sur les panneaux n'écrit qu'une fois.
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

/// Forme écrite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Format {
    /// Arbre nu (J2/J3) : flottant, ou démon sans `layout.tabs.v1`.
    Bare,
    /// Onglets v2.
    V2,
}

/// Pourquoi un document n'est jamais écrit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ReadOnly {
    /// Version plus récente que celle que ce client sait écrire.
    TooNew,
    /// JSON abîmé ou de forme inconnue (nu compris, changement de J2a qui l'écrasait au geste).
    Unreadable,
    /// Onglets v2 sur un démon sans `layout.tabs.v1` : il n'a pas la garde des vieux clients.
    OldDaemon,
}

impl ReadOnly {
    /// Texte du toast.
    pub(crate) fn text(self) -> &'static str {
        match self {
            ReadOnly::TooNew => "Ces onglets viennent d'une version plus récente de Nyris",
            ReadOnly::Unreadable => {
                "Disposition illisible : laissée telle quelle, rien n'est enregistré"
            }
            ReadOnly::OldDaemon => "Démon trop ancien : onglets et fenêtres indisponibles",
        }
    }
}

/// Portée d'une vue du document (spec J4 §5.5) : la fenêtre complète, ou une fenêtre d'onglets
/// (son identifiant dans `ui.windows`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Scope {
    Full,
    Window(String),
}

impl Scope {
    /// Clé `window` de ses onglets ; `None` : la complète.
    pub(crate) fn window(&self) -> Option<&str> {
        match self {
            Scope::Full => None,
            Scope::Window(w) => Some(w),
        }
    }
}

/// Fenêtres d'onglets vivantes et leur préférence, et le champ focalisé de chaque portée.
type Windows = HashMap<String, Option<String>>;

/// Onglet montré par la portée `scope` de `doc` : celui d'un champ focalisé dans cette portée
/// (`local`), sinon sa préférence (`active` pour la complète, celle de la fenêtre sinon) si elle y
/// est, sinon le plus récent de `mru` qui y est, sinon le premier. Lecture tolérante : clé périmée,
/// `active` d'un autre client.
fn shown_in<'a>(
    doc: &'a Doc,
    scope: &Scope,
    windows: &Windows,
    local: &HashMap<Scope, String>,
) -> Option<&'a Tab> {
    let live = |w: &str| windows.contains_key(w);
    let window = scope.window();
    local
        .get(scope)
        .and_then(|t| doc.tab(t))
        .filter(|t| t.scope(&live) == window)
        .or_else(|| {
            let preferred = match scope {
                Scope::Full => doc.active.as_deref(),
                Scope::Window(w) => windows.get(w).and_then(Option::as_deref),
            };
            doc.shown_in(window, preferred, &live)
        })
}

/// L'onglet `tab` est montré par une portée (la complète ou une fenêtre d'onglets vivante).
fn shown_anywhere(doc: &Doc, tab: &str, windows: &Windows, local: &HashMap<Scope, String>) -> bool {
    std::iter::once(Scope::Full)
        .chain(windows.keys().map(|w| Scope::Window(w.clone())))
        .any(|scope| shown_in(doc, &scope, windows, local).is_some_and(|t| t.id == tab))
}

/// Où placer un terminal neuf.
#[derive(Clone)]
pub(crate) enum Placement {
    /// Nouvel onglet en fin de barre : actif, ou montré dans la fenêtre d'onglets `window` (clé posée
    /// dans la même écriture, `active` inchangé).
    Tab { window: Option<String> },
    /// Après `target` de l'onglet `tab`, le long de `axis`. `window` : la fenêtre d'onglets du
    /// geste, pour l'onglet neuf qui remplace `tab` fermé entre-temps (jamais `active` touché).
    Split {
        tab: String,
        target: String,
        axis: Axis,
        window: Option<String>,
    },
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

/// Activation pas encore accusée par le démon, rejouée sur un document relu.
#[derive(Default)]
struct Held {
    /// Dernière écriture qui la porte (`sent`) ; `None` : pas encore envoyée.
    seq: Option<u64>,
    /// Panneau rendu actif dans son onglet.
    pane: Option<String>,
    /// Onglet rendu actif, et l'actif d'avant : un document relu dont l'actif a changé entre-temps
    /// (la CLI) garde le sien, juste après celui-ci dans `mru`.
    tab: Option<(String, Option<String>)>,
    /// Onglet montré par une fenêtre d'onglets : rejoué par `Doc::touch` (`mru`, non-lu), jamais
    /// `active`.
    touch: Option<String>,
}

/// Changement d'un onglet par l'app (titre, épingle, couleur, non-lu, clé `window`), gardé jusqu'à
/// l'accusé du démon : rejoué sur un document relu d'ici là (`conflict`, autre client), sinon perdu.
#[derive(Clone, PartialEq)]
enum TabEdit {
    Title(Option<String>),
    Pinned(bool),
    Color(Option<&'static str>),
    Unread,
    /// `set_window`, ou la clé de ⌘T d'une fenêtre d'onglets ; vers une fenêtre fermée entre-temps,
    /// pas rejouée.
    Window(Option<String>),
}

impl TabEdit {
    /// Titre, épingle et couleur de `tab`, tels qu'ils sont.
    fn of(tab: &Tab) -> [TabEdit; 3] {
        [
            TabEdit::Title(tab.title.clone()),
            TabEdit::Pinned(tab.pinned),
            TabEdit::Color(tab.color),
        ]
    }

    /// Posé sur l'onglet `id` de `doc` (absent : rien) ; vrai s'il change. `live` : fenêtres
    /// d'onglets vivantes.
    fn apply(&self, doc: &mut Doc, id: &str, live: &dyn Fn(&str) -> bool) -> bool {
        let Some(tab) = doc.tab(id) else {
            return false;
        };
        if TabEdit::of(tab).contains(self) {
            return false;
        }
        match self {
            TabEdit::Title(title) => doc.set_title(id, title.as_deref()),
            TabEdit::Pinned(pinned) => doc.set_pinned(id, *pinned),
            TabEdit::Color(color) => doc.set_color(id, *color),
            TabEdit::Unread => return doc.set_unread(id),
            TabEdit::Window(w) => {
                return w.as_deref().is_none_or(live) && doc.set_window(id, w.as_deref(), live);
            }
        }
        true
    }
}

/// Ce que le démon dit d'un terminal du document, qu'il ait une vue ou non (onglet caché, espace
/// quitté) : de quoi nommer son onglet.
#[derive(Clone, Default)]
pub(crate) struct Info {
    /// Titre (OSC) du programme, nettoyé.
    pub(crate) title: Option<String>,
    /// Dossier courant ; vide : inconnu.
    pub(crate) cwd: String,
}

pub(crate) enum DocEvent {
    /// Terminal créé et placé ; `focus` : son panneau prend le focus.
    Inserted { pane: String, focus: bool },
    /// Dernier panneau retiré (fermé, sorti, oublié) : le terminal flottant se cache.
    Emptied,
    /// L'espace tenu n'existe plus chez le démon (`unknown_workspace` à la création d'un terminal) :
    /// la coquille revient à la principale.
    SpaceGone,
    /// Document en lecture seule : au chargement (une fois par connexion), puis à chaque geste refusé.
    ReadOnly(ReadOnly),
}

impl EventEmitter<DocEvent> for SpaceDoc {}

pub(crate) struct SpaceDoc {
    /// Disposition tenue (`layout::MAIN`, `layout::FLOATING`, `ws:<id>`) : lue, écrite et suivie
    /// sous ce nom.
    pub(crate) name: SharedString,
    /// Dossier de l'espace (`ws:<id>`) : celui d'un terminal créé sans panneau actif ; vide pour la
    /// principale et le flottant.
    dir: String,
    /// Onglets ; en `Bare`, un seul, qui porte l'arbre. Sans onglet mais présent : la racine lue,
    /// clés inconnues gardées.
    pub(crate) doc: Option<Doc>,
    format: Format,
    read_only: Option<ReadOnly>,
    /// Lecture seule déjà annoncée sur cette connexion.
    warned: bool,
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
    /// Activation retenue, gardée jusqu'à l'accusé du démon (rejouée sur un document relu d'ici là).
    held: Option<Held>,
    /// Écriture différée de `held` (`ACTIVE_SAVE_DELAY`) ; toute écriture du document l'annule.
    held_timer: Option<Task<()>>,
    /// Scissions de l'app (terminal, placement, dernière écriture qui la porte) pas encore accusées :
    /// rejouées sur un document relu (`conflict`, autre client), sinon le panneau, sans onglet,
    /// serait adopté comme onglet caché.
    placed: Vec<(String, Placement, Option<u64>)>,
    /// Changements d'onglet de l'app (onglet, changement, dernière écriture qui le porte) pas encore
    /// accusés : rejoués comme `placed`.
    edits: Vec<(String, TabEdit, Option<u64>)>,
    /// Écritures envoyées à l'écrivain de cette connexion, et la dernière qu'il a réussie (son rang).
    sent: u64,
    acked: Arc<AtomicU64>,
    /// Onglet d'un champ qui a le focus (`set_active_local`), par portée : montré dans cette portée
    /// à la place de sa préférence, jamais écrit. Un par portée : la vue d'une fenêtre sans champ
    /// n'efface pas celui d'une autre.
    local: HashMap<Scope, String>,
    /// Fenêtres d'onglets vivantes de ce document (ouvertes, ou enregistrées et pas encore
    /// ouvertes) et l'onglet que chacune préfère montrer. Tenu par l'app seule (`Link` les attache) :
    /// recopié dans `WinRecord.active_tab` par la vue de la fenêtre, jamais écrit dans le document.
    pub(crate) windows: Windows,
    /// Caché (terminal flottant) : rien de relu ; le document, la connexion et l'écrivain restent.
    /// Un espace quitté n'est jamais caché : son document suit tout (spec J4 §5.5).
    parked: bool,
    /// Espace réaffiché (`reshow`) : le chargement suivant le traite comme un lancement (plus de
    /// terminal : un shell neuf), sans le cacher pendant ce chargement.
    relaunch: bool,
    /// Lancement retenu (espace quitté avant son premier chargement, ou chargé par une fenêtre
    /// d'onglets seule) : aucun chargement ne lance l'espace ni n'ouvre de terminal ; le prochain
    /// affichage (`unhide`, `reshow`) le fera.
    hold_launch: bool,
    /// Lu sans être montré (palette ⌘J, `Link::load_docs`) : aucun chargement n'y lance l'espace
    /// (aucun terminal ouvert, `launched` gardé pour le premier affichage) ni n'annonce sa lecture
    /// seule, faute de zone d'onglets pour la montrer. `Link::doc` le montre (`unhide`).
    quiet: bool,
    /// Terminaux demandés au démon, pas encore placés : un panneau arrive. Tant qu'il y en a, le
    /// lancement n'en demande pas un autre et l'arbre vidé n'annonce pas `Emptied`.
    pub(crate) creating: usize,
    /// Terminaux du démon au dernier chargement : les vues y lisent sortie, relance, dossier et shell
    /// attendu.
    pub(crate) list: Vec<v1::TerminalInfo>,
    /// Terminaux créés par ce client et placés depuis la dernière synchronisation de la vue (⌘T,
    /// scission) : leur vue ne relit pas leur sortie.
    pub(crate) fresh: HashSet<String>,
    /// Titre et dossier de chaque terminal du document, onglets cachés compris : relus à chaque
    /// chargement, suivis aux événements `TerminalTitle` / `TerminalCwd` que la liaison passe à tous
    /// les documents.
    pub(crate) infos: HashMap<String, Info>,
    /// Changements d'`infos` venus des événements, comptés ; et le rang du dernier changement de
    /// chaque terminal : un chargement dont la liste est plus ancienne ne l'écrase pas.
    info_clock: u64,
    touched: HashMap<String, u64>,
    /// Rang d'`info_clock` au départ du chargement que `apply` accorde (`load`).
    infos_since: Option<u64>,
    /// Chargements lancés ; le rang de celui dont la liste arrive à `apply` (`list_from`).
    loads: u64,
    list_from: Option<u64>,
    /// Terminaux placés par `insert`, avec le nombre de chargements lancés à ce moment : une liste
    /// demandée avant eux ne les a pas, ils n'en sont pas retirés (deux chargements croisés).
    born: Vec<(String, u64)>,
    pub(crate) loaded: Loaded,
    /// Titres de session des agents (J6b), par terminal : copiés d'`AgentStates` par la liaison.
    agent_titles: Arc<HashMap<String, String>>,
}

impl SpaceDoc {
    /// Disposition principale.
    #[cfg(test)]
    pub(crate) fn main() -> Self {
        Self::new(layout::MAIN.into(), String::new())
    }

    /// Terminal flottant : arbre nu toujours ; ses terminaux sont créés `background` (la principale
    /// ne les adopte pas) et il n'adopte aucun terminal. À n'ouvrir que si le démon annonce
    /// `CAP_LAYOUT_NAMED` : un ancien démon écrirait sa disposition sur la principale.
    #[cfg(all(test, unix))]
    pub(crate) fn floating() -> Self {
        Self::new(layout::FLOATING.into(), String::new())
    }

    /// Espace `name` (`ws:<id>` : terminaux créés dans cet espace, `background` pour qu'un client J2
    /// ne les adopte jamais, dans `dir` sans panneau actif).
    pub(crate) fn new(name: SharedString, dir: String) -> Self {
        Self {
            name,
            dir,
            doc: None,
            format: Format::Bare,
            read_only: None,
            warned: false,
            conn: None,
            written: Written::default(),
            version: Arc::default(),
            writer: None,
            launched: false,
            launch_focus: true,
            held: None,
            held_timer: None,
            placed: Vec::new(),
            edits: Vec::new(),
            sent: 0,
            acked: Arc::default(),
            local: HashMap::new(),
            windows: HashMap::new(),
            parked: false,
            relaunch: false,
            hold_launch: false,
            quiet: false,
            creating: 0,
            list: Vec::new(),
            fresh: HashSet::new(),
            infos: HashMap::new(),
            info_clock: 0,
            touched: HashMap::new(),
            infos_since: None,
            loads: 0,
            list_from: None,
            born: Vec::new(),
            loaded: Loaded::default(),
            agent_titles: Arc::default(),
        }
    }

    /// Titres de session des agents relus (`AgentStates::titles`) ; rendu s'ils ont changé.
    pub(crate) fn set_agent_titles(
        &mut self,
        titles: Arc<HashMap<String, String>>,
        cx: &mut Context<Self>,
    ) {
        if !Arc::ptr_eq(&self.agent_titles, &titles) {
            self.agent_titles = titles;
            cx.notify();
        }
    }

    /// `launch_focus` : son premier chargement prend le focus (oui par défaut).
    pub(crate) fn launch_focus(mut self, focus: bool) -> Self {
        self.launch_focus = focus;
        self
    }

    /// Lu sans être montré (`quiet`), jusqu'au premier `unhide`.
    pub(crate) fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    /// Lecture seule, et pourquoi.
    pub(crate) fn read_only(&self) -> Option<ReadOnly> {
        self.read_only
    }

    /// Forme écrite (v2, ou arbre nu : flottant, vieux démon).
    pub(crate) fn format(&self) -> Format {
        self.format
    }

    /// Forme imposée (tests sans démon : la barre se montre en v2).
    #[cfg(test)]
    pub(crate) fn set_format(&mut self, format: Format) {
        self.format = format;
    }

    /// Onglet montré par la portée `scope` (`shown_in`).
    pub(crate) fn shown(&self, scope: &Scope) -> Option<&Tab> {
        shown_in(self.doc.as_ref()?, scope, &self.windows, &self.local)
    }

    /// Arbre de l'onglet montré par `scope`.
    pub(crate) fn tree(&self, scope: &Scope) -> Option<&Node> {
        self.shown(scope).map(|t| &t.tree)
    }

    /// Fenêtres d'onglets vivantes, pour les méthodes de `Doc`.
    fn live(&self) -> HashSet<String> {
        self.windows.keys().cloned().collect()
    }

    /// Portée de l'onglet `tab` : sa fenêtre d'onglets si elle est vivante, sinon la complète.
    pub(crate) fn scope_of(&self, tab: &str) -> Scope {
        let live = |w: &str| self.windows.contains_key(w);
        self.doc
            .as_ref()
            .and_then(|d| d.tab(tab))
            .and_then(|t| t.scope(&live))
            .map_or(Scope::Full, |w| Scope::Window(w.to_owned()))
    }

    /// Onglets de la portée `scope`, dans l'ordre de la barre.
    pub(crate) fn tabs_in(&self, scope: &Scope) -> Vec<&Tab> {
        let live = |w: &str| self.windows.contains_key(w);
        self.doc
            .as_ref()
            .map(|d| d.tabs_in(scope.window(), &live))
            .unwrap_or_default()
    }

    /// Fenêtre d'onglets `id` vivante, qui préfère montrer `active` (restaurée, ouverte). Rien
    /// d'écrit : les vues se réaccordent.
    pub(crate) fn attach_window(
        &mut self,
        id: String,
        active: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.windows.insert(id, active);
        cx.notify();
    }

    /// Fenêtre d'onglets `id` fermée : ses onglets reviennent dans la complète (leur clé désigne une
    /// fenêtre disparue). Rien d'écrit.
    pub(crate) fn detach_window(&mut self, id: &str, cx: &mut Context<Self>) {
        self.windows.remove(id);
        self.local.remove(&Scope::Window(id.to_owned()));
        cx.notify();
    }

    /// Onglet `tab` montré dans sa fenêtre d'onglets (sa préférence), s'il en a une.
    fn prefer(&mut self, tab: &str) {
        if let Scope::Window(w) = self.scope_of(tab) {
            self.windows.insert(w, Some(tab.to_owned()));
        }
    }

    /// Clé `window` de l'onglet `tab` posée (`Some`) ou retirée : une écriture. Vers une fenêtre,
    /// l'onglet y devient la préférence, en tête de `mru` dans la même écriture (montré ensuite,
    /// aucune retenue de plus) ; vers la complète, il en devient l'actif. Lecture seule : refusé,
    /// avec son toast. Vrai si la clé a changé.
    pub(crate) fn set_window(
        &mut self,
        tab: &str,
        window: Option<&str>,
        cx: &mut Context<Self>,
    ) -> bool {
        let live = self.live();
        let live = |w: &str| live.contains(w);
        let sent = self.sent;
        let moved = self.update(cx, |d| {
            let moved = d.set_window(tab, window, &live);
            if moved && window.is_some() {
                d.touch(tab);
            }
            moved
        });
        if !moved {
            return false;
        }
        // Gardée jusqu'à l'accusé de cette écriture (déjà partie : son rang), rejouée sur un
        // `conflict` d'ici là.
        self.pend(tab.to_owned(), TabEdit::Window(window.map(str::to_owned)));
        if let Some(edit) = self.edits.last_mut().filter(|_| self.sent > sent) {
            edit.2 = Some(self.sent);
        }
        if let Some(w) = window {
            self.windows.insert(w.to_owned(), Some(tab.to_owned()));
        }
        true
    }

    /// Caché : rien n'est relu ; réaffiché comme au lancement (disposition vide, ou ne gardant que des
    /// terminaux sortis avec 0 → un terminal neuf).
    pub(crate) fn park(&mut self) {
        self.parked = true;
        self.launched = false;
    }

    /// Réaffiché : terminaux et disposition relus ; disposition vide : un terminal neuf.
    pub(crate) fn unpark(&mut self, cx: &mut Context<Self>) -> Task<()> {
        self.unhide(true);
        self.load(None, true, cx)
    }

    /// Réaffiché sans relire (la liaison s'en charge) : relu comme au lancement s'il était caché, son
    /// premier panneau focalisé selon `focus` (celui de cet affichage, pas du premier).
    pub(crate) fn unhide(&mut self, focus: bool) {
        self.parked = false;
        self.quiet = false;
        self.hold_launch = false;
        self.launch_focus = focus;
    }

    /// Espace réaffiché : comme au lancement, un terminal neuf s'il n'en a plus (J2 §2), au chargement
    /// suivant.
    pub(crate) fn reshow(&mut self) {
        self.relaunch = true;
        self.hold_launch = false;
    }

    /// Espace quitté, ou montré par une fenêtre d'onglets seule : pas encore lancé (ou relancé,
    /// `reshow`), aucun terminal ne s'y ouvre avant son affichage suivant (`unhide`, `reshow`).
    pub(crate) fn hold_launch(&mut self) {
        self.hold_launch = !self.launched || self.relaunch;
    }

    /// Connexion (re)faite : format choisi, disposition et terminaux relus. `focus` : le panneau actif
    /// prend le focus une fois chargé. La tâche rendue finit une fois tout accordé.
    pub(crate) fn connected(
        &mut self,
        conn: Arc<Connection>,
        focus: bool,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        self.disconnected(cx);
        self.format =
            if self.name != layout::FLOATING && conn.supports(nyris_protocol::CAP_LAYOUT_TABS) {
                Format::V2
            } else {
                Format::Bare
            };
        self.warned = false;
        let (tx, mut rx) = unbounded_channel::<String>();
        let (reload_tx, mut reload_rx) = unbounded_channel::<()>();
        let writer = conn.clone();
        // File et version neuves : l'écrivain d'avant, arrêté, n'y touche plus.
        self.written = Written::default();
        self.version = Arc::default();
        // Rangs propres à l'écrivain : les intentions en attente partiront avec sa première écriture.
        self.sent = 0;
        self.acked = Arc::default();
        for placed in &mut self.placed {
            placed.2 = None;
        }
        for edit in &mut self.edits {
            edit.2 = None;
        }
        if let Some(held) = &mut self.held {
            held.seq = None;
        }
        let (written, version, acked) = (
            self.written.clone(),
            self.version.clone(),
            self.acked.clone(),
        );
        let name = self.name.clone();
        let task = Tokio::spawn(cx, async move {
            let mut seq = 0;
            while let Some(json) = rx.recv().await {
                seq += 1;
                // Lue à l'envoi : la suivante de deux écritures rapides se fonde sur la première.
                let expected = version.load(Ordering::SeqCst);
                match writer.layout_set_in(&name, &json, Some(expected)).await {
                    Ok(written_version) => {
                        version.fetch_max(written_version, Ordering::SeqCst);
                        acked.fetch_max(seq, Ordering::SeqCst);
                        settle(&written, &json, true);
                    }
                    Err(ClientError::Daemon(e)) if e.code == "conflict" => {
                        tracing::debug!("disposition refusée (version {expected}) : relue");
                        // Écrite ailleurs entre-temps : nos écritures en file se fondent sur un arbre
                        // périmé, jetées (sous le verrou de `save` : aucune n'est inscrite sans être
                        // vidée) ; la disposition est relue, accordée, puis réécrite.
                        let mut queue = lock(&written);
                        while rx.try_recv().is_ok() {
                            seq += 1;
                        }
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

    /// Disposition illisible remplacée par celle des terminaux vivants de l'espace (v2 : un onglet
    /// par terminal), écrite sur la version lue : une écriture venue d'ailleurs entre-temps la fait
    /// refuser. Aucun terminal tué. Seulement en `ReadOnly::Unreadable` ; réussie : lecture seule
    /// levée, document relu (la tâche finit après lui). `Err` : le texte du toast.
    pub(crate) fn reset(&mut self, cx: &mut Context<Self>) -> Task<Result<(), String>> {
        let refused = match self.read_only {
            Some(ReadOnly::Unreadable) => None,
            None => Some("La disposition de cet espace est lisible : rien à réinitialiser"),
            // Le démon refuserait d'écraser un document plus récent.
            Some(ReadOnly::TooNew) => {
                Some("Disposition d'une version plus récente : mettez Nyris à jour")
            }
            Some(ReadOnly::OldDaemon) => Some("Démon trop ancien : redémarrez le démon"),
        };
        if let Some(refused) = refused {
            return Task::ready(Err(refused.to_owned()));
        }
        let Some(conn) = self.conn.clone() else {
            return Task::ready(Err(
                "Démon déconnecté : la disposition n'a pas été réinitialisée".to_owned(),
            ));
        };
        let (name, format) = (self.name.clone(), self.format);
        let version = self.version.load(Ordering::SeqCst);
        let write = Tokio::spawn(cx, async move {
            let list = conn.terminal_list().await?;
            let terminals: Vec<_> = layout::terminals_for(&name, &list).cloned().collect();
            let doc = match format {
                Format::V2 => tabs::reconcile_doc(None, &terminals).0,
                // `reconcile` n'adopte jamais les terminaux du flottant (`background`, sans espace) :
                // un panneau par terminal vivant, posé ici, sinon ils deviendraient inatteignables.
                Format::Bare if name == layout::FLOATING => bare(
                    terminals
                        .iter()
                        .filter(|t| !t.exited)
                        .fold(None, |tree, t| Some(layout::add_pane(tree, &t.terminal_id))),
                ),
                Format::Bare => bare(layout::reconcile(None, &terminals).0),
            };
            conn.layout_set_in(&name, &doc_json(format, &doc), Some(version))
                .await
        });
        cx.spawn(async move |this, cx| {
            let written = match write.await {
                Ok(Ok(written)) => written,
                Ok(Err(ClientError::Daemon(e))) if e.code == "conflict" => {
                    return Err("La disposition a changé : réessayez".to_owned());
                }
                Ok(Err(e)) => return Err(e.to_string()),
                Err(e) => return Err(e.to_string()),
            };
            let load = this
                .update(cx, |doc, cx| {
                    doc.version.fetch_max(written, Ordering::SeqCst);
                    doc.read_only = None;
                    doc.warned = false;
                    // Relu comme au lancement : plus aucun terminal vivant, un shell neuf.
                    doc.relaunch = true;
                    doc.load(None, false, cx)
                })
                .map_err(|e| e.to_string())?;
            load.await;
            Ok(())
        })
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
                // Sorti proprement, dans n'importe quel onglet : le démon l'oublie, puis le panneau se
                // ferme. Caché : relu au réaffichage.
                let known = !self.parked && self.tab_of(&exit.terminal_id).is_some();
                known.then(|| self.forget_exited(exit.terminal_id.clone(), cx))
            }
            Kind::TerminalBell(bell) => {
                // Onglet caché : non lu, écrit seulement en passant de faux à vrai. Montré par une
                // portée (la complète, une fenêtre d'onglets) : rien.
                let tab = self.tab_of(&bell.terminal_id)?;
                if shown_anywhere(self.doc.as_ref()?, &tab, &self.windows, &self.local) {
                    return None;
                }
                if self.doc.as_mut()?.set_unread(&tab) {
                    self.pend(tab, TabEdit::Unread);
                    self.save();
                    cx.notify();
                }
                None
            }
            // Caché compris : la barre le nomme au réaffichage, le dialogue de fermeture dès maintenant.
            Kind::TerminalTitle(t) => {
                let title = t.title.as_deref().map(sanitize_title);
                self.set_info(&t.terminal_id, |i| &mut i.title, title, cx);
                None
            }
            Kind::TerminalCwd(c) => {
                self.set_info(&c.terminal_id, |i| &mut i.cwd, c.cwd.clone(), cx);
                None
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
                    // Notre écho, ou notre document : sa version est la nôtre, même avant la réponse
                    // de l'écrivain.
                    self.version.fetch_max(changed.version, Ordering::SeqCst);
                    return None;
                }
                // Venue d'ailleurs : sa version n'est adoptée qu'avec le document, par `load` juste
                // avant `apply` ; d'ici là, une écriture de l'app se fonde sur l'ancienne et est
                // refusée au lieu d'écraser ce document.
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

    /// Champ `field` de l'`Info` du terminal `id` posé à `value`, s'il est de ce document (chaque
    /// document reçoit les événements de tous les terminaux) ; les vues ne sont prévenues que s'il
    /// change.
    fn set_info<T: PartialEq>(
        &mut self,
        id: &str,
        field: impl FnOnce(&mut Info) -> &mut T,
        value: T,
        cx: &mut Context<Self>,
    ) {
        if !self.infos.contains_key(id) && self.tab_of(id).is_none() {
            return;
        }
        let slot = field(self.infos.entry(id.to_owned()).or_default());
        if *slot != value {
            *slot = value;
            self.info_clock += 1;
            self.touched.insert(id.to_owned(), self.info_clock);
            cx.notify();
        }
    }

    /// Titre du panneau `id` : choisi, sinon celui de son programme ; `None` sans l'un ni l'autre.
    pub(crate) fn pane_name(&self, id: &str) -> Option<String> {
        self.doc
            .as_ref()
            .and_then(|d| d.tab(d.tab_of(id)?))
            .and_then(|t| t.tree.pane_title(id))
            .or_else(|| self.infos.get(id)?.title.clone())
            .filter(|t| !t.is_empty())
    }

    /// Titre montré de chaque onglet, dans l'ordre de la barre (`tab_title::titles`).
    pub(crate) fn tab_titles(&self) -> Vec<String> {
        let Some(doc) = &self.doc else {
            return Vec::new();
        };
        let panes: Vec<Option<String>> = doc
            .tabs
            .iter()
            .map(|t| t.tree.pane_title(t.tree.active()?))
            .collect();
        let inputs: Vec<TitleInput> = doc
            .tabs
            .iter()
            .zip(&panes)
            .map(|(t, pane)| TitleInput {
                title: t.title.as_deref(),
                label: t.label.as_deref(),
                view: t.tree.active_leaf().and_then(|l| t.tree.view_kind(l)),
                view_title: t.tree.active_leaf().and_then(|l| {
                    crate::view_slot::view_title(t.tree.view_kind(l)?, t.tree.view_extra(l)?)
                }),
                pane: pane.as_deref(),
                agent: t
                    .tree
                    .active()
                    .and_then(|p| self.agent_titles.get(p))
                    .map(String::as_str),
                osc: t
                    .tree
                    .active()
                    .and_then(|p| self.infos.get(p)?.title.as_deref()),
                cwd: t
                    .tree
                    .active()
                    .and_then(|p| self.infos.get(p))
                    .map(|i| i.cwd.as_str()),
            })
            .collect();
        titles(&inputs)
    }

    /// Onglet du panneau `terminal`.
    pub(crate) fn tab_of(&self, terminal: &str) -> Option<String> {
        Some(self.doc.as_ref()?.tab_of(terminal)?.to_owned())
    }

    /// `f` sur le document ; écrit s'il rend vrai. Lecture seule : refusé, annoncé.
    pub(crate) fn update(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Doc) -> bool,
    ) -> bool {
        if self.refused(cx) {
            return false;
        }
        let Some(doc) = &mut self.doc else {
            return false;
        };
        let before: Vec<(String, [TabEdit; 3])> = doc
            .tabs
            .iter()
            .map(|t| (t.id.clone(), TabEdit::of(t)))
            .collect();
        if !f(doc) {
            return false;
        }
        // Titre, épingle, couleur changés : gardés jusqu'à l'accusé de cette écriture.
        let changed: Vec<(String, TabEdit)> = doc
            .tabs
            .iter()
            .filter_map(|t| Some((t, &before.iter().find(|(id, _)| *id == t.id)?.1)))
            .flat_map(|(t, was)| {
                TabEdit::of(t)
                    .into_iter()
                    .filter(|e| !was.contains(e))
                    .map(|e| (t.id.clone(), e))
            })
            .collect();
        for (tab, edit) in changed {
            self.pend(tab, edit);
        }
        self.save();
        cx.notify();
        true
    }

    /// `edit` de l'onglet `tab`, fait et pas encore écrit : remplace un changement de même sorte.
    /// Lecture seule : jamais écrit, rien à garder.
    fn pend(&mut self, tab: String, edit: TabEdit) {
        if self.read_only.is_some() {
            return;
        }
        let kind = std::mem::discriminant(&edit);
        self.edits
            .retain(|(t, e, _)| *t != tab || std::mem::discriminant(e) != kind);
        self.edits.push((tab, edit, None));
    }

    /// `f` sur l'arbre de l'onglet montré par `scope` ; écrit s'il rend vrai.
    pub(crate) fn update_shown(
        &mut self,
        scope: &Scope,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Node) -> bool,
    ) -> bool {
        let Some(tab) = self.shown(scope).map(|t| t.id.clone()) else {
            return false;
        };
        self.update(cx, |doc| doc.tab_mut(&tab).is_some_and(|t| f(&mut t.tree)))
    }

    /// Lecture seule posée telle quelle (tests).
    #[cfg(test)]
    pub(crate) fn set_read_only(&mut self, read_only: Option<ReadOnly>) {
        self.read_only = read_only;
    }

    /// Arbre posé tel quel, en un onglet (tests).
    #[cfg(test)]
    pub(crate) fn set_tree(&mut self, tree: Option<Node>) {
        self.doc = bare(tree);
    }

    /// Hors ligne : rien ne s'écrirait et la reconnexion déferait le geste ; il n'est pas fait, le
    /// toast hors ligne le dit (gestes de disposition, comme `close_pane` et `new_tab`).
    pub(crate) fn offline(&self, cx: &mut App) -> bool {
        let offline = self.conn.is_none();
        if offline {
            crate::terminal::view::offline_hint(cx);
        }
        offline
    }

    /// Lecture seule : le geste est refusé et l'annonce revient.
    pub(crate) fn refused(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(kind) = self.read_only else {
            return false;
        };
        cx.emit(DocEvent::ReadOnly(kind));
        true
    }

    /// Onglet `tab` rendu actif (non lu effacé) ; écrit après `ACTIVE_SAVE_DELAY` sans autre
    /// changement, rejoué sur un document relu d'ici là. Dans une fenêtre d'onglets : il y devient
    /// la préférence, `mru` seul change (`Doc::touch`), jamais l'actif de la complète.
    pub(crate) fn activate(&mut self, tab: &str, cx: &mut Context<Self>) {
        if let Scope::Window(w) = self.scope_of(tab) {
            return self.touch(w, tab, cx);
        }
        let Some(doc) = &mut self.doc else {
            return;
        };
        let before = doc.active.clone();
        if before.as_deref() == Some(tab) || !doc.activate(tab) {
            return;
        }
        self.local.remove(&Scope::Full);
        // Lu : son non-lu en attente n'est plus rejoué.
        self.edits
            .retain(|(t, e, _)| t != tab || *e != TabEdit::Unread);
        let held = self.held_tab(tab.to_owned(), before);
        self.hold(held, cx);
    }

    /// `activate` dans la fenêtre d'onglets `w` : préférence de la fenêtre, `mru` et non-lu, retenus
    /// comme une activation (`Held.touch`).
    fn touch(&mut self, w: String, tab: &str, cx: &mut Context<Self>) {
        let Some(doc) = &mut self.doc else {
            return;
        };
        let scope = Scope::Window(w.clone());
        let same = self.windows.get(&w).and_then(Option::as_deref) == Some(tab)
            && doc.mru.last().map(String::as_str) == Some(tab);
        self.local.remove(&scope);
        self.windows.insert(w, Some(tab.to_owned()));
        if same || !doc.touch(tab) {
            cx.notify();
            return;
        }
        self.edits
            .retain(|(t, e, _)| t != tab || *e != TabEdit::Unread);
        self.prune();
        let held = self.held.take().unwrap_or_default();
        self.hold(
            Held {
                touch: Some(tab.to_owned()),
                ..held
            },
            cx,
        );
    }

    /// Activation retenue de l'onglet `tab`, `before` étant l'actif d'avant ce geste. Une activation
    /// déjà retenue garde son `before` : c'est l'actif que le démon connaît, celui qu'un document
    /// relu montre encore sans être pour autant un changement venu d'ailleurs.
    fn held_tab(&mut self, tab: String, before: Option<String>) -> Held {
        // Accusée, l'activation retenue n'a plus de `before` à transmettre : le démon a la sienne.
        self.prune();
        let held = self.held.take().unwrap_or_default();
        let before = held.tab.clone().map_or(before, |(_, b)| b);
        Held {
            tab: Some((tab, before)),
            ..held
        }
    }

    /// Panneau `id` rendu actif à la souris (son onglet aussi) : écrit après `ACTIVE_SAVE_DELAY` sans
    /// autre changement ; le zoom d'un autre panneau tombe avec.
    pub(crate) fn activate_pane(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(tab) = self.tab_of(id) else {
            return;
        };
        // Comparé au montré de sa portée, champ retiré : un clic dans une fenêtre d'onglets ne
        // bascule jamais la complète ; panneau d'un onglet tenu par un champ : l'onglet redevient
        // la préférence de sa portée.
        let scope = self.scope_of(&tab);
        self.local.remove(&scope);
        if self.shown(&scope).map(|t| t.id.as_str()) != Some(&tab) {
            self.activate(&tab, cx);
        }
        let Some(t) = self.doc.as_mut().and_then(|d| d.tab_mut(&tab)) else {
            return;
        };
        if t.tree.active_leaf() == Some(id) || !t.tree.set_active(id) {
            return;
        }
        unzoom(t, id);
        let held = self.held.take().unwrap_or_default();
        self.hold(
            Held {
                pane: Some(id.to_owned()),
                ..held
            },
            cx,
        );
    }

    /// Activation `held` retenue : écrite après `ACTIVE_SAVE_DELAY`. Lecture seule : locale.
    fn hold(&mut self, held: Held, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ACTIVE_SAVE_DELAY).await;
            this.update(cx, |doc, _| doc.save()).ok();
        });
        self.held = Some(Held { seq: None, ..held });
        self.held_timer = Some(task);
        cx.notify();
    }

    /// Panneau `pane` de l'onglet `tab`, où un champ a le focus (recherche, renommage, menu) : montré
    /// et actif ici, jamais écrit pour lui-même ; sinon ⌘W, la recherche et le titre viseraient un
    /// autre panneau que celui du champ, et le focus serait pris au champ (règle J2c1).
    pub(crate) fn set_active_local(&mut self, scope: &Scope, tab: &str, pane: &str) {
        let Some(shown) = self.doc.as_mut().and_then(|d| d.tab_mut(tab)) else {
            return;
        };
        shown.tree.set_active(pane);
        self.local.remove(scope);
        if self.shown(scope).is_some_and(|t| t.id != tab) {
            self.local.insert(scope.clone(), tab.to_owned());
        }
    }

    /// Panneau `id` de l'onglet montré rendu actif au clavier (⌘] / ⌘[), écrit aussitôt ; le zoom
    /// d'un autre panneau tombe dans la même écriture. Lecture seule : local, sans toast, comme à la
    /// souris.
    pub(crate) fn set_active_pane(&mut self, scope: &Scope, id: &str, cx: &mut Context<Self>) {
        let Some(tab) = self.shown(scope).map(|t| t.id.clone()) else {
            return;
        };
        let Some(t) = self.doc.as_mut().and_then(|d| d.tab_mut(&tab)) else {
            return;
        };
        if t.tree.active_leaf() == Some(id) || !t.tree.set_active(id) {
            return;
        }
        unzoom(t, id);
        self.save();
        cx.notify();
    }

    /// Plus de champ focalisé dans `scope` : sa préférence est de nouveau montrée.
    pub(crate) fn clear_local(&mut self, scope: &Scope) {
        self.local.remove(scope);
    }

    /// Après le panneau actif de l'onglet montré par `scope`, le long de `axis` ; sans panneau, un
    /// onglet neuf de cette portée.
    pub(crate) fn after_active(&self, scope: &Scope, axis: Axis) -> Placement {
        match (
            self.shown(scope),
            self.tree(scope).and_then(Node::active_leaf),
        ) {
            (Some(tab), Some(target)) => Placement::Split {
                tab: tab.id.clone(),
                target: target.to_owned(),
                axis,
                window: scope.window().map(str::to_owned),
            },
            _ => Placement::Tab {
                window: scope.window().map(str::to_owned),
            },
        }
    }

    /// Nouveau terminal placé selon `placement`, dans `cwd` (vide : le dossier de l'espace, sinon
    /// celui que choisit le démon, le dossier personnel pour la principale), à la taille `size`.
    /// `focus` : le panneau neuf prend le focus. Refusé en lecture seule (aucun terminal créé : il
    /// serait adopté plus tard sans que l'utilisateur le voie) et au-delà des bornes.
    pub(crate) fn create(
        &mut self,
        placement: Placement,
        focus: bool,
        cwd: Option<String>,
        size: (u16, u16),
        cx: &mut Context<Self>,
    ) {
        self.create_running(Vec::new(), placement, focus, cwd, size, cx)
    }

    /// `create`, le terminal lançant `argv` au lieu du shell (`gh auth login`, J5d).
    pub(crate) fn create_running(
        &mut self,
        argv: Vec<String>,
        placement: Placement,
        focus: bool,
        cwd: Option<String>,
        size: (u16, u16),
        cx: &mut Context<Self>,
    ) {
        self.create_with(argv, None, placement, focus, cwd, size, cx)
    }

    /// `create`, le démon écrivant dans le shell la commande de l'agent `launch` (J6b,
    /// `TerminalCreate.agent`) ; refusé : un toast « Agent non lancé ».
    pub(crate) fn create_agent(
        &mut self,
        launch: v1::AgentLaunch,
        placement: Placement,
        focus: bool,
        cwd: Option<String>,
        size: (u16, u16),
        cx: &mut Context<Self>,
    ) {
        self.create_with(Vec::new(), Some(launch), placement, focus, cwd, size, cx)
    }

    #[allow(clippy::too_many_arguments)]
    fn create_with(
        &mut self,
        argv: Vec<String>,
        agent: Option<v1::AgentLaunch>,
        placement: Placement,
        focus: bool,
        cwd: Option<String>,
        (cols, rows): (u16, u16),
        cx: &mut Context<Self>,
    ) {
        if self.refused(cx) {
            return;
        }
        let Some(conn) = self.conn.clone() else {
            return;
        };
        let full = match (&placement, &self.doc) {
            (Placement::Tab { .. }, Some(doc)) => {
                (self.format == Format::V2 && !doc.can_add_tab()).then_some(TABS_FULL)
            }
            (Placement::Split { tab, .. }, Some(doc)) => doc
                .tab(tab)
                .is_some_and(|t| !t.can_split())
                .then_some(PANES_FULL),
            _ => None,
        };
        if let Some(full) = full {
            full_toast(full, cx);
            return;
        }
        let cwd = cwd
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| self.dir.clone());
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
        // Son dossier, jusqu'au prochain chargement : le démon n'annonce que ses changements.
        let asked = cwd.clone();
        let lister = conn.clone();
        let is_agent = agent.is_some();
        let asked_agent = agent.as_ref().map(|a| a.agent.clone()).unwrap_or_default();
        let create = Tokio::spawn(cx, async move {
            conn.terminal_create(v1::TerminalCreate {
                cwd,
                argv,
                cols: cols.into(),
                rows: rows.into(),
                background,
                workspace_id,
                agent,
                ..Default::default()
            })
            .await
        });
        cx.spawn(async move |this, cx| {
            let (error, gone) = match create.await {
                Ok(Ok(id)) => {
                    this.update(cx, |doc, cx| {
                        doc.creating -= 1;
                        if !asked.is_empty() {
                            doc.infos
                                .entry(id.clone())
                                .or_default()
                                .cwd
                                .clone_from(&asked);
                        }
                        doc.insert(id.clone(), placement, focus, cx)
                    })
                    .ok();
                    // Sans dossier demandé, le démon prend le sien (`$HOME`) sans l'annoncer : relu
                    // une fois, posé après `insert` (avant, `set_info` l'ignorerait). Échec : rien,
                    // le prochain chargement le donne.
                    if asked.is_empty() {
                        let list = cx.update(|cx| {
                            Tokio::spawn(cx, async move { lister.terminal_list().await })
                        });
                        let found = match list.await {
                            Ok(Ok(list)) => list.into_iter().find(|t| t.terminal_id == id),
                            _ => None,
                        };
                        if let Some(info) = found.filter(|t| !t.cwd.is_empty()) {
                            this.update(cx, |doc, cx| {
                                doc.set_info(&id, |i| &mut i.cwd, info.cwd, cx);
                            })
                            .ok();
                        }
                    }
                    return;
                }
                Ok(Err(e)) => {
                    let gone =
                        matches!(&e, ClientError::Daemon(e) if e.code == "unknown_workspace");
                    let text = match is_agent {
                        true => crate::agents::launch_error_text(&e, &asked_agent),
                        false => e.to_string(),
                    };
                    (text, gone)
                }
                Err(e) => (e.to_string(), false),
            };
            tracing::error!("nouveau terminal : {error}");
            this.update(cx, |doc, cx| {
                doc.creating -= 1;
                // Plus rien à attendre et plus aucun panneau (dans tout le document) : vide.
                let none = doc.doc.as_ref().is_none_or(|d| d.tabs.is_empty());
                if none && doc.creating == 0 {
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
            let title = match is_agent {
                true => "Agent non lancé",
                false => "Terminal non créé",
            };
            cx.update(|cx| show_toast(Notification::error(error).title(title), cx));
        })
        .detach();
    }

    /// Tue le terminal `id` et retire son panneau, une écriture ; actif, il passe la main au voisin
    /// du bord libéré (`Node::close_successor`). Lecture seule : refusé.
    pub(crate) fn close_pane(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.refused(cx) {
            return;
        }
        self.kill(id, cx);
        self.remove_leaf(id, true, cx);
    }

    /// « Fermer » d'une vue (bouton, ⌘W) : sa feuille retirée, une écriture, comme `close_pane` ;
    /// aucun terminal en jeu. Lecture seule : refusé.
    pub(crate) fn close_view(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.refused(cx) || self.offline(cx) {
            return;
        }
        self.remove_leaf(id, true, cx);
    }

    /// Zoom du panneau actif de l'onglet montré posé ou retiré (`Doc::toggle_zoom`) : une écriture.
    /// Refusé : lecture seule (son toast). Rien dans un arbre nu (flottant, vieux démon) : `zoomed`
    /// ne s'y écrit pas.
    pub(crate) fn toggle_zoom(&mut self, scope: &Scope, cx: &mut Context<Self>) -> bool {
        if self.refused(cx) || self.format != Format::V2 || self.offline(cx) {
            return false;
        }
        let Some((tab, leaf)) = self
            .shown(scope)
            .and_then(|t| Some((t.id.clone(), t.tree.active_leaf()?.to_owned())))
        else {
            return false;
        };
        self.update(cx, |d| d.toggle_zoom(&tab, &leaf))
    }

    /// Tailles de toutes les scissions de l'onglet montré retirées (`Node::equalize`) : une écriture
    /// s'il en avait. Lecture seule : refusé.
    pub(crate) fn equalize(&mut self, scope: &Scope, cx: &mut Context<Self>) -> bool {
        if self.refused(cx) || self.offline(cx) {
            return false;
        }
        self.update_shown(scope, cx, Node::equalize)
    }

    /// Ferme les onglets `tabs` : leurs terminaux tués, une écriture. Lecture seule : refusé.
    pub(crate) fn close_tabs(&mut self, tabs: &[String], cx: &mut Context<Self>) {
        if self.refused(cx) {
            return;
        }
        let Some(doc) = &mut self.doc else {
            return;
        };
        let removed: Vec<Tab> = tabs.iter().filter_map(|tab| doc.remove_tab(tab)).collect();
        if removed.is_empty() {
            return;
        }
        // Terminaux seuls : les vues n'ont rien à tuer.
        let killed: Vec<String> = removed
            .iter()
            .flat_map(|t| t.tree.panes())
            .map(str::to_owned)
            .collect();
        let emptied = doc.tabs.is_empty();
        self.placed.retain(|(p, ..)| !killed.contains(p));
        self.born.retain(|(p, _)| !killed.contains(p));
        self.local.retain(|_, t| !tabs.contains(t));
        for id in &killed {
            self.kill(id, cx);
        }
        self.save();
        cx.notify();
        if emptied && self.creating == 0 {
            cx.emit(DocEvent::Emptied);
        }
    }

    /// Onglet `from` fondu à côté de la feuille `target` de `into` (`Doc::merge_tab`) : une écriture.
    /// Refusé : lecture seule (son toast), plus de `MAX_PANES` feuilles (« 64 panneaux au plus »).
    pub(crate) fn merge_tab(
        &mut self,
        from: &str,
        into: &str,
        target: &str,
        side: tabs::Side,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.refused(cx) || self.offline(cx) {
            return false;
        }
        if self.doc.as_ref().is_some_and(|d| !d.can_merge(from, into)) {
            full_toast(PANES_FULL, cx);
            return false;
        }
        let live = self.live();
        let live = |w: &str| live.contains(w);
        if !self.update(cx, |d| d.merge_tab(from, into, target, side, &live)) {
            return false;
        }
        self.prefer(into);
        true
    }

    /// Feuille `leaf` déplacée au côté `side` de la feuille `target` de `into` (`Doc::move_leaf`) :
    /// une écriture. Refusé : lecture seule (son toast), `into` plein (« 64 panneaux au plus »).
    pub(crate) fn move_leaf(
        &mut self,
        leaf: &str,
        into: &str,
        target: &str,
        side: tabs::Side,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.refused(cx) || self.offline(cx) {
            return false;
        }
        if let Some(d) = &self.doc
            && d.tab_of(leaf) != Some(into)
            && d.tab(into).is_some_and(|t| !t.can_split())
        {
            full_toast(PANES_FULL, cx);
            return false;
        }
        let live = self.live();
        let live = |w: &str| live.contains(w);
        if !self.update(cx, |d| d.move_leaf(leaf, into, target, side, &live)) {
            return false;
        }
        self.prefer(into);
        true
    }

    /// Feuille `leaf` sortie dans un onglet neuf, actif, à la place `at` (`Doc::leaf_to_tab`) : une
    /// écriture ; rien si elle est seule. Refusé : lecture seule, barre pleine (« 200 onglets au
    /// plus »).
    pub(crate) fn leaf_to_tab(
        &mut self,
        leaf: &str,
        at: Option<usize>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.refused(cx) || self.offline(cx) {
            return false;
        }
        // Seule dans son onglet, ou d'un autre document : rien à sortir, pas de toast.
        let Some(d) = &self.doc else {
            return false;
        };
        if d.tab_of(leaf)
            .and_then(|t| d.tab(t))
            .is_none_or(|t| t.tree.leaf_ids().len() < 2)
        {
            return false;
        }
        if !d.can_add_tab() {
            full_toast(TABS_FULL, cx);
            return false;
        }
        let live = self.live();
        let live = |w: &str| live.contains(w);
        let mut made = None;
        if !self.update(cx, |d| {
            made = d.leaf_to_tab(leaf, at, &live);
            made.is_some()
        }) {
            return false;
        }
        if let Some(tab) = made {
            self.prefer(&tab);
        }
        true
    }

    /// Onglet `tab` déplacé à la place `to`, dans sa partition (épinglés ou non) ; écrit s'il a bougé.
    /// Lecture seule : refusé, avec le toast.
    pub(crate) fn move_tab(&mut self, tab: &str, to: usize, cx: &mut Context<Self>) {
        if self.refused(cx) || self.offline(cx) {
            return;
        }
        let Some(doc) = &mut self.doc else {
            return;
        };
        let before: Vec<String> = doc.tabs.iter().map(|t| t.id.clone()).collect();
        doc.move_tab(tab, to);
        if doc.tabs.iter().map(|t| &t.id).ne(before.iter()) {
            self.save();
            cx.notify();
        }
    }

    /// Relit les terminaux, et la disposition sauf si `layout` est donnée, puis accorde le document.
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
        let since = self.info_clock;
        self.loads += 1;
        let from = self.loads;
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
                    // dépassé) : son document n'est pas repris ; le nôtre est accordé à la liste.
                    let json = if layout.version < doc.version.load(Ordering::SeqCst) {
                        doc.json()
                    } else {
                        doc.version.fetch_max(layout.version, Ordering::SeqCst);
                        layout.tree_json
                    };
                    doc.infos_since = Some(since);
                    doc.list_from = Some(from);
                    doc.apply(&json, &list, focus, cx)
                })
                .ok();
            }
            Ok(Err(e)) => {
                tracing::warn!("terminaux et disposition non relus : {e}");
                this.update(cx, |doc, cx| doc.load_failed(cx)).ok();
            }
            Err(e) => {
                tracing::warn!("terminaux et disposition non relus : {e}");
                this.update(cx, |doc, cx| doc.load_failed(cx)).ok();
            }
        })
    }

    /// Premier chargement en échec : jamais d'écran vide, l'état vide se montre (ou le document
    /// déjà là) ; le prochain chargement réussi lance encore l'espace (un terminal s'il est vide).
    fn load_failed(&mut self, cx: &mut Context<Self>) {
        if !self.launched && !self.parked && !self.quiet {
            self.launched = true;
            self.relaunch = true;
            cx.notify();
        }
    }

    /// Document `json` lu : `Err` s'il est en lecture seule pour ce client.
    fn read(&self, json: &str) -> Result<Option<Doc>, ReadOnly> {
        let version = layout::doc_version(json);
        if version > tabs::DOC_VERSION {
            return Err(ReadOnly::TooNew);
        }
        let unreadable = |e: LayoutError| {
            tracing::warn!("{e}");
            match e {
                LayoutError::TooNew(_) => ReadOnly::TooNew,
                LayoutError::Unreadable(_) => ReadOnly::Unreadable,
            }
        };
        match self.format {
            Format::V2 => tabs::parse_doc(json).map_err(unreadable),
            // Flottant v2 : écrit par une version qui sait lui donner des onglets.
            Format::Bare if version >= 2 && self.name == layout::FLOATING => Err(ReadOnly::TooNew),
            Format::Bare if version >= 2 => Err(ReadOnly::OldDaemon),
            Format::Bare => layout::parse(json).map(bare).map_err(unreadable),
        }
    }

    /// Accorde le document `json` à la liste des terminaux du démon ; l'écrit s'il en diffère.
    pub(crate) fn apply(
        &mut self,
        json: &str,
        list: &[v1::TerminalInfo],
        focus: bool,
        cx: &mut Context<Self>,
    ) {
        self.prune();
        // Placés ici après le départ de ce chargement : sa liste, plus ancienne, ne les a pas encore ;
        // vivants pour elle. Ceux d'avant, elle les a vus (ou ils sont partis) : oubliés.
        let mut list = list.to_vec();
        if let Some(from) = self.list_from.take() {
            self.born.retain(|(_, at)| *at >= from);
            let workspace_id = layout::layout_workspace_id(&self.name).unwrap_or_default();
            for (id, _) in &self.born {
                if !list.iter().any(|t| t.terminal_id == *id) {
                    list.push(v1::TerminalInfo {
                        terminal_id: id.clone(),
                        workspace_id: workspace_id.to_owned(),
                        background: self.name == layout::FLOATING || !workspace_id.is_empty(),
                        cwd: self
                            .infos
                            .get(id)
                            .map(|i| i.cwd.clone())
                            .unwrap_or_default(),
                        ..Default::default()
                    });
                }
            }
        }
        let list = &list[..];
        let stored = self.read(json);
        let read_only = stored.as_ref().err().copied();
        let tabbed = self.format == Format::V2 || read_only == Some(ReadOnly::OldDaemon);
        let base = match &stored {
            // Lu pendant que nos écritures sont en route (venu d'ailleurs, ou relu) : elles passeront
            // après lui chez le démon, c'est notre document qui reste (complété des terminaux
            // ajoutés).
            Ok(_) if !lock(&self.written).is_empty() => self.doc.clone(),
            Ok(doc) => doc.clone(),
            // Montré sans être jamais écrit : ses onglets s'il se lit, sinon les terminaux.
            Err(ReadOnly::OldDaemon) => tabs::parse_doc(json).ok().flatten(),
            Err(_) => None,
        };
        // Scissions de l'app pas encore accusées (écriture refusée, document d'ailleurs) : remises à
        // leur place avant `reconcile_doc`, qui adopterait sinon le panneau comme onglet caché.
        let mut base = base;
        if let (Format::V2, Ok(_), Some(base)) = (self.format, &stored, &mut base) {
            for (id, placement, _) in &self.placed {
                let alive = list.iter().any(|t| t.terminal_id == *id);
                if alive && base.tab_of(id).is_none() {
                    split_into(base, id, placement);
                }
            }
        }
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
        let mut doc = if tabbed {
            // Plus aucun onglet : la racine lue reste, clés inconnues gardées.
            let empty = base.clone().map(|mut d| {
                d.tabs.clear();
                d.active = None;
                d.mru.clear();
                d
            });
            tabs::reconcile_doc(base, &held).0.or(empty)
        } else {
            let tree = base.and_then(|d| d.tabs.into_iter().next()).map(|t| t.tree);
            bare(layout::reconcile(tree, &held).0)
        };
        // Changements d'onglet pas encore accusés : rejoués sur le document relu (onglets encore là).
        if let (Format::V2, Ok(_), Some(doc)) = (self.format, &stored, &mut doc) {
            let live = self.live();
            let live = |w: &str| live.contains(w);
            for (tab, edit, _) in &self.edits {
                // Non-lu d'un onglet montré par une portée : pas rejoué.
                if *edit == TabEdit::Unread && shown_anywhere(doc, tab, &self.windows, &self.local)
                {
                    continue;
                }
                edit.apply(doc, tab, &live);
            }
        }
        // Activation retenue, pas encore écrite : rejouée sur le document relu (la structure d'un
        // autre client est gardée), écrite plus bas s'il diffère. L'actif d'un document étranger qui a
        // changé entre-temps (la CLI) passe ensuite : l'onglet de l'utilisateur juste avant lui dans
        // `mru`.
        if let (Some(doc), Some(held)) = (&mut doc, &self.held) {
            if let Some(pane) = &held.pane
                && let Some(tab) = doc.tab_of(pane).map(str::to_owned)
                && let Some(tab) = doc.tab_mut(&tab)
            {
                tab.tree.set_active(pane);
                unzoom(tab, pane);
            }
            if let Some((tab, before)) = &held.tab {
                let foreign = doc.active.clone();
                doc.activate(tab);
                if let Some(foreign) = foreign.filter(|f| Some(f) != before.as_ref()) {
                    doc.activate(&foreign);
                }
            }
            // Montré par une fenêtre d'onglets : `mru` seulement, jamais `active`.
            if let Some(tab) = &held.touch {
                doc.touch(tab);
            }
        }
        let finished: Vec<String> = doc
            .iter()
            .flat_map(|d| &d.tabs)
            .flat_map(|t| t.tree.panes())
            .filter(|id| list.iter().any(|t| t.terminal_id == *id && exited_zero(t)))
            .map(str::to_owned)
            .collect();
        for id in &finished {
            self.forget_exited(id.clone(), cx).detach();
        }
        // Lu sans être montré : le lancement attend le premier affichage.
        // Retenu : montré (la zone se peint), le lancement reporté au prochain affichage (`unhide`,
        // `reshow`), comme après un premier chargement en échec.
        let on_hold = !self.quiet && self.hold_launch;
        let launching =
            !self.quiet && !on_hold && (!self.launched || std::mem::take(&mut self.relaunch));
        if on_hold && !self.launched {
            self.relaunch = true;
        }
        self.launched |= !self.quiet;
        // Ce qui s'écrit : le document accordé ; un arbre nu lu n'est réécrit en v2 qu'à une vraie
        // modification (documents comparés, pas leur texte) ; l'actif d'un champ
        // (`set_active_local`) n'y est pas.
        let changed = match (&stored, self.format) {
            (Ok(_), Format::Bare) => bare_json(&doc) != json,
            (Ok(stored), Format::V2) => doc != *stored,
            (Err(_), _) => false,
        };
        self.doc = doc;
        self.list = list.to_vec();
        // Changé par un événement depuis le départ du chargement : plus récent que la liste, gardé.
        let since = self.infos_since.take();
        let mut old = std::mem::take(&mut self.infos);
        self.infos = held
            .iter()
            .map(|t| {
                let id = &t.terminal_id;
                let newer = since.is_some_and(|s| self.touched.get(id).is_some_and(|&at| at > s));
                let info = match old.remove(id).filter(|_| newer) {
                    Some(info) => info,
                    None => Info {
                        title: t.title.as_deref().map(sanitize_title),
                        cwd: t.cwd.clone(),
                    },
                };
                (id.clone(), info)
            })
            .collect();
        let infos = &self.infos;
        self.touched.retain(|id, _| infos.contains_key(id));
        self.read_only = read_only;
        if let Some(kind) = read_only
            && !self.quiet
            && !std::mem::replace(&mut self.warned, true)
        {
            cx.emit(DocEvent::ReadOnly(kind));
        }
        if changed {
            self.save();
        }
        // Une vue n'est jamais finie : un onglet de vues seules n'ouvre pas de terminal.
        let only_finished = self.doc.iter().flat_map(|d| &d.tabs).all(|t| {
            t.tree
                .leaf_ids()
                .iter()
                .all(|p| finished.iter().any(|f| f == p))
        });
        let focus = focus || (launching && self.launch_focus);
        // Un terminal déjà demandé (montré, caché, remontré avant sa création) : c'est lui qui arrive.
        // Lecture seule : aucun.
        let create = launching && only_finished && self.creating == 0 && read_only.is_none();
        self.loaded = Loaded {
            count: self.loaded.count + 1,
            focus,
            created: create,
        };
        if create {
            // Au lancement, jamais d'écran vide : un terminal (spec §2, objectif 3), même si les
            // seuls panneaux, sortis avec 0, vont se fermer ; dans le dossier du panneau actif.
            let cwd = self
                .tree(&Scope::Full)
                .and_then(Node::active)
                .and_then(|a| list.iter().find(|t| t.terminal_id == a))
                .map(|t| t.cwd.clone());
            self.create(
                Placement::Tab { window: None },
                focus,
                cwd,
                DEFAULT_SIZE,
                cx,
            );
        }
        cx.notify();
    }

    /// Terminal `id` créé par `create` : placé selon `placement`, focalisé si `focus`.
    pub(crate) fn insert(
        &mut self,
        id: String,
        placement: Placement,
        focus: bool,
        cx: &mut Context<Self>,
    ) {
        self.fresh.insert(id.clone());
        self.born.push((id.clone(), self.loads));
        if self.format == Format::Bare {
            let tree = self.doc.take().and_then(|d| d.tabs.into_iter().next());
            let tree = match tree.map(|t| t.tree) {
                // Déjà ajouté par une resynchronisation venue entre-temps : il devient actif.
                Some(mut tree) if tree.panes().contains(&id.as_str()) => {
                    tree.set_active(&id);
                    tree
                }
                Some(mut tree) => {
                    let (target, axis) = match &placement {
                        Placement::Split { target, axis, .. }
                            if tree.leaf_ids().contains(&target.as_str()) =>
                        {
                            (Some(target.clone()), *axis)
                        }
                        _ => (tree.active_leaf().map(str::to_owned), Axis::H),
                    };
                    match target {
                        Some(target) => {
                            tree.insert(&target, &id, axis);
                            tree
                        }
                        None => layout::add_pane(Some(tree), &id),
                    }
                }
                None => layout::add_pane(None, &id),
            };
            self.doc = bare(Some(tree));
        } else {
            let live = self.live();
            let live = |w: &str| live.contains(w);
            let mut doc = self.doc.take().unwrap_or_default();
            let before = doc.active.clone();
            match (doc.tab_of(&id).map(str::to_owned), &placement) {
                // Adopté seul dans un onglet par une relecture venue entre-temps : remis dans sa
                // scission.
                (Some(orphan), Placement::Split { tab, target, .. })
                    if orphan != *tab
                        && doc
                            .tab(&orphan)
                            .is_some_and(|t| t.tree.leaf_ids().len() == 1)
                        && doc
                            .tab(tab)
                            .is_some_and(|t| t.tree.leaf_ids().contains(&target.as_str())) =>
                {
                    doc.remove_tab(&orphan);
                    split_into(&mut doc, &id, &placement);
                    doc.show(tab, &live);
                }
                // Déjà placé (resynchronisation venue entre-temps) : son onglet est montré.
                (Some(tab), _) => {
                    if let Some(t) = doc.tab_mut(&tab) {
                        t.tree.set_active(&id);
                    }
                    doc.show(&tab, &live);
                }
                (None, Placement::Split { tab, .. }) if doc.tab(tab).is_some() => {
                    split_into(&mut doc, &id, &placement);
                    doc.show(tab, &live);
                }
                // Onglet neuf, ou onglet visé fermé entre-temps ; ⌘T d'une fenêtre d'onglets : sa
                // clé dans la même écriture, montré là-bas, l'actif de la complète inchangé.
                _ => {
                    doc = tabs::add_tab(Some(doc), &id, None, None);
                    let (Placement::Tab { window } | Placement::Split { window, .. }) = &placement;
                    if let Some(w) = window
                        && live(w)
                        && let Some(tab) = doc.tab_of(&id).map(str::to_owned)
                        && let Some(t) = doc.tab_mut(&tab)
                    {
                        t.window = Some(w.clone());
                        doc.active = before.clone();
                        // Rejouée sur un `conflict` (le relu adopte le terminal sans clé).
                        self.pend(tab, TabEdit::Window(Some(w.clone())));
                    }
                }
            }
            let tab = doc.tab_of(&id).map(str::to_owned);
            // Onglet rendu actif (⌘T) : retenu comme une activation, rejoué sur un document relu
            // jusqu'à l'accusé ; montré par une fenêtre d'onglets : retenu comme un `touch`.
            if doc.active != before
                && let Some(tab) = doc.active.clone()
            {
                self.held = Some(self.held_tab(tab, before));
            } else if let Some(tab) = &tab
                && doc.tab(tab).and_then(|t| t.scope(&live)).is_some()
            {
                self.prune();
                let held = self.held.take().unwrap_or_default();
                self.held = Some(Held {
                    touch: Some(tab.clone()),
                    ..held
                });
            }
            self.doc = Some(doc);
            if let Some(tab) = &tab {
                self.prefer(tab);
            }
            if matches!(placement, Placement::Split { .. }) {
                self.placed.push((id.clone(), placement, None));
            }
        }
        if focus {
            let scope = self
                .tab_of(&id)
                .map_or(Scope::Full, |tab| self.scope_of(&tab));
            self.local.remove(&scope);
        }
        self.save();
        cx.notify();
        cx.emit(DocEvent::Inserted { pane: id, focus });
    }

    /// Retire le panneau `id` (rien s'il est absent) ; son onglet vidé disparaît.
    pub(crate) fn remove_pane(&mut self, id: &str, cx: &mut Context<Self>) {
        self.remove_leaf(id, false, cx);
    }

    /// Retire la feuille `id` (rien si elle est absente) ; son onglet vidé disparaît, son zoom sur
    /// elle tombe. `successor` (fermeture par l'utilisateur) : active, elle passe la main au voisin
    /// du bord libéré, calculé avant le retrait (Orca) ; sinon au précédent (`Node::remove`, comme
    /// la CLI et `reconcile`).
    fn remove_leaf(&mut self, id: &str, successor: bool, cx: &mut Context<Self>) {
        // Fermé avant que sa scission ne soit accusée : une relecture ne la rejoue pas.
        self.placed.retain(|(p, ..)| p != id);
        self.born.retain(|(p, _)| p != id);
        let Some(tab) = self.tab_of(id) else {
            return;
        };
        let Some(doc) = &mut self.doc else {
            return;
        };
        let next = doc
            .tab(&tab)
            .map(|t| &t.tree)
            .filter(|tree| successor && tree.active_leaf() == Some(id))
            .and_then(|tree| tree.close_successor(id))
            .map(str::to_owned);
        doc.take_leaf(id);
        if let (Some(next), Some(t)) = (next, doc.tab_mut(&tab)) {
            t.tree.set_active(&next);
        }
        let emptied = doc.tabs.is_empty();
        // Arbre nu vidé : rien d'écrit à sa place ; document v2 vidé : sa racine reste (clés
        // inconnues gardées).
        if emptied && self.format == Format::Bare {
            self.doc = None;
        }
        self.save();
        cx.notify();
        // Un terminal en route va remplir l'arbre (lancement qui oublie les terminaux sortis) : pas vide.
        // Lancement pas encore fait (réaffiché, chargement en route) : il en ouvrira un, pas vide non
        // plus ; sinon une sortie avec 0 reçue juste après le réaffichage du flottant le recacherait
        // (oubli du terminal avant la fin du chargement), sans terminal neuf.
        if emptied && self.creating == 0 && !self.launch_pending() {
            cx.emit(DocEvent::Emptied);
        }
    }

    /// Le prochain chargement lancera le document (un terminal neuf s'il est vide) : montré, ni lu
    /// sans être montré ni retenu, et pas encore lancé.
    fn launch_pending(&self) -> bool {
        !self.launched && !self.parked && !self.quiet && !self.hold_launch
    }

    /// Fin de glissement d'un séparateur de l'onglet `tab` : tailles de la scission `path`
    /// enregistrées.
    pub(crate) fn resized(
        &mut self,
        tab: &str,
        path: &[usize],
        sizes: Vec<f32>,
        cx: &mut Context<Self>,
    ) {
        let Some(Node::Split {
            children,
            sizes: saved,
            ..
        }) = self
            .doc
            .as_mut()
            .and_then(|d| d.tab_mut(tab))
            .and_then(|t| node_at(&mut t.tree, path))
        else {
            return;
        };
        if sizes.len() != children.len() || saved.as_ref() == Some(&sizes) {
            return;
        }
        // Lecture seule : la scission garde ses tailles à l'écran, sans toast à chaque glissement.
        if self.read_only.is_none() {
            *saved = Some(sizes);
            self.save();
            cx.notify();
        }
    }

    /// Texte écrit du document.
    pub(crate) fn json(&self) -> String {
        doc_json(self.format, &self.doc)
    }

    /// Écrit le document au démon (après les écritures précédentes) et attend son écho.
    fn save(&mut self) {
        let json = self.json();
        self.save_json(json);
    }

    /// Écrit `json` au démon (après les écritures précédentes) et attend son écho. Lecture seule :
    /// jamais.
    fn save_json(&mut self, json: String) {
        let Some((tx, ..)) = self.writer.as_ref().filter(|_| self.read_only.is_none()) else {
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
        // Tout le document est parti, intentions comprises : l'écriture retenue n'a plus lieu d'être,
        // les intentions restent jusqu'à l'accusé de celle-ci (ou d'une suivante). Sans écrivain
        // (coupure), elles attendent la reconnexion, dont `apply` les reprend.
        self.sent += 1;
        // Scissions dont le panneau a quitté le document (relu sans lui) : plus rien à rejouer.
        let doc = self.doc.as_ref();
        self.placed
            .retain(|(p, ..)| doc.is_some_and(|d| d.tab_of(p).is_some()));
        for placed in &mut self.placed {
            placed.2 = Some(self.sent);
        }
        self.edits
            .retain(|(t, ..)| doc.is_some_and(|d| d.tab(t).is_some()));
        for edit in &mut self.edits {
            edit.2 = Some(self.sent);
        }
        if let Some(held) = &mut self.held {
            held.seq = Some(self.sent);
        }
        self.held_timer = None;
    }

    /// Intentions accusées par le démon (une écriture qui les porte a réussi) : oubliées.
    fn prune(&mut self) {
        let acked = self.acked.load(Ordering::SeqCst);
        let done = |seq: Option<u64>| seq.is_some_and(|s| s <= acked);
        self.placed.retain(|(.., seq)| !done(*seq));
        self.edits.retain(|(.., seq)| !done(*seq));
        if self.held.as_ref().is_some_and(|h| done(h.seq)) {
            self.held = None;
        }
    }

    /// Écriture retenue envoyée tout de suite, sans relecture (sortie de l'app, fermeture de la
    /// fenêtre) ; rend sa tâche Tokio, finie à la réponse du démon. À part de l'écrivain, qu'une
    /// fermeture arrête, et détachée : lâcher la poignée ne l'arrête pas, elle aboutit tant que le
    /// processus vit (la sortie l'attend dans son délai). Rien de retenu : `None`.
    // ponytail: une écriture encore en route dans l'écrivain fait refuser celle-ci (`conflict`) ;
    // passer par l'écrivain avec un accusé si ce cas se voit.
    pub(crate) fn flush(&mut self, cx: &App) -> Option<tokio::task::JoinHandle<()>> {
        let _timer = self.held_timer.take()?;
        let conn = self.conn.clone().filter(|_| self.read_only.is_none())?;
        let json = self.json();
        lock(&self.written).push_back(Pending {
            json: json.clone(),
            done: false,
        });
        let (name, version, written) = (
            self.name.clone(),
            self.version.clone(),
            self.written.clone(),
        );
        Some(Tokio::handle(cx).spawn(async move {
            let expected = version.load(Ordering::SeqCst);
            let result = conn.layout_set_in(&name, &json, Some(expected)).await;
            if let Err(e) = &result {
                tracing::warn!("disposition non enregistrée à la sortie : {e}");
            }
            if let Ok(v) = &result {
                version.fetch_max(*v, Ordering::SeqCst);
            }
            settle(&written, &json, result.is_ok());
        }))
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

/// Terminal `id` placé dans `doc` selon la scission `placement` : après sa cible, sinon à droite de
/// l'actif de l'onglet visé ; rien si l'onglet n'existe plus ou pour `Placement::Tab`.
fn split_into(doc: &mut Doc, id: &str, placement: &Placement) {
    let Placement::Split {
        tab, target, axis, ..
    } = placement
    else {
        return;
    };
    let Some(t) = doc.tab_mut(tab) else {
        return;
    };
    // Le panneau neuf, actif, doit se voir : le zoom de l'onglet tombe.
    t.zoomed = None;
    if t.tree.leaf_ids().contains(&target.as_str()) {
        t.tree.insert(target, id, *axis);
    } else {
        t.tree = layout::add_pane(Some(t.tree.clone()), id);
    }
}

/// Feuille `leaf` rendue active dans `tab` : le zoom d'une autre feuille tombe (spec J4 §5.7).
fn unzoom(tab: &mut Tab, leaf: &str) {
    if tab.zoomed.as_deref().is_some_and(|z| z != leaf) {
        tab.zoomed = None;
    }
}

/// Document `Bare` : un onglet qui porte l'arbre.
fn bare(tree: Option<Node>) -> Option<Doc> {
    let tree = tree?;
    let mut doc = Doc::default();
    doc.insert_tab(Tab::new(tabs::tab_id_for(tree.leaf_ids()[0]), tree), true);
    Some(doc)
}

/// Texte écrit de `doc` en `format`.
fn doc_json(format: Format, doc: &Option<Doc>) -> String {
    match format {
        Format::Bare => bare_json(doc),
        Format::V2 => doc.as_ref().map(tabs::to_json_doc).unwrap_or_default(),
    }
}

/// Texte d'un document `Bare` : l'arbre de son onglet ; vide sans onglet.
fn bare_json(doc: &Option<Doc>) -> String {
    doc.as_ref()
        .and_then(|d| d.tabs.first())
        .map(|t| layout::to_json(&t.tree))
        .unwrap_or_default()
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

/// Texte du refus d'un 65e panneau dans un onglet.
const PANES_FULL: &str = "64 panneaux au plus";
/// Texte du refus d'un 201e onglet.
const TABS_FULL: &str = "200 onglets au plus";

/// Toast d'un onglet ou d'une barre pleins (`PANES_FULL`, 200 onglets) : un seul à la fois.
fn full_toast(text: &'static str, cx: &mut App) {
    struct Full;
    show_toast(Notification::warning(text).id::<Full>(), cx);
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
            Node::Pane { .. } | Node::View { .. } => None,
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

    /// Onglet dont la feuille active est un diff : titré par sa feuille ; un éditeur : sa sorte.
    #[test]
    fn diff_tab_titled_from_leaf() {
        let mut sd = SpaceDoc::new("ws:lab".into(), String::new());
        sd.doc = nyris_runtime::tabs::parse_doc(
            r#"{"v":2,"tabs":[
            {"id":"t-v-1","tree":{"view":"diff","id":"v-1","active":true,"workspace":"lab",
                "source":{"kind":"unstaged"},"path":"src/app.rs"}},
            {"id":"t-v-2","tree":{"view":"editor","id":"v-2","active":true}}
        ],"active":"t-v-1"}"#,
        )
        .unwrap();
        assert_eq!(sd.tab_titles(), ["Δ app.rs", "Éditeur"]);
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

#[cfg(test)]
mod doc_tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{AppContext as _, Entity, Subscription, TestAppContext};
    use serde_json::Value;
    use tokio::sync::mpsc::UnboundedReceiver;

    use super::*;

    const BARE: &str =
        r#"{"split":"h","children":[{"terminal":"a"},{"terminal":"b","active":true}]}"#;
    /// Trois onglets, `t-b` actif.
    const TABS: &str = r#"{"v":2,"tabs":[
        {"id":"t-a","tree":{"terminal":"a","active":true}},
        {"id":"t-b","tree":{"split":"h","children":[{"terminal":"b","active":true},{"terminal":"c"}]}},
        {"id":"t-d","tree":{"terminal":"d","active":true}}
    ],"active":"t-b","mru":["t-a","t-b"]}"#;

    struct Doc1 {
        doc: Entity<SpaceDoc>,
        /// Ce que l'écrivain a reçu.
        sent: UnboundedReceiver<String>,
        read_only: Rc<RefCell<Vec<ReadOnly>>>,
        _events: Subscription,
    }

    impl Doc1 {
        fn sent(&mut self) -> Vec<String> {
            let mut sent = Vec::new();
            while let Ok(json) = self.sent.try_recv() {
                sent.push(json);
            }
            sent
        }

        fn panes(&self, cx: &mut TestAppContext) -> Vec<String> {
            self.doc.read_with(cx, |doc, _| {
                doc.tree(&Scope::Full)
                    .map(|t| t.panes().into_iter().map(str::to_owned).collect())
                    .unwrap_or_default()
            })
        }
    }

    fn alive(id: &str) -> v1::TerminalInfo {
        v1::TerminalInfo {
            terminal_id: id.into(),
            pid: 1,
            ..Default::default()
        }
    }

    /// Document `main` en `format`, chargé de `json` avec les terminaux vivants `ids` ; l'écrivain
    /// est un canal relevé par `sent`.
    fn load(cx: &mut TestAppContext, format: Format, json: &str, ids: &[&str]) -> Doc1 {
        let doc = cx.new(|_| SpaceDoc::main());
        let (tx, sent) = unbounded_channel();
        let read_only = Rc::new(RefCell::new(Vec::new()));
        let seen = read_only.clone();
        let events = cx.update(|cx| {
            cx.subscribe(&doc, move |_, event, _| {
                if let DocEvent::ReadOnly(kind) = event {
                    seen.borrow_mut().push(*kind);
                }
            })
        });
        let list: Vec<v1::TerminalInfo> = ids.iter().map(|id| alive(id)).collect();
        doc.update(cx, |doc, cx| {
            doc.format = format;
            doc.writer = Some((tx, Task::ready(Ok(())), Task::ready(())));
            // Pas de terminal ouvert au lancement : aucun démon pour le créer.
            doc.launched = true;
            doc.apply(json, &list, false, cx);
        });
        cx.run_until_parked();
        Doc1 {
            doc,
            sent,
            read_only,
            _events: events,
        }
    }

    fn split(t: &Doc1, id: &str, cx: &mut TestAppContext) {
        t.doc.update(cx, |doc, cx| {
            let placement = doc.after_active(&Scope::Full, Axis::H);
            doc.insert(id.into(), placement, true, cx)
        });
    }

    fn parsed(json: &str) -> tabs::Doc {
        tabs::parse_doc(json).unwrap().unwrap()
    }

    /// Démon à onglets, arbre nu lu et accordé tel quel : rien d'écrit, pas même en v2.
    #[gpui::test]
    fn bare_doc_not_rewritten_on_read(cx: &mut TestAppContext) {
        let mut t = load(cx, Format::V2, BARE, &["a", "b"]);
        assert_eq!(t.sent(), Vec::<String>::new());
        assert_eq!(t.panes(cx), ["a", "b"]);
    }

    /// Première vraie modification d'un arbre nu lu : écrite en v2.
    #[gpui::test]
    fn first_gesture_writes_v2(cx: &mut TestAppContext) {
        let mut t = load(cx, Format::V2, BARE, &["a", "b"]);
        split(&t, "c", cx);
        let sent = t.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(layout::doc_version(&sent[0]), 2);
        let doc = parsed(&sent[0]);
        assert_eq!(doc.active_tab().unwrap().tree.panes(), ["a", "b", "c"]);
    }

    /// Démon sans `layout.tabs.v1`, document v2 : montré (onglet actif), jamais écrit ; annoncé au
    /// chargement, puis à chaque geste refusé.
    #[gpui::test]
    fn old_daemon_v2_doc_is_read_only(cx: &mut TestAppContext) {
        let mut t = load(cx, Format::Bare, TABS, &["a", "b", "c", "d"]);
        assert_eq!(
            *t.read_only.borrow(),
            [ReadOnly::OldDaemon],
            "un toast au chargement"
        );
        assert_eq!(t.panes(cx), ["b", "c"]);
        t.doc.update(cx, |doc, cx| {
            let placement = doc.after_active(&Scope::Full, Axis::H);
            doc.create(placement, true, None, DEFAULT_SIZE, cx);
            doc.close_pane("c", cx);
            // ⌘] : panneau actif changé ici, sans toast ni écriture.
            doc.set_active_pane(&Scope::Full, "c", cx);
            assert_eq!(doc.tree(&Scope::Full).unwrap().active(), Some("c"));
            // Sortie 0 : le panneau se ferme, sans écriture.
            doc.remove_pane("b", cx);
            doc.activate_pane("d", cx);
        });
        cx.executor().advance_clock(ACTIVE_SAVE_DELAY);
        cx.run_until_parked();
        assert_eq!(t.sent(), Vec::<String>::new(), "rien d'écrit");
        assert_eq!(t.read_only.borrow().len(), 3, "un toast par geste refusé");
        // Un rechargement sur la même connexion ne l'annonce pas une seconde fois.
        t.doc.update(cx, |doc, cx| {
            let list = doc.list.clone();
            doc.apply(TABS, &list, false, cx)
        });
        assert_eq!(t.read_only.borrow().len(), 3);
    }

    /// Deux chargements croisés (lancement, puis `LayoutChanged`) : la liste du second, demandée
    /// avant la création du terminal, arrive après son `insert` ; le panneau reste. Une liste
    /// demandée après fait foi.
    #[gpui::test]
    fn stale_list_keeps_pane_placed_after_it(cx: &mut TestAppContext) {
        let cases: [(Format, &str, &[&str]); 2] = [
            (Format::Bare, BARE, &["a", "b"]),
            (Format::V2, TABS, &["a", "b", "c", "d"]),
        ];
        for (format, json, ids) in cases {
            let t = load(cx, format, json, ids);
            let stale: Vec<v1::TerminalInfo> = ids.iter().map(|id| alive(id)).collect();
            let all = |t: &Doc1, cx: &mut TestAppContext| {
                t.doc.read_with(cx, |doc, _| {
                    let doc = doc.doc.as_ref().unwrap();
                    let mut panes: Vec<String> = doc
                        .tabs
                        .iter()
                        .flat_map(|t| t.tree.panes())
                        .map(str::to_owned)
                        .collect();
                    panes.sort();
                    panes
                })
            };
            t.doc.update(cx, |doc, cx| {
                // Chargement lancé (sa liste ne verra pas « n »), puis le terminal placé.
                doc.loads += 1;
                let from = doc.loads;
                doc.insert("n".into(), Placement::Tab { window: None }, true, cx);
                doc.list_from = Some(from);
                doc.apply(json, &stale, false, cx);
            });
            assert!(all(&t, cx).contains(&"n".to_owned()), "{format:?} : gardé");
            t.doc.update(cx, |doc, cx| {
                doc.loads += 1;
                doc.list_from = Some(doc.loads);
                doc.apply(json, &stale, false, cx);
            });
            assert!(!all(&t, cx).contains(&"n".to_owned()), "{format:?} : parti");
        }
    }

    /// Démon sans `layout.tabs.v1`, arbre nu : écrit nu, comme avant.
    #[gpui::test]
    fn old_daemon_bare_doc_stays_bare(cx: &mut TestAppContext) {
        let mut t = load(cx, Format::Bare, BARE, &["a", "b"]);
        split(&t, "c", cx);
        let sent = t.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(layout::doc_version(&sent[0]), 1);
        let tree = layout::parse(&sent[0]).unwrap().unwrap();
        assert_eq!(tree.panes(), ["a", "b", "c"]);
    }

    /// Document d'une version plus récente, ou illisible (nu compris) : terminaux montrés, rien
    /// d'écrit, même au geste.
    #[gpui::test]
    fn too_new_and_unreadable_are_read_only(cx: &mut TestAppContext) {
        for (format, json, kind) in [
            (Format::V2, r#"{"v":3,"tabs":[]}"#, ReadOnly::TooNew),
            (Format::V2, "{", ReadOnly::Unreadable),
            (Format::Bare, "{", ReadOnly::Unreadable),
        ] {
            let mut t = load(cx, format, json, &["a"]);
            assert_eq!(*t.read_only.borrow(), [kind], "{json}");
            assert_eq!(t.panes(cx), ["a"]);
            t.doc.update(cx, |doc, cx| {
                let placement = doc.after_active(&Scope::Full, Axis::H);
                doc.create(placement, true, None, DEFAULT_SIZE, cx);
                doc.update(cx, |_| true);
            });
            assert_eq!(t.sent(), Vec::<String>::new(), "{json}");
            assert_eq!(t.read_only.borrow().len(), 3, "{json}");
            let expected = match kind {
                ReadOnly::TooNew => "Ces onglets viennent d'une version plus récente de Nyris",
                _ => "Disposition illisible : laissée telle quelle, rien n'est enregistré",
            };
            assert_eq!(kind.text(), expected);
        }
    }

    /// Activation écrite puis refusée (`conflict`) : rejouée sur le document relu, et réécrite ; une
    /// fois accusée, elle n'est plus rejouée.
    #[gpui::test]
    fn held_active_survives_conflict(cx: &mut TestAppContext) {
        let mut t = load(cx, Format::V2, TABS, &["a", "b", "c", "d"]);
        t.doc.update(cx, |doc, cx| doc.activate("t-a", cx));
        cx.executor().advance_clock(ACTIVE_SAVE_DELAY);
        cx.run_until_parked();
        assert_eq!(t.sent().len(), 1);
        // Refusée : l'écrivain jette la file ; le document relu est celui d'avant.
        let reload = |t: &Doc1, cx: &mut TestAppContext| {
            t.doc.update(cx, |doc, cx| {
                lock(&doc.written).clear();
                let list = doc.list.clone();
                doc.apply(TABS, &list, false, cx)
            })
        };
        reload(&t, cx);
        let sent = t.sent();
        assert_eq!(sent.len(), 1, "réécrite");
        assert_eq!(parsed(&sent[0]).active.as_deref(), Some("t-a"));
        assert_eq!(t.panes(cx), ["a"]);
        // Accusée : un document relu d'ailleurs ne la voit plus revenir.
        t.doc
            .update(cx, |doc, _| doc.acked.store(doc.sent, Ordering::SeqCst));
        reload(&t, cx);
        assert!(t.sent().is_empty());
        assert_eq!(t.panes(cx), ["b", "c"]);
    }

    /// Relecture après un refus (`conflict`) : l'écrivain a jeté sa file ; `json` est le document
    /// d'un autre client, écrit entre-temps.
    fn reload_after_conflict(t: &Doc1, json: &str, cx: &mut TestAppContext) {
        t.doc.update(cx, |doc, cx| {
            lock(&doc.written).clear();
            let list = doc.list.clone();
            doc.apply(json, &list, false, cx)
        })
    }

    /// Titre choisi écrit puis refusé (`conflict` : un autre client a écrit avant) : gardé, rejoué
    /// sur le document relu et réécrit ; une fois accusé, plus rejoué.
    #[gpui::test]
    fn pending_rename_survives_conflict(cx: &mut TestAppContext) {
        let mut t = load(cx, Format::V2, TABS, &["a", "b", "c", "d"]);
        t.doc.update(cx, |doc, cx| {
            doc.update(cx, |d| {
                d.set_title("t-a", Some("logs"));
                true
            })
        });
        assert_eq!(t.sent().len(), 1);
        reload_after_conflict(&t, TABS, cx);
        let sent = t.sent();
        assert_eq!(sent.len(), 1, "réécrit");
        let title = |doc: &tabs::Doc| doc.tab("t-a").unwrap().title.clone();
        assert_eq!(title(&parsed(&sent[0])).as_deref(), Some("logs"));
        let shown = t
            .doc
            .read_with(cx, |doc, _| title(doc.doc.as_ref().unwrap()));
        assert_eq!(shown.as_deref(), Some("logs"));
        t.doc
            .update(cx, |doc, _| doc.acked.store(doc.sent, Ordering::SeqCst));
        reload_after_conflict(&t, TABS, cx);
        assert!(t.sent().is_empty(), "accusé : plus rejoué");
    }

    /// Non-lu d'une sonnerie, écrit puis refusé (`conflict`) : gardé, rejoué et réécrit ; l'onglet
    /// activé ensuite ne le voit plus revenir.
    #[gpui::test]
    fn pending_unread_survives_conflict(cx: &mut TestAppContext) {
        let mut t = load(cx, Format::V2, TABS, &["a", "b", "c", "d"]);
        let bell = v1::Event {
            kind: Some(Kind::TerminalBell(v1::TerminalBell {
                terminal_id: "a".into(),
            })),
        };
        t.doc.update(cx, |doc, cx| doc.on_event(&bell, cx));
        assert_eq!(t.sent().len(), 1);
        reload_after_conflict(&t, TABS, cx);
        let sent = t.sent();
        assert_eq!(sent.len(), 1, "réécrit");
        assert!(parsed(&sent[0]).tab("t-a").unwrap().unread);
        let unread = |t: &Doc1, cx: &mut TestAppContext| {
            t.doc.read_with(cx, |doc, _| {
                doc.doc.as_ref().unwrap().tab("t-a").unwrap().unread
            })
        };
        assert!(unread(&t, cx), "montré");
        // Lu (activé), pas encore accusé : un document relu ne le remet pas.
        t.doc.update(cx, |doc, cx| {
            doc.activate("t-a", cx);
            doc.activate("t-b", cx);
        });
        reload_after_conflict(&t, TABS, cx);
        assert!(!unread(&t, cx), "lu : plus rejoué");
    }

    /// Espace réaffiché (`reshow`) puis quitté avant son chargement : ce chargement, arrivé pendant
    /// l'absence, n'ouvre pas de terminal ; le retour le fera.
    #[gpui::test]
    fn stale_relaunch_opens_nothing_while_away(cx: &mut TestAppContext) {
        let t = load(cx, Format::V2, "", &[]);
        t.doc.update(cx, |doc, cx| {
            doc.reshow();
            doc.hold_launch();
            doc.apply("", &[], false, cx);
            assert!(!doc.loaded.created, "terminal ouvert dans un espace quitté");
            doc.reshow();
            doc.apply("", &[], false, cx);
            assert!(doc.loaded.created, "le retour ouvre un terminal");
        });
    }

    /// Premier chargement en échec : montré comme lancé (jamais d'écran vide) ; le chargement
    /// réussi suivant lance encore l'espace (un terminal, l'espace étant vide).
    #[gpui::test]
    fn failed_load_still_launches_next_time(cx: &mut TestAppContext) {
        let doc = cx.new(|_| SpaceDoc::main());
        doc.update(cx, |doc, cx| {
            doc.format = Format::V2;
            doc.load_failed(cx);
            assert!(doc.launched, "état vide montré");
            doc.apply("", &[], false, cx);
            assert!(doc.loaded.created, "le chargement suivant lance l'espace");
        });
    }

    /// Terminal adopté seul dans un onglet par une relecture venue avant sa scission : remis dans
    /// celle-ci.
    #[gpui::test]
    fn orphan_split_goes_back_to_its_target(cx: &mut TestAppContext) {
        let mut t = load(cx, Format::V2, TABS, &["a", "b", "c", "d", "e"]);
        let tabs_of = |t: &Doc1, cx: &mut TestAppContext| {
            t.doc.read_with(cx, |doc, _| {
                let doc = doc.doc.as_ref().unwrap();
                doc.tabs.iter().map(|t| t.id.clone()).collect::<Vec<_>>()
            })
        };
        assert_eq!(tabs_of(&t, cx).last().map(String::as_str), Some("t-e"));
        t.sent();
        t.doc.update(cx, |doc, cx| {
            let placement = Placement::Split {
                tab: "t-b".into(),
                target: "b".into(),
                axis: Axis::H,
                window: None,
            };
            doc.insert("e".into(), placement, true, cx)
        });
        assert_eq!(tabs_of(&t, cx), ["t-a", "t-b", "t-d"]);
        assert_eq!(t.panes(cx), ["b", "e", "c"]);
        assert_eq!(t.sent().len(), 1);
    }

    /// Scission fermée avant d'être accusée (coupure : rien d'écrit), panneau encore vivant : la
    /// relecture suivante ne la rejoue pas.
    #[gpui::test]
    fn closed_split_not_replayed(cx: &mut TestAppContext) {
        let mut t = load(cx, Format::V2, TABS, &["a", "b", "c", "d", "e"]);
        split(&t, "e", cx);
        assert!(t.panes(cx).contains(&"e".to_owned()));
        t.sent();
        t.doc.update(cx, |doc, cx| {
            doc.writer = None;
            doc.remove_pane("e", cx);
        });
        t.doc.update(cx, |doc, cx| {
            let list = doc.list.clone();
            doc.apply(TABS, &list, false, cx)
        });
        assert_eq!(t.panes(cx), ["b", "c"]);
    }

    /// Scission dont le panneau a quitté le document (relu sans lui, mort) : oubliée à l'écriture
    /// suivante.
    #[gpui::test]
    fn save_drops_placed_gone_panes(cx: &mut TestAppContext) {
        let mut t = load(cx, Format::V2, TABS, &["a", "b", "c", "d", "e"]);
        split(&t, "e", cx);
        t.sent();
        let list: Vec<_> = ["a", "b", "c", "d"].iter().map(|id| alive(id)).collect();
        t.doc.update(cx, |doc, cx| {
            lock(&doc.written).clear();
            doc.apply(TABS, &list, false, cx);
            doc.update(cx, |_| true);
        });
        assert!(!t.sent().is_empty());
        assert!(t.doc.read_with(cx, |doc, _| doc.placed.is_empty()));
    }

    /// Sonnerie dans un onglet caché : non lu, écrit une fois ; l'onglet activé l'efface.
    #[gpui::test]
    fn bell_in_hidden_tab_marks_unread_once(cx: &mut TestAppContext) {
        let mut t = load(cx, Format::V2, TABS, &["a", "b", "c", "d"]);
        let bell = |id: &str| v1::Event {
            kind: Some(Kind::TerminalBell(v1::TerminalBell {
                terminal_id: id.into(),
            })),
        };
        t.doc.update(cx, |doc, cx| {
            assert!(doc.on_event(&bell("a"), cx).is_none());
            doc.on_event(&bell("a"), cx);
            // Onglet actif : rien.
            doc.on_event(&bell("c"), cx);
        });
        let sent = t.sent();
        assert_eq!(sent.len(), 1, "écrit une fois");
        assert!(parsed(&sent[0]).tab("t-a").unwrap().unread);
        t.doc.update(cx, |doc, cx| doc.activate("t-a", cx));
        assert!(t.sent().is_empty(), "activation retenue");
        cx.executor().advance_clock(ACTIVE_SAVE_DELAY);
        cx.run_until_parked();
        let sent = t.sent();
        assert_eq!(sent.len(), 1);
        let doc = parsed(&sent[0]);
        assert_eq!(doc.active.as_deref(), Some("t-a"));
        assert!(!doc.tab("t-a").unwrap().unread);
    }

    /// `t-a`, `t-b` (actif) dans la complète ; `t-d`, `t-e` tenus par la fenêtre d'onglets `w1`.
    const WIN: &str = r#"{"v":2,"tabs":[
        {"id":"t-a","tree":{"terminal":"a","active":true}},
        {"id":"t-b","tree":{"terminal":"b","active":true}},
        {"id":"t-d","window":"w1","tree":{"terminal":"d","active":true}},
        {"id":"t-e","window":"w1","tree":{"terminal":"e","active":true}}
    ],"active":"t-b","mru":["t-a","t-b"]}"#;

    /// `WIN` chargé, `w1` vivante (préférence `t-d`).
    fn load_win(cx: &mut TestAppContext) -> Doc1 {
        let t = load(cx, Format::V2, WIN, &["a", "b", "d", "e"]);
        t.doc.update(cx, |doc, cx| {
            doc.attach_window("w1".into(), Some("t-d".into()), cx)
        });
        t
    }

    fn w1() -> Scope {
        Scope::Window("w1".into())
    }

    /// Activer un onglet d'une fenêtre d'onglets : `mru` et préférence de la fenêtre, jamais
    /// `active` (celui de la complète), écrit après le délai.
    #[gpui::test]
    fn window_activation_touches_not_active(cx: &mut TestAppContext) {
        let mut t = load_win(cx);
        t.doc.update(cx, |doc, cx| doc.activate("t-e", cx));
        t.doc.read_with(cx, |doc, _| {
            let d = doc.doc.as_ref().unwrap();
            assert_eq!(d.active.as_deref(), Some("t-b"));
            assert_eq!(d.mru.last().map(String::as_str), Some("t-e"));
            assert_eq!(doc.windows["w1"].as_deref(), Some("t-e"));
            assert_eq!(doc.shown(&Scope::Full).unwrap().id, "t-b");
        });
        cx.executor().advance_clock(ACTIVE_SAVE_DELAY);
        cx.run_until_parked();
        let sent = t.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(parsed(&sent[0]).active.as_deref(), Some("t-b"));
    }

    /// Retenue d'une fenêtre d'onglets rejouée sur un document relu (`conflict`) : `mru` seulement,
    /// l'`active` relu reste.
    #[gpui::test]
    fn held_touch_replayed_as_touch(cx: &mut TestAppContext) {
        let t = load_win(cx);
        t.doc.update(cx, |doc, cx| doc.activate("t-e", cx));
        let other = WIN.replace(r#""active":"t-b""#, r#""active":"t-a""#);
        reload_after_conflict(&t, &other, cx);
        t.doc.read_with(cx, |doc, _| {
            let d = doc.doc.as_ref().unwrap();
            assert_eq!(d.active.as_deref(), Some("t-a"));
            assert_eq!(d.mru.last().map(String::as_str), Some("t-e"));
        });
    }

    /// Sonnerie dans l'onglet montré par une fenêtre d'onglets : ni non-lu ni écriture.
    #[gpui::test]
    fn unread_spared_on_tab_window_shown(cx: &mut TestAppContext) {
        let mut t = load_win(cx);
        let bell = v1::Event {
            kind: Some(Kind::TerminalBell(v1::TerminalBell {
                terminal_id: "d".into(),
            })),
        };
        t.doc.update(cx, |doc, cx| doc.on_event(&bell, cx));
        assert!(t.sent().is_empty());
        let unread = t.doc.read_with(cx, |doc, _| {
            doc.doc.as_ref().unwrap().tab("t-d").unwrap().unread
        });
        assert!(!unread);
    }

    /// ⌘T dans la fenêtre d'onglets (`TabArea::new_tab` : `Placement::Tab { window }`) : le nouvel
    /// onglet porte la clé dans la même écriture, montré là-bas ; `active` inchangé. (Le faux démon
    /// de `windows` ne crée pas de terminal : vérifié ici, à l'insertion.)
    #[gpui::test]
    fn cmd_t_in_tab_window_keeps_tab_there(cx: &mut TestAppContext) {
        let mut t = load_win(cx);
        t.doc.update(cx, |doc, cx| {
            let placement = doc.after_active(&w1(), Axis::H);
            assert!(matches!(&placement, Placement::Split { tab, .. } if tab == "t-d"));
            let placement = Placement::Tab {
                window: w1().window().map(str::to_owned),
            };
            doc.insert("n".into(), placement, true, cx)
        });
        let sent = t.sent();
        assert_eq!(sent.len(), 1, "une écriture");
        let d = parsed(&sent[0]);
        let new = d.tabs.iter().find(|t| t.tree.panes() == ["n"]).unwrap();
        assert_eq!(new.window.as_deref(), Some("w1"));
        assert_eq!(d.active.as_deref(), Some("t-b"));
        let shown = t
            .doc
            .read_with(cx, |doc, _| doc.shown(&w1()).map(|t| t.id.clone()));
        assert_eq!(shown, Some(new.id.clone()));
    }

    /// Clé `window` posée (« Déplacer vers… ») puis l'écriture refusée (`conflict`) : rejouée sur le
    /// document relu et réécrite ; une fois accusée, plus rejouée (T5 M2/M4).
    #[gpui::test]
    fn window_key_survives_conflict(cx: &mut TestAppContext) {
        let mut t = load_win(cx);
        t.doc
            .update(cx, |doc, cx| assert!(doc.set_window("t-a", Some("w1"), cx)));
        assert_eq!(t.sent().len(), 1);
        reload_after_conflict(&t, WIN, cx);
        let sent = t.sent();
        assert_eq!(sent.len(), 1, "réécrit");
        let d = parsed(&sent[0]);
        assert_eq!(d.tab("t-a").unwrap().window.as_deref(), Some("w1"));
        t.doc
            .update(cx, |doc, _| doc.acked.store(doc.sent, Ordering::SeqCst));
        reload_after_conflict(&t, WIN, cx);
        let key = t.doc.read_with(cx, |doc, _| {
            doc.doc.as_ref().unwrap().tab("t-a").unwrap().window.clone()
        });
        assert_eq!(key, None, "accusée : plus rejouée");
    }

    /// ⌘T dans `w1`, l'écriture refusée (`conflict`) : le relu adopte le terminal, sa clé rejouée ;
    /// il reste dans `w1` (T5 M2/M4).
    #[gpui::test]
    fn cmd_t_window_key_survives_conflict(cx: &mut TestAppContext) {
        let mut t = load_win(cx);
        t.doc.update(cx, |doc, cx| {
            let placement = Placement::Tab {
                window: Some("w1".into()),
            };
            doc.insert("n".into(), placement, true, cx)
        });
        assert_eq!(t.sent().len(), 1);
        let list: Vec<_> = ["a", "b", "d", "e", "n"]
            .iter()
            .map(|id| alive(id))
            .collect();
        t.doc.update(cx, |doc, cx| {
            lock(&doc.written).clear();
            doc.apply(WIN, &list, false, cx)
        });
        let sent = t.sent();
        assert_eq!(sent.len(), 1, "réécrit");
        let d = parsed(&sent[0]);
        assert_eq!(d.tab("t-n").unwrap().window.as_deref(), Some("w1"));
        assert_eq!(d.active.as_deref(), Some("t-b"));
    }

    /// Scission depuis `w1` dont l'onglet visé a fermé avant l'insertion : l'onglet neuf reste dans
    /// `w1`, `active` de la complète inchangé (M3).
    #[gpui::test]
    fn split_from_tab_window_on_closed_tab_keeps_active(cx: &mut TestAppContext) {
        let mut t = load_win(cx);
        t.doc.update(cx, |doc, cx| {
            let placement = Placement::Split {
                tab: "t-gone".into(),
                target: "x".into(),
                axis: Axis::H,
                window: Some("w1".into()),
            };
            doc.insert("n".into(), placement, true, cx)
        });
        let sent = t.sent();
        let d = parsed(sent.last().unwrap());
        let new = d.tabs.iter().find(|t| t.tree.panes() == ["n"]).unwrap();
        assert_eq!(new.window.as_deref(), Some("w1"));
        assert_eq!(d.active.as_deref(), Some("t-b"));
    }

    /// Un champ focalisé par portée : effacer celui de la complète garde celui de `w1`.
    #[gpui::test]
    fn local_tab_per_scope(cx: &mut TestAppContext) {
        let t = load_win(cx);
        let shown = |t: &Doc1, scope: &Scope, cx: &mut TestAppContext| {
            t.doc
                .read_with(cx, |doc, _| doc.shown(scope).map(|t| t.id.clone()))
        };
        t.doc.update(cx, |doc, _| {
            doc.set_active_local(&Scope::Full, "t-a", "a");
            doc.set_active_local(&w1(), "t-e", "e");
        });
        assert_eq!(shown(&t, &Scope::Full, cx).as_deref(), Some("t-a"));
        assert_eq!(shown(&t, &w1(), cx).as_deref(), Some("t-e"));
        t.doc.update(cx, |doc, _| doc.clear_local(&Scope::Full));
        assert_eq!(shown(&t, &Scope::Full, cx).as_deref(), Some("t-b"));
        assert_eq!(shown(&t, &w1(), cx).as_deref(), Some("t-e"), "gardé");
    }

    /// Deux activations rapprochées : une seule écriture, après le délai, avec la seconde.
    #[gpui::test]
    fn held_active_written_after_300ms(cx: &mut TestAppContext) {
        let mut t = load(cx, Format::V2, TABS, &["a", "b", "c", "d"]);
        t.doc.update(cx, |doc, cx| doc.activate("t-a", cx));
        cx.executor().advance_clock(Duration::from_millis(100));
        t.doc.update(cx, |doc, cx| doc.activate("t-d", cx));
        cx.run_until_parked();
        assert!(t.sent().is_empty());
        assert_eq!(t.panes(cx), ["d"], "montré tout de suite");
        cx.executor().advance_clock(ACTIVE_SAVE_DELAY);
        cx.run_until_parked();
        let sent = t.sent();
        assert_eq!(sent.len(), 1);
        let doc = parsed(&sent[0]);
        assert_eq!(doc.active.as_deref(), Some("t-d"));
        assert_eq!(doc.mru, ["t-b", "t-a", "t-d"]);
    }

    /// Document v2 aux clés de racine inconnues : son dernier onglet parti (fermé, ou ses terminaux
    /// disparus), la racine reste, clés comprises ; `"tabs": []` lu n'est pas réécrit.
    #[gpui::test]
    fn last_tab_gone_keeps_root(cx: &mut TestAppContext) {
        const ONE: &str = r#"{"v":2,"tabs":[{"id":"t-a","tree":{"terminal":"a","active":true}}],
            "active":"t-a","futur":1}"#;
        let root = |json: &str| {
            let value: Value = serde_json::from_str(json).unwrap();
            (value["tabs"].clone(), value["futur"].clone())
        };
        let mut t = load(cx, Format::V2, ONE, &["a"]);
        t.doc.update(cx, |doc, cx| doc.remove_pane("a", cx));
        let sent = t.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(root(&sent[0]), (Value::Array(vec![]), Value::from(1)));
        // Terminaux disparus pendant l'absence de l'app.
        let mut t = load(cx, Format::V2, ONE, &[]);
        let sent = t.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(root(&sent[0]), (Value::Array(vec![]), Value::from(1)));
        // Déjà vide : rien d'écrit.
        let mut t = load(cx, Format::V2, &sent[0], &[]);
        assert!(t.sent().is_empty());
        assert!(t.panes(cx).is_empty());
    }

    /// Fermer deux onglets : leurs panneaux quittent le document, une seule écriture, l'actif
    /// retombe sur le plus récent qui reste.
    #[gpui::test]
    fn close_tabs_writes_once(cx: &mut TestAppContext) {
        let mut t = load(cx, Format::V2, TABS, &["a", "b", "c", "d"]);
        t.doc.update(cx, |doc, cx| {
            doc.close_tabs(&["t-b".into(), "t-d".into()], cx)
        });
        let sent = t.sent();
        assert_eq!(sent.len(), 1);
        let doc = parsed(&sent[0]);
        let ids: Vec<&str> = doc.tabs.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["t-a"]);
        assert_eq!(doc.active.as_deref(), Some("t-a"));
    }

    /// Lecture seule : fermer, épingler et déplacer refusés (annoncés) ; activer, ici seulement,
    /// sans annonce ; rien n'est jamais écrit.
    #[gpui::test]
    fn read_only_tab_gestures_write_nothing(cx: &mut TestAppContext) {
        let mut t = load(cx, Format::Bare, TABS, &["a", "b", "c", "d"]);
        t.doc.update(cx, |doc, cx| {
            doc.close_tabs(&["t-a".into()], cx);
            doc.update(cx, |d| {
                d.set_pinned("t-a", true);
                true
            });
            doc.move_tab("t-d", 0, cx);
            doc.activate("t-a", cx);
        });
        cx.executor().advance_clock(ACTIVE_SAVE_DELAY * 2);
        cx.run_until_parked();
        assert!(t.sent().is_empty(), "rien d'écrit");
        assert_eq!(*t.read_only.borrow(), [ReadOnly::OldDaemon; 4]);
        t.doc.read_with(cx, |doc, _| {
            let d = doc.doc.as_ref().unwrap();
            let ids: Vec<&str> = d.tabs.iter().map(|t| t.id.as_str()).collect();
            assert_eq!(ids, ["t-a", "t-b", "t-d"], "pas déplacé");
            assert_eq!(d.active.as_deref(), Some("t-a"), "activé ici");
            assert!(!d.tab("t-a").unwrap().pinned);
        });
    }

    /// ⌘T écrit puis refusé (`conflict`) : le document relu adopte le terminal en fin de barre, et
    /// l'onglet neuf reste l'actif (rejoué jusqu'à l'accusé) ; accusé, il n'est plus rejoué.
    #[gpui::test]
    fn new_tab_activation_survives_conflict(cx: &mut TestAppContext) {
        let mut t = load(cx, Format::V2, TABS, &["a", "b", "c", "d"]);
        t.doc.update(cx, |doc, cx| {
            doc.insert("n".into(), Placement::Tab { window: None }, true, cx)
        });
        assert_eq!(t.sent().len(), 1);
        let list: Vec<_> = ["a", "b", "c", "d", "n"]
            .iter()
            .map(|id| alive(id))
            .collect();
        let reload = |t: &Doc1, cx: &mut TestAppContext| {
            t.doc.update(cx, |doc, cx| {
                lock(&doc.written).clear();
                doc.apply(TABS, &list, false, cx)
            })
        };
        reload(&t, cx);
        let sent = t.sent();
        assert_eq!(sent.len(), 1, "réécrit");
        assert_eq!(parsed(&sent[0]).active.as_deref(), Some("t-n"));
        assert_eq!(t.panes(cx), ["n"]);
        t.doc
            .update(cx, |doc, _| doc.acked.store(doc.sent, Ordering::SeqCst));
        reload(&t, cx);
        assert_eq!(t.panes(cx), ["b", "c"], "accusé : plus rejoué");
    }

    /// Deux clics rapides (t-a puis t-d) écrits puis refusés (`conflict`) : le document relu montre
    /// encore t-b, l'actif connu du démon, pas un changement d'ailleurs ; t-d reste l'actif.
    #[gpui::test]
    fn two_quick_clicks_survive_conflict(cx: &mut TestAppContext) {
        let mut t = load(cx, Format::V2, TABS, &["a", "b", "c", "d"]);
        t.doc.update(cx, |doc, cx| {
            doc.activate("t-a", cx);
            doc.activate("t-d", cx);
        });
        cx.executor().advance_clock(ACTIVE_SAVE_DELAY);
        cx.run_until_parked();
        assert_eq!(t.sent().len(), 1);
        reload_after_conflict(&t, TABS, cx);
        assert_eq!(parsed(&t.sent()[0]).active.as_deref(), Some("t-d"));
        assert_eq!(t.panes(cx), ["d"]);
    }

    /// Clic sur t-a écrit et accusé, puis clic sur t-d : le document relu (actif t-a, celui que le
    /// démon a accusé) n'est pas un changement d'ailleurs ; t-d reste l'actif.
    #[gpui::test]
    fn click_after_acked_click_survives_reload(cx: &mut TestAppContext) {
        let mut t = load(cx, Format::V2, TABS, &["a", "b", "c", "d"]);
        t.doc.update(cx, |doc, cx| doc.activate("t-a", cx));
        cx.executor().advance_clock(ACTIVE_SAVE_DELAY);
        cx.run_until_parked();
        assert_eq!(t.sent().len(), 1);
        t.doc
            .update(cx, |doc, _| doc.acked.store(doc.sent, Ordering::SeqCst));
        t.doc.update(cx, |doc, cx| doc.activate("t-d", cx));
        let acked = TABS.replace(r#""active":"t-b""#, r#""active":"t-a""#);
        reload_after_conflict(&t, &acked, cx);
        assert_eq!(t.panes(cx), ["d"]);
    }

    /// ⌘T puis un clic avant l'accusé, refusés (`conflict`) : le clic reste l'actif.
    #[gpui::test]
    fn click_after_new_tab_survives_conflict(cx: &mut TestAppContext) {
        let t = load(cx, Format::V2, TABS, &["a", "b", "c", "d"]);
        t.doc.update(cx, |doc, cx| {
            doc.insert("n".into(), Placement::Tab { window: None }, true, cx);
            doc.activate("t-a", cx);
        });
        let list: Vec<_> = ["a", "b", "c", "d", "n"]
            .iter()
            .map(|id| alive(id))
            .collect();
        t.doc.update(cx, |doc, cx| {
            lock(&doc.written).clear();
            doc.apply(TABS, &list, false, cx)
        });
        let active = t
            .doc
            .read_with(cx, |doc, _| doc.doc.as_ref().unwrap().active.clone());
        assert_eq!(active.as_deref(), Some("t-a"));
    }

    /// Dernier onglet, de vues seules, fermé : écrit (sans lui), vide annoncé.
    #[gpui::test]
    fn closing_last_views_tab_writes_and_empties(cx: &mut TestAppContext) {
        const VIEWS: &str = r#"{"v":2,"tabs":[{"id":"V","tree":{"view":"chat","id":"v","active":true}}],
            "active":"V"}"#;
        let mut t = load(cx, Format::V2, VIEWS, &[]);
        assert!(t.sent().is_empty());
        let emptied = Rc::new(RefCell::new(false));
        let seen = emptied.clone();
        let _events = cx.update(|cx| {
            cx.subscribe(&t.doc, move |_, event, _| {
                if let DocEvent::Emptied = event {
                    *seen.borrow_mut() = true;
                }
            })
        });
        t.doc
            .update(cx, |doc, cx| doc.close_tabs(&["V".into()], cx));
        let sent = t.sent();
        assert_eq!(sent.len(), 1);
        assert!(parsed(&sent[0]).tabs.is_empty());
        assert!(*emptied.borrow(), "vide annoncé");
    }

    /// Un titre (OSC) reçu pendant un chargement, dont la liste a été lue avant lui : la liste,
    /// plus ancienne, ne l'écrase pas.
    #[gpui::test]
    fn title_during_load_survives_older_list(cx: &mut TestAppContext) {
        use nyris_protocol::v1::request::Method;
        use nyris_protocol::v1::response::Result as Reply;
        cx.executor().allow_parking();
        cx.update(crate::gpui_tokio::init);
        let dir = tempfile::tempdir().unwrap();
        let paths = nyris_runtime::Paths::from_home(dir.path().join("home")).unwrap();
        let tree = r#"{"terminal":"a","active":true}"#;
        let conn =
            cx.update(|cx| Tokio::handle(cx))
                .block_on(crate::test_support::fake_daemon_answering(
                    paths,
                    &["mux.v1"],
                    move |m| match m {
                        Some(Method::LayoutGet(_)) => Reply::Layout(v1::Layout {
                            tree_json: tree.into(),
                            version: 1,
                            name: String::new(),
                        }),
                        Some(Method::TerminalList(_)) => Reply::Terminals(v1::Terminals {
                            items: vec![v1::TerminalInfo {
                                title: Some("vieux".into()),
                                ..alive("a")
                            }],
                        }),
                        _ => Reply::Ok(v1::Empty {}),
                    },
                ));
        let t = load(cx, Format::Bare, tree, &["a"]);
        let title = v1::Event {
            kind: Some(Kind::TerminalTitle(v1::TerminalTitle {
                terminal_id: "a".into(),
                title: Some("neuf".into()),
            })),
        };
        t.doc.update(cx, |doc, cx| {
            doc.conn = Some(Arc::new(conn));
            doc.load(None, false, cx).detach();
            doc.on_event(&title, cx);
        });
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while t.doc.read_with(cx, |d, _| d.loaded.count) < 2 {
            assert!(std::time::Instant::now() < deadline, "jamais rechargé");
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(10));
        }
        let shown = t.doc.read_with(cx, |d, _| d.infos["a"].title.clone());
        assert_eq!(shown.as_deref(), Some("neuf"));
    }

    /// Disposition illisible, deux terminaux vivants de l'espace (un troisième ailleurs) :
    /// réinitialisée en un document v2 à deux onglets, une écriture, aucun terminal tué ; lecture
    /// seule levée.
    #[gpui::test]
    fn reset_rewrites_unreadable_doc(cx: &mut TestAppContext) {
        use crate::daemon_link::tests::{Fake, in_space, registered, spaces, wait};
        let terminals = vec![in_space("x", "b"), in_space("y", "b"), in_space("z", "c")];
        let fake = Fake::new(cx, &[("ws:b", "{")], terminals);
        let link = fake.link(cx);
        let load = link.update(cx, |l, cx| l.load_docs(&spaces(&["ws:b"]), cx));
        wait(cx, load);
        let b = registered(&link, "ws:b", cx);
        assert_eq!(
            b.read_with(cx, |d, _| d.read_only()),
            Some(ReadOnly::Unreadable)
        );
        let reset = b.update(cx, |d, cx| d.reset(cx));
        assert_eq!(wait(cx, reset), Ok(()));
        cx.run_until_parked();
        assert_eq!(fake.asked("LayoutSet:ws:b"), 1);
        assert_eq!(fake.asked("TerminalKill"), 0, "aucun terminal tué");
        let (json, _) = fake.docs.lock().unwrap()["ws:b"].clone();
        let doc = parsed(&json);
        let panes: Vec<&str> = doc.tabs.iter().flat_map(|t| t.tree.panes()).collect();
        assert_eq!(doc.tabs.len(), 2, "{json}");
        assert_eq!(panes, ["x", "y"]);
        assert_eq!(b.read_with(cx, |d, _| d.read_only()), None);
    }

    /// Flottant illisible, deux terminaux `background` sans espace : un panneau chacun, aucun tué.
    #[gpui::test]
    fn reset_floating_keeps_its_terminals(cx: &mut TestAppContext) {
        use crate::daemon_link::tests::{Fake, in_space, until, wait};
        let terminals = vec![in_space("f1", ""), in_space("f2", ""), in_space("x", "b")];
        let fake = Fake::new(cx, &[(layout::FLOATING, "{")], terminals);
        let link = fake.link(cx);
        let floating = link.update(cx, |l, cx| l.doc(layout::FLOATING, "", false, cx));
        until(cx, "flottant lu", |cx| {
            floating.read_with(cx, |d, _| d.read_only().is_some())
        });
        let reset = floating.update(cx, |d, cx| d.reset(cx));
        assert_eq!(wait(cx, reset), Ok(()));
        let (json, _) = fake.docs.lock().unwrap()[layout::FLOATING].clone();
        let tree = layout::parse(&json).unwrap().unwrap();
        assert_eq!(tree.panes(), ["f1", "f2"]);
        assert_eq!(fake.asked("TerminalKill"), 0);
        assert_eq!(floating.read_with(cx, |d, _| d.read_only()), None);
        assert_eq!(t_panes(&floating, cx), ["f1", "f2"]);
    }

    fn t_panes(doc: &Entity<SpaceDoc>, cx: &mut TestAppContext) -> Vec<String> {
        doc.read_with(cx, |d, _| {
            d.tree(&Scope::Full)
                .map(|t| t.panes().into_iter().map(str::to_owned).collect())
                .unwrap_or_default()
        })
    }

    /// Espace illisible sans terminal vivant : réinitialisé, il en ouvre un (jamais d'écran vide).
    #[gpui::test]
    fn reset_without_terminals_relaunches(cx: &mut TestAppContext) {
        use crate::daemon_link::tests::{Fake, until, wait};
        let fake = Fake::new(cx, &[("ws:b", "{")], Vec::new());
        let link = fake.link(cx);
        let b = link.update(cx, |l, cx| l.doc("ws:b", "/r/b", false, cx));
        until(cx, "b lu", |cx| {
            b.read_with(cx, |d, _| d.read_only().is_some())
        });
        assert_eq!(fake.asked("TerminalCreate"), 0, "lecture seule : aucun");
        let reset = b.update(cx, |d, cx| d.reset(cx));
        assert_eq!(wait(cx, reset), Ok(()));
        // Relu pendant la création (reconnexion, événement) : relance consommée, terminal en
        // cours compté ; aucun second.
        let load = b.update(cx, |d, cx| d.load(None, false, cx));
        until(cx, "terminal demandé et placé", |cx| {
            fake.asked("TerminalCreate") >= 1 && b.read_with(cx, |d, _| d.creating) == 0
        });
        wait(cx, load);
        cx.run_until_parked();
        assert_eq!(fake.asked("TerminalCreate"), 1, "un seul");
    }

    /// Écrite ailleurs depuis la lecture : `conflict`, rien d'écrit, toujours en lecture seule.
    #[gpui::test]
    fn reset_conflict_writes_nothing(cx: &mut TestAppContext) {
        use crate::daemon_link::tests::{Fake, in_space, registered, spaces, wait};
        let fake = Fake::new(cx, &[("ws:b", "{")], vec![in_space("x", "b")]);
        let link = fake.link(cx);
        let load = link.update(cx, |l, cx| l.load_docs(&spaces(&["ws:b"]), cx));
        wait(cx, load);
        let b = registered(&link, "ws:b", cx);
        fake.docs.lock().unwrap().get_mut("ws:b").unwrap().1 += 1;
        let reset = b.update(cx, |d, cx| d.reset(cx));
        assert_eq!(
            wait(cx, reset),
            Err("La disposition a changé : réessayez".to_owned())
        );
        assert_eq!(fake.docs.lock().unwrap()["ws:b"].0, "{");
        assert_eq!(
            b.read_with(cx, |d, _| d.read_only()),
            Some(ReadOnly::Unreadable)
        );
        assert_eq!(fake.asked("TerminalKill"), 0);
    }

    /// Hors ligne, ou démon trop ancien (connecté) : refusé, rien demandé au démon, lecture seule
    /// gardée.
    #[gpui::test]
    fn reset_refused_offline_or_old_daemon(cx: &mut TestAppContext) {
        use crate::daemon_link::tests::{Fake, wait};
        let fake = Fake::new(cx, &[], Vec::new());
        for (format, json, conn, error) in [
            (
                Format::V2,
                "{",
                None,
                "Démon déconnecté : la disposition n'a pas été réinitialisée",
            ),
            (
                Format::Bare,
                TABS,
                Some(fake.conn.clone()),
                "Démon trop ancien : redémarrez le démon",
            ),
        ] {
            let t = load(cx, format, json, &["a", "b", "c", "d"]);
            t.doc.update(cx, |d, _| d.conn = conn);
            let before = t.doc.read_with(cx, |d, _| d.read_only());
            assert!(before.is_some());
            let reset = t.doc.update(cx, |d, cx| d.reset(cx));
            assert_eq!(wait(cx, reset), Err(error.to_owned()));
            cx.run_until_parked();
            assert_eq!(*fake.asked.lock().unwrap(), Vec::<String>::new());
            assert_eq!(t.doc.read_with(cx, |d, _| d.read_only()), before);
        }
    }

    /// Lisible, ou plus récent : refusé, rien d'écrit.
    #[gpui::test]
    fn reset_refused_unless_unreadable(cx: &mut TestAppContext) {
        use crate::daemon_link::tests::{CLEAN_B, Fake, in_space, registered, spaces, wait};
        let docs = [("ws:b", CLEAN_B), ("ws:c", r#"{"v":3,"tabs":[]}"#)];
        let fake = Fake::new(cx, &docs, vec![in_space("x", "b")]);
        let link = fake.link(cx);
        let load = link.update(cx, |l, cx| l.load_docs(&spaces(&["ws:b", "ws:c"]), cx));
        wait(cx, load);
        for (name, error) in [
            (
                "ws:b",
                "La disposition de cet espace est lisible : rien à réinitialiser",
            ),
            (
                "ws:c",
                "Disposition d'une version plus récente : mettez Nyris à jour",
            ),
        ] {
            let doc = registered(&link, name, cx);
            let reset = doc.update(cx, |d, cx| d.reset(cx));
            assert_eq!(wait(cx, reset), Err(error.to_owned()), "{name}");
        }
        cx.run_until_parked();
        assert_eq!(
            fake.asked("LayoutSet:ws:b") + fake.asked("LayoutSet:ws:c"),
            0
        );
    }
}
