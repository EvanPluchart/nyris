//! Graphe des commits : un flux `git log` par emplacement et par filtre, disposé en couloirs au fil de
//! l'eau, servi par pages, libéré `LEASE` après le dernier accès, relu quand sa portée change.

pub(crate) mod lanes;
mod parse;
mod scope;
mod store;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use nyris_protocol::v1;
use prost::Message;
use sha2::{Digest, Sha256};
use tokio::sync::watch;
use tokio::task::AbortHandle;
use tokio::time::Instant;

use super::admission::Queue;
use super::config::Neutral;
use super::exec::{GitCmd, Kind};
use crate::projects::discovery::db_err;
use crate::projects::git::GIT_TIMEOUT;
use crate::projects::operations::OpCtx;
use crate::projects::{Projects, err};
use lanes::Lanes;
use parse::{Decoration, Parsed, parse_record};
use scope::{Scope, Tips};
use store::Store;

/// Format d'un enregistrement (`parse_record`), avec `-z` et `--decorate=full`. Champs séparés par NUL et
/// non par `\x1f` (spec) : un dépôt étranger peut mettre `\x1f` dans un nom ou un sujet.
const FORMAT: &str = "--format=%H%x00%P%x00%aN%x00%aE%x00%at%x00%ct%x00%D%x00%s";
/// L'ouverture répond dès que tant de lignes sont prêtes, que le flux finit, ou après `OPEN_WAIT`.
const FIRST_PAGE: u32 = 300;
const OPEN_WAIT: Duration = Duration::from_millis(200);
/// Lignes d'une page au plus (`GitGraphRows.count`), et ses octets encodés (sous la trame de 16 Mio).
const ROWS_MAX: u32 = 1000;
const PAGE_BYTES: usize = 4 << 20;
/// Mémoire d'un `Store` au plus : 2 × la cible de 64 Mio (spec), deux pendant un échange. Au-delà, le flux
/// s'arrête (`truncated`).
const STORE_MAX: usize = 128 << 20;
/// Octets encodés de la table des références au plus : `GraphInfo` tient sous la trame de 16 Mio. Au-delà,
/// plus aucune référence n'entre (`truncated`), les lignes continuent.
const REFS_BYTES: usize = 4 << 20;
/// Un graphe sans accès depuis autant est libéré, son processus tué.
const LEASE: Duration = Duration::from_secs(5 * 60);
/// Lot de travail du flux ; les infos sont republiées à la fin du premier, puis tous les `REPUBLISH`.
const BATCH: u32 = 2000;
const REPUBLISH: u32 = 10_000;
/// Au-delà de tant de pointes distantes et de tags cochés : `GraphInfo.slow`.
const SLOW_TIPS: u32 = 2000;

/// Graphes ouverts (`Scm.graphs`), clé `(checkout_id, filtre normalisé)` : un flux par emplacement et par
/// filtre, partagé par les onglets de tous ses espaces.
#[derive(Default)]
pub(crate) struct Registry {
    inner: Arc<Mutex<Inner>>,
}

#[derive(Default)]
struct Inner {
    graphs: HashMap<String, Arc<Graph>>,
    keys: HashMap<Key, String>,
}

type Key = (String, Vec<u8>);

struct Graph {
    id: String,
    key: Key,
    checkout_id: String,
    filter: v1::GraphFilter,
    /// Checkout principal, où tourne git : le worktree de l'espace qui ouvre peut être supprimé.
    checkout: PathBuf,
    hash_len: usize,
    object_format: String,
    remote_refs: u32,
    tags: u32,
    commit_graph: bool,
    current: Mutex<Arc<Gen>>,
    access: Mutex<Instant>,
    /// Tâches du graphe (flux, bail), arrêtées à sa libération.
    tasks: Mutex<Vec<AbortHandle>>,
    fresh: Mutex<Fresh>,
}

/// Fraîcheur : empreinte de la portée lue par le dernier flux ; au plus une relance à la fois.
struct Fresh {
    fingerprint: [u8; 32],
    running: bool,
    again: bool,
}

/// Une génération du graphe : ses lignes, et `(prêtes, finie)` pour qui attend.
struct Gen {
    generation: u64,
    live: Mutex<Live>,
    progress: watch::Sender<(u32, bool)>,
}

