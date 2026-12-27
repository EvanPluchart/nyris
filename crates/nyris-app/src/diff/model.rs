//! Spécification d'une vue `diff`, tirée de sa feuille (`{"view": "diff", "id", ...}`) et réécrite
//! à chaque réglage : la feuille seule suffit à rouvrir la vue et à la titrer.

use nyris_protocol::v1;
use nyris_protocol::v1::DiffSourceKind as K;
use serde_json::{Map, Value, json};

use crate::source_control::model::{Row, Section};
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

/// Lignes de la liste des fichiers du diff combiné : chemin, ancien chemin et lettre (`U` : section
/// Conflits), rien d'autre ; l'arbre vient de `source_control::model::tree_rows`, inchangé.
pub(crate) fn file_rows(entries: &[v1::DiffFileEntry]) -> Vec<Row> {
    entries
        .iter()
        .map(|e| Row {
            section: match e.status.as_str() {
                "U" => Section::Conflicts,
                _ => Section::Changed,
            },
            entry: v1::GitEntry {
                path: e.path.clone(),
                old_path: e.old_path.clone(),
                y: e.status.clone(),
                ..Default::default()
            },
        })
        .collect()
}

/// « 12 400 » : milliers séparés par une espace.
pub(crate) fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// Patch d'en-tête seul d'un fichier pas encore chargé : le kit en fait un fichier vide, que la vue
/// replie. Chemins cités à la manière de git (`"a/x\ty"`) : un chemin à espace ou à caractère spécial
/// garde son nom.
pub(crate) fn placeholder(e: &v1::DiffFileEntry) -> String {
    let old = if e.old_path.is_empty() {
        &e.path
    } else {
        &e.old_path
    };
    // Échappé avant d'être cité : le kit décode alors le même texte que dans le patch chargé (écrit
    // brut par git, puis échappé en entier), et deux chemins distincts le restent.
    let escape = |path: &str| crate::sidebar::trust::escape_hidden(path).0;
    let (a, b) = (quoted("a/", &escape(old)), quoted("b/", &escape(&e.path)));
    format!("diff --git {a} {b}\n--- {a}\n+++ {b}\n")
}

