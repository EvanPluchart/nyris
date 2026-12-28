//! État de la barre de projets : le document `ui.sidebar` que le démon garde sans le lire, et ce que
//! l'app en tire (`SidebarState`).
//!
//! Le document est un objet JSON `{"version": 1, …}` dont les clés ne font que s'ajouter ; toute clé
//! inconnue est gardée à l'écriture, dont `orca`, posée par l'import d'Orca (J3a) quand elle manque.
//! Chaque réglage se lit dans la clé de Nyris, sinon dans `orca`, sinon prend le défaut du
//! propriétaire.
//!
//! Statuts par défaut et libellés anglais d'Orca repris de son
//! `src/shared/workspace-status/workspace-status-defaults.ts` (MIT).

use std::collections::BTreeSet;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const MIN_WIDTH: f32 = 220.;
pub const MAX_WIDTH: f32 = 480.;
pub const DEFAULT_WIDTH: f32 = 280.;

/// Largeur ramenée à `MIN_WIDTH..=MAX_WIDTH`.
pub fn clamp_width(w: f32) -> f32 {
    w.clamp(MIN_WIDTH, MAX_WIDTH)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GroupBy {
    #[default]
    Project,
    None,
    Status,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SortBy {
    #[default]
    Manual,
    Recent,
    Name,
    Project,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProjectOrder {
    #[default]
    Manual,
    Recent,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CardStyle {
    #[default]
    V2,
    Compact,
}

/// Champ absent : son défaut.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Filters {
    pub projects: Vec<String>,
    pub hide_sleeping: bool,
    pub except_default_branch: bool,
    pub hide_default_branch: bool,
    pub hide_detached: bool,
}

impl Default for Filters {
    fn default() -> Self {
        Self {
            projects: Vec::new(),
            hide_sleeping: false,
            except_default_branch: true,
            hide_default_branch: false,
            hide_detached: false,
        }
    }
}

/// Lignes montrées sur une carte ; champ absent : montré.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CardDisplay {
    pub branch: bool,
    pub note: bool,
    pub status: bool,
    pub children: bool,
}

impl Default for CardDisplay {
    fn default() -> Self {
        Self {
            branch: true,
            note: true,
            status: true,
            children: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub id: String,
    pub label: String,
    pub color: String,
}

/// Statuts par défaut : identifiant d'Orca, libellé, couleur, couleur sur le thème clair (≥ 3:1 sur
/// son fond de barre), libellé par défaut d'Orca.
const DEFAULT_STATUSES: [(&str, &str, &str, &str, &str); 4] = [
    ("todo", "À faire", "#8a9099", "#7f848d", "Todo"),
    (
        "in-progress",
        "En cours",
        "#c8b26a",
        "#92824d",
        "In progress",
    ),
    ("in-review", "En revue", "#7fae8a", "#668b6e", "In review"),
    ("completed", "Terminé", "#a8968c", "#908178", "Done"),
];

/// Couleur d'un statut sans couleur lisible.
const NEUTRAL: &str = "#8a9099";

pub fn default_statuses() -> Vec<Status> {
    DEFAULT_STATUSES
        .iter()
        .map(|(id, label, color, ..)| Status {
            id: (*id).into(),
            label: (*label).into(),
            color: (*color).into(),
        })
        .collect()
}

/// Couleur à peindre : sur le thème clair, une couleur par défaut passe à sa teinte plus sombre ; les
/// autres restent telles quelles.
pub fn status_color(color: &str, light: bool) -> &str {
    DEFAULT_STATUSES
        .iter()
        .find(|s| light && s.2.eq_ignore_ascii_case(color))
        .map_or(color, |s| s.3)
}

/// Ce que la barre montre, tiré du document.
#[derive(Clone, Debug, PartialEq)]
pub struct SidebarState {
    pub group_by: GroupBy,
    pub sort_by: SortBy,
    pub project_order: ProjectOrder,
    pub collapsed: BTreeSet<String>,
    pub filters: Filters,
    pub card_style: CardStyle,
    pub card: CardDisplay,
    /// Bornée à `MIN_WIDTH..=MAX_WIDTH`.
    pub width: f32,
    pub statuses: Vec<Status>,
    /// Lignes « N worktrees masqués » ouvertes (`external:<projet>`) ; fermées par défaut.
    pub expanded: BTreeSet<String>,
    /// Chemins des worktrees externes gardés masqués : hors du compte de leur ligne (errata J3d).
    pub kept_hidden: BTreeSet<String>,
    /// Section « Agents » dépliée (`agentsOpen`, J6c) ; vrai par défaut.
    pub agents_open: bool,
}

/// Document `ui.sidebar` entier, clés inconnues comprises.
#[derive(Clone, Debug, PartialEq)]
pub struct SidebarDoc {
    pub raw: Map<String, Value>,
}

impl Default for SidebarDoc {
    fn default() -> Self {
        Self::parse("")
    }
}

/// `value` lue en `T` ; illisible : `None`.
fn read<T: DeserializeOwned>(value: Option<&Value>) -> Option<T> {
    T::deserialize(value?).ok()
}

impl SidebarDoc {
    /// Vide ou illisible (pas un objet JSON) : `{"version": 1}`.
    pub fn parse(json: &str) -> SidebarDoc {
        let mut raw = match serde_json::from_str(json) {
            Ok(Value::Object(raw)) => raw,
            _ if json.trim().is_empty() => Map::new(),
            _ => {
                tracing::warn!(
                    "{} illisible : document neuf",
                    nyris_runtime::layout::SIDEBAR
                );
                Map::new()
            }
        };
        raw.entry("version").or_insert(Value::from(1));
        SidebarDoc { raw }
    }

    pub fn to_json(&self) -> String {
        Value::Object(self.raw.clone()).to_string()
    }

    /// Pose `key` ; `None` la retire.
    pub fn set<T: Serialize>(&mut self, key: &str, value: Option<T>) {
        match value.map(serde_json::to_value) {
            Some(Ok(value)) => {
                self.raw.insert(key.into(), value);
            }
            Some(Err(e)) => tracing::warn!("{key} non enregistrée : {e}"),
            None => {
                self.raw.shift_remove(key);
            }
        }
    }

    /// Clés dont la valeur diffère entre `self` et `other` (posées, changées ou retirées).
    pub fn changed_keys(&self, other: &SidebarDoc) -> BTreeSet<String> {
        self.raw
            .keys()
            .chain(other.raw.keys())
            .filter(|k| self.raw.get(*k) != other.raw.get(*k))
            .cloned()
            .collect()
    }

    /// `theirs` (relu après un refus), avec nos valeurs de `keys`, les seules que nous avons changées :
    /// tout le reste vient de `theirs`, `orca` comprise, et une écriture d'ailleurs sur une autre clé
    /// n'est pas défaite.
    pub fn merge_into(&self, theirs: &SidebarDoc, keys: &BTreeSet<String>) -> SidebarDoc {
        let mut merged = theirs.clone();
        for key in keys {
            match self.raw.get(key) {
                Some(value) => {
                    merged.raw.insert(key.clone(), value.clone());
                }
                None => {
                    merged.raw.shift_remove(key);
                }
            }
        }
        merged
    }

    /// Chaque réglage : la valeur de Nyris lisible, sinon celle tirée d'`orca`, sinon le défaut.
    pub fn resolve(&self) -> SidebarState {
        let own = |key| self.raw.get(key);
        let orca = self.raw.get("orca").and_then(Value::as_object);
        let theirs = |key| orca.and_then(|o| o.get(key));
        let theirs_str = |key| theirs(key).and_then(Value::as_str);
        SidebarState {
            group_by: read(own("groupBy"))
                .or_else(|| match theirs_str("groupBy")? {
                    "repo" | "pr-status" => Some(GroupBy::Project),
                    "none" => Some(GroupBy::None),
                    "workspace-status" => Some(GroupBy::Status),
                    _ => None,
                })
                .unwrap_or_default(),
            sort_by: read(own("sortBy"))
                .or_else(|| match theirs_str("sortBy")? {
                    "manual" => Some(SortBy::Manual),
                    "recent" | "smart" => Some(SortBy::Recent),
                    "name" => Some(SortBy::Name),
                    "repo" => Some(SortBy::Project),
                    _ => None,
                })
                .unwrap_or_default(),
            project_order: read(own("projectOrder"))
                .or_else(|| match theirs_str("projectOrderBy")? {
                    "manual" => Some(ProjectOrder::Manual),
                    "recent" => Some(ProjectOrder::Recent),
                    _ => None,
                })
                .unwrap_or_default(),
            collapsed: read(own("collapsed"))
                .or_else(|| read(theirs("collapsed")))
                .unwrap_or_default(),
            filters: read(own("filters")).unwrap_or_default(),
            card_style: read(own("cardStyle")).unwrap_or_default(),
            card: read(own("card"))
                .or_else(|| {
                    let shown: Vec<String> = read(theirs("worktreeCardProperties"))?;
                    let has = |p: &str| shown.iter().any(|s| s == p);
                    Some(CardDisplay {
                        branch: has("branch"),
                        note: has("comment"),
                        status: has("status"),
                        children: true,
                    })
                })
                .unwrap_or_default(),
            width: read::<f32>(own("width"))
                .filter(|w| w.is_finite())
                .map_or(DEFAULT_WIDTH, clamp_width),
            statuses: read(own("statuses"))
                .or_else(|| orca_statuses(theirs("workspaceStatuses")?))
                .unwrap_or_else(default_statuses),
            expanded: read(own("expanded")).unwrap_or_default(),
            kept_hidden: read(own("keptHidden")).unwrap_or_default(),
            agents_open: read(own("agentsOpen")).unwrap_or(true),
        }
    }
}

/// `workspaceStatuses` d'Orca (`[{id, label, color}]`), dans le même ordre : un statut par défaut
/// d'Orca encore à son libellé prend le libellé et la couleur français ; sinon libellé gardé, couleur
/// gardée si c'est un hex. Liste vide ou illisible : `None`.
fn orca_statuses(value: &Value) -> Option<Vec<Status>> {
    let statuses: Vec<Status> = value
        .as_array()?
        .iter()
        .filter_map(|s| {
            let field = |k| s.get(k).and_then(Value::as_str);
            let (id, label) = (field("id")?, field("label")?);
            if let Some((_, fr, color, ..)) =
                DEFAULT_STATUSES.iter().find(|d| d.0 == id && d.4 == label)
            {
                return Some(Status {
                    id: id.into(),
                    label: (*fr).into(),
                    color: (*color).into(),
                });
            }
            let color = field("color")
                .filter(|c| nyris_ui::contrast::parse_hex(c).is_some())
                .unwrap_or(NEUTRAL);
            Some(Status {
                id: id.into(),
                label: label.into(),
                color: color.into(),
            })
        })
        .collect();
    (!statuses.is_empty()).then_some(statuses)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(json: Value) -> SidebarDoc {
        SidebarDoc::parse(&json.to_string())
    }

    fn keys(keys: &[&str]) -> BTreeSet<String> {
        keys.iter().map(|k| (*k).to_owned()).collect()
    }

    #[test]
    fn empty_doc_resolves_to_owner_defaults() {
        let s = SidebarDoc::parse("").resolve();
        assert_eq!(s.group_by, GroupBy::Project);
        assert_eq!(s.sort_by, SortBy::Manual);
        assert_eq!(s.project_order, ProjectOrder::Manual);
        assert_eq!(s.width, 280.);
        assert_eq!(s.card_style, CardStyle::V2);
        assert_eq!(s.card, CardDisplay::default());
        assert!(s.filters.except_default_branch);
        assert!(s.collapsed.is_empty());
        let labels: Vec<_> = s.statuses.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, ["À faire", "En cours", "En revue", "Terminé"]);
        assert_eq!(SidebarDoc::parse("").to_json(), r#"{"version":1}"#);
        assert_eq!(SidebarDoc::parse("[1]").to_json(), r#"{"version":1}"#);
    }

    #[test]
    fn orca_key_fills_absent_fields() {
        let s = doc(serde_json::json!({"version": 1, "orca": {
            "groupBy": "workspace-status", "sortBy": "repo", "projectOrderBy": "recent",
            "collapsed": ["group:g1", "project:p1"],
            "workspaceStatuses": [
                {"id": "todo", "label": "Todo", "color": "neutral"},
                {"id": "x", "label": "Bloqué", "color": "#ff0000"}
            ],
            "worktreeCardProperties": ["status", "comment"]
        }}))
        .resolve();
        assert_eq!(s.group_by, GroupBy::Status);
        assert_eq!(s.sort_by, SortBy::Project);
        assert_eq!(s.project_order, ProjectOrder::Recent);
        assert_eq!(s.collapsed, keys(&["group:g1", "project:p1"]));
        let statuses: Vec<_> = s
            .statuses
            .iter()
            .map(|s| (s.id.as_str(), s.label.as_str(), s.color.as_str()))
            .collect();
        assert_eq!(
            statuses,
            [("todo", "À faire", "#8a9099"), ("x", "Bloqué", "#ff0000")]
        );
        assert_eq!(
            s.card,
            CardDisplay {
                branch: false,
                note: true,
                status: true,
                children: true,
            }
        );
    }

    #[test]
    fn own_key_beats_orca() {
        let s =
            doc(serde_json::json!({"version": 1, "sortBy": "name", "orca": {"sortBy": "recent"}}))
                .resolve();
        assert_eq!(s.sort_by, SortBy::Name);
    }

    #[test]
    fn smart_and_pr_status_fall_back() {
        let s =
            doc(serde_json::json!({"orca": {"sortBy": "smart", "groupBy": "pr-status"}})).resolve();
        assert_eq!(s.sort_by, SortBy::Recent);
        assert_eq!(s.group_by, GroupBy::Project);
        let s = doc(serde_json::json!({"orca": {"sortBy": "futur", "groupBy": 3}})).resolve();
        assert_eq!((s.sort_by, s.group_by), (SortBy::Manual, GroupBy::Project));
    }

    /// J6c : section « Agents » dépliée par défaut ; repliée, relue repliée ; clés inconnues gardées.
    #[test]
    fn agents_open_roundtrip() {
        let mut d = doc(serde_json::json!({"futur": 3}));
        assert!(d.resolve().agents_open);
        d.set("agentsOpen", Some(false));
        let back = SidebarDoc::parse(&d.to_json());
        assert!(!back.resolve().agents_open);
        assert_eq!(back.raw["futur"], 3);
    }

    #[test]
    fn unknown_keys_survive_set() {
        let mut d = doc(serde_json::json!({"version": 1, "orca": {"sortBy": "name"}, "futur": 3}));
        d.set("width", Some(300.));
        let back = SidebarDoc::parse(&d.to_json());
        assert_eq!(back.raw["orca"], serde_json::json!({"sortBy": "name"}));
        assert_eq!(back.raw["futur"], 3);
        assert_eq!(back.raw["width"], 300.);
        d.set::<f32>("width", None);
        assert!(!d.raw.contains_key("width"));
    }

    #[test]
    fn merge_keeps_ours_and_their_rest() {
        let ours = doc(serde_json::json!({"version": 1, "width": 300}));
        let theirs =
            doc(serde_json::json!({"version": 1, "orca": {"sortBy": "recent"}, "width": 250}));
        let merged = ours.merge_into(&theirs, &keys(&["width"]));
        assert_eq!(merged.raw["width"], 300);
        assert_eq!(merged.raw["orca"], serde_json::json!({"sortBy": "recent"}));
    }

    /// Notre `sortBy`, périmé, ne défait pas celui écrit ailleurs pendant que nous posions `width` ;
    /// une clé que nous avons retirée reste retirée.
    #[test]
    fn merge_reapplies_only_changed_keys() {
        let before =
            doc(serde_json::json!({"version": 1, "sortBy": "recent", "cardStyle": "compact"}));
        let mut ours = before.clone();
        ours.set("width", Some(300));
        ours.set::<CardStyle>("cardStyle", None);
        let changed = before.changed_keys(&ours);
        assert_eq!(changed, keys(&["cardStyle", "width"]));
        let theirs =
            doc(serde_json::json!({"version": 1, "sortBy": "name", "cardStyle": "compact"}));
        let merged = ours.merge_into(&theirs, &changed).resolve();
        assert_eq!(merged.sort_by, SortBy::Name);
        assert_eq!(merged.width, 300.);
        assert_eq!(merged.card_style, CardStyle::V2);
    }

    #[test]
    fn width_is_clamped() {
        assert_eq!(doc(serde_json::json!({"width": 100})).resolve().width, 220.);
        assert_eq!(doc(serde_json::json!({"width": 900})).resolve().width, 480.);
        assert_eq!(
            doc(serde_json::json!({"width": 300.5})).resolve().width,
            300.5
        );
    }

    #[test]
    fn clamp_width_bounds() {
        assert_eq!(clamp_width(100.), 220.);
        assert_eq!(clamp_width(900.), 480.);
        assert_eq!(clamp_width(300.), 300.);
    }

    #[test]
    fn bad_own_value_counts_as_absent() {
        let s = doc(serde_json::json!({"groupBy": 3, "orca": {"groupBy": "none"}})).resolve();
        assert_eq!(s.group_by, GroupBy::None);
        // Un réglage illisible ne gâte pas les autres.
        let s =
            doc(serde_json::json!({"filters": {"hideSleeping": "oui"}, "width": 300})).resolve();
        assert_eq!(s.filters, Filters::default());
        assert_eq!(s.width, 300.);
    }

    /// Marques non textuelles : ≥ 3:1 sur le fond de la barre, sombre (`#121316`) et clair
    /// (`#efede8`, teinte plus sombre).
    #[test]
    fn default_status_colors_readable() {
        use nyris_ui::contrast::{parse_hex, ratio};
        for status in default_statuses() {
            for (light, bg) in [(false, "#121316"), (true, "#efede8")] {
                let color = status_color(&status.color, light);
                let r = ratio(parse_hex(color).unwrap(), parse_hex(bg).unwrap());
                assert!(r >= 3.0, "{} ({color}) sur {bg} : {r:.2}", status.id);
            }
        }
        assert_eq!(status_color("#ff0000", true), "#ff0000");
    }
}