/// Lignes d'une génération et ce qu'il faut pour en ajouter.
struct Live {
    store: Store,
    /// Table des références : ajout seulement, aucun indice ne change. Une référence ne décore qu'un
    /// commit d'un flux : chacune y entre une fois.
    refs: Vec<v1::GraphRef>,
    /// Clés de sha des couloirs, parents pas encore lus compris.
    keys: HashMap<Vec<u8>, u32>,
    lanes: Lanes,
    first_parent: bool,
    complete: bool,
    error: Option<v1::Error>,
    /// `STORE_MAX`, plus petit en test.
    budget: usize,
    truncated: bool,
    hash_len: usize,
    /// Enregistrements illisibles (sha ou parents), sautés : `GraphInfo.skipped`.
    skipped: u32,
    /// Octets des clés de `keys` et des noms et libellés de `refs`, tenus à l'ajout.
    side_bytes: usize,
    /// Octets encodés de `refs`, et leur plafond (`REFS_BYTES`, plus petit en test).
    refs_bytes: usize,
    refs_budget: usize,
    /// `refs_budget` atteint : des références manquent (`truncated`).
    refs_full: bool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Live {
    fn new(hash_len: usize, first_parent: bool) -> Self {
        Live {
            store: Store::new(hash_len),
            refs: Vec::new(),
            keys: HashMap::new(),
            lanes: Lanes::new(),
            first_parent,
            complete: false,
            error: None,
            budget: STORE_MAX,
            truncated: false,
            hash_len,
            skipped: 0,
            side_bytes: 0,
            refs_bytes: 0,
            refs_budget: REFS_BYTES,
            refs_full: false,
        }
    }

    /// Mémoire tenue par la génération : lignes, clés des couloirs, table des références.
    // ponytail: tables de hachage comptées à l'entrée près, sans leur surcoût interne (comme `Store`).
    fn heap_bytes(&self) -> usize {
        self.store.heap_bytes()
            + self.keys.capacity() * size_of::<(Vec<u8>, u32)>()
            + self.refs.capacity() * size_of::<v1::GraphRef>()
            + self.side_bytes
    }

    /// Enregistrement `rec` du flux : lu et ajouté, ou sauté et compté. Faux une fois le budget dépassé.
    fn take(&mut self, rec: &[u8]) -> bool {
        match parse_record(rec, self.hash_len) {
            Ok(p) => self.ingest(&p),
            Err(why) => {
                self.skipped += 1;
                tracing::debug!("unreadable git log record: {why}");
                true
            }
        }
    }

    /// Commit suivant du flux : couloirs (parents sans doublon, le premier seul sous `--first-parent`, où
    /// `%P` les donne tous), références, ligne. Faux, et rien d'ajouté, une fois le budget dépassé.
    fn ingest(&mut self, p: &Parsed) -> bool {
        if self.truncated || self.heap_bytes() > self.budget {
            self.truncated = true;
            return false;
        }
        let sha = self.key(&p.sha);
        let take = if self.first_parent { 1 } else { usize::MAX };
        let mut parents: Vec<u32> = Vec::new();
        let mut seen = HashSet::new();
        for parent in p.parents.iter().take(take) {
            let k = self.key(parent);
            if seen.insert(k) {
                parents.push(k);
            }
        }
        let layout = self.lanes.push(sha, &parents);
        let refs = p
            .decorations
            .iter()
            .filter_map(|d| self.ref_of(d))
            .collect();
        self.store.push(p, layout, refs);
        true
    }

    fn key(&mut self, sha: &[u8]) -> u32 {
        if let Some(&k) = self.keys.get(sha) {
            return k;
        }
        let next = u32::try_from(self.keys.len()).unwrap_or(u32::MAX);
        self.side_bytes += sha.len();
        self.keys.insert(sha.to_vec(), next);
        next
    }

    /// Indice de `d`, ajoutée à la fin de la table.
    fn ref_of(&mut self, d: &Decoration) -> Option<u32> {
        let label = ["refs/heads/", "refs/remotes/", "refs/tags/"]
            .iter()
            .find_map(|p| d.name.strip_prefix(p))
            .unwrap_or(&d.name);
        self.push_ref(v1::GraphRef {
            name: d.name.clone(),
            kind: d.kind.into(),
            label: label.to_owned(),
            ..Default::default()
        })
    }

    /// `r` ajoutée à la fin de la table, son indice ; aucune une fois `refs_budget` atteint.
    fn push_ref(&mut self, r: v1::GraphRef) -> Option<u32> {
        let size = r.encoded_len() + 3; // clé et longueur du champ répété, `upstream` posé plus tard
        if self.refs_bytes + size > self.refs_budget {
            self.refs_full = true;
            return None;
        }
        self.refs_bytes += size;
        self.side_bytes += r.name.len() + r.label.len() + r.workspace_id.len();
        let i = u32::try_from(self.refs.len()).unwrap_or(u32::MAX);
        self.refs.push(r);
        Some(i)
    }

    fn page(&self, graph_id: &str, generation: u64, from: u32, count: u32) -> v1::GraphRows {
        v1::GraphRows {
            graph_id: graph_id.to_owned(),
            generation,
            from,
            rows: self.store.rows(from, count.min(ROWS_MAX), PAGE_BYTES),
            ready: self.store.len(),
            complete: self.complete,
            refs_len: u32::try_from(self.refs.len()).unwrap_or(u32::MAX),
            truncated: self.truncated || self.refs_full,
        }
    }
}

impl Gen {
    fn new(generation: u64, hash_len: usize, first_parent: bool) -> Arc<Gen> {
        Arc::new(Gen {
            generation,
            live: Mutex::new(Live::new(hash_len, first_parent)),
            progress: watch::Sender::new((0, false)),
        })
    }
}

impl Graph {
    fn current(&self) -> Arc<Gen> {
        lock(&self.current).clone()
    }