/// `prefix` + `path`, entre guillemets avec échappements C si git le citerait (espace compris : le
/// kit coupe l'en-tête sur l'espace).
fn quoted(prefix: &str, path: &str) -> String {
    let plain = path
        .chars()
        .all(|c| c.is_ascii_graphic() && c != '"' && c != '\\');
    if plain {
        return format!("{prefix}{path}");
    }
    let mut out = String::from("\"");
    out.push_str(prefix);
    for c in path.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => {
                let mut buf = [0u8; 4];
                for b in c.encode_utf8(&mut buf).bytes() {
                    out.push_str(&format!("\\{b:03o}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Nom d'un fichier du diff pour le lecteur d'écran : « src/app.rs, 12 ajouts, 3 suppressions »
/// (singulier à 0 et 1).
pub(crate) fn file_label(path: &str, adds: usize, dels: usize) -> String {
    let n = |k: usize, one: &str, many: &str| format!("{k} {}", if k > 1 { many } else { one });
    format!(
        "{path}, {}, {}",
        n(adds, "ajout", "ajouts"),
        n(dels, "suppression", "suppressions")
    )
}

/// « Copier la commande git diff » : `git diff`, les arguments de la source (ceux du démon,
/// `scm::diff::source_args`), `-w` si le patch montré a été lu sans les espaces, `--`, l'ancien
/// chemin d'un renommage puis le chemin. Non suivi : `git diff --no-index -- /dev/null <chemin>`.
/// Chaque mot variable est cité pour le shell de l'OS (`quote_word`, règles d'Orca). Un mot à caractère
/// caché (bidi, format) : `CopyCommand::Hidden`, sans texte. `None` : un mot qu'aucune citation ne
/// protège, une base de branche pas lue, une source sans commande.
/// `old_rev` : celui du patch lu (base de la branche, parent d'un commit, résolus par le démon).
pub(crate) fn git_command(
    spec: &DiffSpec,
    old_rev: &str,
    untracked: bool,
    ignore_ws: bool,
    windows: bool,
) -> Option<CopyCommand> {
    let s = &spec.source;
    let path = spec.path.as_deref()?;
    // Une révision lue en option par git (`-x`) : jamais copiée.
    let rev = |r: &str| (!r.is_empty() && !r.starts_with('-')).then(|| r.to_owned());
    let worktree = matches!(
        s.kind(),
        K::DiffSourceUnstaged | K::DiffSourceHead | K::DiffSourceBranch
    );
    let (flags, revs): (&[&str], Vec<String>) = match s.kind() {
        _ if untracked && worktree => (&["--no-index"], vec![]),
        K::DiffSourceUnstaged => (&[], vec![]),
        K::DiffSourceStaged => (&["--cached"], vec![]),
        K::DiffSourceHead => (&[], vec!["HEAD".into()]),
        K::DiffSourceBranch => (&[], vec![rev(old_rev)?]),
        K::DiffSourceCommit => {
            let a = rev(&s.a)?;
            // Sous Windows, cmd lit `^` : le sha du parent lu par le démon (l'arbre vide d'une racine).
            let hex =
                matches!(old_rev.len(), 40 | 64) && old_rev.bytes().all(|b| b.is_ascii_hexdigit());
            let parent = match windows && hex {
                true => old_rev.to_owned(),
                false => format!("{a}^{}", s.parent + 1),
            };
            (&[], vec![parent, a])
        }
        K::DiffSourceRange => {
            let dots = if s.symmetric { "..." } else { ".." };
            (&[], vec![format!("{}{dots}{}", rev(&s.a)?, rev(&s.b)?)])
        }
        _ => return None,
    };
    let mut words: Vec<String> = vec!["git".into(), "diff".into()];
    words.extend(flags.iter().map(|f| f.to_string()));
    // Un mot à caractère caché : la commande entière devient `Hidden`, que « Copier » refuse avec un
    // toast qui dit pourquoi (au lieu d'un bouton absent) ; le mot brut n'est jamais gardé. Contrôle :
    // `None`, comme avant.
    let hidden = std::cell::Cell::new(false);
    let quote = |w: &str| {
        let control = w.chars().any(char::is_control);
        if !control && w.chars().any(nyris_runtime::hidden::format_char) {
            hidden.set(true);
            return Some(String::new());
        }
        nyris_runtime::quote::quote_word(w, windows)
    };
    for r in &revs {
        words.push(quote(r)?);
    }
    if ignore_ws {
        words.push("-w".into());
    }
    words.push("--".into());
    if untracked && worktree {
        words.push("/dev/null".into());
    }
    if let Some(old) = spec.old_path.as_deref().filter(|o| *o != path) {
        words.push(quote(old)?);
    }
    words.push(quote(path)?);
    Some(match hidden.get() {
        true => CopyCommand::Hidden,
        false => CopyCommand::Text(words.join(" ")),
    })
}

/// Commande de « Copier la commande git diff » : citée, ou refusée pour un caractère caché (sans son
/// texte : rien ne peut la coller).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CopyCommand {
    Text(String),
    Hidden,
}

/// Plages (octets de `line`) où `query` apparaît, sans casse ; prises dans `line` même, jamais dans
/// une copie en minuscules (dont les longueurs peuvent différer).
#[cfg(test)]
pub(crate) fn find_spans(line: &str, query: &str) -> Vec<std::ops::Range<usize>> {
    find_folded(line, &fold(query))
}

/// `query` en minuscules, une fois pour tout un balayage ([`find_folded`]).
pub(crate) fn fold(query: &str) -> Vec<char> {
    query.chars().flat_map(char::to_lowercase).collect()
}

/// [`find_spans`] pour une requête déjà passée par [`fold`].
pub(crate) fn find_folded(line: &str, q: &[char]) -> Vec<std::ops::Range<usize>> {
    if q.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut from = 0;
    'start: for (start, _) in line.char_indices() {
        if start < from {
            continue;
        }
        let mut want = q.iter();
        let mut next = want.next();
        for (i, c) in line[start..].char_indices() {
            for lc in c.to_lowercase() {
                match next {
                    Some(w) if *w == lc => next = want.next(),
                    _ => continue 'start,
                }
            }
            if next.is_none() {
                let end = start + i + c.len_utf8();
                out.push(start..end);
                from = end;
                continue 'start;
            }
        }
        break;
    }
    out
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

    /// `R` avec son ancien chemin : la ligne de l'arbre dit « ancien → nouveau ».
    #[test]
    fn file_rows_keep_rename() {
        use crate::source_control::model::{TreeRow, tree_rows};
        let e = |path: &str, old: &str, status: &str| v1::DiffFileEntry {
            path: path.into(),
            old_path: old.into(),
            status: status.into(),
            ..Default::default()
        };
        let rows = file_rows(&[e("src/new.rs", "src/old.rs", "R"), e("a.rs", "", "U")]);
        assert_eq!(rows[0].entry.old_path, "src/old.rs");
        assert_eq!(rows[1].section, Section::Conflicts);
        let tree = tree_rows(&rows, &Default::default());
        let labels: Vec<&str> = tree
            .iter()
            .map(|r| match r {
                TreeRow::Folder { label, .. } | TreeRow::File { label, .. } => label.as_str(),
            })
            .collect();
        assert_eq!(labels, ["src", "src/old.rs → new.rs", "a.rs"]);
    }

    /// Recherche sans casse, plages prises dans la ligne d'origine (ß, İ changent de longueur).
    #[test]
    fn find_spans_ignore_case() {
        assert_eq!(find_spans("Foo foo FOO", "foo"), [0..3, 4..7, 8..11]);
        assert_eq!(find_spans("aaaa", "aa"), [0..2, 2..4]);
        assert_eq!(find_spans("x İx", "i̇x"), vec![2..5]);
        assert_eq!(
            find_spans("Straße", "SSE"),
            Vec::<std::ops::Range<usize>>::new()
        );
        assert_eq!(find_spans("abc", ""), Vec::<std::ops::Range<usize>>::new());
        assert_eq!(grouped(12_400), "12 400");
        assert_eq!(grouped(6_210), "6 210");
        assert_eq!(grouped(999), "999");
    }

    /// La commande de chaque source, `-w`, renommage, non suivi ; citée selon l'OS ; refusée quand
    /// aucune citation ne protège un mot.
    #[test]
    fn git_command_per_source() {
        let cmd = |kind: K, path: &str, f: &dyn Fn(&mut DiffSpec)| {
            let mut spec = DiffSpec::file("lab", kind, path);
            f(&mut spec);
            move |old_rev: &str, untracked: bool, ws: bool, windows: bool| {
                git_command(&spec, old_rev, untracked, ws, windows).map(|c| match c {
                    CopyCommand::Text(t) => t,
                    CopyCommand::Hidden => "<caché>".into(),
                })
            }
        };
        let none = |_: &mut DiffSpec| {};
        let unstaged = cmd(K::DiffSourceUnstaged, "src/app.rs", &none);
        assert_eq!(
            unstaged(":0", false, false, false).as_deref(),
            Some("git diff -- src/app.rs")
        );
        assert_eq!(
            unstaged(":0", true, false, false).as_deref(),
            Some("git diff --no-index -- /dev/null src/app.rs")
        );
        let staged = cmd(K::DiffSourceStaged, "a b.rs", &none);
        assert_eq!(
            staged("HEAD", false, true, false).as_deref(),
            Some("git diff --cached -w -- 'a b.rs'")
        );
        assert_eq!(
            staged("HEAD", false, false, true).as_deref(),
            Some("git diff --cached -- \"a b.rs\"")
        );
        // Non suivi hors du worktree : sans objet, la source décide.
        assert_eq!(
            staged("HEAD", true, false, false).as_deref(),
            Some("git diff --cached -- 'a b.rs'")
        );
        let head = cmd(K::DiffSourceHead, "it's.rs", &none);
        assert_eq!(
            head("HEAD", false, false, false).as_deref(),
            Some(r"git diff HEAD -- 'it'\''s.rs'")
        );
        let branch = cmd(K::DiffSourceBranch, "x.rs", &none);
        assert_eq!(
            branch("abc123", false, false, false).as_deref(),
            Some("git diff abc123 -- x.rs")
        );
        assert_eq!(branch("", false, false, false), None, "base pas lue");
        assert_eq!(
            branch("-x", false, false, false),
            None,
            "révision en option"
        );
        let commit = cmd(K::DiffSourceCommit, "x.rs", &|s| {
            s.source.a = "a1".into();
            s.source.parent = 1;
        });
        assert_eq!(
            commit("a1^2", false, false, false).as_deref(),
            Some("git diff 'a1^2' a1 -- x.rs")
        );
        let range = cmd(K::DiffSourceRange, "x.rs", &|s| {
            s.source.a = "a".into();
            s.source.b = "b".into();
            s.source.symmetric = true;
        });
        assert_eq!(
            range("mb", false, false, false).as_deref(),
            Some("git diff a...b -- x.rs")
        );
        let renamed = cmd(K::DiffSourceStaged, "new.rs", &|s| {
            s.old_path = Some("old.rs".into())
        });
        assert_eq!(
            renamed("HEAD", false, false, false).as_deref(),
            Some("git diff --cached -- old.rs new.rs")
        );
        // Aucune citation sûre : `\` sous Unix (fish), `$` sous Windows, caractère de contrôle.
        assert_eq!(
            cmd(K::DiffSourceUnstaged, r"a\b", &none)(":0", false, false, false),
            None
        );
        assert_eq!(
            cmd(K::DiffSourceUnstaged, "a$b", &none)(":0", false, false, true),
            None
        );
        assert_eq!(
            cmd(K::DiffSourceUnstaged, "a\u{1b}b", &none)(":0", false, false, false),
            None
        );
        assert_eq!(
            cmd(K::DiffSourceReview, "x.rs", &none)("", false, false, false),
            None
        );
        // Windows : cmd lit `^` ; un commit prend le sha du parent lu (hex), sinon pas de commande.
        let parent = "c0ffee".repeat(7)[..40].to_owned();
        assert_eq!(
            commit(&parent, false, false, true),
            Some(format!("git diff {parent} a1 -- x.rs"))
        );
        assert_eq!(commit("a1^2", false, false, true), None);
        // PowerShell lit `@nom` comme une dispersion : cité sous Windows seulement.
        let at = cmd(K::DiffSourceUnstaged, "@x.rs", &none);
        assert_eq!(
            at(":0", false, false, true).as_deref(),
            Some("git diff -- \"@x.rs\"")
        );
        assert_eq!(
            at(":0", false, false, false).as_deref(),
            Some("git diff -- @x.rs")
        );
    }

    /// Un caractère caché (bidi, format) n'arrive jamais brut dans la commande : elle le dit, sans
    /// texte à copier ; un contrôle : pas de commande.
    #[test]
    fn git_command_never_carries_hidden_chars() {
        for (a, b) in [("src/a\u{202e}b.rs", ""), ("x.rs", "x\u{200b}y")] {
            let mut spec = DiffSpec::file("lab", K::DiffSourceRange, a);
            spec.source.a = "main".into();
            spec.source.b = if b.is_empty() { "dev".into() } else { b.into() };
            for windows in [false, true] {
                let c = git_command(&spec, "", false, false, windows);
                assert_eq!(c, Some(CopyCommand::Hidden), "{a} {b}");
            }
        }
    }

    /// Un fichier non chargé : un `DiffFile` vide au bon chemin, espaces et guillemets compris.
    #[test]
    fn placeholder_keeps_path() {
        use gpui_kit::component::diff::DiffFile;
        for path in [
            "src/app.rs",
            "dir with space/a b.rs",
            "q\"uote.rs",
            "tab\there.rs",
            "é.rs",
        ] {
            let e = v1::DiffFileEntry {
                path: path.into(),
                status: "M".into(),
                ..Default::default()
            };
            let files = DiffFile::parse(&placeholder(&e)).expect(path);
            assert_eq!(files.len(), 1, "{path}");
            assert_eq!(files[0].path().as_str(), path);
            assert_eq!(files[0].source_lines().count(), 0);
        }
    }
}
