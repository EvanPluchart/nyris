//! Onglets : document de disposition v2, partagé par la CLI et l'app (spec J4 §5.2).
//!
//! `{"v": 2, "tabs": [{"id", "tree", "title"?, "label"?, "color"?, "pinned"?, "zoomed"?, "window"?,
//! "unread"?}], "active"?, "mru"?}` ; `tree` est un arbre de `layout`. Un arbre nu se lit comme un seul
//! onglet. Clés inconnues gardées (racine, onglet).
//!
//! Ordre des onglets et partition des épinglés repris d'Orca (MIT, commit aa011193),
//! `src/shared/workspace-layout/tab-groups/tab-order.ts` : `insertTabIdIntoOrder`,
//! `partitionPinnedTabOrder`, `pinnedRunEnd`.

use nyris_protocol::v1;
use serde_json::{Map, Value};

use crate::layout::{self, Axis, LayoutError, Node};

/// Version écrite (`"v"`), la plus haute que ce client sait lire et écrire.
pub const DOC_VERSION: u32 = 2;
/// Onglets par document au plus : seuls les gestes sont refusés au-delà, jamais la lecture.
pub const MAX_TABS: usize = 200;
/// Panneaux par onglet au plus, même règle.
pub const MAX_PANES: usize = 64;
/// Onglets gardés dans `mru`.
pub const MRU_LEN: usize = 30;
/// Couleurs d'onglet, par nom, dans l'ordre d'Orca (`TabColorPickerRow.tsx`).
pub const TAB_COLORS: [&str; 9] = [
    "blue", "purple", "pink", "red", "orange", "yellow", "green", "teal", "gray",
];

/// Teintes d'Orca, dans l'ordre de `TAB_COLORS` (`TabColorPickerRow.tsx:25-79`).
const TAB_HEX: [u32; 9] = [
    0x3b82f6, 0xa855f7, 0xec4899, 0xef4444, 0xf97316, 0xeab308, 0x22c55e, 0x14b8a6, 0x9ca3af,
];

/// Nom de couleur connu (casse ignorée) ; tout le reste, hexadécimal compris : `None`.
pub fn clean_color(s: &str) -> Option<&'static str> {
    TAB_COLORS.into_iter().find(|c| c.eq_ignore_ascii_case(s))
}

/// Couleur d'onglet la plus proche (distance RVB au carré) de `#rgb` ou `#rrggbb` ; autre chose :
/// `None`.
pub fn nearest_color(hex: &str) -> Option<&'static str> {
    let digits = hex.strip_prefix('#')?;
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let rgb = match digits.len() {
        3 => digits.chars().fold(0, |rgb, c| {
            let n = c.to_digit(16).unwrap_or(0);
            rgb << 8 | n << 4 | n
        }),
        6 => u32::from_str_radix(digits, 16).ok()?,
        _ => return None,
    };
    let channels = |c: u32| [c >> 16 & 0xff, c >> 8 & 0xff, c & 0xff].map(i64::from);
    let distance = |c: u32| -> i64 {
        channels(c)
            .iter()
            .zip(channels(rgb))
            .map(|(a, b)| (a - b).pow(2))
            .sum()
    };
    let at = (0..TAB_HEX.len()).min_by_key(|&i| distance(TAB_HEX[i]))?;
    Some(TAB_COLORS[at])
}

