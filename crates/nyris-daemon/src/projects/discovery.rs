//! Relecture des emplacements et surveillance des worktrees (tâche 3).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use nyris_protocol::v1;
use tokio::sync::{broadcast, mpsc};
use tokio::task::JoinHandle;

use super::git::{common_dir, worktrees};
use super::{GitFacts, Projects, err, lock, path_key};
use crate::db::{WorkspaceRow, now_ms};

/// Anti-rebond des événements de fichiers : relecture 300 ms après le dernier.
pub(crate) const DEBOUNCE: Duration = Duration::from_millis(300);

pub(crate) fn db_err(e: rusqlite::Error) -> v1::Error {
    err("db", e.to_string())
}

/// Verrou de relecture de l'emplacement `checkout_id` : deux relectures d'un même emplacement ne se
/// croisent jamais (une liste plus ancienne validée après une plus récente retirerait un espace
/// vivant) ; un dépôt lent ne bloque pas les autres. Qui tient aussi la barrière d'écriture la prend
/// d'abord, comme `ProjectRefresh`.
pub(super) fn refresh_lock(checkout_id: &str) -> Arc<tokio::sync::Mutex<()>> {
    // ponytail: la table ne se vide jamais, une entrée par emplacement relu ; élaguer si ça compte.
    static LOCKS: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
        LazyLock::new(Mutex::default);
    lock(&LOCKS)
        .entry(checkout_id.to_owned())
        .or_default()
        .clone()
}

/// Relit les worktrees de l'emplacement `checkout_id` et les joint, par `path_key`, à ses espaces
/// vivants : nouvel espace `external` pour un worktree inconnu, `gone_at` pour un espace que git ne
/// liste plus, faits git en mémoire pour les autres. Une erreur de git n'écrit rien. `true` (et
/// `ProjectsChanged`) seulement si une ligne ou un fait a changé.
pub(crate) async fn refresh_checkout(
    projects: &Projects,
    checkout_id: &str,
) -> Result<bool, v1::Error> {
    // Tenu de la liste de git jusqu'aux faits en mémoire.
    let _serial = refresh_lock(checkout_id).lock_owned().await;
    let path = {
        let db = projects.db();
        let checkout = db
            .checkouts()
            .map_err(db_err)?
            .into_iter()
            .find(|c| c.id == checkout_id)
            .ok_or_else(|| err("unknown_project", format!("unknown checkout {checkout_id}")))?;
        let folder = db
            .projects()
            .map_err(db_err)?
            .iter()
            .any(|p| p.id == checkout.project_id && p.kind == "folder");
        if folder {
            return Ok(false);
        }
        checkout.path
    };
    // Avant la liste : une ligne écrite après (par `add`, tâche 5) n'est jamais jugée sur elle.
    let started = now_ms();
    let listed: Vec<Listed> = worktrees(Path::new(&path))
        .await?
        .into_iter()
        .enumerate()
        // Dépôt nu : pas d'arbre de travail à ouvrir.
        .filter(|(_, e)| !e.bare)
        .map(|(i, e)| Listed {
            key: path_key(&e.path),
            path: e.path.to_string_lossy().into_owned(),
            kind: if i == 0 { "main" } else { "worktree" },
            facts: GitFacts::from(&e),
        })
        .collect();

    // Lignes relues après git, sous le verrou : un `add` (tâche 5) ou une autre relecture peut avoir
    // écrit entre-temps. `path_key` y fait quelques `canonicalize`, jamais d'appel git ni d'`await`.
    let (facts, dead, rows_changed) = projects
        .db()
        .in_transaction(|db| join(db, checkout_id, &listed, started))
        .map_err(db_err)?;

    // Après la validation : la révision ne précède jamais les lignes.
    let mut changed = rows_changed;
    {
        let mut git = lock(&projects.git);
        for id in &dead {
            git.remove(id);
        }
        for (id, f) in facts {
            if git.get(&id) != Some(&f) {
                git.insert(id, f);
                changed = true;
            }
        }
    }
    if changed {
        projects.changed();
    }
    Ok(changed)
}

/// Fiche de git prête pour la jointure.
struct Listed {
    key: String,
    path: String,
    kind: &'static str,
    facts: GitFacts,
}

