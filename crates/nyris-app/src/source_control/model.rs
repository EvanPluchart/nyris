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

/// Bout en bout (spec J5 §6, tâche 14) : l'app lancée comme au démarrage (`windows::launch`) sur un vrai
/// démon, git isolé, dépôts dans un dossier du test ; gestes faits comme l'utilisateur (Espace, ⌘↩,
/// boutons, toast).
#[cfg(all(test, unix))]
mod e2e {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use gpui::{Entity, Modifiers, TestAppContext};
    use nyris_protocol::v1;
    use nyris_runtime::client::Connection;

    use super::super::trust_dialog::DIALOGS;
    use super::super::{CONFIRMS, ScPanel, TOASTS, banners, model_of};
    use super::sections;
    use crate::daemon_link::Link;
    use crate::daemon_link::tests::until;
    use crate::test_support::{Daemon, block, git_repo, sh_git};
    use crate::windows::tests::{Win, app, first, frame, show};

    /// L'app au démon du test, sur l'espace principal d'un dépôt, « Modifications » ouvert.
    struct Space {
        win: Win,
        panel: Entity<ScPanel>,
        ws: v1::Workspace,
        /// Connexion du test, comme celle d'un autre client.
        conn: Arc<Connection>,
        _daemon: Daemon,
    }