/// Côté d'une feuille où l'on dépose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    /// Axe de la scission, et vrai si le dépôt va avant la cible.
    fn axis(self) -> (Axis, bool) {
        match self {
            Side::Left => (Axis::H, true),
            Side::Right => (Axis::H, false),
            Side::Top => (Axis::V, true),
            Side::Bottom => (Axis::V, false),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: String,
    pub tree: Node,
    /// Titre choisi.
    pub title: Option<String>,
    /// Titre fourni à la création (`defaultTabs`, `nyris term new --title`).
    pub label: Option<String>,
    pub color: Option<&'static str>,
    pub pinned: bool,
    /// Panneau agrandi.
    pub zoomed: Option<String>,
    /// Fenêtre d'onglets qui le montre.
    pub window: Option<String>,
    /// Sonnerie pendant qu'il était caché.
    pub unread: bool,
    extra: Map<String, Value>,
}

impl Tab {
    pub fn new(id: impl Into<String>, tree: Node) -> Self {
        Tab {
            id: id.into(),
            tree,
            title: None,
            label: None,
            color: None,
            pinned: false,
            zoomed: None,
            window: None,
            unread: false,
            extra: Map::new(),
        }
    }

    /// Fenêtre d'onglets qui le tient : sa clé `window` si `live` la dit vivante ; sinon `None`, la
    /// fenêtre complète.
    pub fn scope(&self, live: &dyn Fn(&str) -> bool) -> Option<&str> {
        self.window.as_deref().filter(|w| live(w))
    }

    pub fn can_split(&self) -> bool {
        self.tree.leaf_ids().len() < MAX_PANES
    }

    /// Sorte de la feuille active (sinon de la première) : `"terminal"`, ou celle de la vue.
    pub fn kind(&self) -> &str {
        let leaf = self
            .tree
            .active_leaf()
            .or_else(|| self.tree.leaf_ids().first().copied());
        leaf.and_then(|l| self.tree.view_kind(l))
            .unwrap_or("terminal")
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doc {
    /// Dans l'ordre de la barre, épinglés d'abord.
    pub tabs: Vec<Tab>,
    /// Onglet actif de la fenêtre complète.
    pub active: Option<String>,
    /// Du plus ancien au plus récent, `MRU_LEN` au plus.
    pub mru: Vec<String>,
    extra: Map<String, Value>,
}

/// Onglet d'un terminal : déterministe, deux clients qui adoptent le même orphelin convergent.
pub fn tab_id_for(terminal: &str) -> String {
    format!("t-{terminal}")
}

/// Document enregistré ; `None` si vide. Version trop récente (dont un groupe d'onglets dans un
/// arbre, J9) : `TooNew` ; illisible ou de forme inconnue : `Unreadable`. Les feuilles de vue
/// (`{"view", "id"}`) se lisent. Les bornes ne sont jamais vérifiées ici.
pub fn parse_doc(json: &str) -> Result<Option<Doc>, LayoutError> {
    if json.trim().is_empty() {
        return Ok(None);
    }
    let value: Value =
        serde_json::from_str(json).map_err(|e| LayoutError::Unreadable(e.to_string()))?;
    let version = layout::version_of(&value);
    if version > DOC_VERSION {
        return Err(LayoutError::TooNew(version));
    }
    let mut root = match value {
        Value::Object(root) if root.contains_key("tabs") => root,
        bare => {
            let tree = tree_from(bare)?;
            let id = tab_id_for(tree.leaf_ids()[0]);
            return Ok(Some(Doc {
                tabs: vec![Tab::new(id.clone(), tree)],
                active: Some(id),
                ..Doc::default()
            }));
        }
    };
    root.remove("v");
    let tabs = take(&mut root, "tabs", |v| match v {
        Value::Array(tabs) => Some(tabs),
        _ => None,
    })?
    .unwrap_or_default();
    let mut doc = Doc {
        tabs: Vec::with_capacity(tabs.len()),
        active: take(&mut root, "active", string)?,
        mru: take(&mut root, "mru", |v| serde_json::from_value(v).ok())?.unwrap_or_default(),
        extra: root,
    };
    for tab in tabs {
        let mut tab = tab_from(tab)?;
        // Identifiant en double : le premier le garde, les suivants sont renommés.
        tab.id = doc.free_id(&tab.id);
        doc.tabs.push(tab);
    }
    Ok(Some(doc))
}

fn tab_from(value: Value) -> Result<Tab, LayoutError> {
    let Value::Object(mut object) = value else {
        return Err(malformed("onglet"));
    };
    let id = take(&mut object, "id", string)?.ok_or_else(|| malformed("id"))?;
    let tree = tree_from(object.remove("tree").ok_or_else(|| malformed("tree"))?)?;
    let stored = take(&mut object, "color", string)?;
    let color = stored.as_deref().and_then(clean_color);
    if let (None, Some(stored)) = (color, stored) {
        // Nom inconnu (couleur d'une version future) : aucune ici, mais gardé tel quel à l'écriture.
        object.insert("color".into(), stored.into());
    }
    Ok(Tab {
        id,
        tree,
        title: take(&mut object, "title", string)?,
        label: take(&mut object, "label", string)?,
        color,
        pinned: take(&mut object, "pinned", |v| v.as_bool())?.unwrap_or(false),
        zoomed: take(&mut object, "zoomed", string)?,
        window: take(&mut object, "window", string)?,
        unread: take(&mut object, "unread", |v| v.as_bool())?.unwrap_or(false),
        extra: object,
    })
}

/// Arbre d'un onglet ; un nœud `{"tabs": …}` (groupe, J9) en fait un document v3.
fn tree_from(value: Value) -> Result<Node, LayoutError> {
    fn has_group(value: &Value) -> bool {
        value.get("tabs").is_some()
            || value
                .get("children")
                .and_then(Value::as_array)
                .is_some_and(|c| c.iter().any(has_group))
    }
    if has_group(&value) {
        return Err(LayoutError::TooNew(DOC_VERSION + 1));
    }
    layout::tree_from(value)
}

/// Clé connue `key`, retirée de `object` ; `null` vaut absente ; de mauvais type : illisible.
fn take<T>(
    object: &mut Map<String, Value>,
    key: &str,
    read: impl FnOnce(Value) -> Option<T>,
) -> Result<Option<T>, LayoutError> {
    object
        .remove(key)
        .filter(|v| !v.is_null())
        .map(|v| read(v).ok_or_else(|| malformed(key)))
        .transpose()
}

fn string(value: Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s),
        _ => None,
    }
}

fn malformed(what: &str) -> LayoutError {
    LayoutError::Unreadable(format!("{what} mal formé"))
}

/// Toujours `"v": 2` ; clés absentes ou fausses omises ; clés inconnues gardées, les connues l'emportent.
pub fn to_json_doc(doc: &Doc) -> String {
    let mut root = Map::new();
    root.insert("v".into(), DOC_VERSION.into());
    root.insert(
        "tabs".into(),
        doc.tabs.iter().map(tab_value).collect::<Vec<_>>().into(),
    );
    if let Some(active) = &doc.active {
        root.insert("active".into(), active.as_str().into());
    }
    root.insert("mru".into(), doc.mru.clone().into());
    keep(&mut root, &doc.extra);
    Value::Object(root).to_string()
}

fn tab_value(tab: &Tab) -> Value {
    let mut object = Map::new();
    object.insert("id".into(), tab.id.as_str().into());
    object.insert("tree".into(), layout::to_value(&tab.tree));
    let color = tab.color.map(str::to_owned);
    for (key, value) in [
        ("title", &tab.title),
        ("label", &tab.label),
        ("color", &color),
        ("zoomed", &tab.zoomed),
        ("window", &tab.window),
    ] {
        if let Some(value) = value {
            object.insert(key.into(), value.as_str().into());
        }
    }
    for (key, on) in [("pinned", tab.pinned), ("unread", tab.unread)] {
        if on {
            object.insert(key.into(), true.into());
        }
    }
    keep(&mut object, &tab.extra);
    Value::Object(object)
}

fn keep(object: &mut Map<String, Value>, extra: &Map<String, Value>) {
    for (key, value) in extra {
        object.entry(key).or_insert_with(|| value.clone());
    }
}

/// `layout::reconcile` sur tous les onglets à la fois (un terminal d'un onglet caché n'est donc pas
/// adopté une seconde fois) : (1) retire de chaque onglet les panneaux absents de la liste ou sortis
/// avec 0, un onglet vidé disparaît (les vues restent toujours : un onglet de vues n'est jamais
/// vidé) ; (2) un terminal vivant absent de tous les onglets devient un onglet en fin de barre, avec
/// ses titre et couleur de création, dans l'ordre de la liste ; (3) une feuille active par onglet,
/// `zoomed` d'une feuille absente (ou d'un onglet d'une feuille) effacé, `active` retombé sur le
/// plus récent de `mru` (sinon le premier), `mru` purgé. `None` sans onglet. Rend aussi les terminaux sortis avec 0 retirés, comme
/// `reconcile`.
pub fn reconcile_doc(
    doc: Option<Doc>,
    terminals: &[v1::TerminalInfo],
) -> (Option<Doc>, Vec<String>) {
    let mut doc = doc.unwrap_or_default();
    let mut finished = Vec::new();
    doc.tabs
        .retain_mut(|tab| !layout::drop_gone(&mut tab.tree, terminals, &mut finished));
    let mut present: Vec<String> = doc
        .tabs
        .iter()
        .flat_map(|t| t.tree.panes())
        .map(str::to_owned)
        .collect();
    for t in terminals {
        if t.exited
            || (t.background && t.workspace_id.is_empty())
            || present.contains(&t.terminal_id)
        {
            continue;
        }
        // Plafond : un terminal de plus (onglets par défaut d'un dépôt) reste hors du document.
        // ponytail: adopté en silence au rechargement qui suit la fermeture d'un onglet (vivant,
        // compté par « Ressources ») ; un toast « 200 onglets au plus » si on le voit arriver.
        if !doc.can_add_tab() {
            break;
        }
        let id = doc.free_id(&tab_id_for(&t.terminal_id));
        doc.insert_tab(
            new_tab(id, &t.terminal_id, Some(&t.tab_title), Some(&t.tab_color)),
            false,
        );
        present.push(t.terminal_id.clone());
    }
    if doc.tabs.is_empty() {
        return (None, finished);
    }
    for tab in &mut doc.tabs {
        tab.tree.ensure_active();
        let leaves = tab.tree.leaf_ids();
        if tab
            .zoomed
            .as_deref()
            .is_some_and(|z| leaves.len() < 2 || !leaves.contains(&z))
        {
            tab.zoomed = None;
        }
    }
    doc.settle();
    (Some(doc), finished)
}

/// Onglet `id` du seul terminal `terminal`, actif ; titre et couleur nettoyés.
fn new_tab(id: String, terminal: &str, label: Option<&str>, color: Option<&str>) -> Tab {
    let mut tab = Tab::new(id, layout::add_pane(None, terminal));
    tab.label = label.and_then(layout::clean_title);
    tab.color = color.and_then(clean_color);
    tab
}

impl Doc {
    pub fn tab(&self, id: &str) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn tab_mut(&mut self, id: &str) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.tab(self.active.as_deref()?)
    }

    /// Onglet qui montre la feuille `leaf` (terminal ou vue).
    pub fn tab_of(&self, leaf: &str) -> Option<&str> {
        self.tabs
            .iter()
            .find(|t| t.tree.leaf_ids().contains(&leaf))
            .map(|t| t.id.as_str())
    }

    /// Retire la feuille `leaf` de son onglet et la rend, clés libres comprises ; l'onglet vidé
    /// disparaît, son `zoomed` sur elle est effacé.
    pub fn take_leaf(&mut self, leaf: &str) -> Option<Node> {
        let id = self.tab_of(leaf)?.to_owned();
        let tab = self.tab_mut(&id)?;
        let node = tab.tree.find_leaf(leaf)?.clone();
        // Le zoom tombe avec sa feuille, et sous deux feuilles : un arbre qui repousse ne cache
        // jamais le panneau neuf (invariant de `toggle_zoom`).
        if tab.zoomed.as_deref() == Some(leaf) || tab.tree.leaf_ids().len() <= 2 {
            tab.zoomed = None;
        }
        if tab.tree.remove(leaf) == Some(None) {
            self.remove_tab(&id);
        }
        Some(node)
    }

    /// `from` et `into` tiennent ensemble en `MAX_PANES` feuilles (un onglet absent : aucune).
    pub fn can_merge(&self, from: &str, into: &str) -> bool {
        let leaves = |t: &str| self.tab(t).map_or(0, |t| t.tree.leaf_ids().len());
        leaves(from) + leaves(into) <= MAX_PANES
    }

    /// Onglet `from` fondu dans `into` : son arbre, tel quel, à côté de la feuille `target` ; sa
    /// feuille active devient celle de `into`, qui devient l'actif ; `from` purgé de `mru`, `zoomed`
    /// de `into` effacé. Faux (rien ne change) si `from == into`, si l'un manque, si `target` n'est
    /// pas dans `into` ou si le total dépasse `MAX_PANES`.
    pub fn merge_tab(
        &mut self,
        from: &str,
        into: &str,
        target: &str,
        side: Side,
        live: &dyn Fn(&str) -> bool,
    ) -> bool {
        let Some(dest) = self.tab(into) else {
            return false;
        };
        if from == into || !dest.tree.leaf_ids().contains(&target) || !self.can_merge(from, into) {
            return false;
        }
        let Some(source) = self.remove_tab(from) else {
            return false;
        };
        let active = source.tree.active_leaf().map(str::to_owned);
        let (axis, before) = side.axis();
        let Some(dest) = self.tab_mut(into) else {
            return false;
        };
        dest.tree.insert_at(target, source.tree, axis, before);
        if let Some(active) = active.or_else(|| dest.tree.active_leaf().map(str::to_owned)) {
            dest.tree.mark_active(Some(&active));
        }
        dest.zoomed = None;
        self.show(into, live);
        true
    }

    /// Feuille `leaf` déplacée à côté de `target` (onglet `into`), active, `into` actif ; son onglet
    /// vidé disparaît. Faux (rien ne change) si `leaf == target`, si l'une manque, si `target` n'est
    /// pas dans `into` ou si `into` dépasserait `MAX_PANES`.
    pub fn move_leaf(
        &mut self,
        leaf: &str,
        into: &str,
        target: &str,
        side: Side,
        live: &dyn Fn(&str) -> bool,
    ) -> bool {
        let Some(dest) = self.tab(into) else {
            return false;
        };
        let Some(source) = self.tab_of(leaf) else {
            return false;
        };
        let grows = source != into;
        if leaf == target
            || !dest.tree.leaf_ids().contains(&target)
            || (grows && dest.tree.leaf_ids().len() >= MAX_PANES)
        {
            return false;
        }
        let Some(node) = self.take_leaf(leaf) else {
            return false;
        };
        let (axis, before) = side.axis();
        let Some(dest) = self.tab_mut(into) else {
            return false;
        };
        dest.tree.insert_at(target, node, axis, before);
        dest.tree.mark_active(Some(leaf));
        dest.zoomed = None;
        self.show(into, live);
        true
    }

    /// Feuille `leaf` sortie dans un onglet neuf, actif, à la place `at` bornée à la partition des
    /// non-épinglés, sinon juste après son onglet ; rend son identifiant : `tab_id_for(leaf)` (suffixé
    /// s'il est pris) pour un terminal, `t-` + un UUIDv7 neuf pour une vue (pré-vol C18 : une vue
    /// sortie deux fois ne reprend jamais un identifiant). Refusé si la feuille est seule dans son
    /// onglet ou au-delà de `MAX_TABS`.
    pub fn leaf_to_tab(
        &mut self,
        leaf: &str,
        at: Option<usize>,
        live: &dyn Fn(&str) -> bool,
    ) -> Option<String> {
        let source = self.tab_of(leaf)?.to_owned();
        if !self.can_add_tab() || self.tab(&source)?.tree.leaf_ids().len() < 2 {
            return None;
        }
        let window = self.tab(&source)?.window.clone();
        let mut node = self.take_leaf(leaf)?;
        node.mark_active(Some(leaf));
        let id = match node {
            Node::View { .. } => format!("t-{}", uuid::Uuid::now_v7()),
            _ => self.free_id(&tab_id_for(leaf)),
        };
        let after = self.position(&source).map_or(self.tabs.len(), |p| p + 1);
        let at = at
            .unwrap_or(after)
            .clamp(self.pinned_end(), self.tabs.len());
        let mut tab = Tab::new(id.clone(), node);
        tab.window = window;
        self.tabs.insert(at, tab);
        self.show(&id, live);
        Some(id)
    }

    /// Pose ou retire le zoom de la feuille `leaf` de l'onglet `tab` ; refusé sous deux feuilles.
    pub fn toggle_zoom(&mut self, tab: &str, leaf: &str) -> bool {
        let Some(t) = self.tab_mut(tab) else {
            return false;
        };
        let leaves = t.tree.leaf_ids();
        if leaves.len() < 2 || !leaves.contains(&leaf) {
            return false;
        }
        t.zoomed = match t.zoomed.as_deref() == Some(leaf) {
            true => None,
            false => Some(leaf.to_owned()),
        };
        true
    }

    /// Onglet suivant (ou précédent) de la sorte de l'onglet `from` (le montré), dans l'ordre de la
    /// barre, en boucle ; `None` s'il est seul de sa sorte ou absent (Orca `tab-type-cycle.ts:112`).
    pub fn next_same_kind(
        &self,
        from: &str,
        forward: bool,
        live: &dyn Fn(&str) -> bool,
    ) -> Option<&str> {
        let active = self.tab(from)?;
        let same: Vec<&Tab> = self
            .tabs_in(active.scope(live), live)
            .into_iter()
            .filter(|t| t.kind() == active.kind())
            .collect();
        let n = same.len();
        if n <= 1 {
            return None;
        }
        let at = same.iter().position(|t| t.id == active.id)?;
        let next = (if forward { at + 1 } else { at + n - 1 }) % n;
        Some(same[next].id.as_str())
    }

    pub fn can_add_tab(&self) -> bool {
        self.tabs.len() < MAX_TABS
    }

    /// Fin de la suite d'épinglés en tête (Orca `pinnedRunEnd`).
    fn pinned_end(&self) -> usize {
        self.tabs
            .iter()
            .position(|t| !t.pinned)
            .unwrap_or(self.tabs.len())
    }

    /// `base` s'il est libre, sinon le premier libre de `base-2`, `base-3`…
    fn free_id(&self, base: &str) -> String {
        (1..)
            .map(|n| match n {
                1 => base.to_owned(),
                n => format!("{base}-{n}"),
            })
            .find(|id| self.tab(id).is_none())
            .expect("un identifiant libre")
    }

    fn position(&self, id: &str) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    /// Orca `insertTabIdIntoOrder` sans ancre : en fin de sa partition (épinglé : après les épinglés).
    pub fn insert_tab(&mut self, tab: Tab, activate: bool) {
        let at = if tab.pinned {
            self.pinned_end()
        } else {
            self.tabs.len()
        };
        let id = tab.id.clone();
        self.tabs.insert(at, tab);
        if activate {
            self.activate(&id);
        }
    }

    /// Rend `id` actif, le plus récent de `mru` (borné à `MRU_LEN`), et efface son non-lu. Faux s'il
    /// est absent.
    pub fn activate(&mut self, id: &str) -> bool {
        let Some(tab) = self.tab_mut(id) else {
            return false;
        };
        tab.unread = false;
        self.active = Some(id.to_owned());
        self.mru.retain(|m| m != id);
        self.mru.push(id.to_owned());
        let over = self.mru.len().saturating_sub(MRU_LEN);
        self.mru.drain(..over);
        true
    }

    /// Onglets de la fenêtre `window` (`None` : la complète), dans l'ordre de la barre.
    pub fn tabs_in(&self, window: Option<&str>, live: &dyn Fn(&str) -> bool) -> Vec<&Tab> {
        self.tabs
            .iter()
            .filter(|t| t.scope(live) == window)
            .collect()
    }

    /// Onglet montré par la fenêtre `window`.
    pub fn shown_in(
        &self,
        window: Option<&str>,
        preferred: Option<&str>,
        live: &dyn Fn(&str) -> bool,
    ) -> Option<&Tab> {
        let tabs = self.tabs_in(window, live);
        let find = |id: &str| tabs.iter().find(|t| t.id == id).copied();
        preferred
            .and_then(find)
            .or_else(|| self.mru.iter().rev().find_map(|id| find(id)))
            .or_else(|| tabs.first().copied())
    }

    /// `mru` et non-lu comme `activate`, `active` inchangé.
    pub fn touch(&mut self, id: &str) -> bool {
        let active = self.active.clone();
        let found = self.activate(id);
        self.active = active;
        found
    }

    /// `activate` si l'onglet est de la complète, sinon `touch`.
    pub fn show(&mut self, id: &str, live: &dyn Fn(&str) -> bool) -> bool {
        match self.tab(id).map(|t| t.scope(live).is_none()) {
            Some(true) => self.activate(id),
            Some(false) => self.touch(id),
            None => false,
        }
    }

    /// Pose ou retire la clé `window`.
    pub fn set_window(
        &mut self,
        tab: &str,
        window: Option<&str>,
        live: &dyn Fn(&str) -> bool,
    ) -> bool {
        let Some(t) = self.tab_mut(tab) else {
            return false;
        };
        if t.window.as_deref() == window {
            return false;
        }
        t.window = window.map(str::to_owned);
        match window {
            None => {
                self.activate(tab);
            }
            Some(_) if self.active.as_deref() == Some(tab) => {
                self.active = self.shown_in(None, None, live).map(|t| t.id.clone());
            }
            Some(_) => {}
        }
        true
    }

    /// Retire l'onglet `id` ; l'actif retombe comme dans `reconcile_doc`.
    pub fn remove_tab(&mut self, id: &str) -> Option<Tab> {
        let tab = self.tabs.remove(self.position(id)?);
        self.settle();
        Some(tab)
    }

    /// Déplace `id` à la place `to`, bornée à sa partition (épinglés ou non).
    pub fn move_tab(&mut self, id: &str, to: usize) {
        let Some(at) = self.position(id) else {
            return;
        };
        let tab = self.tabs.remove(at);
        let end = self.pinned_end();
        let to = if tab.pinned {
            to.min(end)
        } else {
            to.clamp(end, self.tabs.len())
        };
        self.tabs.insert(to, tab);
    }

    /// Orca `partitionPinnedTabOrder` : épinglés, puis `id`, puis les autres ; épinglé, il finit donc
    /// les épinglés, désépinglé, il ouvre les autres.
    pub fn set_pinned(&mut self, id: &str, pinned: bool) {
        let Some(at) = self.position(id) else {
            return;
        };
        let mut tab = self.tabs.remove(at);
        tab.pinned = pinned;
        let (mut order, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.tabs)
            .into_iter()
            .partition(|t| t.pinned);
        order.push(tab);
        order.extend(rest);
        self.tabs = order;
    }

    /// Titre choisi (`clean_title`) ; vide ou `None` : retiré.
    pub fn set_title(&mut self, id: &str, title: Option<&str>) {
        if let Some(tab) = self.tab_mut(id) {
            tab.title = title.and_then(layout::clean_title);
        }
    }

    /// Couleur (`clean_color`) ; inconnue ou `None` : aucune.
    pub fn set_color(&mut self, id: &str, color: Option<&str>) {
        if let Some(tab) = self.tab_mut(id) {
            tab.color = color.and_then(clean_color);
            tab.extra.remove("color");
        }
    }

    /// Marque `id` non lu ; vrai seulement s'il ne l'était pas, jamais sur l'onglet actif.
    pub fn set_unread(&mut self, id: &str) -> bool {
        if self.active.as_deref() == Some(id) {
            return false;
        }
        match self.tab_mut(id) {
            Some(tab) if !tab.unread => {
                tab.unread = true;
                true
            }
            _ => false,
        }
    }

    /// `mru` purgé des onglets disparus ; `active` absent ou disparu : le plus récent de `mru` sans
    /// clé `window`, sinon le premier sans clé, sinon le plus récent de `mru`, sinon le premier.
    /// Approximation sans les fenêtres vivantes : la portée exacte se lit par `shown_in`.
    fn settle(&mut self) {
        let tabs = &self.tabs;
        self.mru.retain(|id| tabs.iter().any(|t| &t.id == id));
        if self.active.as_deref().and_then(|a| self.tab(a)).is_none() {
            let bare = |id: &str| tabs.iter().any(|t| t.id == id && t.window.is_none());
            self.active = self
                .mru
                .iter()
                .rev()
                .find(|id| bare(id))
                .or(tabs.iter().find(|t| t.window.is_none()).map(|t| &t.id))
                .or(self.mru.last())
                .or(tabs.first().map(|t| &t.id))
                .cloned();
        }
    }
}

