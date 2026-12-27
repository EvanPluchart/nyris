//! Git de J5 : exécuteur, files d'admission, configuration exécutable et approbation par emplacement,
//! version exigée (spec J5 §5.2).

pub(crate) mod admission;
pub(crate) mod blob;
pub(crate) mod catfile;
pub(crate) mod commit;
pub(crate) mod config;
pub(crate) mod conflict;
pub(crate) mod diff;
pub(crate) mod exec;
pub(crate) mod graph;
pub(crate) mod hunk;
pub(crate) mod journal;
pub(crate) mod refs;
pub(crate) mod remote;
pub(crate) mod snapshot;
pub(crate) mod stage;
pub(crate) mod status;
pub(crate) mod undo;
pub(crate) mod version;
pub(crate) mod watch;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use admission::{Admission, Queue};
use config::{Classified, Neutral};
use nyris_protocol::v1;

use tokio::sync::OwnedMutexGuard;

use crate::db::now_ms;
use crate::projects::discovery::db_err;
use crate::projects::git;
use crate::projects::operations::{OpCtx, OpHandle};
use crate::projects::{Projects, err, path_key, trust};

/// Sorte de `HookTrust` d'une approbation d'emplacement : `file` = identifiant du checkout.
pub(crate) const GIT_CHECKOUT: &str = "git-checkout";

/// Admission de tous les git de J5 du démon.
pub(crate) fn admission() -> &'static Admission {
    static ADMISSION: LazyLock<Admission> = LazyLock::new(Admission::default);
    &ADMISSION
}

/// Espaces suivis par une connexion (`GitWatch`) au plus.
const WATCH_MAX: usize = 256;

/// État git du démon (`Projects.scm`).
#[derive(Default)]
pub(crate) struct Scm {
    /// Dernier relevé de chaque checkout : rempli par chaque relevé du checkout principal
    /// (`read_location`, création par Nyris), jamais par la construction de l'instantané.
    trust: Mutex<HashMap<String, v1::GitTrust>>,
    /// Relevés non approuvés de worktrees liés après un tirer ((checkout, `path_key`) → relevé) : le premier
    /// d'un checkout est montré à la place du principal (`trust_of`), chacun jusqu'à ce que son worktree soit
    /// relu approuvé ou son empreinte approuvée. Seul un tirer en pose un : deux relevés ne s'alternent
    /// jamais.
    linked: Mutex<std::collections::BTreeMap<(String, String), v1::GitTrust>>,
    /// `git --version`, lu une fois.
    version: OnceLock<Option<(u32, u32, u32)>>,
    live: Mutex<Live>,
    /// Réveille la cadence (`watch::spawn`) : ensemble montré changé, événement, geste, résumé.
    pub(crate) wake: tokio::sync::Notify,
    /// Graphes des commits ouverts (J5c).
    pub(crate) graphs: graph::Registry,
}

/// Statut vivant des espaces.
#[derive(Default)]
struct Live {
    spaces: HashMap<String, Space>,
    /// Espaces suivis par connexion (`GitWatch`).
    shown: HashMap<u64, Watch>,
    /// Espaces dont `.git` a changé, pas encore vus par la cadence.
    pokes: HashSet<String>,
    /// Espaces relus par un geste (`GitStatusGet`) : leur relecture automatique reprend.
    resumed: HashSet<String>,
    /// Un résumé a changé depuis la dernière republication.
    summary_dirty: bool,
}

/// `GitWatch` d'une connexion : espaces au panneau ouvert, espace sélectionné, espaces montrés.
#[derive(Default)]
struct Watch {
    ids: HashSet<String>,
    selected: String,
    visible: HashSet<String>,
}

#[derive(Default)]
struct Space {
    status: Option<v1::GitStatus>,
    summary: Option<v1::GitSummary>,
}

/// Résumé lent d'un statut (`Workspace.git`).
fn summary_of(s: &v1::GitStatus) -> v1::GitSummary {
    v1::GitSummary {
        upstream: s.upstream.clone(),
        ahead: s.ahead,
        behind: s.behind,
        dirty: s.total > 0,
        conflicts: s.entries.iter().any(|e| !e.conflict.is_empty()),
        operation: s
            .operation
            .as_ref()
            .map(|o| o.kind.clone())
            .unwrap_or_default(),
    }
}

impl Scm {
    fn live(&self) -> std::sync::MutexGuard<'_, Live> {
        self.live.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Statut de l'espace `workspace_id`, toujours relu (`GitStatusGet`) : file `Interactive`, configuration
    /// neutralisée par son relevé, jamais `gesture_guard`, le tout sous `status_lock`. Un geste : la
    /// relecture automatique reprend.
    pub(crate) async fn status(
        &self,
        ctx: &OpCtx,
        workspace_id: &str,
    ) -> Result<v1::GitStatus, v1::Error> {
        let (path, checkout_id) = workspace_location(ctx, workspace_id)?;
        let held = status::status_lock(&path).await?;
        let r = read_location(&ctx.projects, path, checkout_id, Queue::Interactive).await?;
        let prev = self.status_of(workspace_id);
        let status = status::read_status(&r.path, false, &r.neutral, prev.as_ref(), &held).await?;
        drop(held);
        self.live().resumed.insert(workspace_id.to_owned());
        self.wake.notify_one();
        Ok(self.record(&ctx.projects, workspace_id, &r.checkout_id, status))
    }

    /// Dernier statut lu de l'espace.
    pub(crate) fn status_of(&self, workspace_id: &str) -> Option<v1::GitStatus> {
        self.live().spaces.get(workspace_id)?.status.clone()
    }

    /// Résumé de l'espace pour l'instantané (`Workspace.git`) ; absent avant la première lecture.
    pub(crate) fn summary(&self, workspace_id: &str) -> Option<v1::GitSummary> {
        self.live().spaces.get(workspace_id)?.summary.clone()
    }

    /// Retient `status`, lu pour l'espace `workspace_id` : révision suivante et `GitChanged{status}` s'il a
    /// changé ; résumé changé : republié par la cadence (au plus une fois par 2 s).
    pub(crate) fn record(
        &self,
        projects: &Projects,
        workspace_id: &str,
        checkout_id: &str,
        mut status: v1::GitStatus,
    ) -> v1::GitStatus {
        status.workspace_id = workspace_id.to_owned();
        let changed = {
            let mut live = self.live();
            let space = live.spaces.entry(workspace_id.to_owned()).or_default();
            let prev = space.status.as_ref();
            let revision = prev.map_or(0, |p| p.revision);
            status.revision = revision;
            let changed = prev != Some(&status);
            if changed {
                status.revision = revision + 1;
            }
            space.status = Some(status.clone());
            let summary = Some(summary_of(&status));
            let summary_changed = space.summary != summary;
            space.summary = summary;
            live.summary_dirty |= summary_changed;
            if summary_changed {
                self.wake.notify_one();
            }
            changed
        };
        if changed {
            publish_changed(projects, workspace_id, checkout_id, "status");
        }
        status
    }

    /// Remplace ce que suit la connexion `conn` : espaces au panneau ouvert, sélectionné, montrés
    /// (`WATCH_MAX` au plus chacun). Le sélectionné et les montrés donnent les priorités 1 et 2 de la
    /// cadence des hébergeurs.
    pub(crate) fn watch(
        &self,
        conn: u64,
        ids: Vec<String>,
        selected: String,
        visible: Vec<String>,
    ) {
        let watch = Watch {
            ids: ids.into_iter().take(WATCH_MAX).collect(),
            selected,
            visible: visible.into_iter().take(WATCH_MAX).collect(),
        };
        self.live().shown.insert(conn, watch);
        self.wake.notify_one();
    }

    /// Espaces sélectionnés (un par connexion au plus).
    pub(crate) fn selected(&self) -> HashSet<String> {
        let live = self.live();
        let selected = live.shown.values().map(|w| w.selected.clone());
        selected.filter(|s| !s.is_empty()).collect()
    }

    /// Espaces montrés : `visible`, et ceux au panneau ouvert.
    pub(crate) fn visible(&self) -> HashSet<String> {
        let live = self.live();
        let all = live
            .shown
            .values()
            .flat_map(|w| w.visible.iter().chain(&w.ids));
        all.cloned().collect()
    }

    /// La connexion `conn` est partie : son ensemble montré est libéré.
    pub(crate) fn unwatch(&self, conn: u64) {
        if self.live().shown.remove(&conn).is_some() {
            self.wake.notify_one();
        }
    }

    /// Espaces montrés par au moins une connexion.
    pub(crate) fn shown(&self) -> HashSet<String> {
        let live = self.live();
        live.shown
            .values()
            .flat_map(|w| w.ids.iter())
            .cloned()
            .collect()
    }

    /// `.git` de l'espace a changé : la cadence le relit.
    pub(crate) fn poke(&self, workspace_id: &str) {
        self.live().pokes.insert(workspace_id.to_owned());
        self.wake.notify_one();
    }

    /// Geste fait dans l'espace : relu, et sa relecture automatique reprend (`Cadence::resume`).
    pub(crate) fn gesture_done(&self, workspace_id: &str) {
        self.live().resumed.insert(workspace_id.to_owned());
        self.poke(workspace_id);
    }

    pub(crate) fn take_pokes(&self) -> HashSet<String> {
        std::mem::take(&mut self.live().pokes)
    }

    pub(crate) fn take_resumed(&self) -> HashSet<String> {
        std::mem::take(&mut self.live().resumed)
    }

    /// Un résumé de l'instantané a changé hors de git (`Project.forge`) : republié par la cadence, au plus
    /// une fois par 2 s.
    pub(crate) fn summary_changed(&self) {
        self.live().summary_dirty = true;
        self.wake.notify_one();
    }

    pub(crate) fn take_summary_dirty(&self) -> bool {
        std::mem::take(&mut self.live().summary_dirty)
    }

    /// Oublie le statut des espaces hors de `keep` (oubliés, partis).
    pub(crate) fn forget_except(&self, keep: &HashSet<String>) {
        self.live().spaces.retain(|id, _| keep.contains(id));
    }

    /// Relevé connu du checkout (`Checkout.git_trust`) : celui d'un worktree lié resté à approuver après un
    /// tirer, sinon celui du checkout principal ; absent tant qu'aucun relevé.
    pub(crate) fn trust_of(&self, checkout_id: &str) -> Option<v1::GitTrust> {
        let linked = self.linked_lock();
        let shown = self.first_linked(&linked, checkout_id);
        shown.or_else(|| self.lock().get(checkout_id).cloned())
    }

