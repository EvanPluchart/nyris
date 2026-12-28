//! Projets, groupes et espaces de travail (`project.v1`) : état partagé, instantané, classement des
//! espaces et normalisation des chemins.
//!
//! Valeurs et règles d'Orca (MIT), code écrit pour Nyris : comparaison de chemins
//! (`cross-platform-path.ts`), icônes importées (`repo-icon.ts`), classement des worktrees et
//! brouillons d'agents (`ownership.ts:227-238`, `agent-scratch-worktrees.ts:9-12`).

pub(crate) mod activity;
pub(crate) mod add;
pub(crate) mod bases;
pub(crate) mod clone;
mod cmd_runner;
pub(crate) mod config;
pub(crate) mod create;
pub(crate) mod creatures;
pub(crate) mod default_tabs;
pub(crate) mod delete;
pub(crate) mod discovery;
pub(crate) mod git;
pub(crate) mod mutate;
pub(crate) mod naming;
pub(crate) mod operations;
pub(crate) mod orca_import;
pub(crate) mod redact;
pub(crate) mod runner;
pub(crate) mod scan;
pub(crate) mod shared_files;
#[cfg(test)]
pub(crate) mod test_git;
pub(crate) mod trust;

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use nyris_protocol::v1;
use tokio::sync::broadcast;

use crate::db::{CheckoutRow, Db, ProjectRow, WorkspaceRow};

/// Faits git d'un espace, relus par la découverte (jamais gardés en base).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct GitFacts {
    /// Nom court ; vide si la tête est détachée.
    pub branch: String,
    pub head: String,
    pub detached: bool,
    pub locked: bool,
    pub prunable: bool,
}

impl From<&git::WorktreeEntry> for GitFacts {
    fn from(e: &git::WorktreeEntry) -> GitFacts {
        let branch = e.branch.as_deref().unwrap_or_default();
        GitFacts {
            branch: branch.strip_prefix("refs/heads/").unwrap_or(branch).into(),
            head: e.head.clone(),
            detached: e.detached,
            locked: e.locked,
            prunable: e.prunable,
        }
    }
}

/// État des projets du démon, partagé par les connexions.
pub(crate) struct Projects {
    db: Arc<Mutex<Db>>,
    /// Canal des événements des terminaux, partagé : `ProjectsChanged` y passe aussi.
    events: broadcast::Sender<v1::Event>,
    revision: AtomicU64,
    /// Faits git par identifiant d'espace (lignes vivantes seulement).
    git: Mutex<HashMap<String, GitFacts>>,
    /// Espace actif de chaque connexion.
    pub(crate) active: Mutex<HashMap<u64, String>>,
    /// Opérations longues (worktrees).
    pub(crate) operations: operations::Operations,
    /// Git de J5 : relevés des emplacements, version.
    pub(crate) scm: crate::scm::Scm,
    /// Hébergeur détecté de chaque projet (`Project.forge`, `forge::detect_project`).
    forge: Mutex<HashMap<String, v1::ForgeRef>>,
    /// PR / MR et issue de chaque espace (`Workspace.review`, `.issue`), tenues par la cadence des
    /// hébergeurs (`forge::cadence`).
    reviews: Mutex<HashMap<String, Reviewed>>,
    /// Entretien des espaces (J5e) : ports à l'écoute.
    pub(crate) upkeep: crate::upkeep::Upkeep,
}