/// Onglet `tab_id_for(terminal)` (suffixé s'il est pris) du seul terminal `terminal`, en fin de barre,
/// actif (⌘T et `nyris term new`). Terminal déjà dans un onglet (nouvel essai après `conflict`, autre
/// client) : cet onglet est seulement activé.
pub fn add_tab(doc: Option<Doc>, terminal: &str, label: Option<&str>, color: Option<&str>) -> Doc {
    let mut doc = doc.unwrap_or_default();
    if let Some(id) = doc.tab_of(terminal).map(str::to_owned) {
        doc.activate(&id);
        return doc;
    }
    let id = doc.free_id(&tab_id_for(terminal));
    doc.insert_tab(new_tab(id, terminal, label, color), true);
    doc
}

impl Node {
    /// Feuille `id` (terminal ou vue).
    pub fn find_leaf(&self, id: &str) -> Option<&Node> {
        match self {
            Node::Split { children, .. } => children.iter().find_map(|c| c.find_leaf(id)),
            leaf => (leaf.leaf_id() == Some(id)).then_some(leaf),
        }
    }

    /// Sous-arbre `sub` placé tel quel à côté de la feuille `target`, côté `side` (gauche / droite :
    /// axe `H`, sinon `V` ; avant pour gauche / haut) : frère si le parent va dans ce sens (ses tailles
    /// oubliées), sinon scission imbriquée à la place de la cible. Faux si la cible manque. Les
    /// feuilles actives ne sont pas touchées : à l'appelant d'en laisser une.
    pub fn insert_subtree(&mut self, target: &str, sub: Node, side: Side) -> bool {
        let (axis, before) = side.axis();
        self.insert_at(target, sub, axis, before)
    }