/// Jointure des fiches `listed` avec les espaces de `checkout_id`. Rend les faits par espace vivant,
/// les espaces qui ne le sont pas (ou plus) et si une ligne a été écrite. `now` : début de la liste
/// (`gone_at`, `created_at`).
fn join(
    db: &crate::db::Db,
    checkout_id: &str,
    listed: &[Listed],
    now: i64,
) -> rusqlite::Result<(HashMap<String, GitFacts>, Vec<String>, bool)> {
    let mut facts = HashMap::new();
    let mut dead = Vec::new();
    let mut matched = HashSet::new();
    let mut changed = false;
    for mut w in db.workspaces()? {
        if w.checkout_id.as_deref() != Some(checkout_id) {
            continue;
        }
        if w.gone_at.is_some() || w.kind == "folder" {
            dead.push(w.id);
            continue;
        }
        let key = path_key(Path::new(&w.path));
        match listed.iter().position(|l| l.key == key) {
            Some(i) => {
                matched.insert(i);
                // Libellé de git (`main` seulement pour le checkout principal) : celui, provisoire,
                // d'un espace importé est corrigé ; `add` donne déjà le même.
                if w.kind != listed[i].kind {
                    w.kind = listed[i].kind.to_owned();
                    db.workspace_upsert(&w)?;
                    changed = true;
                }
                facts.insert(w.id, listed[i].facts.clone());
            }
            // Écrite (ajoutée ou importée) après le début de la liste : la prochaine relecture en
            // jugera. Un import garde la date d'Orca dans `created_at`.
            None if w.created_at.max(w.imported_at.unwrap_or(0)) >= now => {}
            // Un `prunable` reste listé : seul un worktree absent de la liste disparaît.
            None => {
                w.gone_at = Some(now);
                db.workspace_upsert(&w)?;
                dead.push(w.id);
                changed = true;
            }
        }
    }
    // Sans ligne vivante : une ligne neuve, même si le chemin a déjà servi.
    for (i, l) in listed.iter().enumerate() {
        if matched.contains(&i) {
            continue;
        }
        let id = uuid::Uuid::now_v7().to_string();
        db.workspace_upsert(&WorkspaceRow {
            id: id.clone(),
            checkout_id: Some(checkout_id.to_owned()),
            path: l.path.clone(),
            kind: l.kind.to_owned(),
            instance_id: uuid::Uuid::now_v7().to_string(),
            origin: "external".to_owned(),
            last_activity_at: now,
            created_at: now,
            ..Default::default()
        })?;
        facts.insert(id, l.facts.clone());
        changed = true;
    }
    Ok((facts, dead, changed))
}

/// Relit tous les emplacements, l'un après l'autre ; rend (et journalise) les erreurs par
/// emplacement.
pub(crate) async fn refresh_all(projects: &Projects) -> Vec<(String, v1::Error)> {
    let ids: Vec<String> = match projects.db().checkouts() {
        Ok(c) => c.into_iter().map(|c| c.id).collect(),
        Err(e) => {
            tracing::warn!("relecture des emplacements : {e}");
            return vec![(String::new(), db_err(e))];
        }
    };
    let mut errors = Vec::new();
    for id in ids {
        if let Err(e) = refresh_checkout(projects, &id).await {
            tracing::warn!("relecture de l'emplacement {id} : {} {}", e.code, e.message);
            errors.push((id, e));
        }
    }
    errors
}

/// Anti-rebond par clé : une clé est due `DEBOUNCE` après son dernier `push`.
#[derive(Debug, Default)]
pub(crate) struct Debounce {
    deadlines: HashMap<String, Instant>,
}

impl Debounce {
    pub(crate) fn push(&mut self, key: String, now: Instant) {
        self.deadlines.insert(key, now + DEBOUNCE);
    }

    /// Clés dues à `now`, retirées.
    pub(crate) fn due(&mut self, now: Instant) -> Vec<String> {
        let due: Vec<String> = self
            .deadlines
            .iter()
            .filter(|(_, d)| **d <= now)
            .map(|(k, _)| k.clone())
            .collect();
        for k in &due {
            self.deadlines.remove(k);
        }
        due
    }

    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        self.deadlines.values().min().copied()
    }
}