    /// `git <args>` dans `dir` (configuration du test), sortie coupée.
    fn out(dir: &Path, args: &[&str]) -> String {
        let config = dir
            .ancestors()
            .map(|a| a.join("gitconfig"))
            .find(|c| c.is_file())
            .unwrap();
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", &config)
            .env("HOME", config.parent().unwrap())
            .env_remove("XDG_CONFIG_HOME")
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    /// Script exécutable `path` qui touche `witness`.
    fn script(path: &Path, witness: &Path, extra: &str) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let body = format!("#!/bin/sh\ntouch '{}'\n{extra}\n", witness.display());
        std::fs::write(path, body).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Distant nu `<root>/distant.git` de `repo` (`origin`), `main` poussée et suivie.
    fn bare_origin(root: &Path, repo: &Path) -> PathBuf {
        sh_git(root, &["init", "-q", "--bare", "-b", "main", "distant.git"]);
        let bare = root.join("distant.git");
        let url = format!("file://{}", bare.display());
        sh_git(repo, &["remote", "add", "origin", &url]);
        sh_git(repo, &["push", "-q", "-u", "origin", "main"]);
        bare
    }

    /// Fichier `name` de `repo` écrit, indexé et validé.
    fn committed(repo: &Path, name: &str, text: &str) {
        std::fs::write(repo.join(name), text).unwrap();
        sh_git(repo, &["add", name]);
        sh_git(repo, &["commit", "-q", "--no-verify", "-m", name]);
    }

    /// Démon du test (`workspaces.dir` sous `root`), app lancée, projet `repo` déclaré, son espace
    /// principal montré, « Modifications » ouvert et son statut lu. `None` : binaires absents.
    fn open(cx: &mut TestAppContext, root: &Path, repo: &Path) -> Option<Space> {
        TOASTS.with(|t| t.borrow_mut().clear());
        CONFIRMS.with(|c| c.borrow_mut().clear());
        DIALOGS.with(|d| d.borrow_mut().clear());
        cx.executor().allow_parking();
        cx.update(crate::gpui_tokio::init);
        let daemon = block(cx, Daemon::start())?;
        let settings = serde_json::json!({ "workspaces": { "dir": root.join("workspaces") } });
        std::fs::write(daemon.paths.settings_path(), settings.to_string()).unwrap();
        let conn = block(cx, daemon.connect());
        let link = app(cx, daemon.paths.clone());
        cx.update(|cx| crate::windows::launch(cx, |_, _| {}));
        let win = first(cx, &link);
        let path = repo.display().to_string();
        let c = conn.clone();
        let project = block(cx, async move { c.project_add(&path, false).await })
            .unwrap()
            .id;
        let main = |cx: &mut TestAppContext| {
            cx.update(|cx| {
                let snap = Link::global(cx)?
                    .read(cx)
                    .projects
                    .read(cx)
                    .snapshot()?
                    .clone();
                snap.workspaces
                    .into_iter()
                    .find(|w| w.project_id == project && w.kind == "main")
            })
        };
        until(cx, "espace principal", |cx| main(cx).is_some());
        let ws = main(cx).unwrap();
        show(cx, &win, &ws.id);
        let bar = win
            .2
            .read_with(cx, |s, _| s.right_bar.clone())
            .expect("barre de droite");
        bar.update(cx, |b, cx| b.toggle(cx));
        let panel = bar.read_with(cx, |b, _| b.changes.clone());
        let id = ws.id.clone();
        until(cx, "statut lu", |cx| status(cx, &id).is_some());
        frame(cx, win.1).update(|window, _| window.activate_window());
        Some(Space {
            win,
            panel,
            ws,
            conn,
            _daemon: daemon,
        })
    }

    fn status(cx: &mut TestAppContext, ws: &str) -> Option<v1::GitStatus> {
        cx.update(|cx| model_of(ws, cx)?.read(cx).status.clone())
    }

    /// Le statut tenu par le panneau a la ligne `key` (`<section>:<chemin>`).
    fn has(cx: &mut TestAppContext, ws: &str, key: &str) -> bool {
        let Some(s) = status(cx, ws) else {
            return false;
        };
        let s = sections(&s);
        [&s.conflicts, &s.staged, &s.changed, &s.untracked]
            .into_iter()
            .flatten()
            .any(|r| r.key() == key)
    }

    /// Configuration exécutable de l'emplacement de l'espace (instantané de l'app).
    fn trust(cx: &mut TestAppContext, s: &Space) -> Option<v1::GitTrust> {
        let checkout = s.ws.checkout_id.clone();
        cx.update(|cx| {
            let link = Link::global(cx)?;
            let projects = link.read(cx).projects.read(cx);
            projects
                .snapshot()?
                .projects
                .iter()
                .flat_map(|p| &p.checkouts)
                .find(|c| c.id == checkout)?
                .git_trust
                .clone()
        })
    }

    /// Approuve l'emplacement par la connexion du test : un dépôt créé hors de Nyris ne pousse vers un
    /// distant local qu'une fois approuvé, même sans rien à lancer.
    fn approve(cx: &mut TestAppContext, s: &Space) {
        until(cx, "relevé de l'emplacement", |cx| {
            trust(cx, s).is_some_and(|t| !t.hash.is_empty())
        });
        let req = v1::HookTrust {
            project_id: s.ws.project_id.clone(),
            file: s.ws.checkout_id.clone(),
            kind: "git-checkout".into(),
            hash: trust(cx, s).unwrap().hash,
            always: false,
        };
        let conn = s.conn.clone();
        block(cx, async move { conn.hook_trust(req).await }).unwrap();
        until(cx, "emplacement approuvé", |cx| {
            trust(cx, s).is_some_and(|t| t.approved)
        });
    }

    /// Ligne `key` choisie, liste focalisée, puis `keys` tapées.
    fn on_row(cx: &mut TestAppContext, s: &Space, key: &str, keys: &str) {
        let (key, panel) = (key.to_owned(), s.panel.clone());
        let mut vcx = frame(cx, s.win.1);
        vcx.update(|window, cx| {
            panel.update(cx, |p, cx| {
                p.selected = Some(key);
                window.focus(&p.list_focus, cx);
                cx.notify();
            })
        });
        vcx.run_until_parked();
        vcx.simulate_keystrokes(keys);
    }

    /// La validation d'avant finie pour l'app (son `OperationDone` reçu) et plus aucune opération git de
    /// l'espace dans l'instantané : sinon ⌘↩ est ignoré et Pousser, Tirer, Continuer sont grisés.
    fn settled(cx: &mut TestAppContext, s: &Space) {
        let ws = s.ws.id.clone();
        until(cx, "aucune opération en cours", |cx| {
            cx.update(|cx| {
                model_of(&ws, cx).is_some_and(|m| !m.read(cx).committing)
                    && super::super::running_op(&ws, cx).is_none()
            })
        });
    }

    /// `text` tapé dans le message, puis ⌘↩ (Ctrl-Entrée hors macOS).
    fn commit_by_keys(cx: &mut TestAppContext, s: &Space, text: &str) {
        settled(cx, s);
        let message = s.panel.read_with(cx, |p, _| p.message.clone());
        let mut vcx = frame(cx, s.win.1);
        vcx.update(|window, cx| message.update(cx, |m, cx| m.focus(window, cx)));
        vcx.run_until_parked();
        vcx.simulate_input(text);
        vcx.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-enter"
        } else {
            "ctrl-enter"
        });
    }

    fn shown(cx: &mut TestAppContext, s: &Space, selector: &'static str) -> bool {
        frame(cx, s.win.1).debug_bounds(selector).is_some()
    }

    /// Bouton `selector` peint, actif, puis cliqué.
    fn click(cx: &mut TestAppContext, s: &Space, selector: &'static str) {
        settled(cx, s);
        until(cx, selector, |cx| shown(cx, s, selector));
        let mut vcx = frame(cx, s.win.1);
        let b = vcx.debug_bounds(selector).unwrap();
        vcx.simulate_click(b.center(), Modifiers::none());
    }

    fn dialogs() -> usize {
        DIALOGS.with(|d| d.borrow().len())
    }

    fn subject(repo: &Path) -> String {
        out(repo, &["log", "-1", "--format=%s"])
    }

    /// Boucle quotidienne : un fichier écrit paraît au panneau ; Espace l'indexe ; ⌘↩ valide ; « Pousser »
    /// met le distant à jour ; « Annuler » du toast du commit (plan « déjà poussé » confirmé) défait le
    /// commit, ses changements restent indexés.
    #[gpui::test]
    fn daily_loop(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let repo = git_repo(&root);
        let bare = bare_origin(&root, &repo);
        let Some(s) = open(cx, &root, &repo) else {
            return;
        };
        let ws = s.ws.id.clone();
        approve(cx, &s);
        let before = out(&repo, &["rev-parse", "HEAD"]);
        std::fs::write(repo.join("f.txt"), "un\n").unwrap();
        until(cx, "fichier au panneau", |cx| {
            has(cx, &ws, "untracked:f.txt")
        });
        on_row(cx, &s, "untracked:f.txt", "space");
        until(cx, "fichier indexé", |cx| has(cx, &ws, "staged:f.txt"));
        commit_by_keys(cx, &s, "Ajoute f");
        until(cx, "commit fait", |cx| {
            status(cx, &ws).is_some_and(|st| st.entries.is_empty() && st.ahead == 1)
        });
        assert_eq!(subject(&repo), "Ajoute f");
        let head = out(&repo, &["rev-parse", "HEAD"]);
        click(cx, &s, "scm-push");
        until(cx, "distant à jour", |_| {
            out(&bare, &["rev-parse", "main"]) == head
        });
        until(cx, "plus rien d'avance", |cx| {
            status(cx, &ws).is_some_and(|st| st.ahead == 0)
        });
        // Le toast du commit (8 s) : arrivé à sa place (400 ms), puis « Annuler ».
        cx.executor().advance_clock(Duration::from_millis(500));
        click(cx, &s, "undo-toast");
        until(cx, "plan d'annulation", |_| {
            CONFIRMS.with(|c| !c.borrow().is_empty())
        });
        let (title, text) = CONFIRMS.with(|c| c.borrow()[0].clone());
        assert_eq!(title, "Annuler : Commit « Ajoute f »");
        assert!(text.contains("déjà poussé"), "{text}");
        click(cx, &s, "scm-confirm-ok");
        until(cx, "commit défait, changements indexés", |cx| {
            has(cx, &ws, "staged:f.txt")
        });
        assert_eq!(out(&repo, &["rev-parse", "HEAD"]), before);
        assert_eq!(out(&bare, &["rev-parse", "main"]), head, "distant intact");
    }

    /// Tirer (`pull.rebase=true`) qui conflictue : bandeau « Rebase en cours », section Conflits.
    /// « Marquer résolu » (Espace) refusé tant qu'un marqueur reste, puis accepté une fois le fichier corrigé
    /// sur le disque ; Continuer : bandeau parti, statut propre.
    #[gpui::test]
    fn conflicted_pull_finishes(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let repo = git_repo(&root);
        committed(&repo, "f", "base\n");
        let bare = bare_origin(&root, &repo);
        let url = format!("file://{}", bare.display());
        sh_git(&root, &["clone", "-q", &url, "second"]);
        let second = root.join("second");
        committed(&second, "f", "amont\n");
        sh_git(&second, &["push", "-q"]);
        committed(&repo, "f", "ici\n");
        sh_git(&repo, &["config", "pull.rebase", "true"]);
        let Some(s) = open(cx, &root, &repo) else {
            return;
        };
        let ws = s.ws.id.clone();
        approve(cx, &s);
        click(cx, &s, "scm-pull");
        until(cx, "section Conflits", |cx| has(cx, &ws, "conflicts:f"));
        let op = status(cx, &ws)
            .unwrap()
            .operation
            .expect("opération en cours");
        assert_eq!(op.kind, "rebase");
        let text = banners::operation_text(&op, 1);
        assert!(text.starts_with("Rebase en cours"), "{text}");
        until(cx, "bandeau", |cx| shown(cx, &s, "scm-op-banner"));
        on_row(cx, &s, "conflicts:f", "space");
        let refusal = "Marqueurs de conflit restants dans f".to_owned();
        until(cx, "refus des marqueurs", |_| {
            TOASTS.with(|t| t.borrow().contains(&refusal))
        });
        assert!(has(cx, &ws, "conflicts:f"), "toujours en conflit");
        std::fs::write(repo.join("f"), "amont\nici\n").unwrap();
        on_row(cx, &s, "conflicts:f", "space");
        until(cx, "marqué résolu", |cx| has(cx, &ws, "staged:f"));
        click(cx, &s, "scm-op-continue");
        until(cx, "statut propre", |cx| {
            status(cx, &ws)
                .is_some_and(|st| st.operation.is_none() && st.entries.is_empty() && st.ahead == 1)
        });
        until(cx, "bandeau parti", |cx| !shown(cx, &s, "scm-op-banner"));
        assert_eq!(
            std::fs::read_to_string(repo.join("f")).unwrap(),
            "amont\nici\n"
        );
    }

    /// Dépôt d'archive (`.git` venu d'ailleurs) avec husky (`core.hooksPath=.husky`, suivi) et un
    /// `core.fsmonitor` local : bandeau « Dépôt non approuvé », aucun témoin à l'ouverture ; une seule boîte,
    /// au premier commit, qui le relance une fois approuvé (husky tourne) ; puis plus rien, même après un
    /// changement de `.husky/pre-commit` (spec l. 1419, l. 1492).
    #[gpui::test]
    fn untrusted_repo_asks_once(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let origin = git_repo(&root);
        let husky = root.join("husky-témoin");
        script(&origin.join(".husky/pre-commit"), &husky, "");
        sh_git(&origin, &["add", ".husky"]);
        sh_git(&origin, &["commit", "-q", "--no-verify", "-m", "husky"]);
        sh_git(&root, &["clone", "-q", "repo", "archive"]);
        let repo = root.join("archive");
        let monitor = root.join("fsmonitor-témoin");
        let fsmonitor = root.join("fsmonitor.sh");
        script(&fsmonitor, &monitor, "");
        sh_git(&repo, &["config", "core.hooksPath", ".husky"]);
        sh_git(
            &repo,
            &["config", "core.fsmonitor", fsmonitor.to_str().unwrap()],
        );
        // Indexé par un autre (agent, terminal) : le premier geste fait dans Nyris est le commit.
        let staged = |name: &str| {
            std::fs::write(repo.join(name), name).unwrap();
            sh_git(&repo, &["-c", "core.fsmonitor=false", "add", name]);
        };
        staged("un");
        let Some(s) = open(cx, &root, &repo) else {
            return;
        };
        let ws = s.ws.id.clone();
        until(cx, "bandeau « Dépôt non approuvé »", |cx| {
            shown(cx, &s, "scm-untrusted")
        });
        assert!(!monitor.exists(), "fsmonitor lancé sans approbation");
        assert_eq!(dialogs(), 0, "aucune boîte avant un geste");
        commit_by_keys(cx, &s, "un");
        until(cx, "boîte d'approbation", |_| dialogs() == 1);
        assert!(!husky.exists(), "crochet lancé sans approbation");
        click(cx, &s, "scm-trust-ok");
        until(cx, "commit relancé, fait", |_| subject(&repo) == "un");
        assert!(husky.exists(), "husky approuvé jamais lancé");
        until(cx, "bandeau parti", |cx| !shown(cx, &s, "scm-untrusted"));
        // `.husky/` fait partie du travail : le changer ne redemande rien.
        std::fs::remove_file(&husky).unwrap();
        script(&repo.join(".husky/pre-commit"), &husky, "echo modifié >&2");
        staged("deux");
        until(cx, "« deux » au panneau", |cx| {
            has(cx, &ws, "staged:deux")
        });
        commit_by_keys(cx, &s, "deux");
        until(cx, "second commit fait", |_| subject(&repo) == "deux");
        assert!(husky.exists(), "husky changé jamais lancé");
        assert_eq!(dialogs(), 1, "une seule boîte");
        assert!(!shown(cx, &s, "scm-untrusted"));
    }

    /// Banc (spec §5.21) : défilement de « Modifications » sur 1 000 entrées (faux démon, liste
    /// virtualisée) ; cible : aucune image au-delà de 8 ms (chiffres au rapport, sans échec). La fenêtre
    /// entière est redessinée à chaque image : la part du panneau est l'écart des médianes avec la même
    /// fenêtre barre de droite fermée.
    /// `#[gpui::test]` met le texte en forme avec le `NoopTextSystem` (chiffres planchers) ; la variante
    /// `_coretext` (macOS) passe par CoreText.
    #[gpui::test]
    #[ignore = "banc : chiffres au rapport, jamais en CI"]
    fn bench_panel_1000_rows(cx: &mut TestAppContext) {
        panel_1000_rows(cx);
    }

    /// `bench_panel_1000_rows`, texte mis en forme par CoreText (macOS).
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "banc : chiffres au rapport, jamais en CI"]
    fn bench_panel_1000_rows_coretext() {
        crate::test_support::with_platform_text(panel_1000_rows);
    }

    fn panel_1000_rows(cx: &mut TestAppContext) {
        use super::super::tests::{entry, git_fake, opened, painted, set_status, toggle};
        let fake = git_fake(cx);
        let entries = (0..1000)
            .map(|i| entry(&format!("src/m{}/f{i:04}.rs", i / 100), ".", "M"))
            .collect();
        set_status(&fake, entries);
        let o = opened(cx, &fake);
        let draw = |vcx: &mut gpui::VisualTestContext| {
            vcx.update(|window, cx| {
                window.refresh();
                let start = Instant::now();
                window.draw(cx).clear(cx);
                start.elapsed()
            })
        };
        let mut vcx = painted(cx, &o);
        let scroll = o.panel.read_with(&vcx, |p, _| p.scroll.clone());
        let mut times = Vec::new();
        for i in (0..1010).step_by(10) {
            scroll.scroll_to_item(i, gpui::ScrollStrategy::Top);
            times.push(draw(&mut vcx));
        }
        times.sort();
        let (p50, worst) = (times[times.len() / 2], times[times.len() - 1]);
        toggle(cx, &o.win);
        let mut vcx = painted(cx, &o);
        let mut closed: Vec<Duration> = (0..21).map(|_| draw(&mut vcx)).collect();
        closed.sort();
        let base = closed[closed.len() / 2];
        let (panel, panel_worst) = (p50.saturating_sub(base), worst.saturating_sub(base));
        eprintln!(
            "BANC Modifications 1 000 entrées : {} images, fenêtre p50 {p50:?}, pire {worst:?} ; \
             barre fermée p50 {base:?} ; panneau p50 ≈ {panel:?}, pire ≈ {panel_worst:?} (cible : aucune image au-delà de 8 ms)",
            times.len()
        );
    }
}