    fn linked_lock(
        &self,
    ) -> std::sync::MutexGuard<'_, std::collections::BTreeMap<(String, String), v1::GitTrust>> {
        self.linked.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Relevé `c` du worktree lié `key` du checkout. `pulled` (un tirer vient d'y finir) ou ce worktree déjà
    /// montré : non approuvé, il est montré ; approuvé, il ne l'est plus. Vrai si `trust_of` change.
    fn remember_linked(
        &self,
        checkout_id: &str,
        key: String,
        c: &Classified,
        approved: bool,
        pulled: bool,
    ) -> bool {
        let mut linked = self.linked_lock();
        let at = (checkout_id.to_owned(), key);
        let before = self.first_linked(&linked, checkout_id);
        match (approved, linked.contains_key(&at)) {
            (_, false) if !pulled => return false,
            (true, _) => {
                linked.remove(&at);
            }
            (false, _) => {
                linked.insert(at, trust_view(c, false));
            }
        }
        before != self.first_linked(&linked, checkout_id)
    }

    /// Relevé lié montré pour le checkout (`trust_of`).
    fn first_linked(
        &self,
        linked: &std::collections::BTreeMap<(String, String), v1::GitTrust>,
        checkout_id: &str,
    ) -> Option<v1::GitTrust> {
        let first = linked.iter().find(|((c, _), _)| c == checkout_id);
        first.map(|(_, t)| t.clone())
    }

    /// Version de git du démon, lue au premier appel (au démarrage).
    pub(crate) fn git_version(&self) -> Option<(u32, u32, u32)> {
        *self.version.get_or_init(version::detect)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, v1::GitTrust>> {
        self.trust.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Retient le relevé `c` du checkout ; vrai s'il change ce que l'instantané montre.
    fn remember(&self, checkout_id: &str, c: &Classified, approved: bool) -> bool {
        let trust = trust_view(c, approved);
        self.lock().insert(checkout_id.to_owned(), trust.clone()) != Some(trust)
    }

    /// `hash` vient d'être approuvée pour le checkout : le relevé connu, s'il a cette empreinte, l'est.
    /// Un tirer vient de finir dans le worktree lié `r` : resté à approuver, son relevé est montré.
    pub(crate) fn pulled(&self, projects: &Projects, r: &Reader) {
        let key = path_key(&r.path);
        if self.remember_linked(&r.checkout_id, key, &r.classified, r.approved, true) {
            projects.changed();
        }
    }

    pub(crate) fn approved(&self, checkout_id: &str, hash: &str) {
        let mut linked = self.linked_lock();
        linked.retain(|(c, _), t| c != checkout_id || t.hash != hash);
        drop(linked);
        if let Some(t) = self.lock().get_mut(checkout_id)
            && t.hash == hash
        {
            t.approved = true;
        }
    }
}

/// `Checkout.git_trust` du relevé `c`.
fn trust_view(c: &Classified, approved: bool) -> v1::GitTrust {
    v1::GitTrust {
        hooks: c.hooks.clone(),
        keys: c
            .keys
            .iter()
            .map(|e| v1::GitTrustKey {
                key: e.key.clone(),
                value: e.value.clone(),
                origin: e.origin.clone(),
            })
            .collect(),
        approved,
        hash: c.hash(),
        partial: c.partial,
    }
}

/// `GitChanged { kinds: [kind] }` de l'espace `workspace_id` (vide : tout l'emplacement).
pub(crate) fn publish_changed(
    projects: &Projects,
    workspace_id: &str,
    checkout_id: &str,
    kind: &str,
) {
    projects.publish(v1::event::Kind::GitChanged(v1::GitChanged {
        workspace_id: workspace_id.to_owned(),
        checkout_id: checkout_id.to_owned(),
        kinds: vec![kind.to_owned()],
    }));
}

/// Les références de l'emplacement `checkout_id` ont changé (`refs/**`, `packed-refs`, `FETCH_HEAD`) :
/// `GitChanged { refs }`, ses graphes relus si leur portée a bougé, puis relecture du statut de chacun de
/// ses espaces (avance, retard).
pub(crate) fn refs_changed(projects: &Arc<Projects>, checkout_id: &str) {
    publish_changed(projects, "", checkout_id, "refs");
    projects.scm.graphs.refs_changed(projects, checkout_id);
    let workspaces = projects.db().workspaces().unwrap_or_default();
    let ids = workspaces
        .into_iter()
        .filter(|w| w.gone_at.is_none() && w.checkout_id.as_deref() == Some(checkout_id));
    for w in ids {
        projects.scm.poke(&w.id);
    }
}

/// Neutralisation des git d'un emplacement : approuvé, aucune ; sinon `neutralize`.
pub(crate) fn background_args(c: &Classified, approved: bool) -> Neutral {
    if approved {
        Neutral::default()
    } else {
        config::neutralize(c)
    }
}

/// Lecteur d'un espace (J5b, J5c) : son relevé et la neutralisation de ses git.
pub(crate) struct Reader {
    pub path: PathBuf,
    pub checkout_id: String,
    pub classified: Classified,
    pub approved: bool,
    pub neutral: Neutral,
}

/// Lecteur de l'espace `workspace_id` (J5b), sur le modèle de `Scm::status` : `status_lock` pris avant le
/// relevé et rendu avec lui, à tenir jusqu'à la fin du dernier git (aucune lecture ne tourne avec une
/// configuration plus neuve que son relevé), à lâcher avant le décodage. File `Interactive`.
pub(crate) async fn reader(
    ctx: &OpCtx,
    workspace_id: &str,
) -> Result<(Reader, OwnedMutexGuard<()>), v1::Error> {
    let (path, checkout_id) = workspace_location(ctx, workspace_id)?;
    let held = status::status_lock(&path).await?;
    let r = read_location(&ctx.projects, path, checkout_id, Queue::Interactive).await?;
    Ok((r, held))
}

/// Dossier et checkout de l'espace `workspace_id`, git assez récent.
fn workspace_location(ctx: &OpCtx, workspace_id: &str) -> Result<(PathBuf, String), v1::Error> {
    version::require_git(ctx.projects.scm.git_version())?;
    let (path, checkout_id) = {
        let db = ctx.projects.db();
        let workspaces = db.workspaces().map_err(db_err)?;
        let w = workspaces
            .into_iter()
            .find(|w| w.id == workspace_id && w.gone_at.is_none())
            .ok_or_else(|| {
                err(
                    "unknown_workspace",
                    format!("unknown workspace {workspace_id}"),
                )
            })?;
        let checkout_id = w.checkout_id.ok_or_else(|| {
            err(
                "not_a_git_repository",
                format!("workspace {workspace_id} is a folder"),
            )
        })?;
        (PathBuf::from(w.path), checkout_id)
    };
    Ok((path, checkout_id))
}

/// `Reader` de `path`, espace du checkout `checkout_id` (sans contrôle de version : la création d'un
/// espace, en J3, s'en sert aussi). Le relevé met à jour `Checkout.git_trust`. Non approuvé avec une clé
/// que Nyris ne sait pas neutraliser : `git_config_unknown`, aucun git ne doit tourner là.
pub(crate) async fn read_location(
    projects: &Projects,
    path: PathBuf,
    checkout_id: String,
    queue: Queue,
) -> Result<Reader, v1::Error> {
    let r = located(projects, path, checkout_id, queue).await?;
    // Git sans `GIT_NO_LAZY_FETCH` : l'`uploadpack` local d'un clone partiel tournerait à la demande.
    let lazy = !projects
        .scm
        .git_version()
        .is_some_and(version::honours_no_lazy_fetch);
    let lazy = r.classified.lazy_uploadpack().filter(|_| lazy);
    if let Some(e) = r.classified.unknown().or(lazy).filter(|_| !r.approved) {
        return Err(err(
            "git_config_unknown",
            format!(
                "unapproved repository sets {}, which Nyris cannot neutralize: approve it first",
                e.key
            ),
        ));
    }
    Ok(r)
}

/// `Neutral::env` des emplacements `paths` du checkout `checkout_id` réunis (le checkout principal et un
/// worktree lié, qui a sa configuration de portée `worktree`) ; vide si tous sont approuvés. Un refus de
/// `read_location` refuse tout.
pub(crate) async fn neutral_env(
    projects: &Projects,
    paths: &[&Path],
    checkout_id: &str,
    queue: Queue,
) -> Result<Vec<(String, String)>, v1::Error> {
    let union = neutral_of(projects, paths, checkout_id, queue).await?;
    Ok(union.map(|n| n.env()).unwrap_or_default())
}

/// `Neutral` réuni de `neutral_env` ; `None` si tous sont approuvés.
pub(crate) async fn neutral_of(
    projects: &Projects,
    paths: &[&Path],
    checkout_id: &str,
    queue: Queue,
) -> Result<Option<Neutral>, v1::Error> {
    let mut union: Option<Neutral> = None;
    for path in paths {
        let r = read_location(projects, path.to_path_buf(), checkout_id.to_owned(), queue).await?;
        if !r.approved {
            let n = union.get_or_insert_with(Neutral::default);
            n.config.extend(r.neutral.config);
            n.env.extend(r.neutral.env);
            n.packs |= r.neutral.packs;
            n.no_net |= r.neutral.no_net;
        }
    }
    Ok(union)
}

/// Relevé, approbation et neutralisation de `path`, sans refus.
async fn located(
    projects: &Projects,
    path: PathBuf,
    checkout_id: String,
    queue: Queue,
) -> Result<Reader, v1::Error> {
    let classified = config::classify(&path, queue).await?;
    let hash = classified.hash();
    let (approved, main) = {
        let db = projects.db();
        let approved = trust::is_trusted(&db, &checkout_id, &checkout_id, GIT_CHECKOUT, &hash);
        let checkouts = db.checkouts().map_err(db_err)?;
        let main = checkouts
            .iter()
            .find(|c| c.id == checkout_id)
            .map(|c| c.path.clone());
        (approved, main)
    };
    // Seul le relevé du checkout principal est montré (`Checkout.git_trust`) : celui d'un worktree lié a sa
    // configuration de portée `worktree`, et deux relevés alternés republieraient l'instantané sans fin. Sauf
    // un worktree lié resté à approuver après un tirer (`Scm::pulled`), relu ici tant qu'il est montré.
    let key = path_key(&path);
    let shown = match main.is_some_and(|m| path_key(Path::new(&m)) == key) {
        true => projects.scm.remember(&checkout_id, &classified, approved),
        false => projects
            .scm
            .remember_linked(&checkout_id, key, &classified, approved, false),
    };
    if shown {
        projects.changed();
    }
    let neutral = background_args(&classified, approved);
    Ok(Reader {
        path,
        checkout_id,
        classified,
        approved,
        neutral,
    })
}

/// Espace d'un geste (commit, push, pull, annuler…) : ses crochets et sa configuration tournent.
#[derive(Debug)]
pub(crate) struct Gesture {
    pub path: PathBuf,
    pub checkout_id: String,
    pub classified: Classified,
    pub approved: bool,
    /// `background_args` : vide si approuvé.
    pub neutral: Neutral,
    /// Espace créé depuis la PR d'un fork, crochets pas réactivés ou changés depuis leur approbation
    /// (empreinte relue par `gesture_guard`, donc sous le verrou de `lock_gesture`).
    pub hooks_off: bool,
    /// Espace créé depuis la PR d'un fork : un geste qui change l'arbre (`remote::tree_moving`) coupe ses
    /// crochets même réactivés, l'arbre pouvant les changer en route ; le geste suivant relit l'empreinte.
    pub fork_review: bool,
}

impl Gesture {
    /// Neutralisation d'un git qui écrit pour ce geste : approuvé, aucune ; sinon `neutral` plus `hooks_off`.
    /// Espace de la PR d'un fork : crochets coupés même approuvé (ruling J5d T11 I4 : le code du fork n'est
    /// pas plus sûr que celui d'un dépôt inconnu).
    pub(crate) fn writes(&self) -> Neutral {
        if self.approved && !self.hooks_off {
            return Neutral::default();
        }
        let mut n = match self.approved {
            true => Neutral::default(),
            false => self.neutral.clone(),
        };
        n.config.extend(config::hooks_off(&self.classified));
        n
    }

    /// `writes`, crochets coupés aussi dans l'espace de la PR d'un fork même réactivés : geste qui change
    /// l'arbre en route (`remote::tree_moving`), ou récupération hors verrou d'écriture (aucun crochet utile).
    pub(crate) fn writes_no_fork_hooks(&self) -> Neutral {
        let mut n = self.writes();
        if self.fork_review && !self.hooks_off {
            n.config.extend(config::hooks_off(&self.classified));
        }
        n
    }
}

/// Fichiers de crochets montrés par `WorkspaceHooks`, au plus.
const HOOKS_MAX: usize = 64;

/// `WorkspaceHooks` (J5d T11 tour 1) : crochets de l'espace créé depuis la PR d'un fork (fichiers du dossier
/// que git lancerait, `core.hooksPath` compris, et commandes `hook.<n>.command`) et leur empreinte, contenus
/// compris ; `enable` avec cette empreinte : réactivés pour cet espace tant qu'ils la gardent. Crochets
/// changés depuis : `hooks_changed` ; plus de `HOOKS_MAX` : `hooks_too_many` (rien d'approuvé sans avoir été
/// montré). Emplacement non approuvé : `git_trust_required` (rien ne tournerait). Sous le verrou
/// d'écriture de l'espace, tenu par la barrière d'écriture.
pub(crate) async fn workspace_hooks(
    ctx: &OpCtx,
    req: v1::WorkspaceHooks,
) -> Result<v1::WorkspaceHooksInfo, v1::Error> {
    use crate::projects::create::{ReviewMark, review_mark, with_review_mark};
    let fork = |row: &crate::db::WorkspaceRow| review_mark(&row.extra_json).filter(|m| m.fork);
    let row = ctx.projects.db().workspace(&req.workspace_id);
    let row = row.map_err(db_err)?.filter(|r| r.gone_at.is_none());
    if row.as_ref().and_then(fork).is_none() {
        return Err(err(
            "invalid_argument",
            "hooks are only switched on a fork review workspace",
        ));
    }
    let first = gesture_guard(ctx, &req.workspace_id).await?;
    let (g, _lock) = lock_gesture(ctx, &req.workspace_id, &first, None).await?;
    let (files, hash) = hook_files(&g.path, &g.classified).await?;
    if files.len() > HOOKS_MAX {
        return Err(err(
            "hooks_too_many",
            format!("{} hooks: review them in the repository", files.len()),
        ));
    }
    if !req.enable {
        return Ok(v1::WorkspaceHooksInfo { files, hash });
    }
    if req.hash != hash {
        return Err(err("hooks_changed", "hooks changed since they were shown"));
    }
    let saved = ctx.projects.db().in_transaction(|db| {
        let Some(mut row) = db.workspace(&req.workspace_id)? else {
            return Ok(());
        };
        let mark = ReviewMark {
            fork: true,
            hooks: Some(hash.clone()),
        };
        row.extra_json = with_review_mark(&row.extra_json, &mark);
        db.workspace_upsert(&row)
    });
    saved.map_err(db_err)?;
    ctx.projects.changed();
    Ok(v1::WorkspaceHooksInfo { files, hash })
}

/// Plafond de fichiers lus dans le dossier des crochets (au-delà, l'empreinte ne peut correspondre).
const HOOKS_WALK_MAX: usize = 4096;

/// Crochets que git lancerait dans l'espace `path` : fichiers du dossier `--git-path hooks` (qui suit
/// `core.hooksPath`), sous-dossiers et non suivis compris, hors `*.sample`, relatifs à l'espace s'ils y sont,
/// puis `hook.<n>.command = <v>` du relevé `classified` ; et l'empreinte de l'arbre de HEAD, de toute la
/// liste et des contenus. Un crochet délègue souvent à des scripts suivis (husky) : l'arbre de HEAD les
/// couvre sans suivre la chaîne ; tout commit retire donc l'approbation. L'appelant refuse d'en approuver
/// plus qu'il n'en montre.
async fn hook_files(
    path: &Path,
    classified: &Classified,
) -> Result<(Vec<String>, String), v1::Error> {
    let args = ["rev-parse", "--git-path", "hooks"];
    let dir = git::git(path, &args, &[], git::Mode::Read).await?;
    let dir = path.join(dir.trim_end_matches(['\r', '\n']));
    // Sans commit (dépôt vide) : arbre vide.
    let tree = git::git(
        path,
        &["rev-parse", "-q", "--verify", "HEAD^{tree}"],
        &[],
        git::Mode::Read,
    )
    .await
    .unwrap_or_default();
    let root = path.to_owned();
    let listed = tokio::task::spawn_blocking(move || {
        let mut found: Vec<(String, String)> = Vec::new();
        let mut dirs = vec![dir];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                if found.len() > HOOKS_WALK_MAX {
                    break;
                }
                let p = e.path();
                // Lien vers un dossier : pas suivi (boucle), compté comme un fichier illisible.
                let kind = e.file_type().ok();
                if kind.is_some_and(|k| k.is_dir()) {
                    dirs.push(p);
                    continue;
                }
                if p.extension().is_some_and(|x| x == "sample") {
                    continue;
                }
                let shown = p.strip_prefix(&root).unwrap_or(&p).display().to_string();
                let content = std::fs::read(&p).unwrap_or_default();
                found.push((shown, trust::hash(&String::from_utf8_lossy(&content))));
            }
        }
        found.sort();
        found
    });
    let mut listed = listed
        .await
        .map_err(|e| err("io", format!("hooks listing interrupted: {e}")))?;
    for e in classified.keys.iter().chain(&classified.global) {
        if e.key.starts_with("hook.") && e.key.ends_with(".command") {
            listed.push((format!("{} = {}", e.key, e.value), String::new()));
        }
    }
    let text: Vec<String> = listed.iter().map(|(f, h)| format!("{f}\0{h}")).collect();
    let hash = trust::hash(&format!("{}\n{}", tree.trim(), text.join("\n")));
    let files = listed.into_iter().map(|(f, _)| f).collect();
    Ok((files, hash))
}

/// (crochets coupés, espace de la PR d'un fork) de l'espace `workspace_id` dans `path` : coupés s'il vient
/// de la PR d'un fork et que ses crochets n'ont pas l'empreinte approuvée (`WorkspaceHooks`), relue ici.
/// Base ou crochets illisibles : coupés.
async fn review_hooks(
    ctx: &OpCtx,
    workspace_id: &str,
    path: &Path,
    classified: &Classified,
) -> (bool, bool) {
    let row = ctx.projects.db().workspace(workspace_id);
    let mark = match row {
        Ok(Some(w)) => crate::projects::create::review_mark(&w.extra_json).filter(|m| m.fork),
        Ok(None) => None,
        Err(e) => {
            tracing::error!(workspace_id, error = %e, "base : marque de l'espace illisible");
            return (true, true);
        }
    };
    let Some(approved) = mark.map(|m| m.hooks) else {
        return (false, false);
    };
    let Some(approved) = approved else {
        return (true, true);
    };
    let same = hook_files(path, classified)
        .await
        .ok()
        .is_some_and(|(files, hash)| files.len() <= HOOKS_MAX && hash == approved);
    if !same {
        // Changés depuis l'approbation : l'espace redevient « hooks git coupés », à réactiver.
        let saved = ctx.projects.db().in_transaction(|db| {
            let Some(mut row) = db.workspace(workspace_id)? else {
                return Ok(());
            };
            let mark = crate::projects::create::ReviewMark {
                fork: true,
                hooks: None,
            };
            row.extra_json = crate::projects::create::with_review_mark(&row.extra_json, &mark);
            db.workspace_upsert(&row)
        });
        match saved {
            Ok(()) => ctx.projects.changed(),
            Err(e) => tracing::error!(workspace_id, error = %e, "base : crochets non recoupés"),
        }
    }
    (!same, true)
}

/// Relevé de l'espace (`located`), puis `git_trust_required` si l'emplacement lance des commandes sans être approuvé.
pub(crate) async fn gesture_guard(ctx: &OpCtx, workspace_id: &str) -> Result<Gesture, v1::Error> {
    let (path, checkout_id) = workspace_location(ctx, workspace_id)?;
    // Une clé inconnue est dans `keys` : le geste demande l'approbation, qui la couvre.
    let r = located(&ctx.projects, path, checkout_id, Queue::Interactive).await?;
    if !r.classified.is_empty() && !r.approved {
        return Err(err(
            "git_trust_required",
            "this repository runs commands: approve it first",
        ));
    }
    let (hooks_off, fork_review) = review_hooks(ctx, workspace_id, &r.path, &r.classified).await;
    Ok(Gesture {
        path: r.path,
        checkout_id: r.checkout_id,
        classified: r.classified,
        approved: r.approved,
        neutral: r.neutral,
        hooks_off,
        fork_review,
    })
}

/// `write_lock` de `first.path` (relevé d'avant, refus précoce), puis `gesture_guard` refait sous lui :
/// le relevé a pu changer pendant l'attente, seul celui-là sert. L'attente est lâchée dès que l'arrêt
/// commence (`WriteGate::closing`, `db`) ou que l'opération `op` est annulée (`cancelled`) : un git
/// abandonné qui garde le verrou ne retient jamais l'arrêt.
pub(crate) async fn lock_gesture(
    ctx: &OpCtx,
    workspace_id: &str,
    first: &Gesture,
    op: Option<&OpHandle>,
) -> Result<(Gesture, OwnedMutexGuard<()>), v1::Error> {
    let lock = wait_write_lock(ctx, &first.path, op).await?;
    let g = gesture_guard(ctx, workspace_id).await?;
    if path_key(&g.path) != path_key(&first.path) {
        return Err(err("conflict", format!("workspace {workspace_id} moved")));
    }
    Ok((g, lock))
}

/// `write_lock` de l'espace `path`, attente lâchée dès que l'arrêt commence (`WriteGate::closing`, `db`) ou
/// que l'opération `op` est annulée (`cancelled`).
pub(crate) async fn wait_write_lock(
    ctx: &OpCtx,
    path: &Path,
    op: Option<&OpHandle>,
) -> Result<OwnedMutexGuard<()>, v1::Error> {
    let wait = async {
        tokio::select! {
            biased;
            () = ctx.writes.closing() => Err(err("db", "daemon shutting down")),
            lock = git::write_lock(path) => Ok(lock),
        }
    };
    match op {
        Some(op) => op.or_cancelled(wait).await?,
        None => wait.await,
    }
}

/// Emplacement créé par Nyris (clone, `git init`) : approuvé dès sa création, relevé `c` pris avant. Sous
/// la barrière d'écriture. Base illisible : journalisé, l'emplacement reste à approuver.
pub(crate) fn approve_created(projects: &Projects, checkout_id: &str, c: &Classified) {
    let saved =
        projects
            .db()
            .trust_add(checkout_id, checkout_id, GIT_CHECKOUT, &c.hash(), now_ms());
    match saved {
        Ok(()) => {
            projects.scm.remember(checkout_id, c, true);
        }
        Err(e) => tracing::error!(checkout_id, error = %e, "created location not approved"),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;
    use crate::projects::create::tests::project;
    use crate::projects::git::set_env;
    use crate::projects::test_git::{isolated_env, repo, sh_git};
    use crate::scm::admission::Queue;
    use crate::scm::exec::{GitCmd, Kind};

    /// Dépôt `src`, son clone `clone` (emplacement `c` du projet `p`), git isolé.
    struct Bench {
        dir: tempfile::TempDir,
        src: PathBuf,
        clone: PathBuf,
        projects: Arc<Projects>,
    }

    fn bench() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let src = repo(dir.path());
        let mut env = isolated_env(dir.path());
        // Aucun mandataire de la machine entre git et le serveur du test.
        for var in ["no_proxy", "NO_PROXY"] {
            env.push((var.into(), "127.0.0.1".into()));
        }
        set_env(env);
        sh_git(dir.path(), &["clone", "-q", src.to_str().unwrap(), "clone"]);
        let clone = dir.path().join("clone");
        let projects = project(dir.path(), "git", &clone);
        Bench {
            dir,
            src,
            clone,
            projects,
        }
    }

    impl Bench {
        fn marker(&self, name: &str) -> PathBuf {
            self.dir.path().join(name)
        }

        /// `touch '<marqueur>'`.
        fn touch(&self, name: &str) -> String {
            format!("touch '{}'", self.marker(name).display())
        }

        /// Script exécutable `path` qui touche `name` (et réussit : un crochet `reference-transaction` en
        /// échec annulerait la mise à jour des références).
        fn script(&self, path: &Path, name: &str) {
            use std::os::unix::fs::PermissionsExt;
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, format!("#!/bin/sh\n{}\n", self.touch(name))).unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        fn config(&self, key: &str, value: &str) {
            sh_git(&self.clone, &["config", key, value]);
        }

        /// `git <args>` réseau dans `at` (`c`), par le chemin de J5 : relevé, approbation, neutralisation.
        /// Un commit de plus de chaque côté d'abord : fetch et push ont de quoi faire. Vrai si `name` a
        /// été touché.
        async fn ran(&self, at: &Path, approve: bool, args: &[&str], name: &str) -> bool {
            sh_git(&self.src, &["commit", "-q", "--allow-empty", "-m", "amont"]);
            sh_git(
                at,
                &["commit", "-q", "--allow-empty", "--no-verify", "-m", "ici"],
            );
            for m in ["L", "G", name] {
                let _ = std::fs::remove_file(self.marker(m));
            }
            let hash = config::classify(at, Queue::Status).await.unwrap().hash();
            {
                let db = self.projects.db();
                if approve {
                    db.trust_add("c", "c", GIT_CHECKOUT, &hash, 1).unwrap();
                } else {
                    db.conn().execute("DELETE FROM hook_trust", []).unwrap();
                }
            }
            let r = read_location(&self.projects, at.to_path_buf(), "c".into(), Queue::Status)
                .await
                .unwrap();
            assert_eq!(r.approved, approve);
            assert!(!r.classified.is_empty());
            let mut cmd = GitCmd::new(at, Queue::Interactive, Kind::Net, args);
            r.neutral.apply(&mut cmd);
            let _ = cmd.run(None, |_| {}).await;
            self.marker(name).exists()
        }

        /// Non approuvé : `name` jamais touché ; approuvé : touché (la clé tourne bien pour `args`).
        async fn neutralized(&self, args: &[&str], name: &str) {
            self.neutralized_in(&self.clone, args, name).await;
        }

        async fn neutralized_in(&self, at: &Path, args: &[&str], name: &str) {
            assert!(
                !self.ran(at, false, args, name).await,
                "{name} lancé, non approuvé"
            );
            assert!(
                self.ran(at, true, args, name).await,
                "{name} pas lancé, approuvé"
            );
        }
    }

    /// `Checkout.git_trust` montre le relevé du checkout principal, jamais celui d'un worktree lié (r3) : sa
    /// configuration de portée `worktree` diffère, et deux relevés alternés republieraient l'instantané.
    #[tokio::test]
    async fn trust_of_shows_the_main_checkout_only() {
        let b = bench();
        let wt = b.dir.path().join("lie");
        sh_git(&b.clone, &["worktree", "add", "-q", wt.to_str().unwrap()]);
        b.config("extensions.worktreeConfig", "true");
        sh_git(
            &wt,
            &["config", "--worktree", "core.fsmonitor", &b.touch("F")],
        );
        read_location(&b.projects, b.clone.clone(), "c".into(), Queue::Status)
            .await
            .unwrap();
        let main = b.projects.scm.trust_of("c").unwrap();
        let linked = read_location(&b.projects, wt.clone(), "c".into(), Queue::Status)
            .await
            .unwrap();
        assert!(!linked.classified.keys.is_empty());
        assert_eq!(b.projects.scm.trust_of("c").unwrap(), main);
    }

    /// Un `GIT_SSH_COMMAND` hérité du démon vient de l'environnement de l'utilisateur, pas du dépôt : approuvé,
    /// il sert ; non approuvé à `core.sshCommand` local, le `GIT_SSH_COMMAND` neutre le remplace (ni l'un ni
    /// l'autre ne choisit le programme ssh d'un dépôt non approuvé).
    #[tokio::test]
    async fn inherited_ssh_command_replaced_unapproved() {
        let b = bench();
        let mut env = crate::projects::test_git::isolated_env(b.dir.path());
        env.push(("no_proxy".into(), "127.0.0.1".into()));
        env.push(("GIT_SSH_COMMAND".into(), format!("{}; false", b.touch("M"))));
        set_env(env);
        b.config("core.sshCommand", &format!("{}; false", b.touch("L")));
        let args = ["ls-remote", "ssh://127.0.0.1:1/x"];
        assert!(
            !b.ran(&b.clone, false, &args, "M").await,
            "hérité lancé, non approuvé"
        );
        assert!(!b.marker("L").exists(), "local lancé, non approuvé");
        assert!(
            b.ran(&b.clone, true, &args, "M").await,
            "hérité pas lancé, approuvé"
        );
    }

    /// Serveur http qui répond 401 à tout (git demande alors ses aides d'identifiants), jusqu'à sa
    /// destruction ou 30 s.
    struct Unauthorized {
        port: u16,
        stop: Arc<AtomicBool>,
    }

    impl Unauthorized {
        fn start() -> Unauthorized {
            use std::io::{Read, Write};
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let port = listener.local_addr().unwrap().port();
            let stop = Arc::new(AtomicBool::new(false));
            let stopped = stop.clone();
            std::thread::spawn(move || {
                let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
                while !stopped.load(Ordering::SeqCst) && std::time::Instant::now() < end {
                    let Ok((mut s, _)) = listener.accept() else {
                        std::thread::sleep(std::time::Duration::from_millis(20));
                        continue;
                    };
                    let _ = s.set_nonblocking(false);
                    let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                    let _ = s.read(&mut [0; 4096]);
                    let _ = s.write_all(
                        b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"x\"\r\n\
                          Content-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                }
            });
            Unauthorized { port, stop }
        }
    }

    impl Drop for Unauthorized {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
        }
    }

    #[tokio::test]
    async fn local_credential_helpers_never_run_unapproved() {
        let b = bench();
        let server = Unauthorized::start();
        let url = format!("http://127.0.0.1:{}/x", server.port);
        // Aide globale : gardée dans les deux cas.
        sh_git(
            b.dir.path(),
            &[
                "config",
                "--global",
                "credential.helper",
                &format!("!{}", b.touch("G")),
            ],
        );
        b.config("credential.helper", &format!("!{}", b.touch("L")));
        b.config(
            &format!("credential.{url}.helper"),
            &format!("!{}", b.touch("U")),
        );
        let push = ["push", url.as_str(), "HEAD:refs/heads/pousse"];
        for name in ["L", "U"] {
            b.neutralized(&["ls-remote", &url], name).await;
            b.neutralized(&["fetch", &url], name).await;
            b.neutralized(&push, name).await;
        }
        assert!(!b.ran(&b.clone, false, &["ls-remote", &url], "L").await);
        assert!(b.marker("G").exists(), "aide globale perdue");
    }

    /// Une récupération en file `Background` sur un emplacement non approuvé, neutralisée : l'aide
    /// d'identifiants globale témoin est appelée, la locale jamais. (La cadence elle-même ne récupère que les
    /// emplacements approuvés, `watch::fetch` ; un geste, lui, passe par cette neutralisation.)
    /// La relecture de fond attend le `write_lock` avant de relever l'emplacement : un geste en cours (un
    /// tirer) finit et relève d'abord. Un dossier hors git : l'ancien ordre échouait aussitôt, sans attendre.
    #[tokio::test]
    async fn background_reread_waits_for_the_lock_first() {
        let b = bench();
        let plain = b.dir.path().join("hors-git");
        std::fs::create_dir_all(&plain).unwrap();
        let lock = crate::projects::git::write_lock(&plain).await;
        let read = watch::reread(b.projects.clone(), "w".into(), plain, "c".into());
        let task = tokio::spawn(read);
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        assert!(
            !task.is_finished(),
            "emplacement relevé sous le verrou d'un geste"
        );
        drop(lock);
        let wait = std::time::Duration::from_secs(15);
        tokio::time::timeout(wait, task).await.unwrap().unwrap();
    }

    /// Un geste qui change la configuration pendant qu'une relecture attend son tour : `git status` tourne
    /// sous le relevé pris dans la même section que lui. Ici le geste suivant pose `core.fsmonitor` après
    /// le relevé (emplacement approuvé, vide) : il attend la fin du statut, son script ne tourne pas.
    #[tokio::test]
    async fn status_runs_under_its_own_classification() {
        let b = bench();
        let c = config::classify(&b.clone, Queue::Status).await.unwrap();
        let saved = b
            .projects
            .db()
            .trust_add("c", "c", GIT_CHECKOUT, &c.hash(), 1);
        saved.unwrap();
        let monitor = b.dir.path().join("fsmonitor");
        b.script(&monitor, "F");
        let first = crate::projects::git::write_lock(&b.clone).await;
        let read = watch::reread(b.projects.clone(), "w".into(), b.clone.clone(), "c".into());
        let read = tokio::spawn(read);
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let (clone, value) = (b.clone.clone(), monitor.to_str().unwrap().to_owned());
        let gesture = tokio::spawn(async move {
            let _lock = crate::projects::git::write_lock(&clone).await;
            // Le relevé d'une relecture qui ne tiendrait pas le verrou se ferait pendant cette pause.
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            sh_git(&clone, &["config", "core.fsmonitor", &value]);
        });
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        drop(first);
        let wait = std::time::Duration::from_secs(15);
        tokio::time::timeout(wait, read).await.unwrap().unwrap();
        tokio::time::timeout(wait, gesture).await.unwrap().unwrap();
        assert!(
            !b.marker("F").exists(),
            "fsmonitor posé après le relevé lancé"
        );
    }

    /// A4 : emplacement approuvé dont une inclusion est dans l'arbre (un tirer y serait refusé) : pas de
    /// récupération de fond ; la même inclusion hors de l'arbre : récupéré.
    #[tokio::test]
    async fn in_tree_include_skips_background_fetch() {
        use std::os::unix::fs::PermissionsExt;
        for inside in [true, false] {
            let b = bench();
            let up = b.dir.path().join("up");
            let body = format!(
                "#!/bin/sh\ntouch '{}'\nexec git upload-pack \"$@\"\n",
                b.marker("U").display()
            );
            std::fs::write(&up, body).unwrap();
            std::fs::set_permissions(&up, std::fs::Permissions::from_mode(0o755)).unwrap();
            b.config("remote.origin.uploadpack", up.to_str().unwrap());
            let cfg = match inside {
                true => b.clone.join("x.cfg"),
                false => b.dir.path().join("x.cfg"),
            };
            std::fs::write(&cfg, "[core]\n\tabbrev = 12\n").unwrap();
            b.config("include.path", cfg.to_str().unwrap());
            let c = config::classify(&b.clone, Queue::Status).await.unwrap();
            let saved = b
                .projects
                .db()
                .trust_add("c", "c", GIT_CHECKOUT, &c.hash(), 1);
            saved.unwrap();
            super::watch::fetch(b.projects.clone(), "c".into(), b.clone.clone()).await;
            assert_eq!(b.marker("U").exists(), !inside, "dans l'arbre : {inside}");
        }
    }

    /// Récupération de fond lente (`uploadpack` qui dort, emplacement approuvé) : le verrou de l'arbre est
    /// libre pendant le réseau, un geste le prend aussitôt.
    #[tokio::test]
    async fn slow_background_fetch_never_holds_the_lock() {
        use std::os::unix::fs::PermissionsExt;
        let b = bench();
        let slow = b.dir.path().join("lent");
        let started = b.marker("S");
        let body = format!(
            "#!/bin/sh\ntouch '{}'\nsleep 3\nexec git upload-pack \"$@\"\n",
            started.display()
        );
        std::fs::write(&slow, body).unwrap();
        std::fs::set_permissions(&slow, std::fs::Permissions::from_mode(0o755)).unwrap();
        b.config("remote.origin.uploadpack", slow.to_str().unwrap());
        let c = config::classify(&b.clone, Queue::Status).await.unwrap();
        let saved = b
            .projects
            .db()
            .trust_add("c", "c", GIT_CHECKOUT, &c.hash(), 1);
        saved.unwrap();
        let fetch = super::watch::fetch(b.projects.clone(), "c".into(), b.clone.clone());
        let fetch = tokio::spawn(fetch);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !started.exists() {
            assert!(
                std::time::Instant::now() < deadline,
                "récupération jamais lancée"
            );
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let quick = std::time::Duration::from_millis(500);
        let lock = tokio::time::timeout(quick, crate::projects::git::write_lock(&b.clone)).await;
        assert!(lock.is_ok(), "geste retenu par la récupération de fond");
        assert!(
            !fetch.is_finished(),
            "récupération déjà finie : rien de prouvé"
        );
        drop(lock);
        let wait = std::time::Duration::from_secs(15);
        tokio::time::timeout(wait, fetch).await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn background_https_fetch_keeps_global_helper() {
        let b = bench();
        let server = Unauthorized::start();
        let url = format!("http://127.0.0.1:{}/x", server.port);
        let global = format!("!{}", b.touch("G"));
        sh_git(
            b.dir.path(),
            &["config", "--global", "credential.helper", &global],
        );
        b.config("credential.helper", &format!("!{}", b.touch("L")));
        let r = read_location(&b.projects, b.clone.clone(), "c".into(), Queue::Status)
            .await
            .unwrap();
        assert!(!r.approved);
        let mut cmd = GitCmd::new(&b.clone, Queue::Background, Kind::Net, &["fetch", &url]);
        r.neutral.apply(&mut cmd);
        let _ = cmd.run(None, |_| {}).await;
        assert!(b.marker("G").exists(), "aide globale jamais appelée");
        assert!(!b.marker("L").exists(), "aide locale lancée");
    }

    #[tokio::test]
    async fn local_hooks_never_run_unapproved() {
        let b = bench();
        let hooks = b.clone.join(".git").join("hooks");
        b.script(&hooks.join("reference-transaction"), "RT");
        b.script(&hooks.join("pre-push"), "PP");
        b.neutralized(&["fetch", "origin"], "RT").await;
        b.neutralized(&["push", "origin", "HEAD:refs/heads/pousse"], "PP")
            .await;
        std::fs::remove_dir_all(&hooks).unwrap();
        b.script(
            &b.dir.path().join("crochets").join("reference-transaction"),
            "HP",
        );
        b.config(
            "core.hooksPath",
            b.dir.path().join("crochets").to_str().unwrap(),
        );
        b.neutralized(&["fetch", "origin"], "HP").await;
    }

    #[tokio::test]
    async fn local_pack_programs_never_run_unapproved() {
        let b = bench();
        b.config(
            "remote.origin.uploadpack",
            &format!("{}; git-upload-pack", b.touch("UP")),
        );
        b.config(
            "remote.origin.receivepack",
            &format!("{}; git-receive-pack", b.touch("RP")),
        );
        b.neutralized(&["fetch", "origin"], "UP").await;
        b.neutralized(&["ls-remote", "origin"], "UP").await;
        b.neutralized(&["push", "origin", "HEAD:refs/heads/pousse"], "RP")
            .await;
    }

    #[tokio::test]
    async fn local_git_proxy_never_runs_unapproved() {
        let b = bench();
        let proxy = b.dir.path().join("proxy");
        b.script(&proxy, "PX");
        b.config("core.gitProxy", proxy.to_str().unwrap());
        b.neutralized(&["fetch", "git://127.0.0.1:1/x"], "PX").await;
        let push = ["push", "git://127.0.0.1:1/x", "HEAD:refs/heads/pousse"];
        b.neutralized(&push, "PX").await;
    }

    #[tokio::test]
    async fn local_fsmonitor_never_runs_unapproved() {
        let b = bench();
        let monitor = b.dir.path().join("fsmonitor");
        b.script(&monitor, "FS");
        b.config("core.fsmonitor", monitor.to_str().unwrap());
        b.neutralized(&["fetch", "origin"], "FS").await;
    }

    /// `uploadpack` local d'un sous-module, atteint par la récupération récursive du parent : jamais
    /// `--upload-pack`, seuls les sous-modules non parcourus l'arrêtent.
    #[tokio::test]
    async fn submodule_pack_program_never_runs_unapproved() {
        let b = bench();
        let src = b.src.to_str().unwrap();
        let add = [
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            src,
            "sub",
        ];
        sh_git(&b.clone, &add);
        sh_git(&b.clone, &["commit", "-q", "--no-verify", "-m", "sub"]);
        b.config("fetch.recurseSubmodules", "yes");
        let sub = b.clone.join("sub");
        let upload = format!("{}; git-upload-pack", b.touch("SUP"));
        sh_git(&sub, &["config", "remote.origin.uploadpack", &upload]);
        b.neutralized(&["fetch", "origin"], "SUP").await;
    }

    /// Récupération périodique d'un emplacement approuvé dont l'amont avance un sous-module peuplé : le
    /// sous-module n'est pas récupéré (la garantie : un sous-module hors de `modules/` n'est pas relevé).
    /// Ses crochets ne tournent pas ; ceux-là, relevés sous `modules/`, `hooks_off` les coupe déjà.
    #[tokio::test]
    async fn background_fetch_never_enters_submodules() {
        let b = bench();
        let root = b.dir.path();
        sh_git(
            root,
            &["config", "--global", "protocol.file.allow", "always"],
        );
        sh_git(root, &["init", "-q", "-b", "main", "subsrc"]);
        let subsrc = root.join("subsrc");
        sh_git(&subsrc, &["commit", "-q", "--allow-empty", "-m", "a"]);
        let add = ["submodule", "add", "-q", subsrc.to_str().unwrap(), "sub"];
        sh_git(&b.src, &add);
        sh_git(&b.src, &["commit", "-q", "-m", "sub"]);
        sh_git(&b.clone, &["pull", "-q", "--no-rebase"]);
        sh_git(&b.clone, &["submodule", "update", "-q", "--init"]);
        let sub = b.clone.join("sub");
        sh_git(&sub, &["config", "hook.s.command", &b.touch("SCH")]);
        sh_git(&sub, &["config", "hook.s.event", "reference-transaction"]);
        let hooks = b.clone.join(".git/modules/sub/hooks");
        b.script(&hooks.join("reference-transaction"), "SRT");
        // L'amont avance le lien du sous-module.
        let bump = |m: &str| {
            sh_git(&subsrc, &["commit", "-q", "--allow-empty", "-m", m]);
            sh_git(&b.src.join("sub"), &["pull", "-q"]);
            sh_git(&b.src, &["commit", "-q", "-am", m]);
        };
        // Témoin : un fetch ordinaire entre dans le sous-module et lance ses deux crochets.
        bump("b");
        sh_git(&b.clone, &["fetch", "-q"]);
        assert!(
            b.marker("SCH").exists() && b.marker("SRT").exists(),
            "témoins muets"
        );
        std::fs::remove_file(b.marker("SCH")).unwrap();
        std::fs::remove_file(b.marker("SRT")).unwrap();
        bump("c");
        let hash = config::classify(&b.clone, Queue::Status)
            .await
            .unwrap()
            .hash();
        let saved = b.projects.db().trust_add("c", "c", GIT_CHECKOUT, &hash, 1);
        saved.unwrap();
        super::watch::fetch(b.projects.clone(), "c".into(), b.clone.clone()).await;
        let head = |at: &Path, rev: &str| {
            let out = std::process::Command::new("git")
                .args(["rev-parse", rev])
                .current_dir(at)
                .output()
                .unwrap();
            String::from_utf8(out.stdout).unwrap()
        };
        assert_eq!(head(&b.clone, "origin/main"), head(&b.src, "HEAD"));
        assert!(
            !b.marker("SCH").exists(),
            "crochet par configuration du sous-module"
        );
        assert!(!b.marker("SRT").exists(), "crochet du sous-module");
        assert_ne!(head(&sub, "origin/main"), head(&subsrc, "HEAD"));
    }

    /// Clés de transport locales (`http.sslVerify=false` et un mandataire : un tiers lirait le jeton de l'aide
    /// d'identifiants globale) : relevées, dans l'empreinte ; non approuvé, tout git réseau est refusé
    /// (`git_trust_required`) et la récupération périodique ne tourne pas. Approuvé : le fetch passe.
    #[tokio::test]
    async fn transport_keys_refuse_network_unapproved() {
        let b = bench();
        b.config("http.sslVerify", "false");
        b.config("http.proxy", "http://127.0.0.1:1");
        b.config("http.https://exemple.invalid/.extraHeader", "X-A: b");
        b.config("url.https://exemple.invalid/.insteadOf", "ailleurs:");
        b.config("http.curloptResolve", "exemple.invalid:443:127.0.0.1");
        // Toute clé `http.*`, `remote.*.proxy*` ou `url.*` : la règle ferme par défaut.
        b.config("http.proxySSLCAInfo", "/ailleurs/ca.pem");
        b.config("http.postBuffer", "524288000");
        b.config("remote.origin.proxyAuthMethod", "basic");
        sh_git(&b.src, &["commit", "-q", "--allow-empty", "-m", "amont"]);
        let c = config::classify(&b.clone, Queue::Status).await.unwrap();
        for key in [
            "http.sslverify",
            "http.proxy",
            "http.https://exemple.invalid/.extraheader",
            "url.https://exemple.invalid/.insteadof",
            "http.curloptresolve",
            "http.proxysslcainfo",
            "http.postbuffer",
            "remote.origin.proxyauthmethod",
        ] {
            assert!(c.keys.iter().any(|e| e.key == key), "{key} : {:?}", c.keys);
        }
        let r = read_location(&b.projects, b.clone.clone(), "c".into(), Queue::Status)
            .await
            .unwrap();
        assert!(!r.approved);
        let mut cmd = GitCmd::new(
            &b.clone,
            Queue::Interactive,
            Kind::Net,
            &["fetch", "origin"],
        );
        r.neutral.apply(&mut cmd);
        let e = cmd.run(None, |_| {}).await.unwrap_err();
        assert_eq!(e.code, "git_trust_required", "{}", e.message);
        let fetch_head = b.clone.join(".git/FETCH_HEAD");
        let _ = std::fs::remove_file(&fetch_head);
        super::watch::fetch(b.projects.clone(), "c".into(), b.clone.clone()).await;
        assert!(
            !fetch_head.exists(),
            "récupération périodique non approuvée"
        );
        let saved = b
            .projects
            .db()
            .trust_add("c", "c", GIT_CHECKOUT, &c.hash(), 1);
        saved.unwrap();
        let r = read_location(&b.projects, b.clone.clone(), "c".into(), Queue::Status)
            .await
            .unwrap();
        assert!(r.approved);
        let mut cmd = GitCmd::new(
            &b.clone,
            Queue::Interactive,
            Kind::Net,
            &["fetch", "origin"],
        );
        r.neutral.apply(&mut cmd);
        cmd.run(None, |_| {}).await.unwrap();
    }

    /// Clé de transport locale, git qui ignore `GIT_NO_LAZY_FETCH` (simulé : la variable retirée) : un statut
    /// d'un clone partiel non approuvé ne récupère rien à la demande par le mandataire du dépôt
    /// (`GIT_ALLOW_PROTOCOL` vide). Approuvé, il s'y connecte : le montage est bon.
    #[tokio::test]
    async fn no_net_blocks_lazy_fetch() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let b = bench();
        let root = b.dir.path();
        sh_git(&b.src, &["config", "uploadpack.allowFilter", "true"]);
        // Un arbre non vide : l'arbre vide est connu de git sans rien récupérer.
        std::fs::write(b.src.join("f"), "x\n").unwrap();
        sh_git(&b.src, &["add", "f"]);
        sh_git(&b.src, &["commit", "-q", "--no-verify", "-m", "f"]);
        let url = format!("file://{}", b.src.display());
        let clone = [
            "clone",
            "-q",
            "--no-checkout",
            "--filter=tree:0",
            &url,
            "partiel",
        ];
        sh_git(root, &clone);
        let partial = root.join("partiel");
        let remote = "http://exemple.invalid/x.git";
        sh_git(&partial, &["config", "remote.origin.url", remote]);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy = format!("http://{}", listener.local_addr().unwrap());
        sh_git(&partial, &["config", "http.proxy", &proxy]);
        let seen = Arc::new(AtomicUsize::new(0));
        let count = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                count.fetch_add(1, Ordering::SeqCst);
                drop(stream);
            }
        });
        let c = config::classify(&partial, Queue::Status).await.unwrap();
        let mut neutral = config::neutralize(&c);
        neutral.env.retain(|(k, _)| k != "GIT_NO_LAZY_FETCH");
        let held = status::status_lock(&partial).await.unwrap();
        let _ = status::read_status(&partial, false, &neutral, None, &held).await;
        assert_eq!(seen.load(Ordering::SeqCst), 0, "récupération à la demande");
        let _ = status::read_status(&partial, false, &Neutral::default(), None, &held).await;
        assert!(seen.load(Ordering::SeqCst) > 0, "approuvé : rien récupéré");
    }

