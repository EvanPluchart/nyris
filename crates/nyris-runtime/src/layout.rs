//! Arbre de disposition des panneaux de terminal, partagé par la CLI et l'app.
//!
//! Format figé par la CLI (J2a) : panneau `{"terminal": "<id>", "active"?: bool}`, scission
//! `{"split": "h"|"v", "children": [≥ 1 nœud]}` (`h` = côte à côte) ; au plus un panneau actif ;
//! les autres clés sont conservées. L'app ajoute `"sizes": [f32…]` sur une scission (pixels
//! logiques par enfant), ignoré s'il ne correspond pas aux enfants, et `"title"` sur un panneau (titre
//! choisi par l'utilisateur, `MAX_PANE_TITLE` caractères au plus).

use nyris_protocol::term::sanitize_title;
use nyris_protocol::v1;
use serde_json::{Map, Value};

/// Titre de panneau le plus long gardé, en caractères.
pub const MAX_PANE_TITLE: usize = 128;

/// Disposition principale, celle de la fenêtre (et de `nyris term new`).
pub const MAIN: &str = "main";
/// Disposition du terminal flottant. Ses terminaux sont créés `background` : aucune autre disposition
/// ne les adopte.
pub const FLOATING: &str = "floating";
/// Disposition de la barre de projets (document de l'app, `layout.workspace.v1`).
pub const SIDEBAR: &str = "ui.sidebar";
/// Fenêtres de l'app et leurs onglets (document de l'app, `layout.tabs.v1`).
pub const WINDOWS: &str = "ui.windows";

/// Nom de la disposition de l'espace `id` (`layout.workspace.v1`).
pub fn workspace_layout(id: &str) -> String {
    format!("ws:{id}")
}

/// Espace de la disposition `name`, si c'en est une.
pub fn layout_workspace_id(name: &str) -> Option<&str> {
    name.strip_prefix("ws:")
}