/// PR / MR et issue d'un espace.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Reviewed {
    pub review: Option<v1::ReviewSummary>,
    pub issue: Option<v1::IssueSummary>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // Aucune section critique ne panique ; un poison ne laisse rien d'incohérent.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Projects {
    pub(crate) fn new(db: Arc<Mutex<Db>>, events: broadcast::Sender<v1::Event>) -> Arc<Projects> {
        Arc::new(Projects {
            db,
            events,
            revision: AtomicU64::new(0),
            git: Mutex::default(),
            active: Mutex::default(),
            operations: operations::Operations::default(),
            scm: crate::scm::Scm::default(),
            forge: Mutex::default(),
            reviews: Mutex::default(),
            upkeep: crate::upkeep::Upkeep::default(),
        })
    }

    /// PR et issue retenues pour l'espace.
    pub(crate) fn reviewed(&self, workspace_id: &str) -> Reviewed {
        lock(&self.reviews)
            .get(workspace_id)
            .cloned()
            .unwrap_or_default()
    }

    /// Espaces qui ont une PR ou une issue retenue.
    pub(crate) fn reviewed_ids(&self) -> Vec<String> {
        lock(&self.reviews).keys().cloned().collect()
    }

    /// Retient la PR et l'issue de l'espace ; republié (au plus une fois par 2 s) si autre chose que
    /// `fetched_at` change. Rend (vérifications changées, reste de la PR changé).
    pub(crate) fn set_reviewed(&self, workspace_id: &str, new: Reviewed) -> (bool, bool) {
        let undated = |r: &Reviewed| {
            let mut r = r.clone();
            if let Some(x) = r.review.as_mut() {
                x.fetched_at = 0;
            }
            if let Some(x) = r.issue.as_mut() {
                x.fetched_at = 0;
            }
            r
        };
        let (checks, review, any) = {
            let mut map = lock(&self.reviews);
            let old = map.get(workspace_id).cloned().unwrap_or_default();
            let (a, b) = (undated(&old), undated(&new));
            let checks_of = |r: &Reviewed| r.review.as_ref().map(|x| x.checks.clone());
            let without_checks = |r: &Reviewed| {
                r.review.clone().map(|mut x| {
                    x.checks.clear();
                    x
                })
            };
            let checks = checks_of(&a) != checks_of(&b);
            let review = without_checks(&a) != without_checks(&b);
            match new == Reviewed::default() {
                true => map.remove(workspace_id),
                false => map.insert(workspace_id.to_owned(), new),
            };
            (checks, review, a != b)
        };
        if any {
            self.scm.summary_changed();
        }
        (checks, review)
    }

    /// Hébergeur retenu pour le projet.
    pub(crate) fn forge_of(&self, project_id: &str) -> Option<v1::ForgeRef> {
        lock(&self.forge).get(project_id).cloned()
    }

    /// Retient l'hébergeur du projet (`None` : aucun) ; changé, l'instantané est republié par la cadence (au
    /// plus une fois par 2 s).
    pub(crate) fn set_forge(&self, project_id: &str, forge: Option<v1::ForgeRef>) {
        let changed = {
            let mut map = lock(&self.forge);
            let changed = map.get(project_id) != forge.as_ref();
            match forge {
                Some(f) => map.insert(project_id.to_owned(), f),
                None => map.remove(project_id),
            };
            changed
        };
        if changed {
            self.scm.summary_changed();
        }
    }

    pub(crate) fn db(&self) -> MutexGuard<'_, Db> {
        lock(&self.db)
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision.load(Ordering::SeqCst)
    }

    /// Révision suivante, diffusée par `ProjectsChanged`.
    pub(crate) fn changed(&self) {
        let revision = self.revision.fetch_add(1, Ordering::SeqCst) + 1;
        self.publish(v1::event::Kind::ProjectsChanged(v1::ProjectsChanged {
            revision,
        }));
    }

    pub(crate) fn publish(&self, kind: v1::event::Kind) {
        let _ = self.events.send(v1::Event { kind: Some(kind) });
    }

    pub(crate) fn events(&self) -> broadcast::Receiver<v1::Event> {
        self.events.subscribe()
    }

    /// La connexion `conn` est partie : elle n'a plus d'espace actif, ni d'espaces montrés (`GitWatch`).
    pub(crate) fn disconnected(&self, conn: u64) {
        lock(&self.active).remove(&conn);
        self.scm.unwatch(conn);
    }

    /// Instantané complet. `live` : terminaux vivants par espace.
    pub(crate) fn snapshot(
        &self,
        live: &HashMap<String, u32>,
    ) -> rusqlite::Result<v1::ProjectSnapshot> {
        // Révision lue avant les lignes : une écriture concurrente laisse au client une révision plus
        // ancienne (il relira), jamais une plus récente sur des lignes périmées.
        let revision = self.revision();
        let (groups, projects, checkouts, workspaces, active, mut links, space) = {
            let db = self.db();
            (
                db.groups()?,
                db.projects()?,
                db.checkouts()?,
                db.workspaces()?,
                db.meta_get("active_workspace")?,
                db.workspace_links_all()?,
                db.space_all()?,
            )
        };
        // Mesure incomplète ou en échec : jamais une taille montrée comme vraie (`SpaceReport` la marque).
        let disk: HashMap<String, u64> = {
            let incomplete = self.upkeep.space.incomplete();
            space
                .into_iter()
                .filter(|(ws, ..)| !incomplete.contains(ws))
                .map(|(ws, b, _, _)| (ws, b))
                .collect()
        };
        // Hors du verrou de la base : `path_key` et `is_dir` touchent le disque.
        let git = lock(&self.git).clone();
        let forges = lock(&self.forge).clone();
        let reviews = lock(&self.reviews).clone();
        let project_of: HashMap<&str, &ProjectRow> =
            projects.iter().map(|p| (p.id.as_str(), p)).collect();
        let checkout_of: HashMap<&str, &CheckoutRow> =
            checkouts.iter().map(|c| (c.id.as_str(), c)).collect();
        let workspaces = workspaces
            .iter()
            .map(|w| {
                let owner = w
                    .checkout_id
                    .as_deref()
                    .and_then(|id| checkout_of.get(id))
                    .and_then(|c| Some((*c, *project_of.get(c.project_id.as_str())?)));
                let visibility = match owner {
                    Some((c, p)) => classify(w, p, c),
                    // Espace de groupe, sans emplacement.
                    None => v1::WorkspaceVisibility::Visible,
                };
                let facts = git.get(&w.id).cloned().unwrap_or_default();
                let (linked_review, linked_issue) = links.remove(&w.id).unwrap_or_default();
                v1::Workspace {
                    id: w.id.clone(),
                    project_id: owner.map(|(c, _)| c.project_id.clone()).unwrap_or_default(),
                    checkout_id: w.checkout_id.clone().unwrap_or_default(),
                    group_id: w.group_id.clone().unwrap_or_default(),
                    path: w.path.clone(),
                    kind: w.kind.clone(),
                    instance_id: w.instance_id.clone(),
                    origin: w.origin.clone(),
                    display_name: w.display_name.clone().unwrap_or_default(),
                    display_name_pinned: w.display_name_pinned,
                    comment: w.comment.clone(),
                    pinned: w.pinned,
                    unread: w.unread,
                    status: w.status.clone().unwrap_or_default(),
                    manual_order: w.manual_order,
                    sort_order: w.sort_order,
                    last_activity_at: w.last_activity_at,
                    created_at: w.created_at,
                    base_ref: w.base_ref.clone().unwrap_or_default(),
                    preserve_branch: w.preserve_branch,
                    parent_id: w.parent_id.clone().unwrap_or_default(),
                    parent_instance_id: w.parent_instance_id.clone().unwrap_or_default(),
                    links: json_list(&w.links_json),
                    gone_at: w.gone_at,
                    branch: facts.branch,
                    head: facts.head,
                    detached: facts.detached,
                    locked: facts.locked,
                    prunable: facts.prunable,
                    visibility: visibility.into(),
                    live_terminals: live.get(&w.id).copied().unwrap_or(0),
                    setup_state: w.setup_state.clone(),
                    setup_terminal_id: w.setup_terminal_id.clone().unwrap_or_default(),
                    git: self.scm.summary(&w.id),
                    review: reviews.get(&w.id).and_then(|r| r.review.clone()),
                    issue: reviews.get(&w.id).and_then(|r| r.issue.clone()),
                    linked_review: linked_review.unwrap_or_default(),
                    linked_issue: linked_issue.unwrap_or_default(),
                    review_hooks_off: create::review_mark(&w.extra_json).is_some_and(|m| m.fork),
                    ports: self.upkeep.ports.ports_of(&w.id),
                    disk_bytes: disk.get(&w.id).copied(),
                    muted: w.muted,
                }
            })
            .collect();
        let projects = projects
            .iter()
            .map(|p| v1::Project {
                id: p.id.clone(),
                name: p.name.clone(),
                kind: p.kind.clone(),
                badge_color: p.badge_color.clone(),
                icon_json: p.icon_json.clone().unwrap_or_default(),
                group_id: p.group_id.clone().unwrap_or_default(),
                group_rank: p.group_rank,
                hidden_at: p.hidden_at,
                external_visibility: p.external_visibility.clone(),
                agent_trust: p.agent_trust.clone().unwrap_or_default(),
                orca_id: p.orca_id.clone().unwrap_or_default(),
                created_at: p.created_at,
                forge: forges.get(&p.id).cloned(),
                checkouts: checkouts
                    .iter()
                    .filter(|c| c.project_id == p.id)
                    .map(|c| v1::Checkout {
                        id: c.id.clone(),
                        host_id: c.host_id.clone(),
                        path: c.path.clone(),
                        setup_state: c.setup_state.clone(),
                        setup_method: c.setup_method.clone(),
                        base_ref: c.base_ref.clone().unwrap_or_default(),
                        worktree_root: c.worktree_root.clone().unwrap_or_default(),
                        git_username: c.git_username.clone().unwrap_or_default(),
                        shown_external_paths: json_list(&c.shown_external_paths_json),
                        missing: !Path::new(&c.path).is_dir(),
                        always_trusted: c.always_trusted_at.is_some(),
                        git_trust: self.scm.trust_of(&c.id),
                    })
                    .collect(),
            })
            .collect();
        let groups = groups
            .into_iter()
            .map(|g| v1::ProjectGroup {
                id: g.id,
                name: g.name,
                parent_group_id: g.parent_group_id.unwrap_or_default(),
                path: g.path.unwrap_or_default(),
                created_from: g.created_from,
                rank: g.rank,
                tab_order: g.tab_order,
                collapsed: g.collapsed,
                color: g.color.unwrap_or_default(),
            })
            .collect();
        Ok(v1::ProjectSnapshot {
            revision,
            groups,
            projects,
            workspaces,
            active_workspace_id: active.unwrap_or_default(),
            operations: self.operations.list(),
        })
    }
}

