//! Document `ui.windows` (spec J4 §5.8) : fenêtres de l'app, leur espace, leurs bornes, leur état et
//! leur écran ; la fenêtre au premier plan. Pur : lu et écrit par `Link` seul.
//!
//! Format : `{"windows": [{"id": "w-…", "kind": "full" | "tabs", "space": "<id>" | "" | null,
//! "bounds": {"x", "y", "w", "h"}, "state": "windowed" | "maximized" | "fullscreen",
//! "display"?: "<uuid>", "active_tab"?: "t-…", "right"?: {"open", "panel", "width"}}],
//! "focused"?: "w-…"}`. Les autres clés sont gardées ; un enregistrement d'une sorte inconnue est
//! gardé tel quel, jamais ouvert.

use gpui::{Bounds, Pixels, point, px, size};
use nyris_runtime::layout::{LayoutError, doc_version};
use serde_json::{Map, Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WinKind {
    /// Fenêtre complète : barre de gauche, un espace.
    Full,
    /// Fenêtre d'onglets d'un espace (tâche 4).
    Tabs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WinState {
    Windowed,
    Maximized,
    Fullscreen,
}

/// Barre de droite d'une fenêtre complète (spec J5 §5.6) ; `width` à 100 %.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RightState {
    pub open: bool,
    pub panel: String,
    pub width: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct WinRecord {
    pub id: String,
    pub kind: WinKind,
    /// `Some("")` : « Hors projet » ; `None` : aucun espace. Toujours `Some` pour `Tabs` (sans espace :
    /// dans `others`).
    pub space: Option<String>,
    /// Bornes de la fenêtre non agrandie (gardées en plein écran ou agrandie).
    pub bounds: Bounds<Pixels>,
    pub state: WinState,
    /// UUID de l'écran.
    pub display: Option<String>,
    pub active_tab: Option<String>,
    /// Barre de droite ; `None` : jamais touchée, ou illisible.
    pub right: Option<RightState>,
    extra: Map<String, Value>,
}

impl WinRecord {
    pub(crate) fn new(id: String, kind: WinKind, bounds: Bounds<Pixels>) -> Self {
        WinRecord {
            id,
            kind,
            space: None,
            bounds,
            state: WinState::Windowed,
            display: None,
            active_tab: None,
            right: None,
            extra: Map::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct WindowsDoc {
    pub windows: Vec<WinRecord>,
    pub focused: Option<String>,
    /// Enregistrements d'une sorte inconnue, gardés tels quels, jamais ouverts.
    others: Vec<Value>,
    extra: Map<String, Value>,
}

/// Identifiant d'une fenêtre neuve.
pub(crate) fn new_window_id() -> String {
    format!("w-{}", uuid::Uuid::now_v7())
}

fn unreadable(what: &str) -> LayoutError {
    LayoutError::Unreadable(format!("ui.windows : {what}"))
}

/// Document lu ; vide : défaut. Version plus récente : `TooNew` ; JSON ou champ mal formé :
/// `Unreadable`.
pub(crate) fn parse_windows(json: &str) -> Result<WindowsDoc, LayoutError> {
    if json.trim().is_empty() {
        return Ok(WindowsDoc::default());
    }
    let value: Value =
        serde_json::from_str(json).map_err(|e| LayoutError::Unreadable(e.to_string()))?;
    let v = doc_version(json);
    if v > 1 {
        return Err(LayoutError::TooNew(v));
    }
    let Value::Object(mut extra) = value else {
        return Err(unreadable("racine"));
    };
    extra.remove("v");
    let focused = match extra.remove("focused") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s),
        Some(_) => return Err(unreadable("focused")),
    };
    let records = match extra.remove("windows") {
        None => Vec::new(),
        Some(Value::Array(records)) => records,
        Some(_) => return Err(unreadable("windows")),
    };
    let mut doc = WindowsDoc {
        focused,
        extra,
        ..Default::default()
    };
    for record in records {
        let kind = match record.get("kind") {
            Some(Value::String(k)) if k == "full" => WinKind::Full,
            Some(Value::String(k)) if k == "tabs" => WinKind::Tabs,
            Some(Value::String(_)) => {
                doc.others.push(record);
                continue;
            }
            _ => return Err(unreadable("kind")),
        };
        // Fenêtre d'onglets sans espace : rien à montrer, gardée comme une sorte inconnue.
        if kind == WinKind::Tabs && matches!(record.get("space"), None | Some(Value::Null)) {
            doc.others.push(record);
            continue;
        }
        doc.windows.push(record_from(record, kind)?);
    }
    Ok(doc)
}

fn record_from(record: Value, kind: WinKind) -> Result<WinRecord, LayoutError> {
    let Value::Object(mut extra) = record else {
        return Err(unreadable("enregistrement"));
    };
    extra.remove("kind");
    let string = |value: Option<Value>, what: &str| match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(unreadable(what)),
    };
    let id = string(extra.remove("id"), "id")?
        .filter(|id| !id.is_empty())
        .ok_or_else(|| unreadable("id"))?;
    let space = string(extra.remove("space"), "space")?;
    let display = string(extra.remove("display"), "display")?;
    let active_tab = string(extra.remove("active_tab"), "active_tab")?;
    let state = match extra.remove("state") {
        Some(Value::String(s)) if s == "windowed" => WinState::Windowed,
        Some(Value::String(s)) if s == "maximized" => WinState::Maximized,
        Some(Value::String(s)) if s == "fullscreen" => WinState::Fullscreen,
        _ => return Err(unreadable("state")),
    };
    let bounds = extra.remove("bounds").ok_or_else(|| unreadable("bounds"))?;
    let n = |key: &str| {
        bounds
            .get(key)
            .and_then(Value::as_f64)
            .map(|n| px(n as f32))
            .ok_or_else(|| unreadable("bounds"))
    };
    let bounds = Bounds::new(point(n("x")?, n("y")?), size(n("w")?, n("h")?));
    let right = extra.remove("right").as_ref().and_then(right_from);
    Ok(WinRecord {
        id,
        kind,
        space,
        bounds,
        state,
        display,
        active_tab,
        right,
        extra,
    })
}

/// `right` lu ; illisible : `None` (la fenêtre reste lisible, la barre reprend son défaut).
fn right_from(value: &Value) -> Option<RightState> {
    Some(RightState {
        open: value.get("open")?.as_bool()?,
        panel: value.get("panel")?.as_str()?.to_owned(),
        width: value.get("width")?.as_f64()? as f32,
    })
}

/// Document écrit, sans `v` (version 1) ; `display` et `active_tab` omis s'ils sont absents.
pub(crate) fn to_json_windows(doc: &WindowsDoc) -> String {
    let mut windows: Vec<Value> = doc.windows.iter().map(record_json).collect();
    windows.extend(doc.others.iter().cloned());
    let mut root = doc.extra.clone();
    root.insert("windows".into(), Value::Array(windows));
    if let Some(focused) = &doc.focused {
        root.insert("focused".into(), focused.clone().into());
    }
    Value::Object(root).to_string()
}

fn record_json(rec: &WinRecord) -> Value {
    let mut out = rec.extra.clone();
    let b = rec.bounds;
    out.insert("id".into(), rec.id.clone().into());
    let kind = match rec.kind {
        WinKind::Full => "full",
        WinKind::Tabs => "tabs",
    };
    out.insert("kind".into(), kind.into());
    out.insert("space".into(), rec.space.clone().into());
    out.insert(
        "bounds".into(),
        json!({
            "x": f32::from(b.origin.x),
            "y": f32::from(b.origin.y),
            "w": f32::from(b.size.width),
            "h": f32::from(b.size.height),
        }),
    );
    let state = match rec.state {
        WinState::Windowed => "windowed",
        WinState::Maximized => "maximized",
        WinState::Fullscreen => "fullscreen",
    };
    out.insert("state".into(), state.into());
    if let Some(display) = &rec.display {
        out.insert("display".into(), display.clone().into());
    }
    if let Some(tab) = &rec.active_tab {
        out.insert("active_tab".into(), tab.clone().into());
    }
    if let Some(right) = &rec.right {
        out.insert(
            "right".into(),
            json!({"open": right.open, "panel": right.panel, "width": right.width}),
        );
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Trois enregistrements (`full`, `tabs`, `full`), espaces `""`, `lab` et `null`, clés inconnues
    /// à la racine et dans un enregistrement, une sorte inconnue : relu à l'identique, la sorte
    /// inconnue gardée.
    #[test]
    fn windows_doc_round_trip() {
        let json = r#"{"windows":[
            {"id":"w-1","kind":"full","space":"","bounds":{"x":10,"y":20,"w":1200,"h":760},
             "state":"maximized","display":"D-1","later":[1,2]},
            {"id":"w-2","kind":"tabs","space":"lab","bounds":{"x":0.5,"y":0,"w":800,"h":600},
             "state":"windowed","active_tab":"t-a"},
            {"id":"w-4","kind":"full","space":null,"bounds":{"x":0,"y":0,"w":900,"h":600},
             "state":"windowed"},
            {"id":"w-3","kind":"dashboard","whatever":true}
        ],"focused":"w-2","theme":"x"}"#;
        let doc = parse_windows(json).unwrap();
        assert_eq!(doc.windows.len(), 3);
        assert_eq!(doc.windows[0].space.as_deref(), Some(""));
        assert_eq!(doc.windows[0].state, WinState::Maximized);
        assert_eq!(doc.windows[1].kind, WinKind::Tabs);
        assert_eq!(doc.windows[1].space.as_deref(), Some("lab"));
        assert_eq!(doc.windows[2].space, None);
        assert_eq!(doc.windows[1].active_tab.as_deref(), Some("t-a"));
        assert_eq!(doc.focused.as_deref(), Some("w-2"));
        assert_eq!(doc.others.len(), 1);
        assert_eq!(doc.others[0]["kind"], "dashboard");
        let written = to_json_windows(&doc);
        assert_eq!(parse_windows(&written).unwrap(), doc);
        let value: Value = serde_json::from_str(&written).unwrap();
        assert!(value.get("v").is_none(), "pas de v : version 1");
        assert_eq!(value["theme"], "x");
        assert_eq!(value["windows"][0]["later"], json!([1, 2]));
        assert!(value["windows"][1].get("display").is_none());
        assert!(value["windows"][0].get("active_tab").is_none());
        assert_eq!(value["windows"][3]["kind"], "dashboard");
    }

    /// Une fenêtre d'onglets sans espace (`null` ou absent) n'a rien à montrer : gardée telle quelle
    /// comme une sorte inconnue, jamais ouverte.
    #[test]
    fn tab_window_without_space_is_kept_unopened() {
        let json = r#"{"windows":[
            {"id":"w-2","kind":"tabs","space":null,"bounds":{"x":0,"y":0,"w":800,"h":600},
             "state":"windowed","active_tab":"t-a"},
            {"id":"w-5","kind":"tabs","bounds":{"x":0,"y":0,"w":800,"h":600},"state":"windowed"}
        ]}"#;
        let doc = parse_windows(json).unwrap();
        assert!(doc.windows.is_empty(), "{doc:?}");
        assert_eq!(doc.others.len(), 2);
        let written = to_json_windows(&doc);
        let value: Value = serde_json::from_str(&written).unwrap();
        assert_eq!(value["windows"][0]["id"], "w-2");
        assert_eq!(value["windows"][0]["active_tab"], "t-a");
        assert_eq!(parse_windows(&written).unwrap(), doc);
    }

    #[test]
    fn windows_doc_versions() {
        assert_eq!(parse_windows("").unwrap(), WindowsDoc::default());
        assert_eq!(
            parse_windows(r#"{"v":2,"windows":[]}"#),
            Err(LayoutError::TooNew(2))
        );
        assert!(matches!(
            parse_windows("["),
            Err(LayoutError::Unreadable(_))
        ));
        let no_w = r#"{"windows":[{"id":"w-1","kind":"full","space":"","state":"windowed",
            "bounds":{"x":0,"y":0,"h":760}}]}"#;
        assert!(matches!(
            parse_windows(no_w),
            Err(LayoutError::Unreadable(_))
        ));
    }

    /// `right` relu à l'identique, jamais gardé dans `extra` (écrit une seule fois) ; illisible :
    /// `None`, le document reste lisible et ses autres clés sont gardées.
    #[test]
    fn right_round_trip() {
        let json = r#"{"windows":[{"id":"w-1","kind":"full","space":"","state":"windowed",
            "bounds":{"x":0,"y":0,"w":900,"h":600},
            "right":{"open":true,"panel":"changes","width":300},"x":1}]}"#;
        let doc = parse_windows(json).unwrap();
        let rec = &doc.windows[0];
        let want = RightState {
            open: true,
            panel: "changes".into(),
            width: 300.,
        };
        assert_eq!(rec.right.as_ref(), Some(&want));
        assert!(!rec.extra.contains_key("right"), "{:?}", rec.extra);
        assert_eq!(rec.extra["x"], 1);
        let written = to_json_windows(&doc);
        assert_eq!(written.matches(r#""right""#).count(), 1, "{written}");
        assert_eq!(parse_windows(&written).unwrap(), doc);
        let value: Value = serde_json::from_str(&written).unwrap();
        assert_eq!(value["windows"][0]["x"], 1);
        assert_eq!(value["windows"][0]["right"]["width"], 300.0);

        let bad = json.replace(r#"{"open":true,"panel":"changes","width":300}"#, "5");
        let doc = parse_windows(&bad).unwrap();
        assert_eq!(doc.windows[0].right, None);
        assert_eq!(doc.windows[0].extra["x"], 1);
        let written = to_json_windows(&doc);
        assert!(!written.contains(r#""right""#), "{written}");
    }

    #[test]
    fn new_ids_are_prefixed_and_unique() {
        let (a, b) = (new_window_id(), new_window_id());
        assert!(a.starts_with("w-"));
        assert_ne!(a, b);
    }
}