    fn touch(&self) {
        *lock(&self.access) = Instant::now();
    }

    fn info(&self) -> v1::GraphInfo {
        let era = self.current();
        let live = lock(&era.live);
        let checked = |on: bool, n: u32| if on { n } else { 0 };
        let tips =
            checked(self.filter.remotes, self.remote_refs) + checked(self.filter.tags, self.tags);
        v1::GraphInfo {
            graph_id: self.id.clone(),
            generation: era.generation,
            object_format: self.object_format.clone(),
            refs: live.refs.clone(),
            ready: live.store.len(),
            complete: live.complete,
            remote_refs: self.remote_refs,
            tags: self.tags,
            commit_graph: self.commit_graph,
            slow: tips > SLOW_TIPS,
            flat: live.lanes.flat(),
            lanes: u32::from(live.lanes.width()),
            error: live.error.clone(),
            truncated: live.truncated || live.refs_full,
            skipped: live.skipped,
        }
    }

    /// Flux fini en échec (la relance en échec garde l'ancienne génération, jamais en échec).
    fn failed(&self) -> bool {
        let era = self.current();
        let live = lock(&era.live);
        live.complete && live.error.is_some()
    }

    fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) {
        let handle = tokio::spawn(task).abort_handle();
        let mut tasks = lock(&self.tasks);
        tasks.retain(|t| !t.is_finished());
        tasks.push(handle);
    }
}

impl Registry {
    /// `GitGraphOpen` : même clé → même graphe, bail renouvelé ; sinon pointes, portée et flux lancé dans
    /// le checkout principal, neutralisé par son relevé. Répond dès `FIRST_PAGE` lignes prêtes, à la fin du
    /// flux, ou après `OPEN_WAIT` (`ready` peut valoir 0).
    pub(crate) async fn open(
        &self,
        ctx: &OpCtx,
        req: v1::GitGraphOpen,
    ) -> Result<v1::GraphInfo, v1::Error> {
        let (_, checkout_id) = super::workspace_location(ctx, &req.workspace_id)?;
        let filter = normalized(req.filter.unwrap_or_default())?;
        let key = (checkout_id.clone(), filter.encode_to_vec());
        if let Some(g) = self.by_key(&key) {
            // Un premier flux en échec n'est pas gardé : son empreinte n'a pas bougé, aucune relance ne
            // viendrait. Un graphe neuf le remplace.
            if g.failed() {
                release(&self.inner, &g);
            } else {
                g.touch();
                return Ok(g.info());
            }
        }
        let projects = &ctx.projects;
        let (checkout, _) = super::undo::checkout_of(ctx, &checkout_id)?;
        let location = (checkout.clone(), checkout_id.clone());
        let r = super::read_location(projects, location.0, location.1, Queue::Background).await?;
        let n = r.neutral;
        let (object_format, common) = rev_parse(&checkout, &n).await?;
        let hash_len = if object_format == "sha256" { 32 } else { 20 };
        let (remote_refs, tags) = counts(&checkout, &n).await?;
        let tips = scope::tips(&checkout, &workspaces_of(projects, &checkout_id)?, &n).await?;
        let fingerprint = fingerprint(&checkout, &filter, &tips, &n).await?;
        let info = common.join("objects").join("info");
        let commit_graph = info.join("commit-graph").is_file()
            || info
                .join("commit-graphs")
                .join("commit-graph-chain")
                .is_file();
        let era = Gen::new(1, hash_len, filter.first_parent);
        let graph = Arc::new(Graph {
            id: uuid::Uuid::now_v7().to_string(),
            key: key.clone(),
            checkout_id,
            filter,
            checkout,
            hash_len,
            object_format,
            remote_refs,
            tags,
            commit_graph,
            current: Mutex::new(era.clone()),
            access: Mutex::new(Instant::now()),
            tasks: Mutex::default(),
            fresh: Mutex::new(Fresh {
                fingerprint,
                running: true,
                again: false,
            }),
        });
        {
            // Ouvert entre-temps par un autre onglet : le sien.
            let mut inner = lock(&self.inner);
            if let Some(id) = inner.keys.get(&key) {
                let g = inner.graphs[id].clone();
                drop(inner);
                g.touch();
                return Ok(g.info());
            }
            inner.keys.insert(key, graph.id.clone());
            inner.graphs.insert(graph.id.clone(), graph.clone());
        }
        let first = scope::scope(&graph.filter, &tips);
        let driven = drive(
            graph.clone(),
            projects.clone(),
            Some((era.clone(), first, n)),
        );
        graph.spawn(driven);
        graph.spawn(lease(graph.clone(), self.inner.clone()));
        let mut progress = era.progress.subscribe();
        let ready = progress.wait_for(|&(ready, complete)| complete || ready >= FIRST_PAGE);
        let _ = tokio::time::timeout(OPEN_WAIT, ready).await;
        Ok(graph.info())
    }