/// Liste JSON de chaînes d'une colonne ; vide si elle est illisible.
fn json_list(json: &str) -> Vec<String> {
    serde_json::from_str(json).unwrap_or_default()
}

/// Clé de comparaison d'un chemin : chemin absolu, `canonicalize` (liens résolus) de son plus proche
/// ancêtre existant suivi du reste, puis `fold` selon l'OS (casse ignorée sous macOS et Windows). Un
/// chemin garde donc sa clé quand il disparaît.
pub(crate) fn path_key(path: &Path) -> String {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut tail = Vec::new();
    let mut base = path.as_path();
    let path = loop {
        if let Ok(real) = dunce::canonicalize(base) {
            break tail.iter().rev().fold(real, |p, name| p.join(name));
        }
        match (base.parent(), base.file_name()) {
            (Some(parent), Some(name)) => {
                tail.push(name);
                base = parent;
            }
            // Racine absente, ou `..` en fin de chemin : tel quel.
            _ => break path.clone(),
        }
    };
    fold(
        &path.to_string_lossy(),
        cfg!(any(target_os = "macos", windows)),
        cfg!(windows),
    )
}

/// Orthographe normalisée : sous Windows, préfixe `\\?\` retiré (`\\?\UNC\` → `\\`) et `\` → `/` ;
/// minuscules si `fold_case` ; slash final retiré, sauf à la racine.
fn fold(s: &str, fold_case: bool, windows: bool) -> String {
    let mut s = s.to_owned();
    if windows {
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            s = format!(r"\\{rest}");
        } else if let Some(rest) = s.strip_prefix(r"\\?\") {
            s = rest.to_owned();
        }
        s = s.replace('\\', "/");
    }
    if fold_case {
        s = s.to_lowercase();
    }
    // Racine gardée : `/`, ou `c:/` sous Windows.
    let root = s == "/" || (windows && s.len() == 3 && s.ends_with(":/"));
    if !root && s.ends_with('/') {
        s.pop();
    }
    s
}