/// Veille git : `refresh_all`, puis relecture d'un emplacement `DEBOUNCE` après un changement de
/// `<common-dir>/worktrees/` ou d'un `HEAD` ; `GitChanged{refs}` (et relecture du statut de ses espaces)
/// `DEBOUNCE` après un changement de références ; relecture du statut d'un espace dont l'index, `HEAD` ou
/// l'opération en cours change (`Change`). L'ensemble surveillé est recalculé à chaque `ProjectsChanged`.
pub(crate) fn spawn_watch(projects: Arc<Projects>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut events = projects.events();
        let (tx, mut fs_events) = mpsc::unbounded_channel();
        let mut watcher = match notify::recommended_watcher(move |e| {
            let _ = tx.send(e);
        }) {
            Ok(w) => w,
            Err(e) => {
                tracing::error!("veille git : {e}");
                refresh_all(&projects).await;
                return;
            }
        };
        let mut watch = Watch::default();
        let mut debounce = Debounce::default();
        let mut refs = Debounce::default();
        // Armée avant la première relecture : rien ne se perd entre les deux.
        watch.commons(&projects).await;
        watch.arm(&mut watcher);
        refresh_all(&projects).await;
        loop {
            let deadline = debounce
                .next_deadline()
                .into_iter()
                .chain(refs.next_deadline())
                .min();
            // Un chemin nouvellement armé est relu : ce qui s'y est passé avant compte.
            let armed = tokio::select! {
                Some(event) = fs_events.recv() => match event {
                    Ok(event) => {
                        for (id, change) in watch.concerned(&event) {
                            match change {
                                Change::Worktrees => debounce.push(id, Instant::now()),
                                Change::Refs => refs.push(id, Instant::now()),
                                Change::Status(name) => {
                                    if let Some(ws) = watch.space_of(&projects, &id, &name).await {
                                        projects.scm.poke(&ws);
                                    }
                                }
                            }
                        }
                        // `worktrees/` vient peut-être d'apparaître.
                        watch.arm(&mut watcher)
                    }
                    Err(e) => {
                        tracing::warn!("veille git : {e}");
                        Vec::new()
                    }
                },
                event = events.recv() => match event {
                    Ok(v1::Event { kind: Some(v1::event::Kind::ProjectsChanged(_)) })
                    | Err(broadcast::error::RecvError::Lagged(_)) => {
                        watch.commons(&projects).await;
                        watch.arm(&mut watcher)
                    }
                    Ok(_) => Vec::new(),
                    Err(broadcast::error::RecvError::Closed) => return,
                },
                () = sleep_until(deadline), if deadline.is_some() => {
                    for id in refs.due(Instant::now()) {
                        crate::scm::refs_changed(&projects, &id);
                    }
                    for id in debounce.due(Instant::now()) {
                        if let Err(e) = refresh_checkout(&projects, &id).await {
                            tracing::warn!("relecture de l'emplacement {id} : {} {}", e.code, e.message);
                        }
                        // Un HEAD seul (extraction, commit en HEAD détachée) ne touche aucune référence.
                        projects.scm.graphs.refs_changed(&projects, &id);
                    }
                    Vec::new()
                }
            };
            for id in armed {
                debounce.push(id, Instant::now());
            }
        }
    })
}

async fn sleep_until(deadline: Option<Instant>) {
    if let Some(d) = deadline {
        tokio::time::sleep_until(d.into()).await;
    }
}

/// Ce qu'un événement de `.git` change, pour son emplacement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Change {
    /// `worktrees/` ou l'une de ses entrées, un `HEAD` : liste des worktrees relue (J3).
    Worktrees,
    /// `refs/**`, `packed-refs`, `FETCH_HEAD` : `GitChanged{refs}` et statut de ses espaces relu.
    Refs,
    /// Index, `HEAD`, `*_HEAD` ou `rebase-merge/`, `rebase-apply/` d'un espace : son statut relu. Nom du
    /// worktree lié (`worktrees/<nom>/`), vide pour le checkout principal.
    Status(String),
}

/// Fichiers d'un dossier git dont le changement change le statut de son espace.
const STATUS_FILES: [&str; 6] = [
    "index",
    "HEAD",
    "MERGE_HEAD",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "REBASE_HEAD",
];
/// Dossiers d'une opération en cours, surveillés récursivement tant qu'ils existent.
const OPERATION_DIRS: [&str; 2] = ["rebase-merge", "rebase-apply"];

/// Ce que change `rel`, chemin relatif à un dossier git (`name` : son worktree lié, vide pour le principal).
fn classify_git_path(rel: &Path, name: &str, out: &mut Vec<Change>) {
    let mut parts = rel.components().map(|c| c.as_os_str());
    let Some(first) = parts.next() else {
        return;
    };
    let single = parts.next().is_none();
    let status = || Change::Status(name.to_owned());
    if OPERATION_DIRS.iter().any(|d| first == *d) {
        out.push(status());
    } else if single && (first == "packed-refs" || first == "FETCH_HEAD") {
        out.push(Change::Refs);
    } else if single && STATUS_FILES.iter().any(|f| first == *f) {
        if first == "HEAD" {
            out.push(Change::Worktrees);
        }
        out.push(status());
    }
}

/// Dossiers git communs des emplacements et chemins surveillés.
#[derive(Default)]
struct Watch {
    /// Par emplacement : son chemin et son dossier commun canonique (les événements arrivent sous
    /// ce chemin : `/private/var` et non `/var` sous macOS).
    commons: HashMap<String, (String, PathBuf)>,
    /// Chemin surveillé → récursif.
    watched: HashMap<PathBuf, bool>,
}