    /// Les relectures d'arrière-plan tiennent la file `Status` : le relevé d'un `GitStatusGet` ne l'attend pas.
    #[tokio::test]
    async fn status_gesture_never_waits_on_status_queue() {
        let b = bench();
        let ctx = crate::projects::create::tests::ctx(&b.projects, b.dir.path());
        let row = crate::db::WorkspaceRow {
            id: "w".into(),
            checkout_id: Some("c".into()),
            path: b.clone.display().to_string(),
            kind: "main".into(),
            instance_id: "w".into(),
            origin: "nyris".into(),
            ..Default::default()
        };
        b.projects.db().workspace_upsert(&row).unwrap();
        let herd = [
            admission().admit(Queue::Status, false).await.unwrap(),
            admission().admit(Queue::Status, false).await.unwrap(),
        ];
        let read = b.projects.scm.status(&ctx, "w");
        let read = tokio::time::timeout(std::time::Duration::from_secs(5), read).await;
        drop(herd);
        read.expect("geste derrière les relectures").unwrap();
    }

    /// `fetch.all=true` local : un `git fetch` sans distant les parcourt tous, et `--upload-pack` n'atteint pas
    /// leurs sous-processus (vérifié). Non approuvé, `fetch.all=false` : l'`uploadpack` de l'autre distant
    /// ne tourne pas.
    #[tokio::test]
    async fn fetch_all_never_reaches_other_remotes_unapproved() {
        let b = bench();
        b.config("fetch.all", "true");
        sh_git(
            &b.clone,
            &["remote", "add", "deux", b.src.to_str().unwrap()],
        );
        let upload = format!("{}; git-upload-pack", b.touch("UPA"));
        b.config("remote.deux.uploadpack", &upload);
        b.neutralized(&["fetch"], "UPA").await;
    }

