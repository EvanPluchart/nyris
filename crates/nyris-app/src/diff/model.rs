//! Spécification d'une vue `diff`, tirée de sa feuille (`{"view": "diff", "id", ...}`) et réécrite
//! à chaque réglage : la feuille seule suffit à rouvrir la vue et à la titrer.

use nyris_protocol::v1;
use nyris_protocol::v1::DiffSourceKind as K;
use serde_json::{Map, Value, json};

use crate::terminal::hyperlink::display;

/// Ce que montre une vue `diff` et comment.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DiffSpec {
    pub(crate) workspace: String,
    pub(crate) source: v1::DiffSource,
    /// Fichier montré ; `None` : diff combiné (J5b T7).
    pub(crate) path: Option<String>,
    pub(crate) old_path: Option<String>,
    pub(crate) split: bool,
    pub(crate) wrap: bool,
    pub(crate) ignore_ws: bool,
    /// Lignes inchangées repliées (vrai par défaut) ; « Déplier tout » le passe à faux.
    pub(crate) collapse: bool,
    /// Nombre de fichiers du diff combiné, pour le titre.
    pub(crate) files: Option<usize>,
}

impl DiffSpec {
    /// Diff du fichier `path` de `workspace`, source `kind`, réglages par défaut.
    pub(crate) fn file(workspace: &str, kind: K, path: &str) -> Self {
        Self {
            workspace: workspace.to_owned(),
            source: v1::DiffSource {
                workspace_id: workspace.to_owned(),
                kind: kind as i32,
                ..Default::default()
            },
            path: Some(path.to_owned()),
            old_path: None,
            split: false,
            wrap: false,
            ignore_ws: false,
            collapse: true,
            files: None,
        }
    }

    /// Même espace, même source, même fichier : un seul onglet pour eux.
    pub(crate) fn same_target(&self, other: &Self) -> bool {
        self.workspace == other.workspace && self.source == other.source && self.path == other.path
    }
}

const KINDS: [(K, &str); 6] = [
    (K::DiffSourceUnstaged, "unstaged"),
    (K::DiffSourceStaged, "staged"),
    (K::DiffSourceHead, "head"),
    (K::DiffSourceBranch, "branch"),
    (K::DiffSourceCommit, "commit"),
    (K::DiffSourceRange, "range"),
];

/// Spécification lue dans les clés de la feuille ; `None` si l'espace ou la source manque.
pub(crate) fn spec_from_extra(extra: &Map<String, Value>) -> Option<DiffSpec> {
    let text = |m: &Map<String, Value>, k: &str| m.get(k)?.as_str().map(str::to_owned);
    let flag = |k: &str, default: bool| extra.get(k).and_then(Value::as_bool).unwrap_or(default);
    let workspace = text(extra, "workspace").filter(|w| !w.is_empty())?;
    let src = extra.get("source")?.as_object()?;
    let kind = text(src, "kind")?;
    let kind = KINDS.iter().find(|(_, n)| *n == kind)?.0;
    let source = v1::DiffSource {
        workspace_id: workspace.clone(),
        kind: kind as i32,
        a: text(src, "a").unwrap_or_default(),
        b: text(src, "b").unwrap_or_default(),
        symmetric: src
            .get("symmetric")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        parent: src.get("parent").and_then(Value::as_u64).unwrap_or(0) as u32,
    };
    Some(DiffSpec {
        workspace,
        source,
        path: text(extra, "path"),
        old_path: text(extra, "old_path"),
        split: text(extra, "mode").as_deref() == Some("split"),
        wrap: flag("wrap", false),
        ignore_ws: flag("ws", false),
        collapse: flag("collapse", true),
        files: extra
            .get("files")
            .and_then(Value::as_u64)
            .map(|n| n as usize),
    })
}

