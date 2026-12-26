//! Modèle du panneau « Modifications » : le statut git d'un espace montré (`ScModel`, un par
//! espace, tenu par `Link`), ses sections, son arbre et ses lettres.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use gpui::{App, Context, Task};
use nyris_protocol::v1;
use nyris_runtime::client::Connection;

use crate::menus::AppSettings;
use crate::terminal::hyperlink::display;

/// Section du panneau, dans l'ordre de l'affichage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Section {
    Conflicts,
    Staged,
    Changed,
    Untracked,
}

impl Section {
    pub(crate) const ALL: [Section; 4] = [
        Section::Conflicts,
        Section::Staged,
        Section::Changed,
        Section::Untracked,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Section::Conflicts => "Conflits",
            Section::Staged => "Indexés",
            Section::Changed => "Modifiés",
            Section::Untracked => "Non suivis",
        }
    }

    pub(crate) fn id(self) -> &'static str {
        match self {
            Section::Conflicts => "conflicts",
            Section::Staged => "staged",
            Section::Changed => "changed",
            Section::Untracked => "untracked",
        }
    }
}

/// Un fichier dans une section.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub section: Section,
    pub entry: v1::GitEntry,
}

impl Row {
    /// Clé de sélection, unique dans le panneau (un fichier peut être dans deux sections).
    pub(crate) fn key(&self) -> String {
        format!("{}:{}", self.section.id(), self.entry.path)
    }
}

#[derive(Debug, Default)]
pub(crate) struct Sections {
    pub conflicts: Vec<Row>,
    pub staged: Vec<Row>,
    pub changed: Vec<Row>,
    pub untracked: Vec<Row>,
}

impl Sections {
    pub(crate) fn get(&self, section: Section) -> &[Row] {
        match section {
            Section::Conflicts => &self.conflicts,
            Section::Staged => &self.staged,
            Section::Changed => &self.changed,
            Section::Untracked => &self.untracked,
        }
    }
}

/// Lettre de porcelaine v2 qui dit un changement (`.` : aucun).
fn changed(c: &str) -> bool {
    !c.is_empty() && c != "." && c != " "
}

/// Les fichiers de `s` par section. Un conflit n'est que dans Conflits ; un fichier modifié des deux
/// côtés est dans Indexés et dans Modifiés.
pub(crate) fn sections(s: &v1::GitStatus) -> Sections {
    let mut out = Sections::default();
    for e in &s.entries {
        let row = |section| Row {
            section,
            entry: e.clone(),
        };
        if !e.conflict.is_empty() {
            out.conflicts.push(row(Section::Conflicts));
        } else if e.x == "?" {
            out.untracked.push(row(Section::Untracked));
        } else {
            if changed(&e.x) {
                out.staged.push(row(Section::Staged));
            }
            if changed(&e.y) {
                out.changed.push(row(Section::Changed));
            }
        }
    }
    out
}

/// Lettre montrée pour `e` dans `section` : M, A, D, R, C, U, T, ou `?`.
pub(crate) fn status_letter(e: &v1::GitEntry, section: Section) -> char {
    let side = match section {
        Section::Conflicts => return 'U',
        Section::Untracked => return '?',
        Section::Staged => &e.x,
        Section::Changed => &e.y,
    };
    match side.as_str() {
        "M" => 'M',
        "A" => 'A',
        "D" => 'D',
        "R" => 'R',
        "C" => 'C',
        "U" => 'U',
        "T" => 'T',
        _ => '?',
    }
}

/// La lettre dite en mots (lecteur d'écran, infobulle).
pub(crate) fn letter_word(letter: char) -> &'static str {
    match letter {
        'M' => "modifié",
        'A' => "ajouté",
        'D' => "supprimé",
        'R' => "renommé",
        'C' => "copié",
        'U' => "en conflit",
        'T' => "type changé",
        _ => "non suivi",
    }
}

/// Libellé AccessKit d'un fichier : « src/app.rs, modifié, indexé ».
pub(crate) fn a11y_label(row: &Row) -> String {
    let word = letter_word(status_letter(&row.entry, row.section));
    let side = match row.section {
        Section::Staged => ", indexé",
        Section::Changed => ", non indexé",
        Section::Conflicts | Section::Untracked => "",
    };
    format!("{}, {word}{side}", display(&row.entry.path))
}