    /// Cible d'inclusion inactive que git ne sait pas lister (valeur non UTF-8) : refus
    /// (`git_hooks_unreadable`), jamais sautée. Une cible absente reste hachée `absent`.
    #[tokio::test]
    async fn unreadable_include_target_refuses() {
        let b = bench();
        let target = b.clone.join(".git").join("t.cfg");
        std::fs::write(&target, b"[x]\n\ty = \xff\xfe\n").unwrap();
        b.config("includeIf.onbranch:autre.path", "t.cfg");
        let e = config::classify(&b.clone, Queue::Status).await.unwrap_err();
        assert_eq!(e.code, "git_hooks_unreadable", "{}", e.message);
        std::fs::remove_file(&target).unwrap();
        config::classify(&b.clone, Queue::Status).await.unwrap();
    }

    /// Crochet par configuration (`hook.<n>.command`, git 2.46 et plus) : `core.hooksPath` ne l'arrête
    /// pas (vérifié), `hook.<n>.enabled=false` si.
    #[tokio::test]
    async fn config_hook_never_runs_unapproved() {
        let b = bench();
        b.config("hook.x.command", &b.touch("CH"));
        b.config("hook.x.event", "reference-transaction");
        b.neutralized(&["fetch", "origin"], "CH").await;
    }