/// Clés de la feuille pour `spec` (les absentes, `path`, `old_path` et `files`, n'y sont pas).
pub(crate) fn spec_to_extra(spec: &DiffSpec) -> Map<String, Value> {
    let s = &spec.source;
    let kind = KINDS
        .iter()
        .find(|(k, _)| *k as i32 == s.kind)
        .map_or("unstaged", |(_, n)| n);
    let mut source = Map::new();
    source.insert("kind".into(), json!(kind));
    if !s.a.is_empty() {
        source.insert("a".into(), json!(s.a));
    }
    if !s.b.is_empty() {
        source.insert("b".into(), json!(s.b));
    }
    if s.symmetric {
        source.insert("symmetric".into(), json!(true));
    }
    if s.parent != 0 {
        source.insert("parent".into(), json!(s.parent));
    }
    let mut out = Map::new();
    out.insert("workspace".into(), json!(spec.workspace));
    out.insert("source".into(), Value::Object(source));
    if let Some(p) = &spec.path {
        out.insert("path".into(), json!(p));
    }
    if let Some(p) = &spec.old_path {
        out.insert("old_path".into(), json!(p));
    }
    let mode = if spec.split { "split" } else { "unified" };
    out.insert("mode".into(), json!(mode));
    out.insert("wrap".into(), json!(spec.wrap));
    out.insert("ws".into(), json!(spec.ignore_ws));
    out.insert("collapse".into(), json!(spec.collapse));
    if let Some(n) = spec.files {
        out.insert("files".into(), json!(n));
    }
    out
}

/// `extra` (clés de la feuille, inconnues comprises) mis à `spec` : les clés de la spec remplacées,
/// les autres gardées.
pub(crate) fn merge_spec(extra: &Map<String, Value>, spec: &DiffSpec) -> Map<String, Value> {
    let mut out = extra.clone();
    for key in ["path", "old_path", "files"] {
        out.remove(key);
    }
    out.extend(spec_to_extra(spec));
    out
}

/// Titre de l'onglet : « Δ app.rs » ; combiné : « Δ Modifications (12 fichiers) ».
pub(crate) fn title(spec: &DiffSpec) -> String {
    if let Some(path) = &spec.path {
        let name = path.rsplit('/').next().unwrap_or(path);
        return format!("Δ {}", display(name));
    }
    let s = &spec.source;
    let what = match s.kind() {
        K::DiffSourceStaged => "Index".to_owned(),
        K::DiffSourceHead => "Espace".to_owned(),
        K::DiffSourceBranch => "Branche".to_owned(),
        K::DiffSourceCommit => display(&s.a.chars().take(7).collect::<String>()),
        K::DiffSourceRange => {
            let dots = if s.symmetric { "..." } else { ".." };
            let short = |r: &str| display(&r.chars().take(7).collect::<String>());
            format!("{}{dots}{}", short(&s.a), short(&s.b))
        }
        _ => "Modifications".to_owned(),
    };
    match spec.files {
        Some(1) => format!("Δ {what} (1 fichier)"),
        Some(n) => format!("Δ {what} ({n} fichiers)"),
        None => format!("Δ {what}"),
    }
}

/// Bloc dont la plage du côté nouveau contient la ligne `new_line` (un bloc sans ligne nouvelle tient
/// sa seule ligne d'ancrage).
pub(crate) fn hunk_at(hunks: &[v1::HunkInfo], new_line: u32) -> Option<usize> {
    hunks
        .iter()
        .position(|h| (h.new_start..h.new_start + h.new_lines.max(1)).contains(&new_line))
}