impl Watch {
    /// Recalcule les dossiers communs des emplacements git ; git n'est appelé que pour un
    /// emplacement nouveau ou déplacé.
    async fn commons(&mut self, projects: &Projects) {
        let checkouts: HashMap<String, String> = {
            let db = projects.db();
            let (Ok(checkouts), Ok(list)) = (db.checkouts(), db.projects()) else {
                return;
            };
            let git: HashSet<String> = list
                .into_iter()
                .filter(|p| p.kind != "folder")
                .map(|p| p.id)
                .collect();
            checkouts
                .into_iter()
                .filter(|c| git.contains(&c.project_id))
                .map(|c| (c.id, c.path))
                .collect()
        };
        self.commons
            .retain(|id, (path, _)| checkouts.get(id) == Some(path));
        for (id, path) in checkouts {
            if self.commons.contains_key(&id) {
                continue;
            }
            // Échec (dépôt absent…) : réessayé au prochain `ProjectsChanged`.
            if let Ok(common) = common_dir(Path::new(&path)).await
                && let Ok(common) = dunce::canonicalize(common)
            {
                self.commons.insert(id, (path, common));
            }
        }
    }

    /// Surveille `<common>` (non récursif), et récursivement `<common>/refs`, `<common>/worktrees`,
    /// `<common>/rebase-merge` et `<common>/rebase-apply` tant qu'ils existent (armés quand `<common>` voit
    /// leur création) ; rend les emplacements dont un chemin vient d'être armé.
    fn arm(&mut self, watcher: &mut impl notify::Watcher) -> Vec<String> {
        let mut wanted = HashMap::new();
        for (_, common) in self.commons.values() {
            for dir in ["worktrees", "refs"].iter().chain(&OPERATION_DIRS) {
                let dir = common.join(dir);
                if dir.is_dir() {
                    wanted.insert(dir, true);
                }
            }
            wanted.insert(common.clone(), false);
        }
        self.watched.retain(|path, recursive| {
            let keep = wanted.get(path) == Some(recursive);
            if !keep {
                let _ = watcher.unwatch(path);
            }
            keep
        });
        let mut armed = Vec::new();
        for (path, recursive) in wanted {
            if self.watched.contains_key(&path) {
                continue;
            }
            let mode = if recursive {
                notify::RecursiveMode::Recursive
            } else {
                notify::RecursiveMode::NonRecursive
            };
            match watcher.watch(&path, mode) {
                Ok(()) => {
                    armed.extend(
                        self.commons
                            .iter()
                            .filter(|(_, (_, c))| path.starts_with(c))
                            .map(|(id, _)| id.clone()),
                    );
                    self.watched.insert(path, recursive);
                }
                Err(e) => tracing::warn!("veille de {} : {e}", path.display()),
            }
        }
        armed
    }

    /// Ce que `event` change, par emplacement (`Change`) : `worktrees/` lui-même ou l'une de ses entrées
    /// directes, un `HEAD` → `Worktrees` ; `refs/**`, `packed-refs`, `FETCH_HEAD` → `Refs` ; l'index, un
    /// `*_HEAD` ou une opération en cours du dossier git d'un espace → `Status`. Tout, après un débordement
    /// (`need_rescan`).
    fn concerned(&self, event: &notify::Event) -> Vec<(String, Change)> {
        if event.need_rescan() {
            let all = self.commons.keys();
            return all
                .flat_map(|id| [(id.clone(), Change::Worktrees), (id.clone(), Change::Refs)])
                .collect();
        }
        if matches!(event.kind, notify::EventKind::Access(_)) {
            return Vec::new();
        }
        let worktrees = Path::new("worktrees");
        let mut out = Vec::new();
        for path in &event.paths {
            for (id, (_, common)) in &self.commons {
                let Ok(rel) = path.strip_prefix(common) else {
                    continue;
                };
                let mut changes = Vec::new();
                if rel == worktrees || rel.parent() == Some(worktrees) {
                    changes.push(Change::Worktrees);
                } else if rel.starts_with("refs") {
                    changes.push(Change::Refs);
                } else if let Ok(inner) = rel.strip_prefix(worktrees) {
                    let mut parts = inner.components();
                    if let Some(name) = parts.next() {
                        let name = name.as_os_str().to_string_lossy();
                        classify_git_path(parts.as_path(), &name, &mut changes);
                    }
                } else {
                    classify_git_path(rel, "", &mut changes);
                }
                for change in changes {
                    let pair = (id.clone(), change);
                    if !out.contains(&pair) {
                        out.push(pair);
                    }
                }
            }
        }
        out
    }

