//! Graphe des commits : un flux `git log` par emplacement et par filtre, disposé en couloirs au fil de
//! l'eau, servi par pages, libéré `LEASE` après le dernier accès, relu quand sa portée change.

pub(crate) mod detail;
pub(crate) mod lanes;
mod parse;
pub(crate) mod preview;
mod scope;
mod search;
mod store;
/// Dépôt synthétique des bancs (spec §5.21), partagé avec les tests d'intégration.
#[cfg(test)]
#[path = "../../../tests/common/synthetic.rs"]
mod synthetic;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use nyris_protocol::v1;
use prost::Message;
use sha2::{Digest, Sha256};
use tokio::sync::{oneshot, watch};
use tokio::task::AbortHandle;
use tokio::time::Instant;

use super::Reader;
use super::admission::Queue;
use super::config::Neutral;
use super::exec::{GitCmd, Kind};
use crate::projects::discovery::db_err;
use crate::projects::git::{self, GIT_TIMEOUT};
use crate::projects::operations::{self, OpCtx, OpHandle};
use crate::projects::{Projects, err};
use lanes::Lanes;
use parse::{Decoration, Parsed, parse_record, sha_bytes, short_text};
use scope::{Scope, Tips};
use search::MATCHES_MAX;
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
/// Graphes tenus au plus par le démon, et leurs octets (`Live::heap_bytes`) : au-delà, à chaque
/// ouverture, les moins récemment lus sont libérés (jamais celui qu'on ouvre). Chaque bascule de filtre
/// ouvre un graphe ; sans plafond, chacun resterait `LEASE`.
// ponytail: compté à l'ouverture seulement ; un flux qui grandit ensuite reste borné par `STORE_MAX`.
// Un onglet vivant renouvelle son bail toutes les minutes : un plafond de nombre trop bas ferait se
// chasser les onglets ouverts, d'où un nombre large et les octets pour vraie borne.
const GRAPHS_MAX: usize = 8;
const GRAPHS_BYTES: usize = 2 * STORE_MAX;
/// Lot de travail du flux ; les infos sont republiées à la fin du premier, puis tous les `REPUBLISH`.
const BATCH: u32 = 2000;
const REPUBLISH: u32 = 10_000;
/// `git stash list` : champs séparés par NUL (un sujet peut contenir `\x1f`), cinq par stash ; le nom vient
/// du rang dans la liste (`stash@{n}`). Au plus `STASHES_MAX` lus.
const STASH_FORMAT: &str = "--format=%H%x00%P%x00%aN%x00%at%x00%s";
const STASH_FIELDS: usize = 5;
const STASHES_MAX: usize = 1000;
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
    /// `objects/info` du dossier commun : `commit_graph` y est relu à chaque `info` (« Accélérer le graphe »
    /// ne change aucune référence, donc aucune empreinte).
    objects_info: PathBuf,
    current: Mutex<Arc<Gen>>,
    access: Mutex<Instant>,
    /// Tâches du graphe (flux, bail), arrêtées à sa libération.
    tasks: Mutex<Vec<AbortHandle>>,
    fresh: Mutex<Fresh>,
    /// Recherche `CODE` en cours : la suivante l'annule.
    code: Mutex<Option<oneshot::Sender<()>>>,
}

/// Fraîcheur : empreinte de la portée lue par le dernier flux ; au plus une relance à la fois.
struct Fresh {
    fingerprint: [u8; 32],
    running: bool,
    again: bool,
}

/// Une génération du graphe : ses lignes, `(prêtes, finie)` pour qui attend, et la portée de son flux
/// (reprise par `log -S`).
struct Gen {
    generation: u64,
    live: Mutex<Live>,
    progress: watch::Sender<(u32, bool)>,
    scope: Scope,
}

/// Un stash à montrer au-dessus de sa base.
#[derive(Debug, Clone, PartialEq)]
struct Stash {
    sha: Vec<u8>,
    name: String,
    author: String,
    at: i64,
    subject: String,
}

/// Ce que le flux ajoute aux lignes de `git log` : stashes, badges d'espace, branches extraites, amonts.
#[derive(Default)]
struct Side {
    /// Base (sha en octets) → ses stashes, dans l'ordre de la liste.
    stashes: HashMap<Vec<u8>, Vec<Stash>>,
    /// HEAD (sha en octets) → `(espace, libellé)` de chaque espace qui y est.
    heads: HashMap<Vec<u8>, Vec<(String, String)>>,
    /// Branche extraite (nom complet) → son espace.
    checked_out: HashMap<String, String>,
    /// Branche locale → son amont (noms complets).
    upstream: HashMap<String, String>,
}