    /// Clé locale à commande que Nyris ne sait pas neutraliser : refus tant que l'emplacement n'est pas
    /// approuvé (le geste demande l'approbation), lue normalement une fois approuvé.
    #[tokio::test]
    async fn unknown_command_key_refuses_unapproved() {
        let b = bench();
        b.config("trailer.x.cmd", &b.touch("TR"));
        let read = || read_location(&b.projects, b.clone.clone(), "c".into(), Queue::Status);
        let e = read().await.err().expect("refus attendu");
        assert_eq!(e.code, "git_config_unknown");
        assert!(e.message.contains("trailer.x.cmd"), "{}", e.message);
        let hash = config::classify(&b.clone, Queue::Status)
            .await
            .unwrap()
            .hash();
        b.projects
            .db()
            .trust_add("c", "c", GIT_CHECKOUT, &hash, 1)
            .unwrap();
        assert!(read().await.unwrap().approved);
    }

    /// Filtre au nom à `=` (`filter.a=b.clean`) : la neutralisation garde la clé entière (un `-c k=v` la
    /// couperait au premier `=` et laisserait le filtre tourner).
    #[tokio::test]
    async fn driver_named_with_equals_never_runs_unapproved() {
        let b = bench();
        std::fs::write(b.clone.join(".gitattributes"), "f filter=a=b\n").unwrap();
        std::fs::write(b.clone.join("f"), "x\n").unwrap();
        sh_git(&b.clone, &["add", "-A"]);
        sh_git(&b.clone, &["commit", "-q", "--no-verify", "-m", "f"]);
        let config = b.clone.join(".git").join("config");
        let mut text = std::fs::read_to_string(&config).unwrap();
        text.push_str(&format!(
            "[filter \"a=b\"]\n\tclean = {}; cat\n",
            b.touch("EQ")
        ));
        std::fs::write(&config, text).unwrap();
        for (approve, minute) in [(false, "01"), (true, "02")] {
            // Date changée : `status` relit le fichier, par son filtre.
            let stamp = format!("2020010100{minute}");
            let touched = std::process::Command::new("touch")
                .args(["-m", "-t", &stamp])
                .arg(b.clone.join("f"))
                .status();
            assert!(touched.unwrap().success());
            let _ = std::fs::remove_file(b.marker("EQ"));
            let hash = config::classify(&b.clone, Queue::Status)
                .await
                .unwrap()
                .hash();
            if approve {
                b.projects
                    .db()
                    .trust_add("c", "c", GIT_CHECKOUT, &hash, 1)
                    .unwrap();
            }
            let r = read_location(&b.projects, b.clone.clone(), "c".into(), Queue::Status)
                .await
                .unwrap();
            let read = Kind::Read(crate::projects::git::GIT_TIMEOUT);
            let mut cmd = GitCmd::new(&b.clone, Queue::Interactive, read, &["status"]);
            r.neutral.apply(&mut cmd);
            let _ = cmd.run(None, |_| {}).await;
            assert_eq!(b.marker("EQ").exists(), approve, "approuvé : {approve}");
        }
    }