    /// Espace vivant du worktree `name` (vide : checkout principal) de l'emplacement `checkout_id` : son
    /// arbre est le dossier qui porte le `.git` que nomme `<common>/worktrees/<nom>/gitdir`.
    /// `gitdir` lu borné, sans bloquer (FIFO), hors de la boucle de veille.
    async fn space_of(&self, projects: &Projects, checkout_id: &str, name: &str) -> Option<String> {
        let (path, common) = self.commons.get(checkout_id)?;
        let tree = if name.is_empty() {
            PathBuf::from(path)
        } else {
            let file = common.join("worktrees").join(name).join("gitdir");
            let read = move || crate::scm::status::read_small(&file, 4096);
            let gitdir = tokio::task::spawn_blocking(read).await.ok()??;
            let gitdir = String::from_utf8_lossy(&gitdir);
            PathBuf::from(gitdir.lines().next()?.trim())
                .parent()?
                .to_path_buf()
        };
        let key = path_key(&tree);
        let workspaces = projects.db().workspaces().ok()?;
        workspaces
            .into_iter()
            .filter(|w| w.gone_at.is_none() && w.checkout_id.as_deref() == Some(checkout_id))
            .find(|w| path_key(Path::new(&w.path)) == key)
            .map(|w| w.id)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::db::{CheckoutRow, ProjectRow};
    use crate::projects::git::set_env;
    use crate::projects::test_git::{isolated_env, repo, sh_git};

    /// Projet git `p` et son emplacement `c` sur `repo`, sans espace.
    fn seeded(dir: &Path, repo: &Path) -> Arc<Projects> {
        let db = crate::db::open(&dir.join("nyris.db")).unwrap();
        db.project_upsert(&ProjectRow {
            id: "p".into(),
            name: "P".into(),
            kind: "git".into(),
            ..Default::default()
        })
        .unwrap();
        db.checkout_upsert(&CheckoutRow {
            id: "c".into(),
            project_id: "p".into(),
            host_id: "local".into(),
            path: repo.display().to_string(),
            ..Default::default()
        })
        .unwrap();
        Projects::new(Arc::new(Mutex::new(db)), broadcast::channel(64).0)
    }

    fn rows(projects: &Projects) -> Vec<WorkspaceRow> {
        projects.db().workspaces().unwrap()
    }

    fn row_at(projects: &Projects, path: &Path) -> WorkspaceRow {
        let key = path_key(path);
        rows(projects)
            .into_iter()
            .filter(|w| w.gone_at.is_none())
            .find(|w| path_key(Path::new(&w.path)) == key)
            .unwrap_or_else(|| panic!("aucun espace vivant à {path:?}"))
    }

    fn branch_of(projects: &Projects, id: &str) -> Option<String> {
        projects
            .git
            .lock()
            .unwrap()
            .get(id)
            .map(|f| f.branch.clone())
    }

    fn no_event(events: &mut broadcast::Receiver<v1::Event>) -> bool {
        matches!(
            events.try_recv(),
            Err(broadcast::error::TryRecvError::Empty)
        )
    }

    /// Dépôt `<dir>/repo` et worktree `<dir>/wt` (branche `feat`), environnement git isolé.
    fn repo_and_wt(dir: &Path) -> (PathBuf, PathBuf) {
        let repo = repo(dir);
        set_env(isolated_env(dir));
        sh_git(&repo, &["worktree", "add", "-q", "-b", "feat", "../wt"]);
        (repo, dir.join("wt"))
    }

    /// Sous Windows, le dossier commun gardé (et donc surveillé) n'a pas le préfixe `\\?\`.
    #[cfg(windows)]
    #[tokio::test]
    async fn common_dir_is_not_verbatim() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let projects = seeded(dir.path(), &repo);
        let mut watch = Watch::default();
        watch.commons(&projects).await;
        let (_, common) = &watch.commons["c"];
        assert!(!common.to_string_lossy().starts_with(r"\\?\"), "{common:?}");
        assert_eq!(path_key(common), path_key(&repo.join(".git")));
    }

    #[tokio::test]
    async fn refresh_inserts_main_and_external_rows() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = repo_and_wt(dir.path());
        let projects = seeded(dir.path(), &repo);
        assert!(refresh_checkout(&projects, "c").await.unwrap());
        let all = rows(&projects);
        assert_eq!(all.len(), 2, "{all:?}");
        let main = row_at(&projects, &repo);
        let linked = row_at(&projects, &wt);
        assert_eq!(
            (main.kind.as_str(), linked.kind.as_str()),
            ("main", "worktree")
        );
        for w in [&main, &linked] {
            assert_eq!(w.origin, "external");
            assert_eq!(w.checkout_id.as_deref(), Some("c"));
            assert!(w.created_at > 0 && w.last_activity_at == w.created_at);
            assert_eq!((w.links_json.as_str(), w.extra_json.as_str()), ("[]", "{}"));
        }
        let ids: HashSet<&str> = [&main.id, &main.instance_id, &linked.id, &linked.instance_id]
            .into_iter()
            .map(String::as_str)
            .collect();
        assert_eq!(ids.len(), 4);
        assert_eq!(branch_of(&projects, &main.id).as_deref(), Some("main"));
        assert_eq!(branch_of(&projects, &linked.id).as_deref(), Some("feat"));
    }

    #[tokio::test]
    async fn refresh_joins_by_normalized_path() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = repo_and_wt(dir.path());
        let projects = seeded(dir.path(), &repo);
        let seeded_row = WorkspaceRow {
            id: "w".into(),
            checkout_id: Some("c".into()),
            path: format!("{}/", wt.display()),
            kind: "worktree".into(),
            instance_id: "i".into(),
            origin: "nyris".into(),
            ..Default::default()
        };
        projects.db().workspace_upsert(&seeded_row).unwrap();
        refresh_checkout(&projects, "c").await.unwrap();
        let all = rows(&projects);
        assert_eq!(all.len(), 2, "{all:?}");
        assert_eq!(row_at(&projects, &wt), seeded_row);
        assert_eq!(branch_of(&projects, "w").as_deref(), Some("feat"));
    }