/// Lignes d'une génération et ce qu'il faut pour en ajouter.
struct Live {
    store: Store,
    /// Table des références : ajout seulement, aucun indice ne change. Une référence ne décore qu'un
    /// commit d'un flux : chacune y entre une fois.
    refs: Vec<v1::GraphRef>,
    complete: bool,
    error: Option<v1::Error>,
    /// `STORE_MAX`, plus petit en test.
    budget: usize,
    truncated: bool,
    hash_len: usize,
    /// Enregistrements illisibles (sha ou parents), sautés : `GraphInfo.skipped`.
    skipped: u32,
    /// Octets des noms et libellés de `refs`, tenus à l'ajout.
    side_bytes: usize,
    /// Octets encodés de `refs`, et leur plafond (`REFS_BYTES`, plus petit en test).
    refs_bytes: usize,
    refs_budget: usize,
    /// `refs_budget` atteint : des références manquent (`truncated`).
    refs_full: bool,
    side: Side,
    /// Distantes déjà dans la table → indice ; branches locales qui attendent la leur → leurs indices.
    remotes: HashMap<String, u32>,
    awaiting: HashMap<String, Vec<u32>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Live {
    fn new(hash_len: usize, first_parent: bool) -> Self {
        Live {
            store: Store::new(hash_len, first_parent, Lanes::new()),
            refs: Vec::new(),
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
            side: Side::default(),
            remotes: HashMap::new(),
            awaiting: HashMap::new(),
        }
    }

    /// `Live` d'un flux de `filter` : filtre d'auteurs = liste plate dès la première ligne (`--author` ne
    /// réécrit pas les parents : des couloirs attendraient des commits absents), sans stash.
    fn of(hash_len: usize, filter: &v1::GraphFilter, mut side: Side) -> Self {
        let mut live = Live::new(hash_len, filter.first_parent);
        if !filter.authors.is_empty() {
            live.store = Store::new(hash_len, filter.first_parent, Lanes::plain());
            side.stashes.clear();
        }
        live.side = side;
        live
    }

    /// Mémoire tenue par la génération : lignes (index des sha compris), table des références.
    fn heap_bytes(&self) -> usize {
        self.store.heap_bytes() + self.refs.capacity() * size_of::<v1::GraphRef>() + self.side_bytes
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

    /// Commit suivant du flux : références, ligne (disposée par le `Store`). Faux, et rien d'ajouté, une
    /// fois le budget dépassé.
    fn ingest(&mut self, p: &Parsed) -> bool {
        if self.truncated || self.heap_bytes() > self.budget {
            self.truncated = true;
            return false;
        }
        // Déjà là : un stash injecté que la portée lit aussi (`branches: [refs/stash]`).
        if self.store.index_of(&p.sha).is_some() {
            return true;
        }
        if let Some(stashes) = self.side.stashes.remove(&p.sha) {
            self.stashes_above(&p.sha, stashes);
        }
        let mut refs: Vec<u32> = p
            .decorations
            .iter()
            .filter_map(|d| self.ref_of(d))
            .collect();
        for (ws, label) in self.side.heads.remove(&p.sha).unwrap_or_default() {
            refs.extend(self.push_ref(v1::GraphRef {
                kind: v1::GraphRefKind::Workspace.into(),
                label,
                workspace_id: ws,
                ..Default::default()
            }));
        }
        self.store.push(p, refs);
        true
    }

    /// Lignes des `stashes` de la base `base`, juste au-dessus d'elle, chacune reliée à elle seule.
    fn stashes_above(&mut self, base: &[u8], stashes: Vec<Stash>) {
        for st in stashes {
            if self.store.index_of(&st.sha).is_some() {
                continue;
            }
            let r = self.push_ref(v1::GraphRef {
                kind: v1::GraphRefKind::Stash.into(),
                label: format!("{}: {}", st.name, st.subject),
                name: st.name,
                ..Default::default()
            });
            let p = Parsed {
                sha: st.sha,
                parents: vec![base.to_vec()],
                author: st.author,
                email: String::new(),
                at: st.at,
                ct: st.at,
                decorations: Vec::new(),
                subject: st.subject,
            };
            self.store.push(&p, r.into_iter().collect());
        }
    }

    /// Indice de `d`, ajoutée à la fin de la table.
    fn ref_of(&mut self, d: &Decoration) -> Option<u32> {
        let label = ["refs/heads/", "refs/remotes/", "refs/tags/"]
            .iter()
            .find_map(|p| d.name.strip_prefix(p))
            .unwrap_or(&d.name);
        let mut r = v1::GraphRef {
            name: d.name.clone(),
            kind: d.kind.into(),
            label: label.to_owned(),
            ..Default::default()
        };
        let upstream = match d.kind {
            v1::GraphRefKind::Local => {
                r.workspace_id = (self.side.checked_out.get(&d.name).cloned()).unwrap_or_default();
                self.side.upstream.get(&d.name).cloned()
            }
            _ => None,
        };
        let i = self.push_ref(r)?;
        // Amont relié s'il est déjà dans la table, sinon quand il y entre (indices inchangés).
        if let Some(up) = upstream {
            match self.remotes.get(&up) {
                Some(&j) => self.refs[i as usize].upstream = j + 1,
                None => self.awaiting.entry(up).or_default().push(i),
            }
        }
        if d.kind == v1::GraphRefKind::Remote {
            self.remotes.insert(d.name.clone(), i);
            for l in self.awaiting.remove(&d.name).unwrap_or_default() {
                self.refs[l as usize].upstream = i + 1;
            }
        }
        Some(i)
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
    fn new(generation: u64, live: Live, scope: Scope) -> Arc<Gen> {
        Arc::new(Gen {
            generation,
            live: Mutex::new(live),
            progress: watch::Sender::new((0, false)),
            scope,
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
            commit_graph: has_commit_graph(&self.objects_info),
            slow: tips > SLOW_TIPS,
            flat: live.store.lanes().flat(),
            lanes: u32::from(live.store.lanes().width()),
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
        let (tips, side, fingerprint) =
            read_scope(projects, &checkout, &checkout_id, &filter, &n, hash_len).await?;
        let objects_info = common.join("objects").join("info");
        let first = scope::scope(&filter, &tips);
        let era = Gen::new(1, Live::of(hash_len, &filter, side), first.clone());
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
            objects_info,
            current: Mutex::new(era.clone()),
            access: Mutex::new(Instant::now()),
            tasks: Mutex::default(),
            fresh: Mutex::new(Fresh {
                fingerprint,
                running: true,
                again: false,
            }),
            code: Mutex::default(),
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
        self.evict(&graph.id, GRAPHS_MAX, GRAPHS_BYTES);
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

    /// `GitGraphSearch` sur la génération servie : texte, sha et auteurs sur les lignes chargées ; `CODE`
    /// par `log -S` (`code_search`). Graphe inconnu ou expiré : `not_found`.
    pub(crate) async fn search(
        &self,
        projects: &Projects,
        req: v1::GitGraphSearch,
    ) -> Result<v1::GraphMatches, v1::Error> {
        use v1::GraphSearchKind as K;
        let g = lock(&self.inner).graphs.get(&req.graph_id).cloned();
        let g = g.ok_or_else(|| err("not_found", "graph expired"))?;
        g.touch();
        let era = g.current();
        let mut m = v1::GraphMatches {
            graph_id: g.id.clone(),
            generation: era.generation,
            ..Default::default()
        };
        if req.kind() == K::Code {
            (m.rows, m.truncated) = code_search(&g, projects, &era, &req.query).await?;
            return Ok(m);
        }
        let live = lock(&era.live);
        match req.kind() {
            K::Sha => m.rows.extend(search::search_sha(&live.store, &req.query)),
            K::Authors => m.authors = search::search_authors(&live.store, &req.query),
            _ => (m.rows, m.truncated) = search::search_text(&live.store, &req.query, MATCHES_MAX),
        }
        Ok(m)
    }

    /// Au-delà de `max` graphes ou `bytes` tenus : les moins récemment lus libérés, sauf `keep`.
    fn evict(&self, keep: &str, max: usize, bytes: usize) {
        // Registre lâché avant de lire chaque graphe, puis avant chaque `release` (qui le reprend).
        let graphs: Vec<Arc<Graph>> = lock(&self.inner).graphs.values().cloned().collect();
        let sized = (graphs.iter())
            .map(|g| {
                let held = lock(&g.current().live).heap_bytes();
                (*lock(&g.access), held, g.id.clone())
            })
            .collect();
        for id in over_cap(sized, keep, max, bytes) {
            if let Some(g) = graphs.iter().find(|g| g.id == id) {
                release(&self.inner, g);
            }
        }
    }

    fn by_key(&self, key: &Key) -> Option<Arc<Graph>> {
        let inner = lock(&self.inner);
        inner.keys.get(key).map(|id| inner.graphs[id].clone())
    }
}

/// Recherche `CODE` : `log -S<q>` sur la portée et les filtres de la génération `era`, dans l'emplacement,
/// neutralisé par son relevé ; indices des sha trouvés dans `era` (les autres ignorés), triés,
/// `MATCHES_MAX` au plus ; au bout de `GIT_TIMEOUT`, ce qui est trouvé (`truncated`). Une recherche `CODE` suivante sur le même graphe, ou une à `q` vide, annule
/// celle-ci : son git est tué (lecture locale), elle rend `cancelled`. `q` vide : rien.
async fn code_search(
    g: &Graph,
    projects: &Projects,
    era: &Gen,
    q: &str,
) -> Result<(Vec<u32>, bool), v1::Error> {
    if q.contains('\0') {
        return Err(err("invalid_argument", "search query contains NUL"));
    }
    let (tx, cancelled) = oneshot::channel();
    let previous = match q.is_empty() {
        true => lock(&g.code).take(),
        false => lock(&g.code).replace(tx),
    };
    if let Some(previous) = previous {
        let _ = previous.send(());
    }
    if q.is_empty() {
        return Ok((Vec::new(), false));
    }
    // Borné comme toute lecture `Interactive` : rien d'autre ne lâche son créneau (un client parti non plus).
    // Délai atteint pendant la lecture : ce qui est trouvé, `truncated` (opération longue) ; git tué.
    let deadline = Instant::now() + GIT_TIMEOUT;
    let timed_out = || {
        err(
            "git_timeout",
            format!("git timed out after {GIT_TIMEOUT:?}"),
        )
    };
    let run = async {
        let location = (g.checkout.clone(), g.checkout_id.clone());
        let r = super::read_location(projects, location.0, location.1, Queue::Interactive);
        let r = tokio::time::timeout_at(deadline, r)
            .await
            .map_err(|_| timed_out())??;
        let fixed = [
            "log",
            "-z",
            "--no-color",
            "--no-show-signature",
            "--no-textconv",
            "--no-ext-diff",
            "--format=%H",
        ];
        let mut cmd = GitCmd::new(&g.checkout, Queue::Interactive, Kind::Long, &fixed);
        cmd.args.push(format!("-S{q}").into());
        cmd.args.extend(era.scope.args.iter().cloned());
        cmd.stdin = (!era.scope.stdin.is_empty()).then(|| era.scope.stdin.clone());
        r.neutral.apply(&mut cmd);
        let mut stream = tokio::time::timeout_at(deadline, cmd.stream())
            .await
            .map_err(|_| timed_out())??;
        let (mut rows, mut truncated) = (Vec::new(), false);
        loop {
            let next = stream.next_record_capped(0, 2 * g.hash_len + 1);
            let rec = match tokio::time::timeout_at(deadline, next).await {
                Ok(Some(rec)) => rec,
                Ok(None) => break,
                Err(_) => {
                    truncated = true;
                    break;
                }
            };
            let Some(sha) = sha_bytes(&rec?, g.hash_len) else {
                continue;
            };
            let Some(i) = lock(&era.live).store.index_of(&sha) else {
                continue;
            };
            if rows.len() == MATCHES_MAX {
                truncated = true;
                break;
            }
            rows.push(i);
        }
        rows.sort_unstable();
        Ok((rows, truncated))
    };
    tokio::select! {
        found = run => found,
        Ok(()) = cancelled => Err(err("cancelled", "cancelled by a newer code search")),
    }
}

/// Filtre de la clé : listes triées sans doublon ; un nom de branche qui n'est pas une référence complète
/// sûre (`journal::ref_ok`), ou un auteur avec NUL (argument impossible), est refusé.
fn normalized(mut f: v1::GraphFilter) -> Result<v1::GraphFilter, v1::Error> {
    if let Some(bad) = f.branches.iter().find(|b| !super::journal::ref_ok(b)) {
        return Err(err("invalid_argument", format!("invalid ref name {bad:?}")));
    }
    if f.authors.iter().any(|a| a.contains('\0')) {
        return Err(err("invalid_argument", "author name contains NUL"));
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

/// Identifiants à libérer, du moins récemment lu au plus récent, pour revenir à `max` graphes et `bytes`
/// octets au plus ; `keep` jamais. `graphs` : `(dernier accès, octets, id)`.
fn over_cap(
    mut graphs: Vec<(Instant, usize, String)>,
    keep: &str,
    max: usize,
    bytes: usize,
) -> Vec<String> {
    let (mut count, mut held) = (graphs.len(), graphs.iter().map(|g| g.1).sum::<usize>());
    graphs.sort_by_key(|g| g.0);
    let mut out = Vec::new();
    for (_, b, id) in graphs {
        if count <= max && held <= bytes {
            break;
        }
        if id != keep {
            count -= 1;
            held -= b;
            out.push(id);
        }
    }
    out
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
    let (tips, side, fingerprint) = read_scope(
        projects,
        &g.checkout,
        &g.checkout_id,
        &g.filter,
        &n,
        g.hash_len,
    )
    .await?;
    if lock(&g.fresh).fingerprint == fingerprint {
        return Ok(());
    }
    let next = g.current().generation + 1;
    let scope = scope::scope(&g.filter, &tips);
    let era = Gen::new(next, Live::of(g.hash_len, &g.filter, side), scope.clone());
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
    cmd.graph_slot = true;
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
        live.store.shrink();
        live.refs.shrink_to_fit();
        live.store.len()
    };
    era.progress.send_replace((ready, true));
    changed();
}

/// `cmd` lu par flux, au plus `GIT_TIMEOUT` : ses enregistrements terminés par NUL, le `i`-ième gardé
/// jusqu'à `cap(i)` octets, `max` enregistrements et `bytes` octets gardés au plus. Vrai si une borne a
/// arrêté la lecture : git est alors lâché (tué), la suite jamais lue.
async fn records(
    cmd: GitCmd,
    max: usize,
    bytes: usize,
    cap: impl Fn(usize) -> usize,
) -> Result<(Vec<Vec<u8>>, bool), v1::Error> {
    let read = async {
        let mut stream = cmd.stream().await?;
        let (mut out, mut kept) = (Vec::new(), 0);
        loop {
            // Le dernier voulu n'est pas lu au-delà de sa borne : git est lâché juste après.
            let rec = match out.len() + 1 == max {
                true => stream.last_record(0, cap(out.len())).await,
                false => stream.next_record_capped(0, cap(out.len())).await,
            };
            let Some(rec) = rec else { break };
            let rec = rec?;
            kept += rec.len();
            out.push(rec);
            if out.len() >= max || kept >= bytes {
                return Ok((out, true));
            }
        }
        Ok((out, false))
    };
    let timed_out = |_| {
        err(
            "git_timeout",
            format!("git timed out after {GIT_TIMEOUT:?}"),
        )
    };
    tokio::time::timeout(GIT_TIMEOUT, read)
        .await
        .map_err(timed_out)?
}

/// Un commit-graph (fichier seul ou chaîne) sous `objects/info`.
fn has_commit_graph(objects_info: &Path) -> bool {
    objects_info.join("commit-graph").is_file()
        || objects_info
            .join("commit-graphs")
            .join("commit-graph-chain")
            .is_file()
}

/// Sorte d'opération et libellé de « Accélérer le graphe ».
pub(crate) const GIT_COMMIT_GRAPH: &str = "git-commit-graph";
const ACCELERATE: &str = "Accélérer le graphe";

/// `GIT_REF_KIND_COMMIT_GRAPH_WRITE` (Ruling B1), hors du chemin des gestes : entretien sans crochet ni
/// filtre, donc ni approbation (`gesture_guard`) ni barrière de l'arbre ni journal ; toujours neutralisé
/// par le relevé de l'espace (`neutralize`, approuvé compris), aucun transport. `git commit-graph write --reachable
/// --changed-paths` sous le seul `write_lock` de l'espace, attendu jusqu'à l'arrêt ou l'annulation ; puis
/// `GitChanged{graph}` (le drapeau `commit_graph` est relu par `info`) avant `OperationDone`.
pub(crate) async fn accelerate(
    ctx: &OpCtx,
    req: v1::GitRefOp,
) -> Result<v1::response::Result, v1::Error> {
    let ws_id = req.workspace_id;
    let (path, checkout_id) = super::workspace_location(ctx, &ws_id)?;
    let (_, project_id) = super::undo::checkout_of(ctx, &checkout_id)?;
    let r = super::read_location(&ctx.projects, path, checkout_id, Queue::Interactive).await?;
    let op = operations::start(
        &ctx.projects,
        v1::Operation {
            kind: GIT_COMMIT_GRAPH.into(),
            project_id: project_id.clone(),
            workspace_id: ws_id.clone(),
            label: ACCELERATE.into(),
            ..Default::default()
        },
    )?;
    let started = v1::OperationStarted {
        op_id: op.op_id.clone(),
    };
    let ctx = ctx.clone();
    // Hors de la requête, qui tient la barrière d'écriture.
    tokio::spawn(async move {
        let outcome = write_commit_graph(&ctx, &op, &r).await;
        match &outcome {
            Ok(()) => super::publish_changed(&ctx.projects, "", &r.checkout_id, "graph"),
            Err(e) => {
                tracing::warn!(op = %op.op_id, code = %e.code, "git-commit-graph : {}", e.message)
            }
        }
        op.done(outcome.map(|()| v1::OperationResult {
            project_id,
            workspace_id: ws_id,
            journaled: Some(false),
            ..Default::default()
        }));
    });
    Ok(v1::response::Result::OperationStarted(started))
}

async fn write_commit_graph(ctx: &OpCtx, op: &OpHandle, r: &Reader) -> Result<(), v1::Error> {
    let wait = async {
        tokio::select! {
            biased;
            () = ctx.writes.closing() => Err(err("db", "daemon shutting down")),
            lock = git::write_lock(&r.path) => Ok(lock),
        }
    };
    let _lock = op.or_cancelled(wait).await??;
    let args = ["commit-graph", "write", "--reachable", "--changed-paths"];
    let mut cmd = GitCmd::new(&r.path, Queue::Interactive, Kind::Long, &args);
    // Approuvé compris (Ruling B1) : entretien d'arrière-plan, jamais la configuration du dépôt.
    super::config::neutralize(&r.classified).apply(&mut cmd);
    // `--changed-paths` lit les arbres : jamais récupérés d'un clone partiel.
    cmd.no_net = true;
    cmd.env.push(("GIT_NO_LAZY_FETCH".into(), "1".into()));
    op.check()?;
    op.progress(ACCELERATE, None, "");
    let run = cmd.run(None, |line| op.progress(ACCELERATE, None, line));
    // Annulé (arrêt compris) : git tué (`Kind::Long`).
    tokio::select! {
        biased;
        out = run => out.map(drop),
        () = op.cancelled() => Err(err("cancelled", "cancelled")),
    }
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

/// Pointes, ajouts (stashes, badges) et empreinte de la portée de `f` dans l'emplacement `checkout`.
async fn read_scope(
    projects: &Projects,
    checkout: &Path,
    checkout_id: &str,
    f: &v1::GraphFilter,
    n: &Neutral,
    hash_len: usize,
) -> Result<(Tips, Side, [u8; 32]), v1::Error> {
    let workspaces = workspaces_of(projects, checkout_id)?;
    let tips = scope::tips(checkout, &workspaces, n).await?;
    let args = [
        "stash",
        "list",
        "-z",
        "--no-color",
        "--no-show-signature",
        "--encoding=UTF-8",
        STASH_FORMAT,
    ];
    let mut cmd = GitCmd::new(checkout, Queue::Background, Kind::Read(GIT_TIMEOUT), &args);
    n.apply(&mut cmd);
    // Chaque champ borné à la lecture (un sujet de stash peut faire des Mio) ; `STASHES_MAX` stashes.
    let hex = 2 * hash_len + 1;
    let cap = |i: usize| match i % STASH_FIELDS {
        0 => hex,
        1 => 3 * hex, // base, index, non suivis
        3 => 32,
        _ => parse::TEXT_MAX + 1,
    };
    let (listed, _) = records(cmd, STASHES_MAX * STASH_FIELDS, usize::MAX, cap).await?;
    let labels = labels(projects, checkout_id)?;
    let mut side = Side {
        checked_out: tips
            .branches
            .iter()
            .map(|(w, b)| (b.clone(), w.clone()))
            .collect(),
        upstream: tips.upstream_of.iter().cloned().collect(),
        ..Default::default()
    };
    for (ws, head) in &tips.heads {
        let (Some(sha), Some(label)) = (sha_bytes(head, hash_len), labels.get(ws)) else {
            continue;
        };
        let badge = (ws.clone(), format!("espace {label}"));
        side.heads.entry(sha).or_default().push(badge);
    }
    for (base, stash) in parse_stashes(&listed, hash_len) {
        side.stashes.entry(base).or_default().push(stash);
    }
    let fingerprint = fingerprint(checkout, f, &tips, &listed.join(&0u8), n).await?;
    Ok((tips, side, fingerprint))
}

/// Champs de `stash list -z` au format `STASH_FORMAT` : `(base, stash)` dans l'ordre de la liste ; un stash
/// au sha ou à la base illisible est sauté (son rang compte quand même).
fn parse_stashes(fields: &[Vec<u8>], hash_len: usize) -> Vec<(Vec<u8>, Stash)> {
    let mut stashes = Vec::new();
    for (n, [sha, parents, author, at, subject]) in
        fields.as_chunks::<STASH_FIELDS>().0.iter().enumerate()
    {
        let base = parents.split(|&b| b == b' ').next().unwrap_or_default();
        let (Some(sha), Some(base)) = (sha_bytes(sha, hash_len), sha_bytes(base, hash_len)) else {
            continue;
        };
        let stash = Stash {
            sha,
            name: format!("stash@{{{n}}}"),
            author: short_text(author),
            at: parse::time(at),
            subject: short_text(subject),
        };
        stashes.push((base, stash));
    }
    stashes
}

/// Libellé de chaque espace vivant de l'emplacement : nom affiché, sinon nom du dossier.
fn labels(projects: &Projects, checkout_id: &str) -> Result<HashMap<String, String>, v1::Error> {
    let rows = projects.db().workspaces().map_err(db_err)?;
    let live = rows
        .into_iter()
        .filter(|w| w.gone_at.is_none() && w.checkout_id.as_deref() == Some(checkout_id));
    Ok(live
        .map(|w| {
            let folder = Path::new(&w.path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned());
            let name = w.display_name.filter(|n| !n.is_empty()).or(folder);
            (w.id, name.unwrap_or_default())
        })
        .collect())
}

/// Empreinte de la portée : SHA-256 des références de ses espaces de noms (`refs/heads`, `refs/stash`,
/// plus `refs/remotes` et `refs/tags` s'ils sont cochés), des pointes de `tips` avec leurs espaces, des
/// branches extraites et de la liste des stashes `stashes` (retirer `stash@{1}` ne bouge pas `refs/stash`).
async fn fingerprint(
    checkout: &Path,
    f: &v1::GraphFilter,
    tips: &Tips,
    stashes: &[u8],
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
    let heads = tips
        .heads
        .iter()
        .map(|(ws, sha)| (b'h', ws.as_bytes(), sha.as_slice()));
    let upstreams = tips
        .upstreams
        .iter()
        .map(|sha| (b'u', &b""[..], sha.as_slice()));
    let bases = tips
        .bases
        .iter()
        .map(|sha| (b'b', &b""[..], sha.as_slice()));
    let branches = (tips.branches.iter()).map(|(ws, b)| (b'x', ws.as_bytes(), b.as_bytes()));
    for (tag, ws, value) in heads.chain(upstreams).chain(bases).chain(branches) {
        for part in [&[tag][..], ws, &[0], value, &[0]] {
            h.update(part);
        }
    }
    h.update(stashes);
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

    /// Chaque bascule de filtre ouvre un graphe : le registre reste sous `GRAPHS_MAX`, le moins récemment
    /// lu libéré (son onglet le rouvrira sur `not_found`), le dernier ouvert gardé.
    #[tokio::test]
    async fn toggling_filters_stays_bounded() {
        let b = bench();
        let reg = &b.ctx.projects.scm.graphs;
        let mut ids = Vec::new();
        for bits in 0..=GRAPHS_MAX as u8 {
            let filter = v1::GraphFilter {
                remotes: bits & 1 != 0,
                tags: bits & 2 != 0,
                first_parent: bits & 4 != 0,
                date_order: bits & 8 != 0,
                ..Default::default()
            };
            let id = reg
                .open(&b.ctx, open_req("w1", filter))
                .await
                .unwrap()
                .graph_id;
            ids.push(id);
            assert!(lock(&reg.inner).graphs.len() <= GRAPHS_MAX);
        }
        assert_eq!(reg.rows(&ids[0], 0, 1).unwrap_err().code, "not_found");
        assert!(reg.rows(ids.last().unwrap(), 0, 1).is_ok());
        let inner = lock(&reg.inner);
        assert_eq!(
            inner.keys.len(),
            inner.graphs.len(),
            "clés libérées avec leur graphe"
        );
    }

    /// Plafond d'octets : les moins récemment lus partent d'abord, jamais celui qu'on ouvre.
    #[test]
    fn over_cap_frees_least_recent() {
        let t = Instant::now();
        let at = |s: u64| t + Duration::from_secs(s);
        let g = |s: u64, mib: usize, id: &str| (at(s), mib << 20, id.to_owned());
        let three = vec![g(3, 100, "c"), g(1, 100, "a"), g(2, 100, "b")];
        assert_eq!(over_cap(three.clone(), "x", 8, 256 << 20), ["a"]);
        assert_eq!(
            over_cap(three.clone(), "a", 8, 256 << 20),
            ["b"],
            "jamais `keep`"
        );
        assert_eq!(over_cap(three.clone(), "x", 2, usize::MAX), ["a"]);
        assert!(over_cap(three, "x", 8, 300 << 20).is_empty());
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
        assert!(live.store.lanes().flat());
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
        // Les clés des parents pas encore lus : `store::tests::unread_parents_counted`.
        assert!(live.heap_bytes() >= live.store.heap_bytes() + live.side_bytes);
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
        assert_eq!(
            live.store.lanes().width(),
            1,
            "aucun couloir pour le second parent"
        );
    }

    /// Graphe du dépôt synthétique de 150 000 commits (commit-graph présent), portée par défaut, lu
    /// jusqu'au bout dans ce processus ; le fil garde l'environnement git isolé.
    async fn opened_150k() -> (tempfile::TempDir, OpCtx, Arc<Graph>) {
        let repo =
            super::synthetic::synthetic_repo(&super::synthetic::bench_dir(), 150_000, 40, 50, true);
        let dir = tempfile::tempdir().unwrap();
        set_env(isolated_env(dir.path()));
        let projects = project(dir.path(), "git", &repo);
        let row = WorkspaceRow {
            id: "w1".into(),
            checkout_id: Some("c".into()),
            path: repo.display().to_string(),
            kind: "main".into(),
            instance_id: "w1".into(),
            origin: "nyris".into(),
            ..Default::default()
        };
        projects.db().workspace_upsert(&row).unwrap();
        let ctx = ctx(&projects, dir.path());
        let reg = &ctx.projects.scm.graphs;
        let id = reg
            .open(&ctx, open_req("w1", Default::default()))
            .await
            .unwrap()
            .graph_id;
        complete(reg, &id).await;
        let g = lock(&reg.inner).graphs[&id].clone();
        let live = g.current();
        let live = lock(&live.live);
        assert_eq!(live.store.len(), 150_000);
        assert!(!live.truncated && live.skipped == 0 && !live.store.lanes().flat());
        drop(live);
        (dir, ctx, g)
    }

    fn mib(bytes: usize) -> f64 {
        bytes as f64 / f64::from(1 << 20)
    }

    /// `Lanes::push` seul sur les 150 000 lignes déjà lues (ordre du flux, parents par indice de ligne) :
    /// cible ≤ 300 ms.
    #[tokio::test]
    #[ignore = "banc : chiffres au rapport, jamais en CI"]
    async fn bench_lanes_150k() {
        let (_dir, _ctx, g) = opened_150k().await;
        let rows: Vec<(u32, Vec<u32>)> = {
            let era = g.current();
            let live = lock(&era.live);
            (live.store.rows(0, u32::MAX, usize::MAX).into_iter())
                .enumerate()
                .map(|(i, r)| (i as u32, r.parents))
                .collect()
        };
        assert_eq!(rows.len(), 150_000);
        assert!(rows.iter().all(|(_, p)| !p.contains(&store::NO_ROW)));
        let mut lanes = Lanes::new();
        let start = std::time::Instant::now();
        for (sha, parents) in &rows {
            std::hint::black_box(lanes.push(*sha, parents));
        }
        let took = start.elapsed();
        eprintln!(
            "BANC bench_lanes_150k : {:.1} ms, {} couloirs",
            took.as_secs_f64() * 1000.,
            lanes.width()
        );
        assert!(took <= Duration::from_millis(300), "{took:?}");
    }

    /// `Store::heap_bytes` des 150 000 lignes, portée par défaut : ≤ 64 Mio. Pic d'un échange : la
    /// génération servie et la relue, tenues ensemble jusqu'au remplacement, mesuré et rapporté.
    #[tokio::test]
    #[ignore = "banc : chiffres au rapport, jamais en CI"]
    async fn bench_memory_150k() {
        let (_dir, ctx, g) = opened_150k().await;
        let old = g.current();
        let (store, live, segments) = {
            let l = lock(&old.live);
            let rows = l.store.rows(0, u32::MAX, usize::MAX);
            let segments: usize = rows.iter().map(|r| r.segments.len()).sum();
            (l.store.heap_bytes(), l.heap_bytes(), segments)
        };
        // Empreinte faussée : la relance relit tout, sans toucher au dépôt gardé.
        lock(&g.fresh).fingerprint = [0; 32];
        ctx.projects.scm.graphs.refs_changed(&ctx.projects, "c");
        let deadline = std::time::Instant::now() + Duration::from_secs(60);
        while g.current().generation == old.generation {
            assert!(std::time::Instant::now() < deadline, "relance jamais finie");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let new = g.current();
        let (new_store, new_live) = {
            let l = lock(&new.live);
            assert!(l.complete && l.error.is_none());
            (l.store.heap_bytes(), l.heap_bytes())
        };
        eprintln!(
            "BANC bench_memory_150k : Store {:.1} Mio, segments rejoués par page {:.1} Mio (non gardés) \
             (génération {:.1} Mio) ; échange : deux Store {:.1} Mio (deux générations {:.1} Mio)",
            mib(store),
            mib(segments),
            mib(live),
            mib(store + new_store),
            mib(live + new_live)
        );
        assert!(store <= 64 << 20, "{store}");
    }
}