    /// `GitGraphRows` : `count` borné à `ROWS_MAX`, bail renouvelé ; inconnu ou expiré : `not_found`.
    pub(crate) fn rows(
        &self,
        graph_id: &str,
        from: u32,
        count: u32,
    ) -> Result<v1::GraphRows, v1::Error> {
        let g = lock(&self.inner).graphs.get(graph_id).cloned();
        let g = g.ok_or_else(|| err("not_found", "graph expired"))?;
        g.touch();
        let era = g.current();
        let page = lock(&era.live).page(&g.id, era.generation, from, count);
        Ok(page)
    }

    /// Les références ou un HEAD de l'emplacement ont changé : chaque graphe de l'emplacement relit sa
    /// portée en arrière-plan si son empreinte a changé ; au plus une relance à la fois par graphe (un
    /// changement pendant la relance en demande une seule autre).
    pub(crate) fn refs_changed(&self, projects: &Arc<Projects>, checkout_id: &str) {
        let graphs: Vec<Arc<Graph>> = lock(&self.inner)
            .graphs
            .values()
            .filter(|g| g.checkout_id == checkout_id)
            .cloned()
            .collect();
        for g in graphs {
            let mut fresh = lock(&g.fresh);
            fresh.again = true;
            if !fresh.running {
                fresh.running = true;
                drop(fresh);
                g.spawn(drive(g.clone(), projects.clone(), None));
            }
        }
    }

    fn by_key(&self, key: &Key) -> Option<Arc<Graph>> {
        let inner = lock(&self.inner);
        inner.keys.get(key).map(|id| inner.graphs[id].clone())
    }
}

/// Filtre de la clé : listes triées sans doublon ; un nom de branche qui n'est pas une référence complète
/// sûre (`journal::ref_ok`) est refusé.
fn normalized(mut f: v1::GraphFilter) -> Result<v1::GraphFilter, v1::Error> {
    if let Some(bad) = f.branches.iter().find(|b| !super::journal::ref_ok(b)) {
        return Err(err("invalid_argument", format!("invalid ref name {bad:?}")));
    }
    for list in [&mut f.branches, &mut f.authors] {
        list.sort();
        list.dedup();
    }
    Ok(f)
}

/// Bail : libéré `LEASE` après le dernier accès, ses tâches arrêtées (le flux lâché tue git).
async fn lease(g: Arc<Graph>, inner: Arc<Mutex<Inner>>) {
    loop {
        let due = *lock(&g.access) + LEASE;
        tokio::time::sleep_until(due).await;
        if *lock(&g.access) + LEASE <= Instant::now() {
            break;
        }
    }
    release(&inner, &g);
}

/// `g` retiré du registre, ses tâches arrêtées (le flux lâché tue git). Sa clé n'est libérée que si elle
/// le désigne encore.
fn release(inner: &Mutex<Inner>, g: &Graph) {
    let mut registry = lock(inner);
    registry.graphs.remove(&g.id);
    if registry.keys.get(&g.key) == Some(&g.id) {
        registry.keys.remove(&g.key);
    }
    drop(registry);
    for task in lock(&g.tasks).drain(..) {
        task.abort();
    }
}

/// Flux du graphe : le premier (`first`, servi à mesure), puis une relance par changement demandé
/// (`Fresh::again`) tant qu'il en arrive.
async fn drive(g: Arc<Graph>, projects: Arc<Projects>, first: Option<(Arc<Gen>, Scope, Neutral)>) {
    if let Some((era, scope, n)) = first {
        stream_into(&g, &projects, &era, scope, &n, true).await;
    }
    loop {
        {
            let mut fresh = lock(&g.fresh);
            if !fresh.again {
                fresh.running = false;
                return;
            }
            fresh.again = false;
        }
        if let Err(e) = restream(&g, &projects).await {
            tracing::warn!(graph = %g.id, code = %e.code, "relance du graphe : {}", e.message);
        }
    }
}

/// Relance si l'empreinte de la portée a changé : une génération neuve lue à part, qui remplace l'ancienne
/// à sa fin (`generation` + 1, `GitChanged{graph}`) ; l'ancienne sert les pages jusque-là.
async fn restream(g: &Arc<Graph>, projects: &Arc<Projects>) -> Result<(), v1::Error> {
    let location = (g.checkout.clone(), g.checkout_id.clone());
    let r = super::read_location(projects, location.0, location.1, Queue::Background).await?;
    let n = r.neutral;
    let tips = scope::tips(&g.checkout, &workspaces_of(projects, &g.checkout_id)?, &n).await?;
    let fingerprint = fingerprint(&g.checkout, &g.filter, &tips, &n).await?;
    if lock(&g.fresh).fingerprint == fingerprint {
        return Ok(());
    }
    let next = g.current().generation + 1;
    let era = Gen::new(next, g.hash_len, g.filter.first_parent);
    let scope = scope::scope(&g.filter, &tips);
    stream_into(g, projects, &era, scope, &n, false).await;
    if let Some(e) = lock(&era.live).error.clone() {
        return Err(e);
    }
    lock(&g.fresh).fingerprint = fingerprint;
    *lock(&g.current) = era;
    super::publish_changed(projects, "", &g.checkout_id, "graph");
    Ok(())
}