    #[tokio::test]
    async fn removed_worktree_gets_gone_at() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = repo_and_wt(dir.path());
        let projects = seeded(dir.path(), &repo);
        refresh_checkout(&projects, "c").await.unwrap();
        let before = rows(&projects);
        let gone_id = row_at(&projects, &wt).id;
        sh_git(&repo, &["worktree", "remove", "../wt"]);
        assert!(refresh_checkout(&projects, "c").await.unwrap());
        let after = rows(&projects);
        assert_eq!(after.len(), before.len());
        for (b, a) in before.iter().zip(&after) {
            if a.id == gone_id {
                assert!(a.gone_at.is_some());
                let unset = WorkspaceRow {
                    gone_at: None,
                    ..a.clone()
                };
                assert_eq!(&unset, b);
            } else {
                assert_eq!(a, b);
            }
        }
        assert_eq!(branch_of(&projects, &gone_id), None);
    }

    #[tokio::test]
    async fn reused_path_gets_new_identity() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, wt) = repo_and_wt(dir.path());
        let projects = seeded(dir.path(), &repo);
        refresh_checkout(&projects, "c").await.unwrap();
        let old = row_at(&projects, &wt);
        sh_git(&repo, &["worktree", "remove", "../wt"]);
        refresh_checkout(&projects, "c").await.unwrap();
        sh_git(&repo, &["worktree", "add", "-q", "../wt", "feat"]);
        assert!(refresh_checkout(&projects, "c").await.unwrap());
        let new = row_at(&projects, &wt);
        assert_ne!(new.id, old.id);
        assert_ne!(new.instance_id, old.instance_id);
        let old_now = projects.db().workspace(&old.id).unwrap().unwrap();
        assert!(old_now.gone_at.is_some());
        assert_eq!(rows(&projects).len(), 3);
    }

    #[tokio::test]
    async fn failed_listing_marks_nothing_gone() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, _) = repo_and_wt(dir.path());
        let projects = seeded(dir.path(), &repo);
        refresh_checkout(&projects, "c").await.unwrap();
        let before = rows(&projects);
        let facts = projects.git.lock().unwrap().clone();
        let mut events = projects.events();

        // Dossier du dépôt renommé : `not_found`, jamais `git_missing`.
        let moved = dir.path().join("ailleurs");
        std::fs::rename(&repo, &moved).unwrap();
        let e = refresh_checkout(&projects, "c").await.unwrap_err();
        assert_eq!(e.code, "not_found");
        assert_eq!(rows(&projects), before);
        assert_eq!(*projects.git.lock().unwrap(), facts);
        assert!(no_event(&mut events));
        std::fs::rename(&moved, &repo).unwrap();

        // git introuvable : `PATH` vide pour l'enfant. Unix seulement : sous Windows, la recherche du
        // programme retombe sur le `PATH` du parent.
        #[cfg(unix)]
        {
            let mut env = isolated_env(dir.path());
            env.push(("PATH".into(), String::new()));
            set_env(env);
            let e = refresh_checkout(&projects, "c").await.unwrap_err();
            assert_eq!(e.code, "git_missing");
            assert_eq!(rows(&projects), before);
            assert_eq!(*projects.git.lock().unwrap(), facts);
            assert!(no_event(&mut events));
        }
    }

    /// Une relecture lente (liste prise, validation retardée) et une seconde, lancée après un
    /// `worktree add` : le nouveau worktree reste vivant. Le `git` du `PATH` de la première est une
    /// enveloppe qui garde la sortie du vrai git, marque `listed`, puis attend 2 s.
    #[cfg(unix)]
    #[tokio::test]
    async fn concurrent_refreshes_keep_new_worktree() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (repo, _) = repo_and_wt(dir.path());
        let projects = seeded(dir.path(), &repo);
        let path = std::env::var_os("PATH").unwrap();
        let real = std::env::split_paths(&path)
            .map(|d| d.join("git"))
            .find(|g| g.is_file())
            .expect("git dans le PATH");
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let listed = dir.path().join("listed");
        let wrapper = bin.join("git");
        std::fs::write(
            &wrapper,
            format!(
                "#!/bin/sh\n'{}' \"$@\" > '{out}' || exit $?\ntouch '{}'\nsleep 2\ncat '{out}'\n",
                real.display(),
                listed.display(),
                out = dir.path().join("out").display(),
            ),
        )
        .unwrap();
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut slow = isolated_env(dir.path());
        let joined = std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&path)));
        slow.push((
            "PATH".into(),
            joined.unwrap().to_string_lossy().into_owned(),
        ));
        set_env(slow);

        let first = tokio::spawn({
            let projects = projects.clone();
            async move { refresh_checkout(&projects, "c").await }
        });
        tokio::time::timeout(Duration::from_secs(15), async {
            while !listed.exists() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("première liste prise");
        sh_git(&repo, &["worktree", "add", "-q", "-b", "x", "../x"]);
        set_env(isolated_env(dir.path()));
        refresh_checkout(&projects, "c").await.unwrap();
        first.await.unwrap().unwrap();

        let all = rows(&projects);
        assert!(all.iter().all(|w| w.gone_at.is_none()), "{all:?}");
        assert_eq!(all.len(), 3, "{all:?}");
        row_at(&projects, &dir.path().join("x"));
    }

    /// Ligne écrite hors relecture (`add`, tâche 5) après le début de la liste qui l'ignore : jamais
    /// retirée sur cette liste.
    #[test]
    fn row_newer_than_listing_is_not_gone() {
        let dir = tempfile::tempdir().unwrap();
        let projects = seeded(dir.path(), dir.path());
        let started = now_ms();
        for (id, created_at) in [("neuf", started), ("ancien", started - 1)] {
            projects
                .db()
                .workspace_upsert(&WorkspaceRow {
                    id: id.into(),
                    checkout_id: Some("c".into()),
                    path: dir.path().join(id).display().to_string(),
                    kind: "worktree".into(),
                    instance_id: id.into(),
                    origin: "nyris".into(),
                    created_at,
                    ..Default::default()
                })
                .unwrap();
        }
        let (_, dead, changed) = join(&projects.db(), "c", &[], started).unwrap();
        assert_eq!((dead, changed), (vec!["ancien".to_owned()], true));
        let neuf = projects.db().workspace("neuf").unwrap().unwrap();
        assert_eq!(neuf.gone_at, None);
    }

    /// Import validé après le début d'une liste qui ne voit pas encore son worktree : la date
    /// d'Orca (`createdAt`) est ancienne, mais `imported_at`, pris à l'écriture, le garde vivant.
    #[test]
    fn imported_after_listing_is_not_gone() {
        use super::super::orca_import::{Domains, Existing, apply, plan};
        let dir = tempfile::tempdir().unwrap();
        let projects = seeded(dir.path(), dir.path());
        let wt = dir.path().join("wt");
        std::fs::create_dir(&wt).unwrap();
        let root = dir.path().display().to_string();
        let domains = Domains(HashMap::from([
            (
                "repos".to_owned(),
                serde_json::json!([{ "id": "r", "path": root, "kind": "git" }]),
            ),
            (
                "worktreeMeta".to_owned(),
                serde_json::json!({ format!("r::{}", wt.display()): { "createdAt": 1 } }),
            ),
        ]));
        let plan = plan(&domains, &Existing::read(&projects.db()).unwrap(), &[]);
        // Liste commencée après le plan, avant l'écriture.
        let planned = now_ms();
        while now_ms() <= planned {
            std::hint::spin_loop();
        }
        let started = now_ms();
        apply(&projects.db(), &plan).unwrap();
        let (_, dead, _) = join(&projects.db(), "c", &[], started).unwrap();
        let imported = rows(&projects)
            .into_iter()
            .find(|w| w.orca_id.is_some())
            .unwrap();
        assert_eq!(imported.gone_at, None, "{imported:?}");
        assert!(!dead.contains(&imported.id));
    }

    #[tokio::test]
    async fn refresh_publishes_only_on_change() {
        let dir = tempfile::tempdir().unwrap();
        let (repo, _) = repo_and_wt(dir.path());
        let projects = seeded(dir.path(), &repo);
        let mut events = projects.events();
        assert!(refresh_checkout(&projects, "c").await.unwrap());
        assert!(events.try_recv().is_ok());
        assert!(!refresh_checkout(&projects, "c").await.unwrap());
        assert!(no_event(&mut events));
        assert_eq!(projects.revision(), 1);
    }

    /// `worktrees/<n>/gitdir` en FIFO (planté par un dépôt ou un agent) : la veille ne s'y bloque pas.
    #[cfg(unix)]
    #[test]
    fn fifo_gitdir_never_blocks() {
        let dir = tempfile::tempdir().unwrap();
        let common = dir.path().join(".git");
        let fifo = common.join("worktrees").join("a").join("gitdir");
        std::fs::create_dir_all(fifo.parent().unwrap()).unwrap();
        let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
        let projects = seeded(dir.path(), dir.path());
        let watch = Watch {
            commons: HashMap::from([("c".to_owned(), ("/r".to_owned(), common))]),
            watched: HashMap::new(),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let _ = tx.send(rt.block_on(watch.space_of(&projects, "c", "a")));
        });
        let got = rx.recv_timeout(std::time::Duration::from_secs(5));
        assert_eq!(got.expect("veille bloquée sur une FIFO"), None);
    }

    #[test]
    fn concerned_classifies_paths() {
        let common = PathBuf::from("/r/.git");
        let watch = Watch {
            commons: HashMap::from([("c".to_owned(), ("/r".to_owned(), common.clone()))]),
            watched: HashMap::new(),
        };
        let of = |rel: &str| {
            let event =
                notify::Event::new(notify::EventKind::Modify(notify::event::ModifyKind::Any))
                    .add_path(common.join(rel));
            watch.concerned(&event)
        };
        let one = |change: Change| vec![("c".to_owned(), change)];
        let status = |name: &str| Change::Status(name.into());
        assert_eq!(of("refs/heads/x"), one(Change::Refs));
        assert_eq!(of("packed-refs"), one(Change::Refs));
        assert_eq!(of("FETCH_HEAD"), one(Change::Refs));
        assert_eq!(of("worktrees/a/FETCH_HEAD"), one(Change::Refs));
        assert_eq!(of("index"), one(status("")));
        assert_eq!(of("worktrees/a/index"), one(status("a")));
        assert_eq!(of("rebase-merge/msgnum"), one(status("")));
        assert_eq!(of("worktrees/a/rebase-apply"), one(status("a")));
        assert_eq!(of("worktrees/a"), one(Change::Worktrees));
        assert_eq!(of("worktrees"), one(Change::Worktrees));
        assert_eq!(
            of("HEAD"),
            vec![
                ("c".to_owned(), Change::Worktrees),
                ("c".to_owned(), status(""))
            ]
        );
        assert!(of("index.lock").is_empty());
        assert!(of("objects/ab/cdef").is_empty());
        assert!(of("config").is_empty());
    }

    #[test]
    fn debounce_waits_300ms_after_last_event() {
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let mut d = Debounce::default();
        d.push("c".into(), t0);
        d.push("c".into(), t0 + ms(200));
        assert_eq!(d.next_deadline(), Some(t0 + ms(500)));
        assert!(d.due(t0 + ms(450)).is_empty());
        assert_eq!(d.due(t0 + ms(500)), ["c"]);
        assert_eq!(d.next_deadline(), None);
        assert!(d.due(t0 + ms(900)).is_empty());
    }

    /// Attend que `ok` tienne, relu à chaque événement ; 15 s au plus.
    async fn wait_until(
        events: &mut broadcast::Receiver<v1::Event>,
        mut ok: impl FnMut() -> bool,
        what: &str,
    ) {
        tokio::time::timeout(Duration::from_secs(15), async {
            while !ok() {
                if let Err(broadcast::error::RecvError::Closed) = events.recv().await {
                    panic!("canal fermé");
                }
            }
        })
        .await
        .unwrap_or_else(|_| panic!("délai dépassé : {what}"));
    }

    #[tokio::test]
    async fn watcher_sees_worktree_add_and_head_change() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let projects = seeded(dir.path(), &repo);
        let mut events = projects.events();
        let watch = spawn_watch(projects.clone());
        let wt = dir.path().join("wt");
        let live = |p: &Projects| rows(p).iter().filter(|w| w.gone_at.is_none()).count();
        wait_until(&mut events, || live(&projects) == 1, "relecture initiale").await;

        let revision = projects.revision();
        sh_git(&repo, &["worktree", "add", "-q", "-b", "feat", "../wt"]);
        wait_until(&mut events, || live(&projects) == 2, "worktree ajouté").await;
        assert!(projects.revision() > revision);
        let id = row_at(&projects, &wt).id;

        sh_git(&wt, &["switch", "-q", "-c", "autre"]);
        let switched = || branch_of(&projects, &id).as_deref() == Some("autre");
        wait_until(&mut events, switched, "HEAD du worktree").await;
        watch.abort();
        let _ = watch.await;
    }
}