/// Visibilité d'un espace d'emplacement (spec §5.3 ; Orca `worktree/visibility/ownership.ts`,
/// `agent-scratch-worktrees.ts`), dans l'ordre : créé par Nyris ou par Orca ; checkout principal ou
/// dossier ; brouillon d'agent (`.claude/worktrees/`, `.gsd-workspaces/` à la racine de
/// l'emplacement) ; sinon externe, montré selon le projet ou la liste de l'emplacement.
pub(crate) fn classify(
    ws: &WorkspaceRow,
    project: &ProjectRow,
    checkout: &CheckoutRow,
) -> v1::WorkspaceVisibility {
    use v1::WorkspaceVisibility::{HiddenExternal, HiddenScratch, Visible};
    if matches!(ws.origin.as_str(), "nyris" | "orca")
        || matches!(ws.kind.as_str(), "main" | "folder")
    {
        return Visible;
    }
    let key = path_key(Path::new(&ws.path));
    let root = path_key(Path::new(&checkout.path));
    let under_root = key.strip_prefix(&root).and_then(|r| r.strip_prefix('/'));
    if under_root
        .is_some_and(|r| r.starts_with(".claude/worktrees/") || r.starts_with(".gsd-workspaces/"))
    {
        return HiddenScratch;
    }
    let shown = project.external_visibility == "show"
        || json_list(&checkout.shown_external_paths_json)
            .iter()
            .any(|p| path_key(Path::new(p)) == key);
    if shown { Visible } else { HiddenExternal }
}