/// `git log` de `scope` lu dans `era` jusqu'au bout ; chaque commit servi dès qu'il est poussé. `publish` :
/// `GitChanged{graph}` après le premier lot, tous les `REPUBLISH` commits, et à la fin. Une erreur du
/// flux va dans `Live.error`, la génération est alors finie.
async fn stream_into(
    g: &Graph,
    projects: &Projects,
    era: &Gen,
    scope: Scope,
    n: &Neutral,
    publish: bool,
) {
    let fixed = [
        "log",
        "-z",
        "--no-color",
        "--no-show-signature",
        "--encoding=UTF-8",
        "--decorate=full",
        FORMAT,
    ];
    let mut cmd = GitCmd::new(
        &g.checkout,
        Queue::Background,
        Kind::Read(GIT_TIMEOUT),
        &fixed,
    );
    cmd.args.extend(scope.args);
    cmd.stdin = (!scope.stdin.is_empty()).then_some(scope.stdin);
    n.apply(&mut cmd);
    let changed = || {
        if publish {
            super::publish_changed(projects, "", &g.checkout_id, "graph");
        }
    };
    // Champs du commit en cours, séparés par NUL ; un commit illisible est sauté et compté (`Live::take`).
    let (mut record, mut fields) = (Vec::new(), 0);
    let failed = match cmd.stream().await {
        Err(e) => Some(e),
        Ok(mut stream) => loop {
            let cap = parse::field_cap(fields, g.hash_len);
            let field = match stream.next_record_capped(0, cap).await {
                None => break None,
                Some(Err(e)) => break Some(e),
                Some(Ok(field)) => field,
            };
            if fields > 0 {
                record.push(0);
            }
            record.extend_from_slice(&field);
            fields += 1;
            if fields < parse::FIELDS {
                continue;
            }
            let (ready, more) = {
                let mut live = lock(&era.live);
                let more = live.take(&record);
                (live.store.len(), more)
            };
            record.clear();
            fields = 0;
            if !more {
                tracing::warn!(graph = %g.id, ready, "graph stream stopped at its memory budget");
                break None;
            }
            era.progress.send_replace((ready, false));
            if ready == BATCH || ready % REPUBLISH == 0 {
                changed();
            }
            if ready % BATCH == 0 {
                tokio::task::yield_now().await;
            }
        },
    };
    let ready = {
        let mut live = lock(&era.live);
        if fields > 0 {
            live.skipped += 1; // commit coupé par la fin du flux
        }
        if live.skipped > 0 {
            tracing::warn!(graph = %g.id, skipped = live.skipped, "unreadable git log records skipped");
        }
        live.complete = true;
        live.error = failed;
        live.store.len()
    };
    era.progress.send_replace((ready, true));
    changed();
}

/// Lecture neutralisée par `n` dans `at` : file d'arrière-plan, aucun transport ; sa sortie.
async fn read(
    at: &Path,
    args: &[&str],
    n: &Neutral,
    stdin: Option<Vec<u8>>,
) -> Result<Vec<u8>, v1::Error> {
    let mut cmd = GitCmd::new(at, Queue::Background, Kind::Read(GIT_TIMEOUT), args);
    n.apply(&mut cmd);
    cmd.no_net = true;
    cmd.stdin = stdin;
    Ok(cmd.run(None, |_| {}).await?.stdout)
}

/// Format des objets (`sha1`, `sha256`) et dossier commun de `checkout`, en un `rev-parse`.
async fn rev_parse(checkout: &Path, n: &Neutral) -> Result<(String, PathBuf), v1::Error> {
    let args = [
        "rev-parse",
        "--show-object-format",
        "--path-format=absolute",
        "--git-common-dir",
    ];
    let out = String::from_utf8_lossy(&read(checkout, &args, n, None).await?).into_owned();
    match out.lines().collect::<Vec<_>>()[..] {
        [format, common] => Ok((format.to_owned(), PathBuf::from(common))),
        _ => Err(err(
            "git_failed",
            format!("unexpected rev-parse output {out:?}"),
        )),
    }
}

/// Branches distantes et tags, en un `for-each-ref` ; les références symboliques (`origin/HEAD`) ne
/// comptent pas.
async fn counts(checkout: &Path, n: &Neutral) -> Result<(u32, u32), v1::Error> {
    let args = [
        "for-each-ref",
        "--format=%(refname)%00%(symref)",
        "refs/remotes",
        "refs/tags",
    ];
    let out = read(checkout, &args, n, None).await?;
    let (mut remotes, mut tags) = (0, 0);
    for line in out.split(|&b| b == b'\n') {
        match line.strip_suffix(b"\0") {
            Some(name) if name.starts_with(b"refs/remotes/") => remotes += 1,
            Some(name) if name.starts_with(b"refs/tags/") => tags += 1,
            _ => {}
        }
    }
    Ok((remotes, tags))
}