/// Ligne de l'arbre d'une section.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum TreeRow {
    /// Dossier, compacté (`a/b/c` quand `a` et `b` n'ont qu'un dossier chacun) ; `path` complet.
    Folder {
        path: String,
        label: String,
        depth: usize,
        collapsed: bool,
    },
    /// Fichier : son nom, ou `ancien → nouveau` pour un renommé.
    File {
        row: Row,
        label: String,
        depth: usize,
    },
}

#[derive(Default)]
struct Dir<'a> {
    dirs: BTreeMap<&'a str, Dir<'a>>,
    files: Vec<&'a Row>,
}

/// L'arbre de `entries` : dossiers d'abord, par nom ; dossiers à un seul sous-dossier compactés ;
/// le contenu d'un dossier de `collapsed` (chemin complet) omis.
pub(crate) fn tree_rows(entries: &[Row], collapsed: &HashSet<String>) -> Vec<TreeRow> {
    let mut root = Dir::default();
    for row in entries {
        let mut dir = &mut root;
        let mut parts: Vec<&str> = row.entry.path.split('/').collect();
        parts.pop();
        for part in parts {
            dir = dir.dirs.entry(part).or_default();
        }
        dir.files.push(row);
    }
    let mut out = Vec::new();
    emit(&root, "", 0, collapsed, &mut out);
    out
}

fn emit(
    dir: &Dir,
    prefix: &str,
    depth: usize,
    collapsed: &HashSet<String>,
    out: &mut Vec<TreeRow>,
) {
    for (name, mut sub) in &dir.dirs {
        let mut label = (*name).to_owned();
        while sub.files.is_empty() && sub.dirs.len() == 1 {
            let (next, inner) = sub.dirs.iter().next().unwrap();
            label = format!("{label}/{next}");
            sub = inner;
        }
        let path = match prefix {
            "" => label.clone(),
            p => format!("{p}/{label}"),
        };
        let shut = collapsed.contains(&path);
        out.push(TreeRow::Folder {
            path: path.clone(),
            label: display(&label),
            depth,
            collapsed: shut,
        });
        if !shut {
            emit(sub, &path, depth + 1, collapsed, out);
        }
    }
    for row in &dir.files {
        let name = row.entry.path.rsplit('/').next().unwrap_or_default();
        let label = match row.entry.old_path.as_str() {
            "" => display(name),
            old => format!("{} → {}", display(old), display(name)),
        };
        out.push(TreeRow::File {
            row: (*row).clone(),
            label,
            depth,
        });
    }
}

/// `got` remplace `current` : jamais une réponse d'une révision plus ancienne (lue avant le dernier
/// changement, arrivée après).
pub(crate) fn newer(current: Option<&v1::GitStatus>, got: &v1::GitStatus) -> bool {
    current.is_none_or(|c| got.revision >= c.revision)
}

/// Présentation des fichiers (réglage `scm.view`) : arbre par défaut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum View {
    #[default]
    Tree,
    List,
}

impl View {
    pub(crate) fn read(cx: &App) -> View {
        let list = cx.try_global::<AppSettings>().and_then(|s| {
            s.settings
                .root_value("scm")?
                .get("view")?
                .as_str()
                .map(|v| v == "list")
        });
        if list == Some(true) {
            View::List
        } else {
            View::Tree
        }
    }

    /// Enregistrée dans `settings.json` (`scm.view`), les autres clés de `scm` gardées.
    pub(crate) fn write(self, cx: &mut App) {
        let value = match self {
            View::Tree => "tree",
            View::List => "list",
        };
        let edit = move |s: &mut crate::settings::Settings| {
            let mut scm = s
                .root_value("scm")
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default();
            scm.insert("view".into(), value.into());
            s.set_root_value("scm", scm.into());
        };
        if !cx.has_global::<AppSettings>() {
            return;
        }
        let state = cx.global_mut::<AppSettings>();
        edit(&mut state.settings);
        if let Some(path) = state.path.clone()
            && let Err(message) = crate::menus::save_settings(&path, edit)
        {
            tracing::error!("{message}");
        }
    }
}