/// Orca `MAX_REPO_ICON_DATA_URL_LENGTH`.
pub(crate) const MAX_ICON: usize = 400 * 1024;

/// `#rgb` ou `#rrggbb` en minuscules ; sinon `None`.
pub(crate) fn normalize_color(color: &str) -> Option<String> {
    let hex = color.strip_prefix('#')?;
    (matches!(hex.len(), 3 | 6) && hex.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| color.to_ascii_lowercase())
}

/// Icône gardée : tout type sauf une image en `data:` autre que PNG ou WebP, de plus de 400 Kio, ou
/// ni `data:` ni `https:`.
pub(crate) fn icon_ok(icon: &serde_json::Value) -> bool {
    if !icon.is_object() {
        return false;
    }
    if icon["type"] != "image" {
        return true;
    }
    let src = icon["src"].as_str().unwrap_or_default();
    src.len() <= MAX_ICON
        && (src.starts_with("data:image/png;")
            || src.starts_with("data:image/webp;")
            || src.starts_with("https:"))
}

/// Erreur de protocole : `code` stable, message anglais.
pub(crate) fn err(code: &str, message: impl Into<String>) -> v1::Error {
    v1::Error {
        code: code.into(),
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::db::{CheckoutRow, GroupRow, ProjectRow, WorkspaceRow};
    use v1::WorkspaceVisibility::{HiddenExternal, HiddenScratch, Visible};

    #[test]
    fn path_key_normalizes_spelling() {
        assert_eq!(fold(r"\\?\C:\Users\X\", true, true), "c:/users/x");
        assert_eq!(fold(r"\\?\UNC\srv\share\", false, true), "//srv/share");
        assert_eq!(fold("/a/B/", false, false), "/a/B");
        assert_eq!(fold("/", false, false), "/");
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("Dossier");
        std::fs::create_dir(&d).unwrap();
        let key = path_key(&d);
        assert_eq!(path_key(&d.join(".")), key);
        assert_eq!(path_key(Path::new(&format!("{}/", d.display()))), key);
        #[cfg(unix)]
        {
            let link = dir.path().join("lien");
            std::os::unix::fs::symlink(&d, &link).unwrap();
            assert_eq!(path_key(&link), key);
        }
        #[cfg(target_os = "macos")]
        assert_eq!(path_key(&dir.path().join("DOSSIER")), key);
        // Chemin absent : même clé une fois disparu, ancêtre existant résolu.
        assert_eq!(path_key(&d.join("absent/x")), format!("{key}/absent/x"));
        #[cfg(unix)]
        assert_eq!(
            path_key(&dir.path().join("lien/absent/x")),
            path_key(&d.join("absent/x"))
        );
    }

    /// Sous Windows, la clé d'un dossier existant, ou d'un chemin dont seul le parent existe, n'a pas le
    /// préfixe `\\?\`, écrit `\\?\` ou `C:\`.
    #[cfg(windows)]
    #[test]
    fn path_key_has_no_verbatim_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let verbatim = std::fs::canonicalize(dir.path()).unwrap();
        assert!(
            verbatim.to_string_lossy().starts_with(r"\\?\"),
            "{verbatim:?}"
        );
        let plain = dunce::simplified(&verbatim).to_path_buf();
        for p in [&verbatim, &plain] {
            for path in [p.clone(), p.join("absent")] {
                let key = path_key(&path);
                assert!(
                    !key.starts_with(r"\\?\") && !key.starts_with("//?/"),
                    "{key}"
                );
            }
        }
        assert_eq!(path_key(&verbatim), path_key(&plain));
        assert_eq!(
            path_key(&verbatim.join("absent")),
            path_key(&plain.join("absent"))
        );
    }

    /// Brouillon d'agent disparu sous une racine atteinte par un lien (sous macOS, le dossier temporaire
    /// lui-même : `/var` → `/private/var`) : toujours un brouillon, pas un externe.
    #[cfg(unix)]
    #[test]
    fn gone_scratch_under_symlinked_root_stays_scratch() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("depot");
        std::fs::create_dir(&real).unwrap();
        let link = dir.path().join("lien");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let show = ProjectRow {
            external_visibility: "show".into(),
            ..Default::default()
        };
        for (root, ws_root) in [(&real, &link), (&link, &link), (&link, &real)] {
            let ck = CheckoutRow {
                path: root.display().to_string(),
                ..Default::default()
            };
            let gone = ws_root.join(".claude/worktrees/x").display().to_string();
            let w = ws(&gone, "worktree", "external");
            assert_eq!(classify(&w, &show, &ck), HiddenScratch, "{gone}");
        }
    }

    fn ws(path: &str, kind: &str, origin: &str) -> WorkspaceRow {
        WorkspaceRow {
            path: path.into(),
            kind: kind.into(),
            origin: origin.into(),
            ..Default::default()
        }
    }

    #[test]
    fn classify_follows_spec_order() {
        let hide = ProjectRow::default();
        let show = ProjectRow {
            external_visibility: "show".into(),
            ..Default::default()
        };
        let ck = CheckoutRow {
            path: "/r/p".into(),
            ..Default::default()
        };
        let scratch = "/r/p/.claude/worktrees/a";
        let cases = [
            (ws(scratch, "worktree", "nyris"), &hide, &ck, Visible),
            (ws(scratch, "worktree", "orca"), &hide, &ck, Visible),
            (ws("/r/p", "main", "external"), &hide, &ck, Visible),
            (ws("/r/f", "folder", "external"), &hide, &ck, Visible),
            (
                ws(scratch, "worktree", "external"),
                &show,
                &ck,
                HiddenScratch,
            ),
            (
                ws("/r/p/.gsd-workspaces/b", "worktree", "external"),
                &show,
                &ck,
                HiddenScratch,
            ),
            (
                ws("/r/p/sub/.claude/worktrees/x", "worktree", "external"),
                &hide,
                &ck,
                HiddenExternal,
            ),
            (
                ws("/r/w", "worktree", "external"),
                &hide,
                &ck,
                HiddenExternal,
            ),
            (ws("/r/w", "worktree", "external"), &show, &ck, Visible),
        ];
        for (i, (w, p, c, want)) in cases.iter().enumerate() {
            assert_eq!(classify(w, p, c), *want, "cas {i} : {}", w.path);
        }
        let shown = CheckoutRow {
            shown_external_paths_json: r#"["/r/w/"]"#.into(),
            ..ck.clone()
        };
        assert_eq!(
            classify(&ws("/r/w", "worktree", "external"), &hide, &shown),
            Visible
        );
    }

    pub(super) fn projects_in(dir: &Path) -> Arc<Projects> {
        let db = crate::db::open(&dir.join("nyris.db")).unwrap();
        Projects::new(Arc::new(Mutex::new(db)), broadcast::channel(16).0)
    }

    #[test]
    fn snapshot_maps_rows() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        let gone = dir.path().join("absent").display().to_string();
        let here = dir.path().display().to_string();
        {
            let db = projects.db();
            db.group_upsert(&GroupRow {
                id: "g".into(),
                name: "G".into(),
                created_from: "manual".into(),
                rank: Some(2.0),
                ..Default::default()
            })
            .unwrap();
            db.project_upsert(&ProjectRow {
                id: "p".into(),
                name: "P".into(),
                kind: "git".into(),
                badge_color: "#8b5cf6".into(),
                group_id: Some("g".into()),
                created_at: 42,
                ..Default::default()
            })
            .unwrap();
            for (id, path) in [("c1", &gone), ("c2", &here)] {
                db.checkout_upsert(&CheckoutRow {
                    id: id.into(),
                    project_id: "p".into(),
                    host_id: id.into(),
                    path: path.clone(),
                    shown_external_paths_json: r#"["/x"]"#.into(),
                    ..Default::default()
                })
                .unwrap();
            }
            db.workspace_upsert(&WorkspaceRow {
                id: "w".into(),
                checkout_id: Some("c2".into()),
                path: here.clone(),
                kind: "main".into(),
                instance_id: "i".into(),
                origin: "external".into(),
                links_json: r#"["https://exemple.test"]"#.into(),
                ..Default::default()
            })
            .unwrap();
            db.meta_set("active_workspace", Some("w")).unwrap();
        }
        projects.git.lock().unwrap().insert(
            "w".into(),
            GitFacts {
                branch: "main".into(),
                head: "abc".into(),
                detached: false,
                locked: true,
                prunable: false,
            },
        );
        let live = HashMap::from([("w".to_owned(), 2)]);
        let s = projects.snapshot(&live).unwrap();
        assert_eq!(s.groups.len(), 1);
        assert_eq!(
            (s.groups[0].id.as_str(), s.groups[0].rank),
            ("g", Some(2.0))
        );
        let p = &s.projects[0];
        assert_eq!(
            (p.group_id.as_str(), p.external_visibility.as_str()),
            ("g", "hide")
        );
        assert_eq!(
            p.created_at, 42,
            "date de création transmise (J3d, marques)"
        );
        assert_eq!(p.checkouts.len(), 2);
        assert!(p.checkouts[0].missing && !p.checkouts[1].missing);
        assert_eq!(p.checkouts[0].shown_external_paths, ["/x"]);
        let w = &s.workspaces[0];
        assert_eq!((w.project_id.as_str(), w.checkout_id.as_str()), ("p", "c2"));
        assert_eq!(w.live_terminals, 2);
        assert_eq!(
            (w.branch.as_str(), w.head.as_str(), w.locked),
            ("main", "abc", true)
        );
        assert_eq!(w.links, ["https://exemple.test"]);
        // Entretien (J5e) : aucun port sans scan, aucune taille sans mesure.
        assert!(w.ports.is_empty());
        assert_eq!(w.disk_bytes, None);
        assert_eq!(w.visibility(), Visible);
        assert_eq!(s.active_workspace_id, "w");
    }

    #[test]
    fn colors_and_icons() {
        assert_eq!(normalize_color("#ABC").as_deref(), Some("#abc"));
        assert_eq!(normalize_color("#a1B2c3").as_deref(), Some("#a1b2c3"));
        for bad in ["red", "#abcd", "#ggg", "abc", ""] {
            assert_eq!(normalize_color(bad), None, "{bad}");
        }
        assert!(icon_ok(
            &serde_json::json!({ "type": "lucide", "name": "Box" })
        ));
        assert!(icon_ok(
            &serde_json::json!({ "type": "image", "src": "data:image/webp;base64,AA", "source": "file" })
        ));
        assert!(!icon_ok(
            &serde_json::json!({ "type": "image", "src": "http://x/y.png", "source": "favicon" })
        ));
        assert!(!icon_ok(&serde_json::json!("texte")));
    }

    #[test]
    fn changed_bumps_revision_and_publishes() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        let mut events = projects.events();
        projects.changed();
        projects.changed();
        for want in [1, 2] {
            match events.try_recv().unwrap().kind {
                Some(v1::event::Kind::ProjectsChanged(c)) => assert_eq!(c.revision, want),
                other => panic!("ProjectsChanged attendu : {other:?}"),
            }
        }
        assert_eq!(projects.snapshot(&HashMap::new()).unwrap().revision, 2);
    }

    #[test]
    fn disconnected_forgets_active_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        projects.active.lock().unwrap().insert(7, "w".into());
        projects.disconnected(7);
        assert!(projects.active.lock().unwrap().is_empty());
    }
}