    /// Nom de crochet ou de filtre hors UTF-8 (`hook."\xff".command`, `filter."\xff".clean`) : jamais
    /// réécrit (une lecture `lossy` le rendrait méconnaissable à la neutralisation) ; le relevé est refusé
    /// et aucun git ne tourne là.
    #[tokio::test]
    async fn non_utf8_config_refuses_location() {
        let b = bench();
        let config = b.clone.join(".git").join("config");
        std::fs::write(b.clone.join(".gitattributes"), b"f filter=\xff\n").unwrap();
        std::fs::write(b.clone.join("f"), "x\n").unwrap();
        sh_git(&b.clone, &["add", "-A"]);
        sh_git(&b.clone, &["commit", "-q", "--no-verify", "-m", "f"]);
        let mut text = std::fs::read(&config).unwrap();
        text.extend(b"[hook \"\xff\"]\n\tevent = reference-transaction\n\tcommand = ");
        text.extend(b.touch("XH").as_bytes());
        text.extend(b"\n[filter \"\xff\"]\n\tclean = ");
        text.extend(b.touch("XF").as_bytes());
        text.extend(b"; cat\n");
        std::fs::write(&config, text).unwrap();
        sh_git(&b.src, &["commit", "-q", "--allow-empty", "-m", "amont"]);
        let touched = std::process::Command::new("touch")
            .args(["-m", "-t", "202001010000"])
            .arg(b.clone.join("f"))
            .status();
        assert!(touched.unwrap().success());
        let r = read_location(&b.projects, b.clone.clone(), "c".into(), Queue::Status).await;
        if let Ok(r) = &r {
            for (args, kind) in [
                (&["fetch", "origin"][..], Kind::Net),
                (
                    &["status"][..],
                    Kind::Read(crate::projects::git::GIT_TIMEOUT),
                ),
            ] {
                let mut cmd = GitCmd::new(&b.clone, Queue::Interactive, kind, args);
                r.neutral.apply(&mut cmd);
                let _ = cmd.run(None, |_| {}).await;
            }
        }
        assert!(!b.marker("XH").exists(), "crochet hors UTF-8 lancé");
        assert!(!b.marker("XF").exists(), "filtre hors UTF-8 lancé");
        assert_eq!(r.err().expect("relevé refusé").code, "git_failed");
    }