/// Même chose du côté ancien (ligne supprimée cliquée).
pub(crate) fn hunk_at_old(hunks: &[v1::HunkInfo], old_line: u32) -> Option<usize> {
    hunks
        .iter()
        .position(|h| (h.old_start..h.old_start + h.old_lines.max(1)).contains(&old_line))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    /// Feuille → spec → feuille : mêmes clés ; une clé inconnue survit à la réécriture.
    #[test]
    fn spec_round_trips_extra() {
        let leaf = map(json!({
            "workspace": "lab",
            "source": {"kind": "range", "a": "a1", "b": "b2", "symmetric": true},
            "path": "src/app.rs",
            "old_path": "src/old.rs",
            "mode": "split",
            "wrap": true,
            "ws": true,
            "collapse": false,
            "files": 12,
        }));
        let spec = spec_from_extra(&leaf).unwrap();
        assert!(spec.split && spec.wrap && spec.ignore_ws && !spec.collapse);
        assert_eq!(spec.files, Some(12));
        assert_eq!(spec.source.kind(), K::DiffSourceRange);
        assert_eq!(spec_to_extra(&spec), leaf);
        let mut with_unknown = leaf.clone();
        with_unknown.insert("futur".into(), json!(1));
        let mut next = spec.clone();
        next.split = false;
        let merged = merge_spec(&with_unknown, &next);
        assert_eq!(merged.get("futur"), Some(&json!(1)));
        assert_eq!(merged.get("mode"), Some(&json!("unified")));
        assert_eq!(
            spec_from_extra(&map(json!({"source": {"kind": "head"}}))),
            None
        );
        let plain = spec_from_extra(&map(json!({
            "workspace": "lab", "source": {"kind": "unstaged"}
        })))
        .unwrap();
        assert!(plain.collapse && !plain.split && plain.path.is_none());
    }

    #[test]
    fn titles() {
        let file = DiffSpec::file("lab", K::DiffSourceUnstaged, "src/app.rs");
        assert_eq!(title(&file), "Δ app.rs");
        let mut all = DiffSpec {
            path: None,
            ..file.clone()
        };
        assert_eq!(title(&all), "Δ Modifications");
        all.files = Some(12);
        assert_eq!(title(&all), "Δ Modifications (12 fichiers)");
        let cases = [
            (K::DiffSourceStaged, "", "", "Δ Index (12 fichiers)"),
            (K::DiffSourceHead, "", "", "Δ Espace (12 fichiers)"),
            (K::DiffSourceBranch, "", "", "Δ Branche (12 fichiers)"),
            (
                K::DiffSourceCommit,
                "a1b2c3d4e5",
                "",
                "Δ a1b2c3d (12 fichiers)",
            ),
            (K::DiffSourceRange, "a", "b", "Δ a..b (12 fichiers)"),
        ];
        let hidden = DiffSpec::file("lab", K::DiffSourceUnstaged, "src/a\u{202e}b.rs");
        assert_eq!(title(&hidden), "Δ a\\u{202e}b.rs");
        let cases = cases.into_iter().chain([(
            K::DiffSourceRange,
            "a\u{202e}",
            "b",
            "Δ a\\u{202e}..b (12 fichiers)",
        )]);
        for (kind, a, b, want) in cases {
            all.source.kind = kind as i32;
            all.source.a = a.into();
            all.source.b = b.into();
            assert_eq!(title(&all), want);
        }
    }

    /// Tailles : les unités de l'app (`source_control::size_text`, drift T5).
    #[test]
    fn size_texts() {
        use crate::source_control::size_text;
        assert_eq!(size_text(24_117_248), "23 Mo");
        assert_eq!(size_text(512 * 1024), "512 Ko");
        assert_eq!(size_text(1_572_864), "1,5 Mo");
    }

    #[test]
    fn hunk_lookup() {
        let h = |old_start, old_lines, new_start, new_lines| v1::HunkInfo {
            old_start,
            old_lines,
            new_start,
            new_lines,
            line: 0,
        };
        let hunks = [h(1, 3, 1, 4), h(10, 2, 11, 0), h(20, 1, 30, 5)];
        assert_eq!(hunk_at(&hunks, 1), Some(0));
        assert_eq!(hunk_at(&hunks, 4), Some(0));
        assert_eq!(hunk_at(&hunks, 5), None);
        assert_eq!(hunk_at(&hunks, 11), Some(1));
        assert_eq!(hunk_at(&hunks, 34), Some(2));
        assert_eq!(hunk_at(&hunks, 35), None);
        assert_eq!(hunk_at_old(&hunks, 11), Some(1));
        assert_eq!(hunk_at_old(&hunks, 12), None);
    }
}