/// Empreinte de la portée : SHA-256 des références de ses espaces de noms (`refs/heads`, `refs/stash`,
/// plus `refs/remotes` et `refs/tags` s'ils sont cochés) et des pointes de `tips`.
async fn fingerprint(
    checkout: &Path,
    f: &v1::GraphFilter,
    tips: &Tips,
    n: &Neutral,
) -> Result<[u8; 32], v1::Error> {
    let mut args = vec![
        "for-each-ref",
        "--format=%(objectname) %(refname)",
        "refs/heads",
        "refs/stash",
    ];
    if f.remotes {
        args.push("refs/remotes");
    }
    if f.tags {
        args.push("refs/tags");
    }
    let mut h = Sha256::new();
    h.update(read(checkout, &args, n, None).await?);
    let heads = tips.heads.iter().map(|(_, sha)| (b'h', sha));
    let upstreams = tips.upstreams.iter().map(|sha| (b'u', sha));
    let bases = tips.bases.iter().map(|sha| (b'b', sha));
    for (tag, sha) in heads.chain(upstreams).chain(bases) {
        h.update([tag]);
        h.update(sha);
    }
    Ok(h.finalize().into())
}

/// Espaces vivants de l'emplacement : identifiant, dossier, `base_ref`.
fn workspaces_of(
    projects: &Projects,
    checkout_id: &str,
) -> Result<Vec<(String, PathBuf, Option<String>)>, v1::Error> {
    let rows = projects.db().workspaces().map_err(db_err)?;
    Ok(rows
        .into_iter()
        .filter(|w| w.gone_at.is_none() && w.checkout_id.as_deref() == Some(checkout_id))
        .map(|w| (w.id, PathBuf::from(w.path), w.base_ref))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::WorkspaceRow;
    use crate::projects::create::tests::{ctx, project};
    use crate::projects::git::set_env;
    use crate::projects::test_git::{isolated_env, repo, sh_git};

    /// Dépôt à deux commits, son worktree lié ; espaces `w1` (principal) et `w2` (lié) de l'emplacement `c`.
    struct Bench {
        _dir: tempfile::TempDir,
        ctx: OpCtx,
    }

    fn bench() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        sh_git(&repo, &["commit", "-q", "--allow-empty", "-m", "deux"]);
        let linked = dir.path().join("lie");
        sh_git(
            &repo,
            &["worktree", "add", "-q", "-b", "x", linked.to_str().unwrap()],
        );
        let projects = project(dir.path(), "git", &repo);
        for (id, path, kind) in [("w1", &repo, "main"), ("w2", &linked, "worktree")] {
            let row = WorkspaceRow {
                id: id.into(),
                checkout_id: Some("c".into()),
                path: path.display().to_string(),
                kind: kind.into(),
                instance_id: id.into(),
                origin: "nyris".into(),
                ..Default::default()
            };
            projects.db().workspace_upsert(&row).unwrap();
        }
        let ctx = ctx(&projects, dir.path());
        Bench { _dir: dir, ctx }
    }

    fn open_req(ws: &str, filter: v1::GraphFilter) -> v1::GitGraphOpen {
        v1::GitGraphOpen {
            workspace_id: ws.into(),
            filter: Some(filter),
        }
    }

    /// Attend la fin du flux du graphe `id`.
    async fn complete(reg: &Registry, id: &str) {
        let g = lock(&reg.inner).graphs[id].clone();
        let mut progress = g.current().progress.subscribe();
        progress.wait_for(|&(_, done)| done).await.unwrap();
    }

    #[tokio::test]
    async fn lease_frees_after_five_minutes() {
        let b = bench();
        let reg = &b.ctx.projects.scm.graphs;
        let id = reg
            .open(&b.ctx, open_req("w1", Default::default()))
            .await
            .unwrap()
            .graph_id;
        complete(reg, &id).await;
        // Flux fini : plus aucun processus ni délai réel en attente.
        tokio::time::pause();
        let almost = LEASE - Duration::from_secs(1);
        tokio::time::advance(almost).await;
        assert_eq!(reg.rows(&id, 0, 10).unwrap().rows.len(), 2, "à 4 min 59");
        // L'accès a renouvelé le bail : encore là 9 min 58 après l'ouverture (vu sans y accéder).
        tokio::time::advance(almost).await;
        tokio::task::yield_now().await;
        assert!(lock(&reg.inner).graphs.contains_key(&id), "bail renouvelé");
        // 5 min 01 après le dernier accès.
        tokio::time::advance(Duration::from_secs(2)).await;
        tokio::task::yield_now().await;
        let e = reg.rows(&id, 0, 10).unwrap_err();
        assert_eq!(
            (e.code.as_str(), e.message.as_str()),
            ("not_found", "graph expired")
        );
        assert!(lock(&reg.inner).keys.is_empty(), "clé libérée");
    }

    #[tokio::test]
    async fn same_key_same_graph() {
        let b = bench();
        let reg = &b.ctx.projects.scm.graphs;
        let main = reg
            .open(&b.ctx, open_req("w1", Default::default()))
            .await
            .unwrap();
        let linked = reg
            .open(&b.ctx, open_req("w2", Default::default()))
            .await
            .unwrap();
        assert_eq!(
            main.graph_id, linked.graph_id,
            "un flux par emplacement et par filtre"
        );
        let remotes = v1::GraphFilter {
            remotes: true,
            ..Default::default()
        };
        let other = reg.open(&b.ctx, open_req("w2", remotes)).await.unwrap();
        assert_ne!(other.graph_id, main.graph_id);
        // Filtre normalisé : même liste dans un autre ordre, même graphe.
        let named = |list: &[&str]| v1::GraphFilter {
            branches: list.iter().map(|b| b.to_string()).collect(),
            ..Default::default()
        };
        let ab = reg.open(
            &b.ctx,
            open_req("w1", named(&["refs/heads/main", "refs/heads/x"])),
        );
        let ba = reg.open(
            &b.ctx,
            open_req("w2", named(&["refs/heads/x", "refs/heads/main"])),
        );
        assert_eq!(ab.await.unwrap().graph_id, ba.await.unwrap().graph_id);
        let bad = reg.open(&b.ctx, open_req("w1", named(&["--all"]))).await;
        assert_eq!(bad.unwrap_err().code, "invalid_argument");
        let unknown = reg.open(&b.ctx, open_req("nul", Default::default())).await;
        assert_eq!(unknown.unwrap_err().code, "unknown_workspace");
        assert_eq!(reg.rows("nul", 0, 1).unwrap_err().code, "not_found");
    }

    /// Commit `n` (sha `n` répété), ses parents et ses décorations, tel que `git log` l'écrit.
    fn parsed(n: char, parents: &[char], decorations: &str) -> Parsed {
        let sha = |c: char| c.to_string().repeat(40);
        let parents: Vec<String> = parents.iter().map(|&p| sha(p)).collect();
        let rec = [
            &sha(n),
            &parents.join(" "),
            "A",
            "a@x",
            "1",
            "1",
            decorations,
            "s",
        ]
        .join("\0");
        parse_record(rec.as_bytes(), 20).unwrap()
    }

    #[test]
    fn ref_table_append_only() {
        let mut live = Live::new(20, false);
        live.ingest(&parsed(
            'a',
            &['b'],
            "HEAD -> refs/heads/main, tag: refs/tags/v1",
        ));
        live.ingest(&parsed('b', &['c'], ""));
        let before = live.page("g", 1, 0, 300);
        assert_eq!(before.refs_len, 2);
        let table: Vec<v1::GraphRef> = live.refs.clone();
        assert_eq!(table[0].label, "main");
        assert_eq!(table[1].kind(), v1::GraphRefKind::Tag);
        // Une décoration lue plus bas prend l'indice suivant ; rien ne bouge avant elle.
        live.ingest(&parsed('c', &[], "refs/remotes/origin/main, refs/stash"));
        let after = live.page("g", 1, 0, 300);
        assert_eq!(after.refs_len, 4);
        assert!(before.refs_len < after.refs_len);
        assert_eq!(after.rows[0].refs, before.rows[0].refs);
        assert_eq!(after.rows[0].refs, [0, 1]);
        assert_eq!(after.rows[2].refs, [2, 3]);
        assert_eq!(live.refs[..2], table[..]);
        assert_eq!(live.refs[2].label, "origin/main");
        assert_eq!(live.refs[3].kind(), v1::GraphRefKind::Stash);
        assert_eq!(live.page("g", 1, 1, u32::MAX).rows.len(), 2);
    }

    /// Des milliers de branches parallèles (pointes dont le parent n'est pas encore lu) : la mémoire reste
    /// bornée, le graphe passe en mode plat.
    #[test]
    fn parallel_branches_stay_small() {
        let mut live = Live::new(20, false);
        let sha = |i: u32| format!("{i:040x}");
        for i in 0..5000 {
            let rec = [&sha(i), &sha(1_000_000 + i), "A", "a@x", "1", "1", "", "s"].join("\0");
            assert!(live.ingest(&parse_record(rec.as_bytes(), 20).unwrap()));
        }
        assert!(
            live.store.heap_bytes() < 8 << 20,
            "{} octets",
            live.store.heap_bytes()
        );
        assert!(live.lanes.flat());
    }

    /// Mémoire du `Store` au-delà du budget : le flux s'arrête, la page dit `truncated`.
    #[test]
    fn store_budget_truncates() {
        let mut live = Live::new(20, false);
        live.budget = 64 << 10;
        let sha = |i: u32| format!("{i:040x}");
        let mut kept = 0;
        for i in (1..=2000).rev() {
            let rec = [&sha(i), &sha(i - 1), "A", "a@x", "1", "1", "", "s"].join("\0");
            if !live.ingest(&parse_record(rec.as_bytes(), 20).unwrap()) {
                break;
            }
            kept += 1;
        }
        assert!(kept > 0 && kept < 2000, "{kept}");
        assert!(live.truncated);
        // Dépassé au plus d'une croissance de tableau (capacités doublées).
        assert!(
            live.store.heap_bytes() <= 2 * (64 << 10),
            "{}",
            live.store.heap_bytes()
        );
        let len = live.store.len();
        assert!(!live.ingest(&parsed('e', &[], "")));
        assert_eq!(live.store.len(), len, "plus rien après l'arrêt");
        let page = live.page("g", 1, 0, 1);
        assert!(page.truncated);
    }

    /// Un enregistrement n'est sauté (et compté) que si son sha ou ses parents sont illisibles : une date
    /// illisible garde le commit, à 0.
    #[test]
    fn take_skips_only_unreadable_shas() {
        let a = "a".repeat(40);
        let mut live = Live::new(20, false);
        let rec = |fields: [&str; 8]| fields.join("\0").into_bytes();
        assert!(live.take(&rec(["zz", "", "A", "a@x", "1", "1", "", "s"])));
        assert!(live.take(&rec([&a, "zz", "A", "a@x", "1", "1", "", "s"])));
        assert!(live.take(b"pas un commit"));
        assert_eq!((live.skipped, live.store.len()), (3, 0));
        assert!(live.take(&rec([&a, "", "A", "a@x", "t", "u", "", "s"])));
        assert_eq!((live.skipped, live.store.len()), (3, 1));
        assert_eq!(live.page("g", 1, 0, 1).rows[0].time, 0);
    }

    /// Le budget compte tout `Live` : une table de références aux longs noms l'épuise, même quand les
    /// lignes elles-mêmes tiennent peu ; les clés des parents pas encore lus comptent aussi.
    #[test]
    fn budget_counts_refs_and_keys() {
        let mut live = Live::new(20, false);
        live.budget = 64 << 10;
        let sha = |i: u32| format!("{i:040x}");
        let long = "r".repeat(4000);
        let mut kept = 0;
        for i in 1..=200 {
            let deco = format!("refs/heads/{long}{i}");
            let rec = [&sha(i), "", "A", "a@x", "1", "1", &deco, "s"].join("\0");
            if !live.ingest(&parse_record(rec.as_bytes(), 20).unwrap()) {
                break;
            }
            kept += 1;
        }
        assert!(
            live.truncated,
            "{kept} lignes, {} octets",
            live.heap_bytes()
        );
        let keys = live.keys.len() * 20;
        assert!(live.heap_bytes() >= live.store.heap_bytes() + keys);
    }

    /// La table des références s'arrête à son budget d'octets (une `GraphInfo` tient dans une trame) ; les
    /// lignes continuent, sans leurs références, et la page dit `truncated`.
    #[test]
    fn ref_table_bounded() {
        use prost::Message;
        let mut live = Live::new(20, false);
        live.refs_budget = 8 << 10;
        let sha = |i: u32| format!("{i:040x}");
        for i in (1..=500).rev() {
            let deco = format!("tag: refs/tags/{}{i}", "t".repeat(200));
            let rec = [&sha(i), &sha(i - 1), "A", "a@x", "1", "1", &deco, "s"].join("\0");
            assert!(live.ingest(&parse_record(rec.as_bytes(), 20).unwrap()));
        }
        assert_eq!(live.store.len(), 500, "les lignes continuent");
        let table: usize = live.refs.iter().map(|r| r.encoded_len() + 3).sum();
        assert!(table <= 8 << 10, "{table}");
        assert!(!live.refs.is_empty());
        let page = live.page("g", 1, 0, 1);
        assert!(page.truncated);
        let last = live.page("g", 1, 499, 1);
        assert!(last.rows[0].refs.is_empty());
    }

    #[test]
    fn page_count_capped() {
        let mut live = Live::new(20, false);
        let sha = |i: u32| format!("{i:040x}");
        for i in (1..=ROWS_MAX + 5).rev() {
            let rec = [&sha(i), &sha(i - 1), "A", "a@x", "1", "1", "", "s"].join("\0");
            live.ingest(&parse_record(rec.as_bytes(), 20).unwrap());
        }
        assert_eq!(live.page("g", 1, 0, u32::MAX).rows.len(), ROWS_MAX as usize);
        assert_eq!(live.page("g", 1, ROWS_MAX, 300).rows.len(), 5);
    }

    /// Parents en double : une seule arête ; sous `--first-parent`, `%P` les donne tous mais seul le
    /// premier compte (sinon chaque fusion ouvrirait un couloir jusqu'en bas).
    #[test]
    fn ingest_dedupes_and_follows_first_parent() {
        use nyris_protocol::graph::{SegKind, decode_segments};
        let from_node = |live: &Live, row: u32| {
            let segs = decode_segments(&live.store.rows(row, 1, usize::MAX)[0].segments).unwrap();
            segs.iter().filter(|s| s.kind == SegKind::FromNode).count()
        };
        let mut live = Live::new(20, false);
        live.ingest(&parsed('f', &['a', 'a'], ""));
        assert_eq!(from_node(&live, 0), 1);
        let mut live = Live::new(20, true);
        live.ingest(&parsed('f', &['a', 'b'], ""));
        live.ingest(&parsed('a', &[], ""));
        assert_eq!(from_node(&live, 0), 1);
        assert_eq!(live.lanes.width(), 1, "aucun couloir pour le second parent");
    }
}
