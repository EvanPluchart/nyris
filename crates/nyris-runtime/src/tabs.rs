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

use crate::layout::{self, LayoutError, Node};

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

/// Nom de couleur connu (casse ignorée) ; tout le reste, hexadécimal compris : `None`.
pub fn clean_color(s: &str) -> Option<&'static str> {
    TAB_COLORS.into_iter().find(|c| c.eq_ignore_ascii_case(s))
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

    pub fn can_split(&self) -> bool {
        self.tree.panes().len() < MAX_PANES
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
/// arbre, J9) : `TooNew` ; illisible ou de forme inconnue (dont une vue typée, J4b) : `Unreadable`.
/// Les bornes ne sont jamais vérifiées ici.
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
            let id = tab_id_for(tree.panes()[0]);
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
/// avec 0, un onglet vidé disparaît ; (2) un terminal vivant absent de tous les onglets devient un
/// onglet en fin de barre, avec ses titre et couleur de création, dans l'ordre de la liste ; (3) un
/// panneau actif par onglet, `active` retombé sur le plus récent de `mru` (sinon le premier), `mru`
/// purgé. `None` sans onglet. Rend aussi les terminaux sortis avec 0 retirés, comme `reconcile`.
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

    /// Onglet qui montre le panneau `terminal`.
    pub fn tab_of(&self, terminal: &str) -> Option<&str> {
        self.tabs
            .iter()
            .find(|t| t.tree.panes().contains(&terminal))
            .map(|t| t.id.as_str())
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

    /// `mru` purgé des onglets disparus ; `active` absent ou disparu : le plus récent de `mru` encore
    /// là, sinon le premier onglet.
    fn settle(&mut self) {
        let tabs = &self.tabs;
        self.mru.retain(|id| tabs.iter().any(|t| &t.id == id));
        if self.active.as_deref().and_then(|a| self.tab(a)).is_none() {
            self.active = self
                .mru
                .last()
                .or(self.tabs.first().map(|t| &t.id))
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
        assert!(matches!(err(view), LayoutError::Unreadable(_)));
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
}