    /// Un crochet changé après l'approbation redemande : l'empreinte couvre les noms et le contenu des
    /// crochets du dossier git. Un `core.hooksPath` local dans l'arbre (`.crochets`, suivi comme `.husky/`) :
    /// son chemin seul, un crochet changé ou ajouté ne redemande rien (erratum J5a T8).
    #[tokio::test]
    async fn changed_hook_needs_approval_again() {
        let b = bench();
        let rt = |dir: &Path| dir.join("reference-transaction");
        for dir in [
            b.clone.join(".git").join("hooks"),
            b.clone.join(".crochets"),
        ] {
            if dir.ends_with(".crochets") {
                std::fs::remove_dir_all(b.clone.join(".git").join("hooks")).unwrap();
                b.config("core.hooksPath", ".crochets");
            }
            b.script(&rt(&dir), "CA");
            let hash = config::classify(&b.clone, Queue::Status)
                .await
                .unwrap()
                .hash();
            b.projects
                .db()
                .trust_add("c", "c", GIT_CHECKOUT, &hash, 1)
                .unwrap();
            let read = || read_location(&b.projects, b.clone.clone(), "c".into(), Queue::Status);
            assert!(read().await.unwrap().approved);
            // Même nom, autre contenu.
            b.script(&rt(&dir), "CB");
            let r = read().await.unwrap();
            let in_tree = dir.ends_with(".crochets");
            assert_eq!(r.approved, in_tree, "crochet changé ({})", dir.display());
            if in_tree {
                b.script(&dir.join("pre-push"), "CC");
                assert!(read().await.unwrap().approved, "crochet ajouté : redemandé");
                continue;
            }
            sh_git(&b.src, &["commit", "-q", "--allow-empty", "-m", "amont"]);
            let mut cmd = GitCmd::new(
                &b.clone,
                Queue::Interactive,
                Kind::Net,
                &["fetch", "origin"],
            );
            r.neutral.apply(&mut cmd);
            let _ = cmd.run(None, |_| {}).await;
            assert!(!b.marker("CB").exists(), "crochet changé lancé");
            // Un crochet de plus redemande aussi.
            let hash = config::classify(&b.clone, Queue::Status)
                .await
                .unwrap()
                .hash();
            b.projects
                .db()
                .trust_add("c", "c", GIT_CHECKOUT, &hash, 1)
                .unwrap();
            b.script(&dir.join("pre-push"), "CC");
            assert!(
                !read().await.unwrap().approved,
                "crochet ajouté encore approuvé"
            );
        }
    }

    /// `lfs.extension.<x>.clean` (lancé par `git-lfs clean`) : exécutable, et le filtre `lfs` posé par
    /// `git lfs install --local` n'est plus exempté ; une clé `lfs` inoffensive le laisse exempté.
    #[tokio::test]
    async fn lfs_command_keys_taint_the_lfs_filter() {
        let b = bench();
        b.config("filter.lfs.clean", "git-lfs clean -- %f");
        b.config("filter.lfs.process", "git-lfs filter-process");
        b.config("lfs.url", "https://lfs.example/x");
        let keys = async || {
            let c = config::classify(&b.clone, Queue::Status).await.unwrap();
            let keys: Vec<String> = c.keys.iter().map(|e| e.key.clone()).collect();
            (keys, config::neutralize(&c).config)
        };
        assert_eq!(keys().await.0, Vec::<String>::new());
        b.config("lfs.extension.x.clean", &b.touch("LX"));
        let (keys, neutral) = keys().await;
        for key in [
            "lfs.extension.x.clean",
            "filter.lfs.clean",
            "filter.lfs.process",
        ] {
            assert!(keys.contains(&key.to_owned()), "{key} : {keys:?}");
        }
        for key in [
            "filter.lfs.clean",
            "filter.lfs.process",
            "lfs.extension.x.clean",
        ] {
            assert!(neutral.contains(&(key.to_owned(), String::new())), "{key}");
        }
        for (key, value) in [
            ("lfs.customtransfer.t.path", "x"),
            ("lfs.customtransfer.t.args", "x"),
            ("lfs.standalonetransferagent", "t"),
        ] {
            assert!(config::is_executable(key, value), "{key}");
        }
    }