    /// Toutes les tailles retirées, récursivement ; vrai si une a changé.
    pub fn equalize(&mut self) -> bool {
        let Node::Split {
            children,
            sizes,
            extra,
            ..
        } = self
        else {
            return false;
        };
        let mut changed = sizes.take().is_some() | extra.remove("sizes").is_some();
        for child in children {
            changed |= child.equalize();
        }
        changed
    }

    /// Feuille qui prend le focus quand `leaf` se ferme (Orca `pane-close-focus-successor.ts:5-28`) :
    /// celle du frère qui touche le bord libéré. `None` si `leaf` est seule ou absente.
    pub fn close_successor(&self, leaf: &str) -> Option<&str> {
        let Node::Split { axis, children, .. } = self else {
            return None;
        };
        let Some(i) = children.iter().position(|c| c.leaf_id() == Some(leaf)) else {
            return children.iter().find_map(|c| c.close_successor(leaf));
        };
        let mut node = children.get(if i == 0 { 1 } else { i - 1 })?;
        while let Node::Split {
            axis: own,
            children: nested,
            ..
        } = node
        {
            node = match own == axis && i != 0 {
                true => nested.last()?,
                false => nested.first()?,
            };
        }
        node.leaf_id()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{self, doc_version};
    use serde_json::json;

    fn doc(value: Value) -> Doc {
        parse_doc(&value.to_string()).unwrap().unwrap()
    }

    fn ids(doc: &Doc) -> Vec<&str> {
        doc.tabs.iter().map(|t| t.id.as_str()).collect()
    }

    /// Onglet `id` qui porte le seul panneau `terminal`, actif.
    fn tab(id: &str, terminal: &str) -> Value {
        json!({ "id": id, "tree": { "terminal": terminal, "active": true } })
    }

    fn info(id: &str) -> v1::TerminalInfo {
        v1::TerminalInfo {
            terminal_id: id.into(),
            ..Default::default()
        }
    }

    fn exited(id: &str, code: i32) -> v1::TerminalInfo {
        v1::TerminalInfo {
            exited: true,
            exit_code: Some(code),
            ..info(id)
        }
    }

    #[test]
    fn bare_tree_reads_as_one_tab() {
        let d = doc(json!({ "split": "h", "children": [
            { "terminal": "a" }, { "terminal": "b", "active": true },
        ]}));
        assert_eq!(ids(&d), ["t-a"]);
        assert_eq!(tab_id_for("a"), "t-a");
        assert_eq!(d.tabs[0].tree.panes(), ["a", "b"]);
        assert_eq!(d.tabs[0].tree.active(), Some("b"));
        assert_eq!(d.active.as_deref(), Some("t-a"));
        assert!(d.mru.is_empty());
        assert_eq!(parse_doc(" \n").unwrap(), None);
    }

    #[test]
    fn v2_round_trip_keeps_unknown_keys() {
        let d = doc(json!({ "x": 1, "tabs": [
            { "id": "t-a", "tree": { "terminal": "a", "active": true }, "x": [2], "pinned": true,
              "color": "green", "title": "Serveur", "label": "Dev", "zoomed": "a", "window": "w-1",
              "unread": true },
            tab("t-b", "b"),
        ], "active": "t-a", "mru": ["t-b", "t-a"] }));
        let a = &d.tabs[0];
        assert!(a.pinned && a.unread);
        assert_eq!(a.color, Some("green"));
        assert_eq!(a.title.as_deref(), Some("Serveur"));
        assert_eq!(a.label.as_deref(), Some("Dev"));
        assert_eq!(a.zoomed.as_deref(), Some("a"));
        assert_eq!(a.window.as_deref(), Some("w-1"));
        let json = to_json_doc(&d);
        let written: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(written["v"], 2);
        assert_eq!(written["x"], 1);
        assert_eq!(written["tabs"][0]["x"], json!([2]));
        assert_eq!(written["tabs"][1], tab("t-b", "b"));
        assert_eq!(parse_doc(&json).unwrap(), Some(d));
        // Couleur inconnue (version future) : aucune ici, gardée à l'écriture ; un geste la remplace.
        let mut d = doc(json!({ "tabs": [
            { "id": "t-a", "tree": { "terminal": "a" }, "color": "mauve", "title": null },
        ], "active": null }));
        assert_eq!(
            (d.tabs[0].color, &d.tabs[0].title, &d.active),
            (None, &None, &None)
        );
        let written: Value = serde_json::from_str(&to_json_doc(&d)).unwrap();
        assert_eq!(written["tabs"][0]["color"], "mauve");
        d.set_color("t-a", None);
        let written: Value = serde_json::from_str(&to_json_doc(&d)).unwrap();
        assert!(written["tabs"][0].get("color").is_none());
    }

    #[test]
    fn newer_and_nested_are_too_new() {
        let err = |v: Value| parse_doc(&v.to_string()).unwrap_err();
        assert_eq!(
            err(json!({ "v": 3, "tabs": [tab("t-a", "a")] })),
            LayoutError::TooNew(3)
        );
        let nested = json!({ "tabs": [{ "id": "t-a", "tree": { "split": "h", "children": [
            { "terminal": "a" }, { "tabs": [tab("t-b", "b")], "active": "t-b" },
        ]}}]});
        assert_eq!(err(nested), LayoutError::TooNew(3));
        let view = json!({ "tabs": [{ "id": "t-v", "tree": { "view": "editor", "id": "v-1" } }] });
        assert_eq!(doc(view).tab("t-v").unwrap().tree.leaf_ids(), ["v-1"]);
        // Arbre nu de vues seules : un onglet, sans panique.
        let bare = doc(json!({ "view": "chat", "id": "c" }));
        assert_eq!(ids(&bare), ["t-c"]);
        assert_eq!(LayoutError::TooNew(3).to_string(), "version 3 plus récente");
    }

    #[test]
    fn doc_version_levels() {
        assert_eq!(doc_version(""), 1);
        assert_eq!(doc_version(r#"{"terminal":"a"}"#), 1);
        assert_eq!(
            doc_version(&json!({ "tabs": [tab("t-a", "a")] }).to_string()),
            2
        );
        assert_eq!(doc_version(r#"{"v":7,"tabs":[]}"#), 7);
        assert_eq!(doc_version("]"), 1);
        // Avec `tabs`, jamais sous 2 ; `v` qui n'est pas un entier : trop récent.
        assert_eq!(doc_version(r#"{"v":1,"tabs":[]}"#), 2);
        assert_eq!(doc_version(r#"{"v":"3","tabs":[]}"#), u32::MAX);
        // `"v": null` vaut absent : arbre nu 1, à côté de `tabs` 2.
        assert_eq!(doc_version(r#"{"v":null,"terminal":"a"}"#), 1);
        assert_eq!(doc_version(r#"{"v":null,"tabs":[]}"#), 2);
        assert!(matches!(
            parse_doc(r#"{"v":3.0,"tabs":[]}"#),
            Err(LayoutError::TooNew(_))
        ));
    }

    #[test]
    fn hidden_tab_terminal_not_readopted() {
        let before = doc(json!({ "tabs": [tab("A", "a"), tab("B", "b")], "active": "A" }));
        let (after, finished) = reconcile_doc(Some(before.clone()), &[info("a"), info("b")]);
        assert_eq!(after, Some(before));
        assert!(finished.is_empty());
    }

    #[test]
    fn orphan_becomes_last_tab_with_hints() {
        let before = doc(json!({ "tabs": [tab("A", "a"), tab("B", "b")], "active": "A" }));
        let c = v1::TerminalInfo {
            tab_title: " Dev\u{7}".into(),
            tab_color: "Teal".into(),
            ..info("c")
        };
        let (after, _) = reconcile_doc(Some(before.clone()), &[info("a"), info("b"), c.clone()]);
        let after = after.unwrap();
        assert_eq!(ids(&after), ["A", "B", "t-c"]);
        let new = after.tab("t-c").unwrap();
        assert_eq!(new.label.as_deref(), Some("Dev"));
        assert_eq!(new.color, Some("teal"));
        assert_eq!(new.tree.active(), Some("c"));
        assert_eq!(after.active.as_deref(), Some("A"));
        let red = v1::TerminalInfo {
            tab_color: "#ff0000".into(),
            ..c
        };
        let (after, _) = reconcile_doc(Some(before), &[info("a"), info("b"), red]);
        assert_eq!(after.unwrap().tab("t-c").unwrap().color, None);
        // Document vide : le premier orphelin est actif ; sortis et `background` hors espace jamais
        // adoptés.
        let floating = v1::TerminalInfo {
            background: true,
            ..info("f")
        };
        let list = [info("x"), exited("z", 3), floating, info("y")];
        let (after, _) = reconcile_doc(None, &list);
        let after = after.unwrap();
        assert_eq!(ids(&after), ["t-x", "t-y"]);
        assert_eq!(after.active.as_deref(), Some("t-x"));
        assert_eq!(reconcile_doc(None, &[]), (None, vec![]));
    }

    /// Terminaux de l'espace au-delà de `MAX_TABS` (onglets par défaut d'un fichier du dépôt) : laissés
    /// hors du document, jamais un onglet de trop.
    #[test]
    fn adoption_stops_at_max_tabs() {
        let list: Vec<_> = (0..MAX_TABS - 1).map(|i| info(&format!("a{i}"))).collect();
        let (full, _) = reconcile_doc(None, &list);
        let extra = (0..5).map(|i| info(&format!("b{i}")));
        let more: Vec<v1::TerminalInfo> = list.iter().cloned().chain(extra).collect();
        let after = reconcile_doc(full, &more).0.unwrap();
        assert_eq!(after.tabs.len(), MAX_TABS);
        assert_eq!(after.tabs.last().unwrap().id, "t-b0");
    }

    #[test]
    fn exit_zero_removes_tab_and_falls_back_to_mru() {
        let before = doc(json!({ "tabs": [
            { "id": "A", "tree": { "split": "h", "children": [
                { "terminal": "a", "active": true }, { "terminal": "c" },
            ]}},
            tab("B", "b"),
            tab("C", "c"),
        ], "active": "C", "mru": ["A", "B", "C"] }));
        let (after, finished) = reconcile_doc(
            Some(before.clone()),
            &[info("a"), info("b"), exited("c", 0)],
        );
        let after = after.unwrap();
        assert_eq!(ids(&after), ["A", "B"]);
        assert_eq!(after.tabs[0].tree.panes(), ["a"]);
        assert_eq!(after.active.as_deref(), Some("B"));
        assert_eq!(after.mru, ["A", "B"]);
        assert_eq!(finished, ["c"]);
        let (after, finished) = reconcile_doc(
            Some(before.clone()),
            &[info("a"), info("b"), exited("c", 3)],
        );
        assert_eq!(after, Some(before));
        assert!(finished.is_empty());
    }

    /// Terminal sorti avec 0 puis relancé par le démon sous le même identifiant, alors que son onglet
    /// `t-c` vit encore (il porte `d`) : le nouvel onglet est `t-c-2`.
    #[test]
    fn relaunched_orphan_gets_a_free_id() {
        let before = doc(
            json!({ "tabs": [{ "id": "t-c", "tree": { "split": "h", "children": [
                { "terminal": "c", "active": true }, { "terminal": "d" },
            ]}}]}),
        );
        let (after, finished) = reconcile_doc(Some(before), &[exited("c", 0), info("d")]);
        assert_eq!(finished, ["c"]);
        let (after, _) = reconcile_doc(after, &[info("c"), info("d")]);
        let after = after.unwrap();
        assert_eq!(ids(&after), ["t-c", "t-c-2"]);
        assert_eq!(after.tab("t-c-2").unwrap().tree.panes(), ["c"]);
        // Même règle à la lecture : le premier garde l'identifiant.
        let twice = doc(json!({ "tabs": [tab("t-a", "a"), tab("t-a", "b"), tab("t-a", "c")] }));
        assert_eq!(ids(&twice), ["t-a", "t-a-2", "t-a-3"]);
    }

    /// Nouvel essai de `nyris term new` après `conflict` : un autre client a déjà adopté `x`.
    #[test]
    fn add_tab_is_idempotent() {
        let adopted = add_tab(add_tab(None, "x", None, None).into(), "y", None, None);
        let again = add_tab(Some(adopted.clone()), "x", Some("Dev"), None);
        assert_eq!(ids(&again), ["t-x", "t-y"]);
        assert_eq!(again.active.as_deref(), Some("t-x"));
        assert_eq!(again.tab("t-x"), adopted.tab("t-x"));
        // Identifiant pris par un onglet qui ne montre plus `x` : suffixé.
        let mut moved = adopted;
        moved.tab_mut("t-x").unwrap().tree = layout::add_pane(None, "z");
        assert_eq!(
            ids(&add_tab(Some(moved), "x", None, None)),
            ["t-x", "t-y", "t-x-2"]
        );
    }

    #[test]
    fn one_active_leaf_per_tab() {
        let before = doc(
            json!({ "tabs": [{ "id": "A", "tree": { "split": "v", "children": [
                { "terminal": "a" }, { "terminal": "b" },
            ]}}]}),
        );
        let (after, _) = reconcile_doc(Some(before), &[info("a"), info("b")]);
        let after = after.unwrap();
        assert_eq!(after.tabs[0].tree.active(), Some("a"));
        assert_eq!(after.active.as_deref(), Some("A"));
        let two = json!({ "tabs": [{ "id": "A", "tree": { "split": "v", "children": [
            { "terminal": "a", "active": true }, { "terminal": "b", "active": true },
        ]}}]});
        assert!(matches!(
            parse_doc(&two.to_string()),
            Err(LayoutError::Unreadable(_))
        ));
    }

    #[test]
    fn bounds_never_refuse_reading() {
        let tabs: Vec<Value> = (0..250)
            .map(|i| tab(&format!("T{i}"), &i.to_string()))
            .collect();
        let d = doc(json!({ "tabs": tabs }));
        assert_eq!(d.tabs.len(), 250);
        assert!(!d.can_add_tab());
        let list: Vec<_> = (0..250).map(|i| info(&i.to_string())).collect();
        let (after, _) = reconcile_doc(Some(d), &list);
        assert_eq!(after.unwrap().tabs.len(), 250);
        let mut tree = None;
        for i in 0..MAX_PANES {
            if i == MAX_PANES - 1 {
                assert!(Tab::new("T", tree.clone().unwrap()).can_split());
            }
            tree = Some(layout::add_pane(tree, &i.to_string()));
        }
        assert!(!Tab::new("T", tree.unwrap()).can_split());
    }

    #[test]
    fn pinning_partitions() {
        let mut d = doc(json!({ "tabs": [tab("A", "a"), tab("B", "b"), tab("C", "c")] }));
        d.set_pinned("C", true);
        assert_eq!(ids(&d), ["C", "A", "B"]);
        d.set_pinned("A", true);
        assert_eq!(ids(&d), ["C", "A", "B"]);
        d.set_pinned("C", false);
        assert_eq!(ids(&d), ["A", "C", "B"]);
        d.insert_tab(Tab::new("D", layout::add_pane(None, "d")), false);
        assert_eq!(ids(&d), ["A", "C", "B", "D"]);
        let mut pinned = Tab::new("E", layout::add_pane(None, "e"));
        pinned.pinned = true;
        d.insert_tab(pinned, false);
        assert_eq!(ids(&d), ["A", "E", "C", "B", "D"]);
        d.move_tab("B", 0);
        assert_eq!(ids(&d), ["A", "E", "B", "C", "D"]);
        d.move_tab("A", 9);
        assert_eq!(ids(&d), ["E", "A", "B", "C", "D"]);
        d.move_tab("D", 3);
        assert_eq!(ids(&d), ["E", "A", "B", "D", "C"]);
    }

    #[test]
    fn activate_bounds_mru_and_clears_unread() {
        let mut d = None;
        for i in 0..=MRU_LEN {
            d = Some(add_tab(d, &i.to_string(), None, None));
        }
        let mut d = d.unwrap();
        assert_eq!(d.mru.len(), MRU_LEN);
        assert_eq!(d.mru[0], "t-1");
        assert_eq!(d.active.as_deref(), Some("t-30"));
        assert!(!d.set_unread("t-30"));
        assert!(d.set_unread("t-0"));
        assert!(!d.set_unread("t-0"));
        assert!(d.activate("t-0"));
        assert!(!d.tab("t-0").unwrap().unread);
        assert_eq!(d.mru.len(), MRU_LEN);
        assert_eq!(d.mru.last().map(String::as_str), Some("t-0"));
        assert!(!d.activate("absent"));
    }

    /// Feuille active unique, document relu à l'identique.
    fn sound(d: &Doc) {
        for t in &d.tabs {
            let json = layout::to_json(&t.tree);
            assert_eq!(
                layout::parse(&json).unwrap().as_ref(),
                Some(&t.tree),
                "{json}"
            );
            assert!(t.tree.active_leaf().is_some(), "{json}");
        }
        assert_eq!(parse_doc(&to_json_doc(d)).unwrap().as_ref(), Some(d));
    }

    fn tree_of(d: &Doc, tab: &str) -> Value {
        serde_json::from_str(&layout::to_json(&d.tab(tab).unwrap().tree)).unwrap()
    }

    #[test]
    fn views_survive_reconcile() {
        let before = doc(json!({ "tabs": [
            { "id": "A", "tree": { "split": "h", "children": [
                { "terminal": "a", "active": true }, { "view": "editor", "id": "v-1" },
            ]}},
            { "id": "B", "tree": { "view": "chat", "id": "v-2" } },
        ], "active": "A" }));
        let (after, finished) = reconcile_doc(Some(before), &[exited("a", 0)]);
        let after = after.unwrap();
        assert_eq!(finished, ["a"]);
        assert_eq!(ids(&after), ["A", "B"]);
        assert_eq!(after.tab("A").unwrap().tree.leaf_ids(), ["v-1"]);
        assert_eq!(after.tab("A").unwrap().tree.active_leaf(), Some("v-1"));
        assert_eq!(after.tab("B").unwrap().tree.active_leaf(), Some("v-2"));
        sound(&after);
    }

    #[test]
    fn dangling_zoom_cleared() {
        let before = doc(
            json!({ "tabs": [{ "id": "A", "zoomed": "a", "tree": { "split": "h",
            "children": [{ "terminal": "a" }, { "terminal": "b", "active": true }] } }] }),
        );
        let (after, _) = reconcile_doc(Some(before.clone()), &[info("a"), info("b")]);
        assert_eq!(after.unwrap().tabs[0].zoomed.as_deref(), Some("a"));
        let (after, _) = reconcile_doc(Some(before.clone()), &[info("b")]);
        assert_eq!(after.unwrap().tabs[0].zoomed, None);
        // `b` sorti : `a`, seul, n'est plus agrandi ; un arbre qui repousse ne le cache pas.
        let (after, _) = reconcile_doc(Some(before), &[info("a")]);
        assert_eq!(after.unwrap().tabs[0].zoomed, None);
    }

    /// A{a|b|c} agrandi sur `a` : `c` retiré, le zoom reste (deux feuilles) ; `b` retiré, il tombe
    /// (une feuille) ; `move_leaf` qui vide la source aussi.
    #[test]
    fn take_leaf_drops_zoom_below_two() {
        let mut d = doc(json!({ "tabs": [
            { "id": "A", "zoomed": "a", "tree": { "split": "h", "children": [
                { "terminal": "a", "active": true }, { "terminal": "b" }, { "terminal": "c" }] } },
            { "id": "B", "zoomed": "d", "tree": { "split": "h", "children": [
                { "terminal": "d", "active": true }, { "terminal": "e" }] } },
        ], "active": "A" }));
        d.take_leaf("c");
        assert_eq!(d.tab("A").unwrap().zoomed.as_deref(), Some("a"));
        d.take_leaf("b");
        assert_eq!(d.tab("A").unwrap().zoomed, None);
        assert!(d.move_leaf("e", "A", "a", Side::Right, &|_| false));
        assert_eq!(d.tab("B").unwrap().zoomed, None);
        sound(&d);
    }

    /// A{a}, B{h: b, c} (`c` actif), B actif.
    fn two_tabs() -> Doc {
        doc(json!({ "tabs": [
            { "id": "A", "tree": { "terminal": "a", "active": true }, "zoomed": "a" },
            { "id": "B", "tree": { "split": "h", "children": [
                { "terminal": "b" }, { "terminal": "c", "active": true },
            ]}},
        ], "active": "B", "mru": ["A", "B"] }))
    }

    #[test]
    fn merge_tab_inserts_subtree() {
        let mut d = two_tabs();
        assert!(d.merge_tab("B", "A", "a", Side::Right, &|_| false));
        assert_eq!(ids(&d), ["A"]);
        assert_eq!(
            tree_of(&d, "A"),
            json!({ "split": "h", "children": [
                { "terminal": "a" },
                { "split": "h", "children": [{ "terminal": "b" }, { "terminal": "c", "active": true }] },
            ]})
        );
        assert_eq!(d.tab("A").unwrap().zoomed, None);
        assert_eq!(d.mru, ["A"]);
        assert_eq!(d.active.as_deref(), Some("A"));
        sound(&d);
        // Parent dans le même sens : frère, jamais aplati ; tailles du parent retirées.
        let mut d = doc(json!({ "tabs": [
            { "id": "A", "tree": { "split": "h", "sizes": [1.0, 2.0], "children": [
                { "terminal": "a", "active": true }, { "terminal": "x" },
            ]}},
            { "id": "B", "tree": { "split": "h", "children": [
                { "terminal": "b" }, { "terminal": "c", "active": true },
            ]}},
        ]}));
        assert!(d.merge_tab("B", "A", "a", Side::Right, &|_| false));
        assert_eq!(
            tree_of(&d, "A"),
            json!({ "split": "h", "children": [
                { "terminal": "a" },
                { "split": "h", "children": [{ "terminal": "b" }, { "terminal": "c", "active": true }] },
                { "terminal": "x" },
            ]})
        );
        sound(&d);
    }

    #[test]
    fn merge_tab_sides() {
        let merged = |side: Side| {
            let mut d = two_tabs();
            assert!(d.merge_tab("B", "A", "a", side, &|_| false));
            sound(&d);
            let tree = tree_of(&d, "A");
            let first = tree["children"][0].get("terminal").cloned();
            (tree["split"].clone(), first)
        };
        let b_first = (json!("h"), None);
        assert_eq!(merged(Side::Left), b_first);
        assert_eq!(merged(Side::Right), (json!("h"), Some(json!("a"))));
        assert_eq!(merged(Side::Top), (json!("v"), None));
        assert_eq!(merged(Side::Bottom), (json!("v"), Some(json!("a"))));
    }

    #[test]
    fn merge_refusals() {
        let base = two_tabs();
        let mut d = base.clone();
        assert!(!d.merge_tab("B", "B", "b", Side::Right, &|_| false));
        assert!(!d.merge_tab("B", "A", "zz", Side::Right, &|_| false));
        assert!(
            !d.merge_tab("B", "A", "b", Side::Right, &|_| false),
            "cible hors de A"
        );
        assert!(!d.merge_tab("Z", "A", "a", Side::Right, &|_| false));
        assert_eq!(d, base);
        // 40 + 30 feuilles : au-delà de MAX_PANES.
        let mut big = Doc::default();
        for (tab, n) in [("A", 40), ("B", 30)] {
            let mut tree = None;
            for i in 0..n {
                tree = Some(layout::add_pane(tree, &format!("{tab}{i}")));
            }
            big.insert_tab(Tab::new(tab, tree.unwrap()), false);
        }
        let before = big.clone();
        assert!(!big.merge_tab("B", "A", "A0", Side::Right, &|_| false));
        assert_eq!(big, before);
    }

    #[test]
    fn move_leaf_between_tabs() {
        let mut d = doc(json!({ "tabs": [
            { "id": "A", "tree": { "split": "h", "children": [
                { "terminal": "a", "active": true }, { "terminal": "b", "title": "logs" },
            ]}},
            tab("C", "c"),
        ], "active": "A" }));
        let before = d.clone();
        assert!(
            !d.move_leaf("c", "C", "c", Side::Bottom, &|_| false),
            "sur elle-même"
        );
        assert!(!d.move_leaf("b", "C", "zz", Side::Bottom, &|_| false));
        assert_eq!(d, before);
        assert!(d.move_leaf("b", "C", "c", Side::Bottom, &|_| false));
        assert_eq!(tree_of(&d, "A"), json!({ "terminal": "a", "active": true }));
        assert_eq!(
            tree_of(&d, "C"),
            json!({ "split": "v", "children": [
                { "terminal": "c" }, { "terminal": "b", "title": "logs", "active": true },
            ]})
        );
        assert_eq!(d.active.as_deref(), Some("C"));
        sound(&d);
        assert!(d.move_leaf("a", "C", "c", Side::Left, &|_| false));
        assert_eq!(ids(&d), ["C"], "A vidé : retiré");
        assert_eq!(d.tab("C").unwrap().tree.leaf_ids(), ["a", "c", "b"]);
        sound(&d);
    }

    #[test]
    fn leaf_to_tab_ids_and_place() {
        let mut d = doc(json!({ "tabs": [
            { "id": "t-a", "tree": { "split": "h", "children": [
                { "terminal": "a", "active": true }, { "terminal": "b" },
            ]}},
            tab("Z", "z"),
        ], "active": "Z" }));
        assert_eq!(
            d.leaf_to_tab("a", None, &|_| false).as_deref(),
            Some("t-a-2")
        );
        assert_eq!(ids(&d), ["t-a", "t-a-2", "Z"]);
        assert_eq!(d.active.as_deref(), Some("t-a-2"));
        assert_eq!(d.tab("t-a").unwrap().tree.leaf_ids(), ["b"]);
        sound(&d);
        assert_eq!(
            d.leaf_to_tab("b", None, &|_| false),
            None,
            "seule dans son onglet"
        );
        assert_eq!(d.leaf_to_tab("zz", None, &|_| false), None);
        // Un épinglé en tête : la place 0 devient 1.
        let mut d = doc(json!({ "tabs": [
            { "id": "P", "pinned": true, "tree": { "terminal": "p", "active": true } },
            { "id": "A", "tree": { "split": "v", "children": [
                { "terminal": "a" }, { "view": "chat", "id": "v", "active": true },
            ]}},
        ]}));
        let v = d.leaf_to_tab("v", Some(0), &|_| false).unwrap();
        assert_eq!(ids(&d), ["P", v.as_str(), "A"]);
        assert_eq!(d.tab("A").unwrap().tree.active_leaf(), Some("a"));
        sound(&d);
    }

    /// Vue sortie en onglet : `t-` + un UUIDv7 neuf (C18) ; sortie une seconde fois après être
    /// revenue, jamais le même identifiant.
    #[test]
    fn view_to_tab_gets_fresh_uuid() {
        let mut d = doc(
            json!({ "tabs": [{ "id": "A", "tree": { "split": "h", "children": [
                { "terminal": "a", "active": true }, { "view": "chat", "id": "v" },
            ]}}]}),
        );
        let first = d.leaf_to_tab("v", None, &|_| false).unwrap();
        let uuid = |id: &str| uuid::Uuid::parse_str(id.strip_prefix("t-").unwrap()).unwrap();
        assert_eq!(uuid(&first).get_version_num(), 7);
        assert!(d.move_leaf("v", "A", "a", Side::Right, &|_| false));
        let second = d.leaf_to_tab("v", None, &|_| false).unwrap();
        assert_eq!(uuid(&second).get_version_num(), 7);
        assert_ne!(first, second);
        sound(&d);
    }

    /// Bornes : pas d'onglet de plus au-delà de `MAX_TABS`, pas de feuille de plus au-delà de
    /// `MAX_PANES` ; exactement `MAX_PANES` après une fusion, déplacer dans un même onglet plein.
    #[test]
    fn gestures_refused_at_bounds() {
        let row = |prefix: &str, n: usize| {
            let mut tree = None;
            for i in 0..n {
                tree = Some(layout::add_pane(tree, &format!("{prefix}{i}")));
            }
            tree.unwrap()
        };
        let mut full = Doc::default();
        full.insert_tab(Tab::new("A", row("a", 2)), true);
        for i in 1..MAX_TABS {
            full.insert_tab(Tab::new(format!("T{i}"), row(&format!("t{i}-"), 1)), false);
        }
        let before = full.clone();
        assert_eq!(
            full.leaf_to_tab("a0", None, &|_| false),
            None,
            "200 onglets"
        );
        assert_eq!(full, before);
        let mut d = Doc::default();
        d.insert_tab(Tab::new("A", row("a", MAX_PANES)), true);
        d.insert_tab(Tab::new("B", row("b", 2)), false);
        let before = d.clone();
        assert!(
            !d.move_leaf("b0", "A", "a0", Side::Right, &|_| false),
            "A plein"
        );
        assert_eq!(d, before);
        assert!(
            d.move_leaf("a0", "A", "a5", Side::Bottom, &|_| false),
            "même onglet plein"
        );
        assert_eq!(d.tab("A").unwrap().tree.leaf_ids().len(), MAX_PANES);
        sound(&d);
        let mut d = Doc::default();
        d.insert_tab(Tab::new("A", row("a", 40)), true);
        d.insert_tab(Tab::new("B", row("b", MAX_PANES - 40)), false);
        assert!(
            d.merge_tab("B", "A", "a0", Side::Right, &|_| false),
            "exactement 64"
        );
        assert_eq!(d.tab("A").unwrap().tree.leaf_ids().len(), MAX_PANES);
        sound(&d);
    }

    #[test]
    fn toggle_zoom_rules() {
        let mut d = doc(
            json!({ "tabs": [tab("A", "a"), { "id": "B", "tree": { "split": "h",
            "children": [{ "terminal": "b", "active": true }, { "view": "diff", "id": "v" }] } }] }),
        );
        assert!(!d.toggle_zoom("A", "a"), "une feuille");
        assert!(!d.toggle_zoom("B", "zz"));
        assert!(d.toggle_zoom("B", "v"));
        assert_eq!(d.tab("B").unwrap().zoomed.as_deref(), Some("v"));
        assert!(d.toggle_zoom("B", "v"));
        assert_eq!(d.tab("B").unwrap().zoomed, None);
    }

    #[test]
    fn equalize_clears_sizes() {
        let mut node = layout::parse(
            &json!({ "split": "h", "sizes": [1.0, 2.0], "children": [
                { "terminal": "a", "active": true },
                { "split": "v", "sizes": [3.0, 4.0], "children": [{ "terminal": "b" }, { "terminal": "c" }] },
            ]})
            .to_string(),
        )
        .unwrap()
        .unwrap();
        assert!(node.equalize());
        let json = layout::to_json(&node);
        assert!(!json.contains("sizes"), "{json}");
        assert!(!node.equalize());
    }

    #[test]
    fn close_successor_follows_orca() {
        let t = |v: Value| layout::parse(&v.to_string()).unwrap().unwrap();
        let row = t(json!({ "split": "h", "children": [
            { "terminal": "a" }, { "terminal": "b" }, { "terminal": "c" },
        ]}));
        assert_eq!(row.close_successor("a"), Some("b"));
        assert_eq!(row.close_successor("c"), Some("b"));
        assert_eq!(row.close_successor("zz"), None);
        let same = t(json!({ "split": "h", "children": [
            { "split": "h", "children": [{ "terminal": "a" }, { "terminal": "b" }] },
            { "terminal": "c" },
        ]}));
        assert_eq!(same.close_successor("c"), Some("b"));
        let cross = t(json!({ "split": "h", "children": [
            { "split": "v", "children": [{ "terminal": "a" }, { "terminal": "b" }] },
            { "terminal": "c" },
        ]}));
        assert_eq!(cross.close_successor("c"), Some("a"));
        let first = t(json!({ "split": "h", "children": [
            { "terminal": "a" },
            { "split": "v", "children": [{ "terminal": "b" }, { "terminal": "c" }] },
        ]}));
        assert_eq!(first.close_successor("a"), Some("b"));
        assert_eq!(first.close_successor("c"), Some("b"), "imbriquée");
        // Deux niveaux : l'axe comparé est celui du parent de la feuille fermée.
        let deep = t(json!({ "split": "h", "children": [
            { "split": "v", "children": [
                { "split": "h", "children": [{ "terminal": "a" }, { "terminal": "b" }] },
                { "terminal": "c" },
            ]},
            { "terminal": "d" },
        ]}));
        assert_eq!(deep.close_successor("d"), Some("b"));
        assert_eq!(t(json!({ "terminal": "a" })).close_successor("a"), None);
    }

    #[test]
    fn same_kind_cycles() {
        let editor = |id: &str| json!({ "id": id, "tree": { "view": "editor", "id": id } });
        let d = doc(json!({ "tabs": [
            tab("A", "a"), editor("E"), tab("B", "b"), tab("C", "c"),
        ], "active": "E" }));
        assert_eq!(d.tab("E").unwrap().kind(), "editor");
        assert_eq!(d.tab("A").unwrap().kind(), "terminal");
        assert_eq!(
            d.next_same_kind("E", true, &|_| false),
            None,
            "seul éditeur"
        );
        assert_eq!(
            d.next_same_kind("C", true, &|_| false),
            Some("A"),
            "en boucle"
        );
        assert_eq!(
            d.next_same_kind("A", true, &|_| false),
            Some("B"),
            "éditeur sauté"
        );
        assert_eq!(d.next_same_kind("A", false, &|_| false), Some("C"));
        assert_eq!(
            d.next_same_kind("Z", true, &|_| false),
            None,
            "onglet absent"
        );
    }

    #[test]
    fn nearest_color_maps_orca_hex() {
        assert_eq!(nearest_color("#3b82f6"), Some("blue"));
        assert_eq!(nearest_color("#f00"), Some("red"));
        assert_eq!(nearest_color("#abc"), Some("gray"));
        assert_eq!(nearest_color("#22c55e"), Some("green"));
        assert_eq!(nearest_color("#22C55E"), Some("green"));
        for bad in ["red", "#12", "#gggggg", "3b82f6", "#3b82f6ff", ""] {
            assert_eq!(nearest_color(bad), None, "{bad}");
        }
    }

    #[test]
    fn gestures_edit_and_remove() {
        let mut d = add_tab(None, "a", Some(" Dev "), Some("RED"));
        let a = d.active_tab().unwrap();
        assert_eq!(
            (a.id.as_str(), a.label.as_deref(), a.color),
            ("t-a", Some("Dev"), Some("red"))
        );
        d = add_tab(Some(d), "b", None, Some("#f00"));
        assert_eq!(d.tab("t-b").unwrap().color, None);
        assert_eq!(d.tab_of("b"), Some("t-b"));
        assert_eq!(d.tab_of("z"), None);
        d.set_title("t-a", Some("  Serveur\u{1b} "));
        d.set_color("t-a", Some("Gray"));
        let a = d.tab("t-a").unwrap();
        assert_eq!(
            (a.title.as_deref(), a.color),
            (Some("Serveur"), Some("gray"))
        );
        d.set_title("t-a", Some("  "));
        assert_eq!(d.tab("t-a").unwrap().title, None);
        assert_eq!(d.active.as_deref(), Some("t-b"));
        assert_eq!(d.remove_tab("t-b").unwrap().id, "t-b");
        assert_eq!(
            (d.active.as_deref(), d.mru.as_slice()),
            (Some("t-a"), &["t-a".to_owned()][..])
        );
        assert!(d.remove_tab("t-b").is_none());
        d.remove_tab("t-a");
        assert_eq!((d.active.as_deref(), d.mru.len()), (None, 0));
    }

    /// Onglet `id` du seul panneau `terminal`, dans la fenêtre d'onglets `window`.
    fn tab_in(id: &str, terminal: &str, window: &str) -> Value {
        json!({ "id": id, "tree": { "terminal": terminal, "active": true }, "window": window })
    }

    fn w1(w: &str) -> bool {
        w == "w1"
    }

    #[test]
    fn set_window_moves_active_away() {
        let mut d = doc(
            json!({ "tabs": [tab("A", "a"), tab("B", "b"), tab("C", "c")],
            "active": "A", "mru": ["C", "A"] }),
        );
        assert!(d.set_window("A", Some("w1"), &w1));
        assert_eq!(d.active.as_deref(), Some("C"));
        assert_eq!(d.tab("A").unwrap().window.as_deref(), Some("w1"));
        assert!(!d.set_window("A", Some("w1"), &w1), "inchangé");
    }

    #[test]
    fn set_window_none_activates() {
        let mut d = doc(json!({ "tabs": [tab("A", "a"), tab_in("B", "b", "w1")],
            "active": "A", "mru": ["A"] }));
        assert!(d.set_window("B", None, &w1));
        assert_eq!(d.tab("B").unwrap().window, None);
        assert_eq!(d.active.as_deref(), Some("B"));
        assert_eq!(d.mru.last().map(String::as_str), Some("B"));
    }

    #[test]
    fn tabs_in_ignores_dead_windows() {
        let d =
            doc(json!({ "tabs": [tab("A", "a"), tab_in("B", "b", "w9"), tab_in("C", "c", "w1")] }));
        let ids = |t: Vec<&Tab>| t.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(d.tabs_in(None, &w1)), ["A", "B"]);
        assert_eq!(ids(d.tabs_in(Some("w1"), &w1)), ["C"]);
        assert_eq!(d.tab("B").unwrap().scope(&w1), None);
        assert_eq!(d.tab("C").unwrap().scope(&w1), Some("w1"));
    }

    #[test]
    fn shown_in_falls_back_in_scope() {
        let d = doc(
            json!({ "tabs": [tab("A", "a"), tab_in("B", "b", "w1"), tab("C", "c")],
            "active": "B", "mru": ["C", "A", "B"] }),
        );
        let id = |t: Option<&Tab>| t.map(|t| t.id.clone());
        assert_eq!(id(d.shown_in(None, Some("B"), &w1)).as_deref(), Some("A"));
        assert_eq!(id(d.shown_in(Some("w1"), None, &w1)).as_deref(), Some("B"));
        assert_eq!(id(d.shown_in(None, Some("C"), &w1)).as_deref(), Some("C"));
        let fresh = doc(json!({ "tabs": [tab_in("B", "b", "w1"), tab("C", "c")] }));
        assert_eq!(
            id(fresh.shown_in(None, None, &w1)).as_deref(),
            Some("C"),
            "le premier"
        );
        assert_eq!(id(fresh.shown_in(Some("w2"), None, &w1)), None);
    }

    #[test]
    fn touch_keeps_active() {
        let mut d = doc(json!({ "tabs": [tab("A", "a"), { "id": "B",
            "tree": { "terminal": "b", "active": true }, "unread": true }],
            "active": "A", "mru": ["B", "A"] }));
        assert!(d.touch("B"));
        assert_eq!(d.active.as_deref(), Some("A"));
        assert_eq!(d.mru, ["A", "B"]);
        assert!(!d.tab("B").unwrap().unread);
        assert!(!d.touch("Z"));
    }

    #[test]
    fn leaf_to_tab_inherits_window() {
        let mut d = doc(json!({ "tabs": [tab("A", "a"), { "id": "B", "window": "w1",
            "tree": { "split": "h", "children": [
                { "terminal": "b", "active": true }, { "terminal": "c" }] } }],
            "active": "A", "mru": ["A"] }));
        let id = d.leaf_to_tab("c", None, &w1).unwrap();
        assert_eq!(d.tab(&id).unwrap().window.as_deref(), Some("w1"));
        assert_eq!(d.active.as_deref(), Some("A"));
        assert_eq!(d.mru.last(), Some(&id));
    }

    #[test]
    fn merge_in_window_keeps_active() {
        let mut d = doc(json!({ "tabs": [tab("A", "a"), tab_in("B", "b", "w1"),
            tab_in("C", "c", "w1")], "active": "A", "mru": ["A"] }));
        assert!(d.merge_tab("C", "B", "b", Side::Right, &w1));
        assert_eq!(d.active.as_deref(), Some("A"));
        assert_eq!(d.mru.last().map(String::as_str), Some("B"));
    }

    #[test]
    fn next_same_kind_stays_in_scope() {
        let d = doc(
            json!({ "tabs": [tab("A", "a"), tab_in("B", "b", "w1"), tab("C", "c"),
            tab_in("D", "d", "w1")] }),
        );
        assert_eq!(d.next_same_kind("B", true, &w1), Some("D"));
        assert_eq!(d.next_same_kind("A", true, &w1), Some("C"));
    }

    #[test]
    fn settle_prefers_unwindowed() {
        let mut d = doc(
            json!({ "tabs": [tab("A", "a"), tab("B", "b"), tab_in("C", "c", "w1"),
            tab("D", "d")], "active": "D", "mru": ["A", "B", "C", "D"] }),
        );
        d.remove_tab("D");
        assert_eq!(d.active.as_deref(), Some("B"));
        let mut d = doc(
            json!({ "tabs": [tab_in("C", "c", "w1"), tab("A", "a"), tab("D", "d")],
            "active": "D", "mru": ["C", "D"] }),
        );
        d.remove_tab("D");
        assert_eq!(d.active.as_deref(), Some("A"), "le premier sans clé");
    }
}