/// Statut git d'un espace montré par un panneau ouvert ; relu à son entrée dans la veille et à
/// chaque `GitChanged { status | refs }` de l'espace.
pub(crate) struct ScModel {
    pub space: String,
    pub status: Option<v1::GitStatus>,
    /// Lecture en cours.
    pub loading: bool,
    /// Dernière lecture refusée, et son code (`not_a_git_repository`, `git_too_old`…).
    pub load_error: Option<String>,
    pub load_code: String,
    /// Erreur du dernier geste, montrée dans le panneau jusqu'au suivant.
    pub error: Option<String>,
    /// Ce refus demande d'approuver le dépôt (`git_trust_required`).
    pub trust: bool,
    /// Geste relancé après une approbation : refusé encore, il dit son erreur, sans 2e boîte.
    pub retried: bool,
    /// Message du commit tapé ici (`None` : jamais touché, le modèle du dépôt le préremplit).
    pub draft: Option<String>,
    /// Validation partie (réponse ou issue attendue).
    pub committing: bool,
    /// Opération de la validation en cours (`OperationStarted` reçu) et message envoyé : seule son
    /// issue, texte inchangé, vide le champ.
    pub in_flight: Option<String>,
    pub sent: String,
    /// Texte du champ, tenu à chaque frappe (case « Modifier » cochée ou non) et posé à l'envoi :
    /// différent de `sent` à l'issue, il a été tapé pendant la validation et reste.
    pub typed: Option<String>,
    /// Validations faites : les panneaux qui montrent l'espace remettent leur champ.
    pub committed: u64,
    /// Validation partie quand la connexion s'est perdue : son issue ne viendra peut-être jamais.
    pub unknown: bool,
    fetch: Task<()>,
}

impl ScModel {
    pub(crate) fn new(space: String) -> Self {
        ScModel {
            space,
            status: None,
            loading: false,
            load_error: None,
            load_code: String::new(),
            error: None,
            trust: false,
            retried: false,
            draft: None,
            committing: false,
            in_flight: None,
            sent: String::new(),
            typed: None,
            committed: 0,
            unknown: false,
            fetch: Task::ready(()),
        }
    }

    /// Connexion perdue : le statut reste montré, mais un démon relancé repart de la révision 1, et
    /// la prochaine réponse est prise quelle que soit la sienne. Une validation partie est lâchée
    /// (son issue peut ne jamais venir) : dite inconnue à la reconnexion.
    pub(crate) fn disconnected(&mut self, cx: &mut Context<Self>) {
        if let Some(status) = &mut self.status {
            status.revision = 0;
        }
        self.fetch = Task::ready(());
        self.loading = false;
        self.in_flight = None;
        if std::mem::take(&mut self.committing) {
            self.unknown = true;
        }
        cx.notify();
    }