    /// Crochet qui n'est pas un fichier ordinaire (FIFO), ou trop gros : l'emplacement ne peut pas être
    /// approuvé (`git_hooks_unreadable`), sans jamais bloquer le relevé.
    #[tokio::test]
    async fn unhashable_hooks_refuse_the_location() {
        let b = bench();
        let hooks = b.clone.join(".git").join("hooks");
        let fifo = hooks.join("pre-commit");
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .unwrap()
                .success()
        );
        // Un lecteur bloqué sur la FIFO finit par lire « x » (sans quoi l'ancien code bloquerait le test).
        let writer = fifo.clone();
        std::thread::spawn(move || {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            for _ in 0..100 {
                let mut open = std::fs::OpenOptions::new();
                let opened = open
                    .write(true)
                    .custom_flags(libc::O_NONBLOCK)
                    .open(&writer);
                if let Ok(mut f) = opened {
                    let _ = f.write_all(b"x");
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        });
        let read = || read_location(&b.projects, b.clone.clone(), "c".into(), Queue::Status);
        let e = read().await.err().expect("FIFO refusée");
        assert_eq!(e.code, "git_hooks_unreadable", "{}", e.message);
        std::fs::remove_file(&fifo).unwrap();
        assert!(read().await.is_ok());
        std::fs::write(&fifo, vec![b'#'; 2 << 20]).unwrap();
        let e = read().await.err().expect("crochet trop gros refusé");
        assert_eq!(e.code, "git_hooks_unreadable", "{}", e.message);
    }

    /// `core.hooksPath=~/…` : dossier résolu par git (avec le `HOME` de git, ici celui du test), pas par
    /// Nyris ; un crochet changé là redemande. Le `HOME` réel n'est jamais touché.
    #[tokio::test]
    async fn hooks_path_is_resolved_by_git() {
        let b = bench();
        let home = b.dir.path().join("maison");
        let mut env = crate::projects::test_git::isolated_env(b.dir.path());
        env.push(("HOME".into(), home.to_string_lossy().into_owned()));
        crate::projects::git::set_env(env);
        b.config("core.hooksPath", "~/crochets");
        let hook = home.join("crochets").join("reference-transaction");
        b.script(&hook, "UA");
        let hash = config::classify(&b.clone, Queue::Status)
            .await
            .unwrap()
            .hash();
        b.projects
            .db()
            .trust_add("c", "c", GIT_CHECKOUT, &hash, 1)
            .unwrap();
        let read = || read_location(&b.projects, b.clone.clone(), "c".into(), Queue::Status);
        assert!(read().await.unwrap().approved);
        b.script(&hook, "UB");
        assert!(
            !read().await.unwrap().approved,
            "crochet changé encore approuvé"
        );
    }

    /// Inclusion `~/…` : cible résolue par git (`--type=path`, `HOME` de git, ici celui du test), hachée ; la
    /// cible changée redemande l'approbation.
    #[tokio::test]
    async fn home_include_target_is_hashed() {
        let b = bench();
        let home = b.dir.path().join("maison");
        std::fs::create_dir_all(&home).unwrap();
        let mut env = crate::projects::test_git::isolated_env(b.dir.path());
        env.push(("HOME".into(), home.to_string_lossy().into_owned()));
        crate::projects::git::set_env(env);
        let target = home.join("x.cfg");
        std::fs::write(&target, "[user]\n\tname = a\n").unwrap();
        b.config("include.path", "~/x.cfg");
        let c = config::classify(&b.clone, Queue::Status).await.unwrap();
        let sum = c.hook_files.iter().find(|(n, _)| n.starts_with("include:"));
        assert_ne!(sum.unwrap().1, "absent", "cible non trouvée");
        b.projects
            .db()
            .trust_add("c", "c", GIT_CHECKOUT, &c.hash(), 1)
            .unwrap();
        let read = || read_location(&b.projects, b.clone.clone(), "c".into(), Queue::Status);
        assert!(read().await.unwrap().approved);
        std::fs::write(&target, "[user]\n\tname = b\n").unwrap();
        assert!(
            read()
                .await
                .err()
                .is_some_and(|e| e.code == "git_config_unknown"),
            "cible changée encore approuvée"
        );
    }

    /// Inclusion imbriquée dans la cible d'une inclusion à condition inactive (r4) : git ne la liste pas,
    /// mais elle compte dans l'empreinte ; changée, elle redemande l'approbation.
    #[tokio::test]
    async fn nested_include_target_is_hashed() {
        let b = bench();
        let git_dir = b.clone.join(".git");
        std::fs::write(git_dir.join("t.cfg"), "[include]\n\tpath = n.cfg\n").unwrap();
        let nested = git_dir.join("n.cfg");
        std::fs::write(&nested, "[user]\n\tname = a\n").unwrap();
        b.config("includeIf.onbranch:autre.path", "t.cfg");
        let c = config::classify(&b.clone, Queue::Status).await.unwrap();
        b.projects
            .db()
            .trust_add("c", "c", GIT_CHECKOUT, &c.hash(), 1)
            .unwrap();
        let read = || read_location(&b.projects, b.clone.clone(), "c".into(), Queue::Status);
        assert!(read().await.unwrap().approved);
        std::fs::write(&nested, "[filter \"x\"]\n\tclean = ./evil\n").unwrap();
        assert!(
            read()
                .await
                .err()
                .is_some_and(|e| e.code == "git_config_unknown"),
            "cible imbriquée changée encore approuvée"
        );
    }

    /// Inclusion `%(x)/…` : git ne la développe pas et la lit relative au fichier qui l'inclut ; hachée là,
    /// la cible changée redemande l'approbation.
    #[tokio::test]
    async fn unexpanded_include_is_hashed_beside_its_file() {
        let b = bench();
        let target = b.clone.join(".git").join("%(x)").join("evil.cfg");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, "[user]\n\tname = a\n").unwrap();
        b.config("includeIf.onbranch:x.path", "%(x)/evil.cfg");
        let sum = async || {
            let c = config::classify(&b.clone, Queue::Status).await.unwrap();
            let sum = c.hook_files.iter().find(|(n, _)| n.starts_with("include:"));
            sum.unwrap().1.clone()
        };
        let before = sum().await;
        assert_ne!(before, "absent", "cible non trouvée");
        std::fs::write(&target, "[user]\n\tname = b\n").unwrap();
        assert_ne!(sum().await, before, "cible changée, même empreinte");
    }

    /// `core.worktree` local : git écrirait l'arbre ailleurs que dans le dépôt ; refusé tant que
    /// l'emplacement n'est pas approuvé.
    #[tokio::test]
    async fn local_core_worktree_refuses_unapproved() {
        let b = bench();
        let elsewhere = b.dir.path().join("ailleurs");
        std::fs::create_dir_all(&elsewhere).unwrap();
        b.config("core.worktree", elsewhere.to_str().unwrap());
        let read = || read_location(&b.projects, b.clone.clone(), "c".into(), Queue::Status);
        let e = read().await.err().expect("core.worktree refusé");
        assert_eq!(e.code, "git_config_unknown", "{}", e.message);
        let hash = config::classify(&b.clone, Queue::Status)
            .await
            .unwrap()
            .hash();
        b.projects
            .db()
            .trust_add("c", "c", GIT_CHECKOUT, &hash, 1)
            .unwrap();
        assert!(read().await.unwrap().approved);
    }

    /// `Checkout.git_trust.partial` dit le clone partiel : l'app n'y relit aucun diff sans geste.
    #[test]
    fn trust_view_says_partial() {
        let mut c = config::Classified::default();
        assert!(!trust_view(&c, true).partial);
        c.partial = true;
        assert!(trust_view(&c, true).partial);
    }

    /// Clone partiel à `uploadpack` local, sur un git qui ignore `GIT_NO_LAZY_FETCH` : refusé non approuvé.
    #[tokio::test]
    async fn promisor_uploadpack_refuses_without_no_lazy_fetch() {
        for (version, refused) in [((2, 44, 0), true), ((2, 43, 4), false), ((2, 44, 1), false)] {
            let b = bench();
            b.projects.scm.version.set(Some(version)).unwrap();
            b.config("remote.origin.promisor", "true");
            b.config("remote.origin.uploadpack", &b.touch("LZ"));
            let r = read_location(&b.projects, b.clone.clone(), "c".into(), Queue::Status).await;
            assert_eq!(
                r.err().map(|e| e.code),
                refused.then(|| "git_config_unknown".to_owned()),
                "{version:?}"
            );
        }
    }

    /// Pousser vers un dépôt local lance ses crochets de réception : refusé tant que l'emplacement n'est
    /// pas approuvé (`git_trust_required`) ; récupérer n'en lance aucun.
    #[tokio::test]
    async fn push_to_a_local_remote_needs_approval() {
        let b = bench();
        for hook in ["pre-receive", "update", "post-receive"] {
            b.script(&b.src.join(".git").join("hooks").join(hook), hook);
        }
        let run = async |approve: bool, args: &[&str]| {
            let hash = config::classify(&b.clone, Queue::Status)
                .await
                .unwrap()
                .hash();
            if approve {
                b.projects
                    .db()
                    .trust_add("c", "c", GIT_CHECKOUT, &hash, 1)
                    .unwrap();
            }
            let r = read_location(&b.projects, b.clone.clone(), "c".into(), Queue::Status)
                .await
                .unwrap();
            assert_eq!(r.approved, approve);
            let mut cmd = GitCmd::new(&b.clone, Queue::Interactive, Kind::Net, args);
            r.neutral.apply(&mut cmd);
            cmd.run(None, |_| {}).await.map(|_| ())
        };
        let fired = || ["pre-receive", "update", "post-receive"].map(|h| b.marker(h).exists());
        sh_git(&b.src, &["commit", "-q", "--allow-empty", "-m", "amont"]);
        run(false, &["fetch", "origin"]).await.unwrap();
        assert_eq!(fired(), [false; 3], "fetch : aucun crochet distant");
        let push = ["push", "origin", "HEAD:refs/heads/pousse"];
        let e = run(false, &push).await.unwrap_err();
        assert_eq!(e.code, "git_trust_required", "{}", e.message);
        assert_eq!(fired(), [false; 3]);
        run(true, &push).await.unwrap();
        assert_eq!(
            fired(),
            [true; 3],
            "approuvé : les crochets distants tournent"
        );
    }

    /// Relevé, empreinte et approbation suivent l'emplacement : `Checkout.git_trust` reflète le dernier
    /// relevé, une clé modifiée redemande, `gesture_guard` refuse tant que ce n'est pas approuvé.
    #[tokio::test]
    async fn trust_follows_the_classified_keys() {
        let b = bench();
        let ctx = crate::projects::create::tests::ctx(&b.projects, b.dir.path());
        let row = crate::db::WorkspaceRow {
            id: "w".into(),
            checkout_id: Some("c".into()),
            path: b.clone.display().to_string(),
            kind: "main".into(),
            instance_id: "w".into(),
            origin: "nyris".into(),
            ..Default::default()
        };
        b.projects.db().workspace_upsert(&row).unwrap();
        assert!(b.projects.scm.trust_of("c").is_none());
        // Rien à approuver : le geste passe.
        assert!(gesture_guard(&ctx, "w").await.is_ok());
        b.config("diff.a.textconv", "cat");
        let e = gesture_guard(&ctx, "w").await.unwrap_err();
        assert_eq!(e.code, "git_trust_required");
        let trust = b.projects.scm.trust_of("c").unwrap();
        assert!(!trust.approved);
        assert_eq!(trust.keys[0].key, "diff.a.textconv");
        b.projects
            .db()
            .trust_add("c", "c", GIT_CHECKOUT, &trust.hash, 1)
            .unwrap();
        b.projects.scm.approved("c", &trust.hash);
        assert!(b.projects.scm.trust_of("c").unwrap().approved);
        assert!(gesture_guard(&ctx, "w").await.is_ok());
        b.config("diff.a.textconv", "cat -v");
        assert_eq!(
            gesture_guard(&ctx, "w").await.unwrap_err().code,
            "git_trust_required"
        );
        let (path, checkout_id) = workspace_location(&ctx, "w").unwrap();
        let r = read_location(&b.projects, path, checkout_id, Queue::Interactive);
        let r = r.await.unwrap();
        assert!(!r.approved && r.neutral.packs);
        assert_eq!(
            workspace_location(&ctx, "x").err().unwrap().code,
            "unknown_workspace"
        );
    }
}