/// Terminaux que la disposition `name` peut garder, à passer à `reconcile` : ceux sans espace pour la
/// principale (qui n'adopte pas les `background`, ceux du flottant), les `background` sans espace pour
/// le flottant (qui n'adopte donc rien), ceux de l'espace `id` pour `ws:<id>` ; aucun pour un autre nom.
pub fn terminals_for<'a>(
    name: &'a str,
    terminals: &'a [v1::TerminalInfo],
) -> impl Iterator<Item = &'a v1::TerminalInfo> {
    let workspace = layout_workspace_id(name);
    terminals.iter().filter(move |t| match workspace {
        Some(id) => !id.is_empty() && t.workspace_id == id,
        None => t.workspace_id.is_empty() && (name == MAIN || (name == FLOATING && t.background)),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Côte à côte.
    H,
    /// L'un sous l'autre.
    V,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Pane {
        terminal: String,
        active: bool,
        extra: Map<String, Value>,
    },
    Split {
        axis: Axis,
        children: Vec<Node>,
        sizes: Option<Vec<f32>>,
        extra: Map<String, Value>,
    },
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum LayoutError {
    #[error("disposition illisible, laissée telle quelle : {0}")]
    Unreadable(String),
    /// Document d'une version que ce client ne sait pas écrire : lu seulement.
    #[error("version {0} plus récente")]
    TooNew(u32),
}

/// Version du document `json` : `v` de la racine (2 au moins à côté de `tabs`, `null` comme absent, la
/// plus haute s'il n'est pas un entier) ; arbre nu, vide ou illisible : 1.
pub fn doc_version(json: &str) -> u32 {
    serde_json::from_str(json).map_or(1, |value| version_of(&value))
}

/// `doc_version` d'un document déjà lu.
pub(crate) fn version_of(value: &Value) -> u32 {
    let Value::Object(object) = value else {
        return 1;
    };
    let least = if object.contains_key("tabs") { 2 } else { 1 };
    object.get("v").filter(|v| !v.is_null()).map_or(least, |v| {
        v.as_u64()
            .map_or(u32::MAX, |v| u32::try_from(v).unwrap_or(u32::MAX))
            .max(least)
    })
}

/// Disposition enregistrée ; `None` si vide. Illisible ou de forme inconnue : erreur, pour ne jamais
/// l'écraser.
pub fn parse(json: &str) -> Result<Option<Node>, LayoutError> {
    if json.trim().is_empty() {
        return Ok(None);
    }
    let value: Value =
        serde_json::from_str(json).map_err(|e| LayoutError::Unreadable(e.to_string()))?;
    tree_from(value).map(Some)
}

/// Arbre lu depuis `value` : forme d'arbre, au plus un panneau actif.
pub(crate) fn tree_from(value: Value) -> Result<Node, LayoutError> {
    let node =
        from_value(value).ok_or_else(|| LayoutError::Unreadable("forme inattendue".into()))?;
    if node.leaves().iter().filter(|(_, active)| *active).count() > 1 {
        return Err(LayoutError::Unreadable("plusieurs panneaux actifs".into()));
    }
    Ok(node)
}

/// Nœud lu depuis `value` ; `None` s'il n'a pas la forme d'un arbre de disposition. Une scission vide
/// ne montre rien : l'app n'en écrit pas.
fn from_value(value: Value) -> Option<Node> {
    let Value::Object(mut extra) = value else {
        return None;
    };
    if let Some(terminal) = extra.remove("terminal") {
        let Value::String(terminal) = terminal else {
            return None;
        };
        if extra.contains_key("split") {
            return None;
        }
        let active = match extra.remove("active") {
            None => false,
            Some(Value::Bool(active)) => active,
            Some(_) => return None,
        };
        return Some(Node::Pane {
            terminal,
            active,
            extra,
        });
    }
    let axis = match extra.remove("split")?.as_str()? {
        "h" => Axis::H,
        "v" => Axis::V,
        _ => return None,
    };
    let Value::Array(children) = extra.remove("children")? else {
        return None;
    };
    if children.is_empty() || extra.contains_key("active") {
        return None;
    }
    let children = children
        .into_iter()
        .map(from_value)
        .collect::<Option<Vec<_>>>()?;
    // Tailles mal formées : laissées telles quelles parmi les autres clés.
    let sizes = extra
        .remove("sizes")
        .and_then(|raw| match serde_json::from_value(raw.clone()) {
            Ok(sizes) => Some(sizes),
            Err(_) => {
                extra.insert("sizes".into(), raw);
                None
            }
        });
    Some(Node::Split {
        axis,
        children,
        sizes,
        extra,
    })
}

pub fn to_json(node: &Node) -> String {
    to_value(node).to_string()
}

pub(crate) fn to_value(node: &Node) -> Value {
    let mut object = Map::new();
    let extra = match node {
        Node::Pane {
            terminal,
            active,
            extra,
        } => {
            object.insert("terminal".into(), terminal.as_str().into());
            if *active {
                object.insert("active".into(), true.into());
            }
            extra
        }
        Node::Split {
            axis,
            children,
            sizes,
            extra,
        } => {
            let axis = match axis {
                Axis::H => "h",
                Axis::V => "v",
            };
            object.insert("split".into(), axis.into());
            object.insert(
                "children".into(),
                children.iter().map(to_value).collect::<Vec<_>>().into(),
            );
            if let Some(sizes) = sizes {
                object.insert("sizes".into(), sizes.as_slice().into());
            }
            extra
        }
    };
    // Les clés connues l'emportent : des tailles mal formées gardées dans `extra` ne masquent pas
    // celles posées depuis.
    for (key, value) in extra {
        object.entry(key).or_insert_with(|| value.clone());
    }
    Value::Object(object)
}

/// Titre de panneau (ou d'onglet) affichable : `sanitize_title`, `MAX_PANE_TITLE` caractères au plus ;
/// vide → aucun.
pub fn clean_title(raw: &str) -> Option<String> {
    let cut: String = sanitize_title(raw).chars().take(MAX_PANE_TITLE).collect();
    let cut = cut.trim_end();
    (!cut.is_empty()).then(|| cut.to_owned())
}

fn leaf(terminal: &str, active: bool) -> Node {
    Node::Pane {
        terminal: terminal.into(),
        active,
        extra: Map::new(),
    }
}

fn row(children: Vec<Node>) -> Node {
    Node::Split {
        axis: Axis::H,
        children,
        sizes: None,
        extra: Map::new(),
    }
}

impl Node {
    /// Terminaux des panneaux, en profondeur.
    pub fn panes(&self) -> Vec<&str> {
        self.leaves().into_iter().map(|(id, _)| id).collect()
    }

    pub fn active(&self) -> Option<&str> {
        self.leaves()
            .into_iter()
            .find(|(_, active)| *active)
            .map(|(id, _)| id)
    }

    /// Rend `id` seul panneau actif ; faux (et rien ne change) s'il est absent.
    pub fn set_active(&mut self, id: &str) -> bool {
        if !self.panes().contains(&id) {
            return false;
        }
        self.mark_active(Some(id));
        true
    }

    /// Ajoute le panneau `new_id`, actif, après `target` le long de `axis` : frère si le parent de
    /// `target` va déjà dans ce sens (ses tailles sont alors oubliées), sinon scission imbriquée à la
    /// place de `target`. Cible absente : rien ne change.
    pub fn insert(&mut self, target: &str, new_id: &str, axis: Axis) {
        if !self.panes().contains(&target) {
            return;
        }
        self.mark_active(None);
        self.insert_after(target, new_id, axis);
    }

    /// Retire le panneau `id` : `None` s'il est absent, `Some(None)` si l'arbre est alors vide, sinon
    /// `Some(Some(actif))`. Retiré actif (ou aucun actif) : le précédent dans l'ordre prend la main,
    /// sinon le suivant. Une scission à un enfant est remplacée par cet enfant.
    pub fn remove(&mut self, id: &str) -> Option<Option<String>> {
        let order: Vec<String> = self.panes().into_iter().map(str::to_owned).collect();
        let at = order.iter().position(|p| p == id)?;
        if self.prune(id) {
            return Some(None);
        }
        if let Some(active) = self.active() {
            return Some(Some(active.to_owned()));
        }
        let remaining = self.panes();
        let next = order[..at]
            .iter()
            .rev()
            .chain(&order[at + 1..])
            .find(|p| remaining.contains(&p.as_str()))?
            .clone();
        self.mark_active(Some(&next));
        Some(Some(next))
    }

    /// Titre choisi pour le panneau `terminal`, s'il en a un : nettoyé et coupé comme à l'écriture, la
    /// disposition pouvant venir de n'importe quel client.
    pub fn pane_title(&self, terminal: &str) -> Option<String> {
        match self {
            Node::Pane {
                terminal: id,
                extra,
                ..
            } if id == terminal => clean_title(extra.get("title")?.as_str()?),
            Node::Pane { .. } => None,
            Node::Split { children, .. } => children.iter().find_map(|c| c.pane_title(terminal)),
        }
    }

    /// Pose (ou retire, `None`) le titre du panneau `terminal` (Orca,
    /// `titles/use-pane-title-rename-actions.ts`) : nettoyé (`sanitize_title`), coupé à
    /// `MAX_PANE_TITLE` caractères ; vide après nettoyage, il est retiré. Faux si rien ne change ou si
    /// le panneau est absent.
    pub fn set_pane_title(&mut self, terminal: &str, title: Option<String>) -> bool {
        let Some(extra) = self.pane_extra(terminal) else {
            return false;
        };
        let title = title.and_then(|t| clean_title(&t)).map(Value::String);
        if extra.get("title") == title.as_ref() {
            return false;
        }
        match title {
            Some(title) => extra.insert("title".into(), title),
            None => extra.remove("title"),
        };
        true
    }

    /// Clés libres du (premier) panneau `terminal`.
    fn pane_extra(&mut self, terminal: &str) -> Option<&mut Map<String, Value>> {
        match self {
            Node::Pane {
                terminal: id,
                extra,
                ..
            } => (id == terminal).then_some(extra),
            Node::Split { children, .. } => {
                children.iter_mut().find_map(|c| c.pane_extra(terminal))
            }
        }
    }

    /// Tailles de la scission, si elles valent pour ses enfants (une par enfant, finies, > 0).
    pub fn valid_sizes(&self) -> Option<&[f32]> {
        let Node::Split {
            children,
            sizes: Some(sizes),
            ..
        } = self
        else {
            return None;
        };
        (sizes.len() == children.len() && sizes.iter().all(|s| s.is_finite() && *s > 0.0))
            .then_some(sizes.as_slice())
    }

    /// Aucun panneau actif : le premier le devient.
    pub(crate) fn ensure_active(&mut self) {
        if self.active().is_none() {
            let first = self.panes()[0].to_owned();
            self.mark_active(Some(&first));
        }
    }

    fn leaves(&self) -> Vec<(&str, bool)> {
        match self {
            Node::Pane {
                terminal, active, ..
            } => vec![(terminal.as_str(), *active)],
            Node::Split { children, .. } => children.iter().flat_map(Node::leaves).collect(),
        }
    }

    /// Seul `id` reste actif ; aucun si `id` est `None` ou absent.
    fn mark_active(&mut self, id: Option<&str>) {
        match self {
            Node::Pane {
                terminal, active, ..
            } => *active = id == Some(terminal.as_str()),
            Node::Split { children, .. } => children.iter_mut().for_each(|c| c.mark_active(id)),
        }
    }

    /// Voir `insert` ; vrai une fois le panneau placé.
    fn insert_after(&mut self, target: &str, new_id: &str, axis: Axis) -> bool {
        let is_target =
            |node: &Node| matches!(node, Node::Pane { terminal, .. } if terminal == target);
        if is_target(self) {
            *self = Node::Split {
                axis,
                children: vec![self.clone(), leaf(new_id, true)],
                sizes: None,
                extra: Map::new(),
            };
            return true;
        }
        let Node::Split {
            axis: own,
            children,
            sizes,
            ..
        } = self
        else {
            return false;
        };
        for i in 0..children.len() {
            if *own == axis && is_target(&children[i]) {
                children.insert(i + 1, leaf(new_id, true));
                *sizes = None;
                return true;
            }
            if children[i].insert_after(target, new_id, axis) {
                return true;
            }
        }
        false
    }

    /// Retire les panneaux `id` ; vrai si `self` est alors vide.
    fn prune(&mut self, id: &str) -> bool {
        let Node::Split {
            children, sizes, ..
        } = self
        else {
            return self.panes() == [id];
        };
        let before = children.len();
        children.retain_mut(|c| !c.prune(id));
        if children.len() != before {
            *sizes = None;
        }
        match children.len() {
            0 => true,
            1 => {
                *self = children.remove(0);
                false
            }
            _ => false,
        }
    }
}

/// `tree` avec le terminal `id`, actif, à droite du panneau actif ; sans panneau actif, à droite de
/// tout ; sans arbre, il en devient la racine (sémantique de `nyris term new`).
pub fn add_pane(tree: Option<Node>, id: &str) -> Node {
    let Some(mut root) = tree else {
        return leaf(id, true);
    };
    match root.active().map(str::to_owned) {
        Some(active) => root.insert(&active, id, Axis::H),
        None => root = row(vec![root, leaf(id, true)]),
    }
    root
}

/// Accorde `tree` à la liste des terminaux du démon : retire les panneaux absents de la liste ou sortis
/// avec le code 0 ; garde les sortis avec un autre code ou un code inconnu (bandeau de relance) ; ajoute
/// à droite de la racine les terminaux vivants absents de l'arbre, non `background` ou d'un espace
/// (créés `background` : un client J2 ne les adopte jamais) ; laisse un seul
/// panneau actif (le premier si aucun). Rend aussi les terminaux sortis avec 0 retirés, que l'appelant
/// fait oublier au démon.
pub fn reconcile(
    tree: Option<Node>,
    terminals: &[v1::TerminalInfo],
) -> (Option<Node>, Vec<String>) {
    let mut tree = tree;
    let mut finished = Vec::new();
    if let Some(root) = &mut tree
        && drop_gone(root, terminals, &mut finished)
    {
        tree = None;
    }
    let mut present: Vec<String> = tree
        .as_ref()
        .map(|t| t.panes().into_iter().map(str::to_owned).collect())
        .unwrap_or_default();
    for t in terminals {
        if t.exited
            || (t.background && t.workspace_id.is_empty())
            || present.contains(&t.terminal_id)
        {
            continue;
        }
        let pane = leaf(&t.terminal_id, false);
        tree = Some(match tree {
            None => pane,
            Some(Node::Split {
                axis: Axis::H,
                mut children,
                extra,
                ..
            }) => {
                children.push(pane);
                Node::Split {
                    axis: Axis::H,
                    children,
                    sizes: None,
                    extra,
                }
            }
            Some(root) => row(vec![root, pane]),
        });
        present.push(t.terminal_id.clone());
    }
    if let Some(root) = &mut tree {
        root.ensure_active();
    }
    (tree, finished)
}

/// Étape 1 de `reconcile` : retire de `tree` les panneaux absents de `terminals` ou sortis avec 0, et
/// ajoute ces derniers à `finished` (une seule fois chacun). Vrai si `tree` est alors vide.
pub(crate) fn drop_gone(
    tree: &mut Node,
    terminals: &[v1::TerminalInfo],
    finished: &mut Vec<String>,
) -> bool {
    let panes: Vec<String> = tree.panes().into_iter().map(str::to_owned).collect();
    for id in &panes {
        match terminals.iter().find(|t| &t.terminal_id == id) {
            Some(t) if !(t.exited && t.exit_code == Some(0)) => continue,
            // Identifiant en double (arbre ou autre onglet) : rendu une seule fois.
            Some(_) if !finished.contains(id) => finished.push(id.clone()),
            _ => {}
        }
        if tree.remove(id) == Some(None) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Arbre lu depuis un littéral `json!`.
    fn tree(value: Value) -> Node {
        parse(&value.to_string()).unwrap().unwrap()
    }

    /// JSON écrit, relu en `Value` : l'ordre des clés dépend des fonctions de serde_json.
    fn written(node: &Node) -> Value {
        serde_json::from_str(&to_json(node)).unwrap()
    }

    fn info(id: &str, exited: bool, exit_code: Option<i32>, background: bool) -> v1::TerminalInfo {
        v1::TerminalInfo {
            terminal_id: id.into(),
            exited,
            exit_code,
            background,
            ..Default::default()
        }
    }

    #[test]
    fn parse_accepts_cli_shapes() {
        assert_eq!(parse("").unwrap(), None);
        assert_eq!(parse("  \n").unwrap(), None);
        let raw = json!({ "split": "v", "ratio": 0.5, "children": [
            { "terminal": "a" },
            { "split": "h", "children": [{ "terminal": "b", "active": true }] },
        ]});
        let node = tree(raw.clone());
        assert_eq!(node.panes(), ["a", "b"]);
        assert_eq!(node.active(), Some("b"));
        assert_eq!(written(&node), raw);
    }

    #[test]
    fn parse_rejects_unknown_shapes_and_two_active() {
        let two_active = r#"{"split":"h","children":[{"terminal":"a","active":true},
            {"terminal":"b","active":true}]}"#;
        for raw in [
            "{",
            "null",
            "{}",
            "[]",
            r#"{"type":"row"}"#,
            two_active,
            r#"{"split":"h","children":[]}"#,
            r#"{"split":"x","children":[{"terminal":"a"}]}"#,
            r#"{"terminal":1}"#,
            r#"{"terminal":"a","active":"oui"}"#,
            r#"{"terminal":"a","split":"h","children":[{"terminal":"b"}]}"#,
            r#"{"split":"h","active":true,"children":[{"terminal":"a"}]}"#,
        ] {
            let err = parse(raw).expect_err(raw).to_string();
            assert!(err.starts_with("disposition illisible"), "{err}");
        }
        assert_eq!(
            parse(two_active).unwrap_err(),
            LayoutError::Unreadable("plusieurs panneaux actifs".into())
        );
        // Tailles mal formées : clé conservée telle quelle, l'arbre reste lisible.
        let raw = json!({ "split": "h", "sizes": "abc", "children": [{ "terminal": "a" }] });
        let node = tree(raw.clone());
        assert_eq!(node.valid_sizes(), None);
        assert_eq!(written(&node), raw);
    }

    #[test]
    fn add_pane_matches_cli() {
        assert_eq!(
            written(&add_pane(None, "a")),
            json!({ "terminal": "a", "active": true })
        );
        // Panneau actif dans une colonne : il est scindé en rangée.
        let column = tree(json!({ "split": "v", "children": [
            { "terminal": "a" },
            { "terminal": "b", "active": true },
        ]}));
        assert_eq!(
            written(&add_pane(Some(column), "c")),
            json!({ "split": "v", "children": [
                { "terminal": "a" },
                { "split": "h", "children": [
                    { "terminal": "b" },
                    { "terminal": "c", "active": true },
                ]},
            ]})
        );
        // Aucun panneau actif : à droite de tout, même si la racine est déjà une rangée.
        assert_eq!(
            written(&add_pane(Some(tree(json!({ "terminal": "a" }))), "b")),
            json!({ "split": "h", "children": [
                { "terminal": "a" },
                { "terminal": "b", "active": true },
            ]})
        );
        let row =
            tree(json!({ "split": "h", "children": [{ "terminal": "a" }, { "terminal": "b" }] }));
        assert_eq!(
            written(&add_pane(Some(row), "c")),
            json!({ "split": "h", "children": [
                { "split": "h", "children": [{ "terminal": "a" }, { "terminal": "b" }] },
                { "terminal": "c", "active": true },
            ]})
        );
        // Suite de `nyris term new` : une seule rangée, le dernier actif.
        let mut root = None;
        for id in ["a", "b", "c"] {
            root = Some(add_pane(root, id));
        }
        assert_eq!(
            written(&root.unwrap()),
            json!({ "split": "h", "children": [
                { "terminal": "a" },
                { "terminal": "b" },
                { "terminal": "c", "active": true },
            ]})
        );
    }

    #[test]
    fn unknown_keys_survive_roundtrip() {
        let node = parse(r#"{"terminal":"a","active":true,"x":1}"#)
            .unwrap()
            .unwrap();
        assert_eq!(
            written(&node),
            json!({ "terminal": "a", "active": true, "x": 1 })
        );
        let raw = json!({ "split": "h", "y": [1, 2], "sizes": [200.0, 300.0], "children": [
            { "terminal": "a", "z": { "k": "v" } },
            { "terminal": "b" },
        ]});
        assert_eq!(written(&tree(raw.clone())), raw);
    }

    #[test]
    fn insert_down_nests_vertical() {
        let mut node = tree(json!({ "split": "h", "sizes": [100.0, 200.0], "children": [
            { "terminal": "a", "active": true },
            { "terminal": "b" },
        ]}));
        node.insert("a", "c", Axis::V);
        assert_eq!(
            written(&node),
            json!({ "split": "h", "sizes": [100.0, 200.0], "children": [
                { "split": "v", "children": [{ "terminal": "a" }, { "terminal": "c", "active": true }] },
                { "terminal": "b" },
            ]})
        );
        // Racine seule : elle devient une colonne.
        let mut node = tree(json!({ "terminal": "a" }));
        node.insert("a", "b", Axis::V);
        assert_eq!(
            written(&node),
            json!({ "split": "v", "children": [{ "terminal": "a" }, { "terminal": "b", "active": true }] })
        );
        // Cible absente : rien ne change.
        let before = node.clone();
        node.insert("zz", "c", Axis::H);
        assert_eq!(node, before);
    }

    #[test]
    fn insert_right_in_row_adds_sibling() {
        let mut node = tree(json!({ "split": "h", "sizes": [100.0, 200.0], "children": [
            { "terminal": "a" },
            { "terminal": "b", "active": true },
        ]}));
        node.insert("a", "c", Axis::H);
        assert_eq!(
            written(&node),
            json!({ "split": "h", "children": [
                { "terminal": "a" },
                { "terminal": "c", "active": true },
                { "terminal": "b" },
            ]})
        );
        assert!(node.set_active("b"));
        assert_eq!(node.active(), Some("b"));
        assert!(!node.set_active("zz"));
        assert_eq!(node.active(), Some("b"));
    }

    #[test]
    fn remove_collapses_and_picks_previous() {
        let mut node = tree(json!({ "split": "h", "sizes": [1.0, 2.0], "children": [
            { "terminal": "a" },
            { "split": "v", "children": [{ "terminal": "b", "active": true }, { "terminal": "c" }] },
        ]}));
        assert_eq!(node.remove("zz"), None);
        // Actif retiré : le précédent dans l'ordre prend la main ; la colonne à un enfant disparaît.
        assert_eq!(node.remove("b"), Some(Some("a".into())));
        assert_eq!(
            written(&node),
            json!({ "split": "h", "sizes": [1.0, 2.0], "children": [
                { "terminal": "a", "active": true },
                { "terminal": "c" },
            ]})
        );
        // Premier retiré : le suivant ; la rangée à un enfant devient ce panneau.
        assert_eq!(node.remove("a"), Some(Some("c".into())));
        assert_eq!(written(&node), json!({ "terminal": "c", "active": true }));
        // Panneau inactif retiré : l'actif reste.
        let mut node = tree(json!({ "split": "h", "children": [
            { "terminal": "a" }, { "terminal": "b" }, { "terminal": "c", "active": true },
        ]}));
        assert_eq!(node.remove("a"), Some(Some("c".into())));
        assert_eq!(node.panes(), ["b", "c"]);
        assert_eq!(node.valid_sizes(), None);
        // Scission vide après retrait : elle disparaît aussi.
        let mut node = tree(json!({ "split": "h", "children": [
            { "split": "v", "children": [{ "terminal": "a" }] },
            { "terminal": "b" },
        ]}));
        assert_eq!(node.remove("a"), Some(Some("b".into())));
        assert_eq!(written(&node), json!({ "terminal": "b", "active": true }));
    }

    #[test]
    fn remove_last_is_empty() {
        let mut node = tree(json!({ "terminal": "a", "active": true }));
        assert_eq!(node.remove("a"), Some(None));
        let mut node = tree(json!({ "split": "v", "children": [{ "terminal": "a" }] }));
        assert_eq!(node.remove("a"), Some(None));
    }

    #[test]
    fn sizes_mismatch_ignored() {
        let sized = |sizes: Value| {
            tree(json!({ "split": "h", "sizes": sizes, "children": [
                { "terminal": "a" }, { "terminal": "b" },
            ]}))
        };
        assert_eq!(
            sized(json!([200.0, 300.5])).valid_sizes(),
            Some(&[200.0, 300.5][..])
        );
        for bad in [
            json!([200.0]),
            json!([1.0, 2.0, 3.0]),
            json!([0.0, 1.0]),
            json!([-1.0, 1.0]),
            json!([1e40, 1.0]),
            json!([]),
        ] {
            assert_eq!(sized(bad.clone()).valid_sizes(), None, "{bad}");
        }
        assert_eq!(tree(json!({ "terminal": "a" })).valid_sizes(), None);
    }

    #[test]
    fn sizes_set_over_malformed_ones_are_written() {
        let mut node = tree(json!({ "split": "h", "sizes": "abc", "children": [
            { "terminal": "a" }, { "terminal": "b" },
        ]}));
        let Node::Split { sizes, .. } = &mut node else {
            panic!("scission attendue");
        };
        *sizes = Some(vec![100.0, 200.0]);
        assert_eq!(written(&node)["sizes"], json!([100.0, 200.0]));
    }

    #[test]
    fn empty_id_pane_never_becomes_active() {
        let mut node = tree(json!({ "split": "h", "children": [
            { "terminal": "" }, { "terminal": "b", "active": true },
        ]}));
        node.insert("b", "c", Axis::H);
        assert_eq!(
            written(&node),
            json!({ "split": "h", "children": [
                { "terminal": "" }, { "terminal": "b" }, { "terminal": "c", "active": true },
            ]})
        );
    }

    #[test]
    fn reconcile_reports_duplicate_once() {
        let node = tree(json!({ "split": "h", "children": [
            { "terminal": "fini" }, { "terminal": "a" }, { "terminal": "fini" },
        ]}));
        let list = [
            info("fini", true, Some(0), false),
            info("a", false, None, false),
        ];
        let (node, dropped) = reconcile(Some(node), &list);
        assert_eq!(node.unwrap().panes(), ["a"]);
        assert_eq!(dropped, ["fini"]);
    }

    #[test]
    fn reconcile_drops_forgotten_and_exit0_keeps_failed() {
        let node = tree(json!({ "split": "h", "children": [
            { "terminal": "oublie" },
            { "terminal": "fini", "active": true },
            { "terminal": "echoue" },
            { "terminal": "inconnu" },
            { "terminal": "vivant" },
        ]}));
        let list = [
            info("fini", true, Some(0), false),
            info("echoue", true, Some(2), false),
            info("inconnu", true, None, false),
            info("vivant", false, None, false),
        ];
        let (node, dropped) = reconcile(Some(node), &list);
        let node = node.unwrap();
        assert_eq!(node.panes(), ["echoue", "inconnu", "vivant"]);
        assert_eq!(node.active(), Some("echoue"));
        // Seuls les terminaux encore listés sont à oublier côté démon.
        assert_eq!(dropped, ["fini"]);
        // Tout disparu : arbre vide.
        let (node, dropped) = reconcile(Some(tree(json!({ "terminal": "oublie" }))), &[]);
        assert_eq!((node, dropped), (None, Vec::<String>::new()));
    }

    #[test]
    fn reconcile_adds_orphans_right() {
        let list = [
            info("a", false, None, false),
            info("orphelin", false, None, false),
            info("cache", false, None, true),
            info("mort", true, Some(1), false),
        ];
        let (node, dropped) = reconcile(
            Some(tree(json!({ "terminal": "a", "active": true }))),
            &list,
        );
        assert!(dropped.is_empty());
        assert_eq!(
            written(&node.unwrap()),
            json!({ "split": "h", "children": [
                { "terminal": "a", "active": true },
                { "terminal": "orphelin" },
            ]})
        );
        // Racine déjà en rangée : un enfant de plus, tailles oubliées.
        let row = tree(json!({ "split": "h", "sizes": [1.0, 2.0], "children": [
            { "terminal": "a", "active": true }, { "terminal": "b" },
        ]}));
        let list = [
            info("a", false, None, false),
            info("b", false, None, false),
            info("c", false, None, false),
        ];
        assert_eq!(
            written(&reconcile(Some(row), &list).0.unwrap()),
            json!({ "split": "h", "children": [
                { "terminal": "a", "active": true }, { "terminal": "b" }, { "terminal": "c" },
            ]})
        );
        // Sans arbre : les orphelins le forment.
        let (node, _) = reconcile(None, &list);
        assert_eq!(node.unwrap().panes(), ["a", "b", "c"]);
        assert_eq!(reconcile(None, &[]).0, None);
    }

    #[test]
    fn reconcile_fixes_missing_active() {
        let list = [info("a", false, None, false), info("b", false, None, false)];
        let node =
            tree(json!({ "split": "v", "children": [{ "terminal": "a" }, { "terminal": "b" }] }));
        let (node, _) = reconcile(Some(node), &list);
        assert_eq!(node.unwrap().active(), Some("a"));
        let (node, _) = reconcile(None, &list);
        assert_eq!(node.unwrap().active(), Some("a"));
    }
    #[test]
    fn pane_title_set_trim_and_clear() {
        let mut node = tree(json!({ "split": "h", "children": [
            { "terminal": "a", "keep": 1 }, { "terminal": "b", "active": true },
        ]}));
        assert_eq!(node.pane_title("a"), None);
        assert!(node.set_pane_title("a", Some("  build \u{1b}\u{202e} ".into())));
        assert_eq!(node.pane_title("a"), Some("build".into()));
        assert_eq!(node.pane_title("b"), None);
        // Inchangé, panneau absent : rien.
        assert!(!node.set_pane_title("a", Some("build".into())));
        assert!(!node.set_pane_title("x", Some("y".into())));
        // Gardé à l'écriture, relu, autres clés intactes.
        let again = tree(written(&node));
        assert_eq!(again.pane_title("a"), Some("build".into()));
        assert_eq!(written(&again)["children"][0]["keep"], 1);
        // 128 caractères au plus.
        assert!(node.set_pane_title("b", Some("é".repeat(300))));
        assert_eq!(node.pane_title("b"), Some("é".repeat(MAX_PANE_TITLE)));
        // Vide après nettoyage, ou `None` : retiré.
        assert!(node.set_pane_title("a", Some(" \u{7} ".into())));
        assert_eq!(node.pane_title("a"), None);
        assert!(written(&node)["children"][0].get("title").is_none());
        assert!(!node.set_pane_title("a", None));
        assert!(node.set_pane_title("b", None));
        assert_eq!(node.pane_title("b"), None);
        // Titre illisible (pas une chaîne) : aucun ; `None` le retire.
        let mut odd = tree(json!({ "terminal": "a", "title": 3 }));
        assert_eq!(odd.pane_title("a"), None);
        assert!(odd.set_pane_title("a", None));
        assert_eq!(written(&odd), json!({ "terminal": "a" }));
    }
    /// Titre lu d'une disposition écrite par un autre client : nettoyé, coupé, vide → aucun.
    #[test]
    fn pane_title_read_is_sanitized() {
        let node = tree(json!({ "split": "h", "children": [
            { "terminal": "a", "title": "\u{202e}abc\u{1b}x" },
            { "terminal": "b", "title": "é".repeat(5000) },
            { "terminal": "c", "title": " \u{7}\u{2066} " },
        ]}));
        assert_eq!(node.pane_title("a").as_deref(), Some("abcx"));
        assert_eq!(node.pane_title("b"), Some("é".repeat(MAX_PANE_TITLE)));
        assert_eq!(node.pane_title("c"), None);
    }

    /// Le flottant garde ses panneaux et n'adopte rien, ni les terminaux de la principale ni un
    /// terminal `background` absent de son arbre ; un terminal de la principale glissé dans son arbre
    /// en est retiré.
    #[test]
    fn floating_never_adopts() {
        let list = [
            info("a", false, None, false),
            info("f", false, None, true),
            info("g", false, None, true),
        ];
        let held: Vec<_> = terminals_for(FLOATING, &list).cloned().collect();
        let (floating, _) = reconcile(Some(leaf("f", true)), &held);
        assert_eq!(floating.unwrap().panes(), ["f"]);
        assert_eq!(reconcile(None, &held).0, None);
        let both = tree(json!({ "split": "h", "children": [
            { "terminal": "a" }, { "terminal": "f", "active": true },
        ]}));
        let (floating, _) = reconcile(Some(both), &held);
        assert_eq!(floating.unwrap().panes(), ["f"]);
    }

    /// Terminal d'espace : créé `background` par le démon.
    fn in_workspace(id: &str, workspace: &str) -> v1::TerminalInfo {
        v1::TerminalInfo {
            workspace_id: workspace.into(),
            ..info(id, false, None, true)
        }
    }

    fn mixed() -> [v1::TerminalInfo; 4] {
        [
            info("a", false, None, false),
            info("f", false, None, true),
            in_workspace("w1", "1"),
            in_workspace("w2", "2"),
        ]
    }

    fn adopted(name: &str, list: &[v1::TerminalInfo]) -> Vec<String> {
        let held: Vec<_> = terminals_for(name, list).cloned().collect();
        reconcile(None, &held)
            .0
            .map(|n| n.panes().into_iter().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    #[test]
    fn workspace_layout_adopts_only_its_terminals() {
        let list = mixed();
        assert_eq!(adopted(&workspace_layout("1"), &list), ["w1"]);
        assert_eq!(adopted(&workspace_layout("2"), &list), ["w2"]);
        assert!(adopted("ws:", &list).is_empty());
        assert!(adopted("autre", &list).is_empty());
    }

    /// `main` adopte les terminaux sans espace, jamais ceux d'un espace ni le flottant ; un panneau
    /// d'espace glissé dans son arbre en est retiré.
    #[test]
    fn main_adopts_terminals_without_workspace() {
        let list = mixed();
        assert_eq!(adopted(MAIN, &list), ["a"]);
        let held: Vec<_> = terminals_for(MAIN, &list).cloned().collect();
        let both = tree(json!({ "split": "h", "children": [
            { "terminal": "a", "active": true }, { "terminal": "w1" },
        ]}));
        assert_eq!(reconcile(Some(both), &held).0.unwrap().panes(), ["a"]);
    }

    /// `ui.windows` : document de l'app, ni espace ni terminaux.
    #[test]
    fn windows_name_is_not_a_workspace() {
        assert_eq!(layout_workspace_id(WINDOWS), None);
        assert!(adopted(WINDOWS, &mixed()).is_empty());
    }
}