    /// Reconnecté : une validation perdue est dite inconnue (le statut, lui, est relu par la veille).
    pub(crate) fn reconnected(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.unknown) {
            self.error = Some("Résultat inconnu, statut rechargé".into());
            self.trust = false;
            cx.notify();
        }
    }

    /// Relit le statut ; une réponse plus ancienne que celle tenue est jetée.
    pub(crate) fn refresh(&mut self, conn: Arc<Connection>, cx: &mut Context<Self>) {
        let space = self.space.clone();
        self.loading = true;
        let read = crate::sidebar::call(cx, async move { conn.git_status_get(&space).await });
        self.fetch = cx.spawn(async move |this, cx| {
            let got = read.await;
            this.update(cx, |m, cx| {
                m.loading = false;
                match got {
                    Ok(status) => {
                        m.load_error = None;
                        m.load_code.clear();
                        if newer(m.status.as_ref(), &status) {
                            m.status = Some(status);
                        }
                    }
                    Err(e) => {
                        m.load_error = Some(super::error_text(&e));
                        m.load_code = super::code(&e).to_owned();
                    }
                }
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn entry(path: &str, x: &str, y: &str) -> v1::GitEntry {
        v1::GitEntry {
            path: path.into(),
            x: x.into(),
            y: y.into(),
            ..Default::default()
        }
    }

    fn paths(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|r| r.entry.path.as_str()).collect()
    }

    #[test]
    fn sections_split() {
        let mut conflict = entry("c.rs", "U", "U");
        conflict.conflict = "UU".into();
        let status = v1::GitStatus {
            entries: vec![
                entry("both.rs", "M", "M"),
                entry("new.txt", "?", "?"),
                conflict,
                entry("staged.rs", "A", "."),
                entry("work.rs", ".", "D"),
            ],
            ..Default::default()
        };
        let s = sections(&status);
        assert_eq!(paths(&s.staged), ["both.rs", "staged.rs"]);
        assert_eq!(paths(&s.changed), ["both.rs", "work.rs"]);
        assert_eq!(paths(&s.untracked), ["new.txt"]);
        assert_eq!(
            paths(&s.conflicts),
            ["c.rs"],
            "conflit : dans Conflits seulement"
        );
        assert!(s.staged.iter().all(|r| r.section == Section::Staged));
    }

    fn rows(list: &[&str]) -> Vec<Row> {
        list.iter()
            .map(|p| Row {
                section: Section::Changed,
                entry: entry(p, ".", "M"),
            })
            .collect()
    }

    fn shape(t: &[TreeRow]) -> Vec<String> {
        t.iter()
            .map(|r| match r {
                TreeRow::Folder { label, depth, .. } => format!("{depth}d {label}"),
                TreeRow::File { label, depth, .. } => format!("{depth}f {label}"),
            })
            .collect()
    }

    #[test]
    fn tree_compacts_folders() {
        let t = tree_rows(
            &rows(&["a/b/c/x.rs", "a/b/c/y.rs", "top.rs"]),
            &HashSet::new(),
        );
        assert_eq!(shape(&t), ["0d a/b/c", "1f x.rs", "1f y.rs", "0f top.rs"]);
        // Un dossier qui a un fichier et un sous-dossier n'est pas compacté.
        let t = tree_rows(&rows(&["a/k.rs", "a/b/z.rs"]), &HashSet::new());
        assert_eq!(shape(&t), ["0d a", "1d b", "2f z.rs", "1f k.rs"]);
        // Replié : son contenu omis.
        let shut = HashSet::from(["a/b/c".to_owned()]);
        let t = tree_rows(&rows(&["a/b/c/x.rs", "top.rs"]), &shut);
        assert_eq!(shape(&t), ["0d a/b/c", "0f top.rs"]);
        assert!(matches!(&t[0], TreeRow::Folder { collapsed: true, path, .. } if path == "a/b/c"));
        // Renommé : ancien → nouveau.
        let mut renamed = rows(&["src/new.rs"]);
        renamed[0].entry.old_path = "src/old.rs".into();
        let t = tree_rows(&renamed, &HashSet::new());
        assert_eq!(shape(&t)[1], "1f src/old.rs → new.rs");
    }

    /// Un nom à U+202E ou saut de ligne est lu échappé, jamais comme un autre nom.
    #[test]
    fn labels_escape_hidden_characters() {
        let row = Row {
            section: Section::Staged,
            entry: entry("a\u{202e}b.rs\nc", "M", "."),
        };
        assert_eq!(a11y_label(&row), "a\\u{202e}b.rs\\u{a}c, modifié, indexé");
        let renamed = v1::GitEntry {
            old_path: "x\u{200b}.rs".into(),
            ..entry("y.rs", "R", ".")
        };
        let rows = tree_rows(
            &[Row {
                section: Section::Staged,
                entry: renamed,
            }],
            &Default::default(),
        );
        assert!(
            rows.iter().any(
                |r| matches!(r, TreeRow::File { label, .. } if label == "x\\u{200b}.rs → y.rs")
            ),
            "{rows:?}"
        );
    }

    #[test]
    fn letters() {
        let e = |x: &str, y: &str| entry("f", x, y);
        assert_eq!(status_letter(&e("M", "."), Section::Staged), 'M');
        assert_eq!(status_letter(&e("A", "D"), Section::Staged), 'A');
        assert_eq!(status_letter(&e("A", "D"), Section::Changed), 'D');
        assert_eq!(status_letter(&e("R", "."), Section::Staged), 'R');
        assert_eq!(status_letter(&e("C", "."), Section::Staged), 'C');
        assert_eq!(status_letter(&e(".", "T"), Section::Changed), 'T');
        assert_eq!(status_letter(&e("U", "U"), Section::Conflicts), 'U');
        assert_eq!(status_letter(&e("?", "?"), Section::Untracked), '?');
        let staged = Row {
            section: Section::Staged,
            entry: entry("src/app.rs", "M", "."),
        };
        assert_eq!(a11y_label(&staged), "src/app.rs, modifié, indexé");
    }

    #[test]
    fn stale_revision_dropped() {
        let at = |revision| v1::GitStatus {
            revision,
            ..Default::default()
        };
        assert!(newer(None, &at(1)));
        assert!(newer(Some(&at(3)), &at(4)));
        assert!(newer(Some(&at(3)), &at(3)), "même révision : relue");
        assert!(!newer(Some(&at(5)), &at(4)), "plus ancienne : jetée");
    }
}
