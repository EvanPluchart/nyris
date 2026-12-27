//! Espace disque de chaque espace : `bytes` occupés, `reclaimable` (ce que sa suppression rendrait).
//! Parcours d'un arbre non fiable : liens symboliques et points d'analyse (jonctions Windows) jamais
//! suivis, autre système de fichiers jamais traversé, entrées, profondeur et durée plafonnées (au-delà :
//! `incomplete`, `bytes` est alors un minimum), sur un fil à part en basse priorité, arrêté dès que
//! l'espace disparaît, l'opération est annulée ou le démon s'arrête. Aucun chemin parcouru n'est
//! journalisé ni rendu : rien à échapper. « Jamais suivis » suppose qu'aucun processus ne remplace un
//! dossier par un lien entre son `lstat` et son ouverture (lecture seule ; chiffres faux au pire).
//!
//! Mesure reprise d'Orca (commit aa011193), Copyright (c) 2026 Lovecast Inc., licence MIT (voir
//! `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`) : `src/main/workspaces/space-analysis/
//! workspace-reclaimable-bytes.ts` (blocs de 512 o, inode à plusieurs liens compté une fois et rendu
//! seulement si tous ses liens sont dans l'espace, magasin `.pnpm` exclu sous un `.modules.yaml`).

use std::collections::{HashMap, HashSet};
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use nyris_protocol::v1;
use tokio::sync::watch;

use crate::projects::discovery::db_err;
use crate::projects::git::{GIT_TIMEOUT, parse_worktree_list};
use crate::projects::operations::{self, OpCtx};
use crate::projects::{Projects, err};
use crate::scm::admission::Queue;
use crate::scm::exec::{GitCmd, Kind};

/// Inodes à plusieurs liens notés au plus ; au-delà, ils ne sont plus comptés (`incomplete`).
pub(crate) const MAX_LINKED: usize = 200_000;
/// Durée d'une mesure au plus.
pub(crate) const SCAN_LIMIT: Duration = Duration::from_secs(120);
/// Entrées lues au plus (mémoire et durée bornées sur un arbre hostile).
pub(crate) const MAX_ENTRIES: u64 = 2_000_000;
/// Profondeur au plus : autant de dossiers ouverts à la fois.
pub(crate) const MAX_DEPTH: usize = 64;
/// Échéance, arrêt et disparition de l'espace relus toutes les `CHECK_EVERY` entrées.
const CHECK_EVERY: u64 = 1024;
/// Premier passage quotidien, après le démarrage : jamais pendant la vie d'un démon de test (quelques
/// secondes), ni au moment où la machine ouvre sa session. Calendrier de la spec pour l'entretien.
// ponytail: un démon de test qui vivrait plus de 2 min mesurerait ses espaces (des dossiers temporaires) ;
// un réglage explicite si un tel test apparaît.
const START_DELAY: Duration = Duration::from_secs(120);
/// Passage quotidien : espaces mesurés il y a plus longtemps.
const DAILY: Duration = Duration::from_secs(24 * 3600);
/// Message du refus `db` de `WriteGate` à l'arrêt.
const SHUTTING_DOWN: &str = "daemon shutting down";
/// Sortie de `git worktree list` gardée au plus.
const WORKTREES_MAX: usize = 1 << 20;

/// Résultat d'une mesure.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Measure {
    pub bytes: u64,
    pub reclaimable: u64,
    pub incomplete: bool,
}

/// Plafonds du parcours (abaissés par les tests).
struct Limits {
    linked: usize,
    entries: u64,
    depth: usize,
}

const LIMITS: Limits = Limits {
    linked: MAX_LINKED,
    entries: MAX_ENTRIES,
    depth: MAX_DEPTH,
};

/// Mesure `root` (déjà canonique), sans entrer dans `exclude` (canoniques). Synchrone : sur un fil à
/// part. `stop` relu toutes les `CHECK_EVERY` entrées, comme l'échéance : vrai, la mesure s'arrête,
/// `incomplete`.
pub(crate) fn measure(
    root: &Path,
    exclude: &[PathBuf],
    deadline: Instant,
    stop: &dyn Fn() -> bool,
) -> Measure {
    walk(root, exclude, deadline, stop, &LIMITS)
}

fn walk(
    root: &Path,
    exclude: &[PathBuf],
    deadline: Instant,
    stop: &dyn Fn() -> bool,
    limits: &Limits,
) -> Measure {
    let mut t = Tally::default();
    let Ok(meta) = fs::symlink_metadata(root) else {
        t.incomplete = true;
        return t.done();
    };
    if !meta.is_dir() {
        t.incomplete = true;
        return t.done();
    }
    let root_dev = dev(&meta);
    t.dir(&meta);
    let mut excluded: HashSet<PathBuf> = exclude.iter().cloned().collect();
    // Un `fs::ReadDir` par niveau : `limits.depth` dossiers ouverts au plus.
    let mut stack = Vec::new();
    match fs::read_dir(root) {
        Ok(rd) => stack.push(rd),
        Err(_) => t.incomplete = true,
    }
    let mut seen: u64 = 0;
    loop {
        if seen.is_multiple_of(CHECK_EVERY) && (Instant::now() >= deadline || stop()) {
            t.incomplete = true;
            break;
        }
        let Some(top) = stack.last_mut() else { break };
        let Some(entry) = top.next() else {
            stack.pop();
            continue;
        };
        seen += 1;
        if seen > limits.entries {
            t.incomplete = true;
            break;
        }
        // `DirEntry::metadata` ne suit pas un lien (Unix : `lstat` ; Windows : données de recherche).
        let Ok(entry) = entry else {
            t.incomplete = true;
            continue;
        };
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            // Effacé depuis `readdir` (build, `npm install`) : rien à compter.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                t.incomplete = true;
                continue;
            }
        };
        if meta.file_type().is_symlink() || reparse(&meta) {
            continue;
        }
        if !meta.is_dir() {
            t.file(&meta, limits);
            continue;
        }
        // Point de montage : un autre système de fichiers, hors de l'espace.
        if dev(&meta) != root_dev {
            continue;
        }
        let path = entry.path();
        if excluded.contains(&path) {
            continue;
        }
        t.dir(&meta);
        if stack.len() >= limits.depth {
            t.incomplete = true;
            continue;
        }
        if entry.file_name() == "node_modules" && path.join(".modules.yaml").exists() {
            // Magasin virtuel de pnpm : blocs partagés, même sous un seul lien.
            excluded.insert(path.join(".pnpm"));
        }
        match fs::read_dir(&path) {
            Ok(rd) => stack.push(rd),
            Err(_) => t.incomplete = true,
        }
    }
    t.done()
}

/// Comptes en cours.
#[derive(Default)]
struct Tally {
    bytes: u64,
    reclaimable: u64,
    incomplete: bool,
    /// `(dev, ino)` → (liens, octets, liens vus) des fichiers à plusieurs liens (Unix).
    linked: HashMap<(u64, u64), (u64, u64, u64)>,
}

impl Tally {
    /// Un dossier compte son propre bloc, jamais dédupliqué (son `nlink` compte ses sous-dossiers).
    fn dir(&mut self, meta: &Metadata) {
        let size = size(meta);
        self.bytes = self.bytes.saturating_add(size);
        self.reclaimable = self.reclaimable.saturating_add(size);
    }

    fn file(&mut self, meta: &Metadata, limits: &Limits) {
        let size = size(meta);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if meta.nlink() > 1 {
                let key = (meta.dev(), meta.ino());
                if let Some(l) = self.linked.get_mut(&key) {
                    l.2 += 1;
                } else if self.linked.len() >= limits.linked {
                    // Pas compté : `bytes` reste un minimum.
                    self.incomplete = true;
                } else {
                    self.linked.insert(key, (meta.nlink(), size, 1));
                    self.bytes = self.bytes.saturating_add(size);
                }
                return;
            }
        }
        #[cfg(not(unix))]
        let _ = limits.linked;
        self.bytes = self.bytes.saturating_add(size);
        self.reclaimable = self.reclaimable.saturating_add(size);
    }

    fn done(self) -> Measure {
        let whole = self
            .linked
            .values()
            .filter(|(links, _, seen)| seen >= links);
        Measure {
            bytes: self.bytes,
            reclaimable: whole.fold(self.reclaimable, |r, l| r.saturating_add(l.1)),
            incomplete: self.incomplete,
        }
    }
}

/// Octets occupés : blocs de 512 o sous Unix, longueur sous Windows (sans déduplication, décision 8).
fn size(meta: &Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.blocks().saturating_mul(512)
    }
    #[cfg(not(unix))]
    meta.len()
}

fn dev(meta: &Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.dev()
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        0
    }
}

/// Point d'analyse Windows (lien, jonction, point de montage, fichier de nuage) : jamais suivi ni compté.
fn reparse(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

/// Fil courant en basse priorité (processeur et disque). Un fil par mesure : la priorité ne se relève pas
/// (Linux), elle ne doit pas rester à un fil partagé.
// ponytail: retours ignorés ; sous Linux seul le `nice` processeur est posé (le disque ne le suit qu'avec
// CFQ/BFQ) : `ioprio_set(IOPRIO_CLASS_IDLE)` si la mesure gêne un jour.
fn background_priority() {
    #[cfg(target_os = "macos")]
    // SAFETY: change seulement la classe de service du fil courant.
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_BACKGROUND, 0);
    }
    #[cfg(target_os = "linux")]
    // SAFETY: `gettid` vise le fil courant seul (jamais 0, le processus entier).
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, libc::gettid() as libc::id_t, 10);
    }
    #[cfg(windows)]
    // SAFETY: pseudo-handle du fil courant.
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
        };
        SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
}

/// Parcours d'une mesure et son délai ; un autre parcours sous test (appel système bloqué, panique).
#[derive(Clone, Copy)]
struct Walker {
    walk: fn(&Path, &[PathBuf], Instant, &dyn Fn() -> bool) -> Measure,
    limit: Duration,
}

impl Default for Walker {
    fn default() -> Self {
        Walker {
            walk: measure,
            limit: SCAN_LIMIT,
        }
    }
}

/// Service de l'espace disque, global (`Upkeep::space`).
#[derive(Default)]
pub(crate) struct SpaceService {
    /// Une mesure à la fois (`SpaceScan` et passage quotidien).
    turn: tokio::sync::Mutex<()>,
    /// Espaces dont la dernière mesure est incomplète : `0009` n'a pas la colonne, gardé en mémoire
    /// jusqu'à la mesure suivante.
    incomplete: Mutex<HashSet<String>>,
    /// Parmi eux, ceux dont la dernière mesure a échoué : leur ligne d'avant n'est ni la taille ni un
    /// minimum de l'actuelle (des fichiers ont pu partir), elle n'est plus montrée.
    failed: Mutex<HashSet<String>>,
    walker: Mutex<Walker>,
}

/// Lève `stop` à la destruction : une mesure lâchée (annulée, tâche interrompue) arrête son fil.
struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl SpaceService {
    pub(crate) fn incomplete(&self) -> MutexGuard<'_, HashSet<String>> {
        self.incomplete.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn failed(&self) -> MutexGuard<'_, HashSet<String>> {
        self.failed.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Mesure de `ws` en échec : incomplète, sa ligne d'avant cachée.
    fn mark_failed(&self, ws: &str) {
        self.incomplete().insert(ws.to_owned());
        self.failed().insert(ws.to_owned());
    }

    /// Mesure l'espace `ws`, range sa ligne (sous la barrière d'écriture), pousse `UpkeepChanged{space}`
    /// et republie l'instantané. Espace inconnu, disparu ou effacé en cours : rien. Arrêt : `db` ;
    /// `cancel` levé : `cancelled`.
    async fn measure_one(
        &self,
        ctx: &OpCtx,
        ws: &str,
        cancel: &mut watch::Receiver<bool>,
    ) -> Result<(), v1::Error> {
        let stop = Arc::new(AtomicBool::new(false));
        let _stop = StopOnDrop(stop.clone());
        let work = async {
            let _turn = self.turn.lock().await;
            let Some((root, exclude)) = target(&ctx.projects, ws).await? else {
                return Ok(());
            };
            let _permit = crate::scm::admission()
                .acquire(Queue::Background, false)
                .await;
            let walker = *self.walker.lock().unwrap_or_else(|e| e.into_inner());
            let m = walk_thread(&ctx.projects, ws, root, exclude, stop.clone(), walker).await?;
            if stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            let stored = {
                let _entered = ctx.writes.enter().await?;
                let at = crate::db::now_ms();
                ctx.projects.db().space_put(ws, &m, at).map_err(db_err)?
            };
            if !stored {
                return Ok(());
            }
            let mut incomplete = self.incomplete();
            if m.incomplete {
                incomplete.insert(ws.to_owned());
            } else {
                incomplete.remove(ws);
            }
            drop(incomplete);
            self.failed().remove(ws);
            ctx.projects
                .publish(v1::event::Kind::UpkeepChanged(v1::UpkeepChanged {
                    kinds: vec!["space".into()],
                    workspace_ids: vec![ws.to_owned()],
                    ..Default::default()
                }));
            ctx.projects.changed();
            Ok(())
        };
        tokio::select! {
            biased;
            () = ctx.writes.closing() => Err(err("db", SHUTTING_DOWN)),
            _ = cancel.wait_for(|c| *c) => Err(err("cancelled", "cancelled")),
            done = work => done,
        }
    }
}

/// Dossier canonique de l'espace vivant `ws`, et les worktrees logés dedans (à exclure) ; `None` : espace
/// inconnu, disparu, ou dossier absent.
async fn target(
    projects: &Projects,
    ws: &str,
) -> Result<Option<(PathBuf, Vec<PathBuf>)>, v1::Error> {
    let row = projects.db().workspace(ws).map_err(db_err)?;
    let Some(w) = row.filter(|w| w.gone_at.is_none()) else {
        return Ok(None);
    };
    let Ok(root) = dunce::canonicalize(&w.path) else {
        return Ok(None);
    };
    if !root.is_dir() {
        return Ok(None);
    }
    let worktrees = match w.checkout_id {
        Some(checkout_id) => nested_worktrees(projects, &root, checkout_id).await,
        None => Vec::new(),
    };
    Ok(Some((root.clone(), excludes(&root, &worktrees))))
}

/// `git worktree list` de l'emplacement `root`, neutralisé, en arrière-plan ; vide sur un échec (l'espace
/// est alors mesuré entier).
async fn nested_worktrees(projects: &Projects, root: &Path, checkout_id: String) -> Vec<PathBuf> {
    let listed = async {
        let r =
            crate::scm::read_location(projects, root.to_path_buf(), checkout_id, Queue::Background)
                .await?;
        let args = ["worktree", "list", "--porcelain", "-z"];
        let mut cmd = GitCmd::new(root, Queue::Background, Kind::Read(GIT_TIMEOUT), &args);
        r.neutral.apply(&mut cmd);
        cmd.no_net = true;
        let (out, _) = cmd.run_capped(WORKTREES_MAX).await?;
        Ok::<_, v1::Error>(parse_worktree_list(&out.stdout))
    };
    match listed.await {
        Ok(list) => list.into_iter().map(|e| e.path).collect(),
        Err(e) => {
            tracing::debug!(code = %e.code, "espace disque : worktrees non listés");
            Vec::new()
        }
    }
}

/// Worktrees strictement dans `root` (canonique), canoniques.
fn excludes(root: &Path, worktrees: &[PathBuf]) -> Vec<PathBuf> {
    worktrees
        .iter()
        .filter_map(|w| dunce::canonicalize(w).ok())
        .filter(|w| w != root && w.starts_with(root))
        .collect()
}

/// `measure` sur son propre fil, en basse priorité ; s'arrête dès que `stop` est levé ou que l'espace
/// `ws` n'est plus vivant en base.
async fn walk_thread(
    projects: &Arc<Projects>,
    ws: &str,
    root: PathBuf,
    exclude: Vec<PathBuf>,
    stop: Arc<AtomicBool>,
    walker: Walker,
) -> Result<Measure, v1::Error> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let (projects, ws, flag) = (projects.clone(), ws.to_owned(), stop.clone());
    let deadline = Instant::now() + walker.limit;
    std::thread::Builder::new()
        .name("nyris-space".into())
        .spawn(move || {
            background_priority();
            let alive = || {
                let row = projects.db().workspace(&ws);
                row.ok().flatten().is_some_and(|w| w.gone_at.is_none())
            };
            let stopped = || {
                let gone = !alive();
                if gone {
                    flag.store(true, Ordering::Relaxed);
                }
                flag.load(Ordering::Relaxed)
            };
            let _ = tx.send((walker.walk)(&root, &exclude, deadline, &stopped));
        })
        .map_err(|e| err("db", format!("space walk not started: {e}")))?;
    // Un appel système bloqué (NFS `hard`, FUSE figé) ne relit jamais l'échéance : bornée ici, le fil
    // averti par `stop`.
    // ponytail: le fil bloqué vit jusqu'au retour de son appel, un au plus par mesure ; `openat` non
    // bloquant si cela compte un jour.
    match tokio::time::timeout(walker.limit + walker.limit / 16, rx).await {
        Ok(m) => m.map_err(|_| err("db", "space walk interrupted")),
        Err(_) => {
            stop.store(true, Ordering::Relaxed);
            Err(err("git_timeout", "space walk timed out"))
        }
    }
}

/// Espaces vivants (sans `gone_at`), dans l'ordre de la base.
fn live(projects: &Projects) -> Result<Vec<String>, v1::Error> {
    let rows = projects.db().workspaces().map_err(db_err)?;
    Ok(rows
        .into_iter()
        .filter(|w| w.gone_at.is_none())
        .map(|w| w.id)
        .collect())
}

/// Arrêt du démon ou annulation : la file s'arrête ; tout autre échec est noté sur l'espace (`incomplete`,
/// sa taille d'avant n'est plus montrée comme vraie) et la file continue.
fn stops(e: &v1::Error) -> bool {
    e.code == "cancelled" || (e.code == "db" && e.message == SHUTTING_DOWN)
}

/// `SpaceScan` : opération `space_scan` sur les espaces demandés (vide : tous), mesurés un à un dans sa
/// propre tâche ; annulable entre deux espaces et pendant une mesure. Elle finit toujours sans erreur
/// (annulée, arrêt, base en échec compris : la file s'arrête là) : une `space_scan` en échec ne reste
/// jamais, cachée, dans l'instantané.
pub(crate) fn scan(ctx: &OpCtx, req: v1::SpaceScan) -> Result<v1::response::Result, v1::Error> {
    let mut ids = live(&ctx.projects)?;
    if !req.workspace_ids.is_empty() {
        ids.retain(|id| req.workspace_ids.contains(id));
    }
    let op = operations::start(
        &ctx.projects,
        v1::Operation {
            kind: "space_scan".into(),
            label: "Mesure de l'espace disque".into(),
            ..Default::default()
        },
    )?;
    let started = v1::OperationStarted {
        op_id: op.op_id.clone(),
    };
    let ctx = ctx.clone();
    // Hors de la requête, qui tient la barrière d'écriture : chaque ligne la prend à son tour.
    tokio::spawn(async move {
        let space = &ctx.projects.upkeep.space;
        let mut cancel = op.cancel_watch();
        let n = ids.len();
        for (i, ws) in ids.iter().enumerate() {
            let percent = u32::try_from(i * 100 / n).unwrap_or(100);
            op.progress(&format!("{} / {n}", i + 1), Some(percent), "");
            if let Err(e) = space.measure_one(&ctx, ws, &mut cancel).await {
                if stops(&e) {
                    break;
                }
                tracing::warn!(op = %op.op_id, code = %e.code, "mesure de l'espace disque en échec");
                space.mark_failed(ws);
            }
        }
        op.done(Ok(v1::OperationResult::default()));
    });
    Ok(v1::response::Result::OperationStarted(started))
}

/// `SpaceReportGet` : toutes les lignes (la cascade de `0009` retire celles des espaces oubliés), plus les
/// espaces vivants dont la mesure a échoué sans ligne d'avant. `incomplete` vit en mémoire (`0009` n'a pas
/// la colonne) : après un redémarrage, le minimum d'une mesure plafonnée se relit comme une taille.
pub(crate) fn report(projects: &Projects) -> Result<v1::SpaceReport, v1::Error> {
    let rows = projects.db().space_all().map_err(db_err)?;
    let live = live(projects)?;
    let incomplete = projects.upkeep.space.incomplete();
    let failed = projects.upkeep.space.failed();
    let mut items: Vec<v1::SpaceEntry> = rows
        .into_iter()
        .filter(|(ws, ..)| !failed.contains(ws))
        .map(|(ws, bytes, reclaimable, at)| v1::SpaceEntry {
            incomplete: incomplete.contains(&ws),
            workspace_id: ws,
            bytes,
            reclaimable_bytes: reclaimable,
            scanned_at: at,
        })
        .collect();
    // Échec sans mesure d'avant : listé quand même, sans taille (`scanned_at` 0 : jamais mesuré).
    let missing: Vec<String> = live
        .into_iter()
        .filter(|ws| incomplete.contains(ws) && !items.iter().any(|e| &e.workspace_id == ws))
        .collect();
    items.extend(missing.into_iter().map(|ws| v1::SpaceEntry {
        workspace_id: ws,
        incomplete: true,
        ..Default::default()
    }));
    let total_bytes = items.iter().map(|e| e.bytes).fold(0, u64::saturating_add);
    Ok(v1::SpaceReport { items, total_bytes })
}

/// Passage quotidien : `START_DELAY` après le démarrage puis toutes les 24 h, chaque espace vivant jamais
/// mesuré ou mesuré il y a plus de 24 h. Un refus `db` (arrêt) arrête le passage.
pub(crate) async fn run(ctx: OpCtx) {
    let first = tokio::time::Instant::now() + START_DELAY;
    let mut every = tokio::time::interval_at(first, DAILY);
    // Jamais levé : seule l'opération `SpaceScan` s'annule.
    let (_never, mut cancel) = watch::channel(false);
    loop {
        every.tick().await;
        let due = match due(&ctx.projects, crate::db::now_ms()) {
            Ok(due) => due,
            Err(e) => {
                tracing::warn!(code = %e.code, "espace disque : passage quotidien sauté");
                continue;
            }
        };
        for ws in due {
            if let Err(e) = ctx
                .projects
                .upkeep
                .space
                .measure_one(&ctx, &ws, &mut cancel)
                .await
            {
                if stops(&e) {
                    break;
                }
                tracing::warn!(code = %e.code, "espace disque : mesure quotidienne en échec");
                ctx.projects.upkeep.space.mark_failed(&ws);
            }
        }
    }
}

/// Espaces vivants sans mesure, ou mesurés avant `now` − 24 h.
fn due(projects: &Projects, now: i64) -> Result<Vec<String>, v1::Error> {
    let scanned: HashMap<String, i64> = projects
        .db()
        .space_all()
        .map_err(db_err)?
        .into_iter()
        .map(|(ws, _, _, at)| (ws, at))
        .collect();
    let day = i64::try_from(DAILY.as_millis()).unwrap_or(i64::MAX);
    let mut ids = live(projects)?;
    ids.retain(|id| {
        scanned
            .get(id)
            .is_none_or(|&at| now.saturating_sub(at) >= day)
    });
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use tokio::sync::broadcast;

    use super::*;
    use crate::db::{GroupRow, WorkspaceRow};

    fn never() -> bool {
        false
    }

    fn run(root: &Path, exclude: &[PathBuf]) -> Measure {
        measure(root, exclude, Instant::now() + SCAN_LIMIT, &never)
    }

    /// Dossier du test (gardé) et son espace `<dossier>/space`, canonique.
    fn tmp() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        let space = root.join("space");
        fs::create_dir(&space).unwrap();
        (dir, root, space)
    }

    fn write(p: &Path, n: usize) {
        fs::write(p, vec![0x5a; n]).unwrap();
    }

    #[cfg(unix)]
    fn blk(p: &Path) -> u64 {
        use std::os::unix::fs::MetadataExt;
        fs::symlink_metadata(p).unwrap().blocks() * 512
    }

    fn whole(bytes: u64) -> Measure {
        Measure {
            bytes,
            reclaimable: bytes,
            incomplete: false,
        }
    }

    #[cfg(unix)]
    #[test]
    fn hard_links_counted_once() {
        let (_dir, _, space) = tmp();
        let a = space.join("a");
        write(&a, 64 * 1024);
        fs::hard_link(&a, space.join("b")).unwrap();
        assert!(blk(&a) >= 64 * 1024);
        assert_eq!(run(&space, &[]), whole(blk(&space) + blk(&a)));
    }

    #[cfg(unix)]
    #[test]
    fn outside_link_not_reclaimable() {
        let (_dir, root, space) = tmp();
        let a = space.join("a");
        write(&a, 64 * 1024);
        fs::hard_link(&a, root.join("dehors")).unwrap();
        let m = run(&space, &[]);
        assert_eq!(
            (m.bytes, m.reclaimable),
            (blk(&space) + blk(&a), blk(&space))
        );
        assert!(!m.incomplete);
    }

    /// Lien vers un gros fichier extérieur, vers le parent, et boucle : rien de suivi, rien de compté.
    #[cfg(unix)]
    #[test]
    fn symlinks_not_followed() {
        let (_dir, root, space) = tmp();
        write(&root.join("gros"), 1 << 20);
        std::os::unix::fs::symlink(root.join("gros"), space.join("lien")).unwrap();
        std::os::unix::fs::symlink(&root, space.join("parent")).unwrap();
        std::os::unix::fs::symlink(&space, space.join("boucle")).unwrap();
        assert_eq!(run(&space, &[]), whole(blk(&space)));
    }

    #[cfg(unix)]
    #[test]
    fn nested_worktree_excluded() {
        let (_dir, root, space) = tmp();
        let wt = space.join("wt");
        fs::create_dir(&wt).unwrap();
        write(&wt.join("f"), 64 * 1024);
        let listed = [
            space.clone(),
            wt.clone(),
            root.join("ailleurs"),
            root.clone(),
        ];
        let exclude = excludes(&space, &listed);
        assert_eq!(exclude, [wt]);
        assert_eq!(run(&space, &exclude), whole(blk(&space)));
    }

    #[cfg(unix)]
    #[test]
    fn pnpm_store_excluded() {
        let (_dir, _, space) = tmp();
        let nm = space.join("node_modules");
        fs::create_dir_all(nm.join(".pnpm")).unwrap();
        write(&nm.join(".pnpm").join("f"), 64 * 1024);
        write(&nm.join(".modules.yaml"), 10);
        let want = blk(&space) + blk(&nm) + blk(&nm.join(".modules.yaml"));
        assert_eq!(run(&space, &[]), whole(want));
    }

    #[test]
    fn deadline_marks_incomplete() {
        let (_dir, _, space) = tmp();
        write(&space.join("a"), 10);
        assert!(measure(&space, &[], Instant::now(), &never).incomplete);
    }

    #[test]
    fn stop_marks_incomplete() {
        let (_dir, _, space) = tmp();
        write(&space.join("a"), 10);
        let stop = || true;
        assert!(measure(&space, &[], Instant::now() + SCAN_LIMIT, &stop).incomplete);
    }

    #[cfg(unix)]
    #[test]
    fn linked_cap_marks_incomplete() {
        let (_dir, _, space) = tmp();
        for name in ["a", "b"] {
            write(&space.join(name), 4096);
            fs::hard_link(space.join(name), space.join(format!("{name}2"))).unwrap();
        }
        let limits = Limits {
            linked: 1,
            ..LIMITS
        };
        let m = walk(&space, &[], Instant::now() + SCAN_LIMIT, &never, &limits);
        assert!(m.incomplete);
        assert_eq!(m.bytes, blk(&space) + blk(&space.join("a")));
    }

    #[test]
    fn entries_cap_marks_incomplete() {
        let (_dir, _, space) = tmp();
        for name in ["a", "b", "c"] {
            write(&space.join(name), 10);
        }
        let limits = Limits {
            entries: 2,
            ..LIMITS
        };
        let m = walk(&space, &[], Instant::now() + SCAN_LIMIT, &never, &limits);
        assert!(m.incomplete);
    }

    /// Arbre plus profond que `MAX_DEPTH` : la mesure s'arrête à la profondeur, sans récursion.
    #[test]
    fn deep_nesting_marks_incomplete() {
        let (_dir, _, space) = tmp();
        let mut deep = space.clone();
        for _ in 0..MAX_DEPTH + 10 {
            deep.push("d");
        }
        fs::create_dir_all(&deep).unwrap();
        assert!(run(&space, &[]).incomplete);
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_dir_marks_incomplete() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, _, space) = tmp();
        let locked = space.join("ferme");
        fs::create_dir(&locked).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        // Superutilisateur : le dossier reste lisible, rien à vérifier.
        let readable = fs::read_dir(&locked).is_ok();
        let m = run(&space, &[]);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
        if !readable {
            assert!(m.incomplete);
            assert_eq!(m.bytes, blk(&space) + blk(&locked));
        }
    }

    /// Noms à caractères de contrôle ou invisibles : comptés comme les autres, jamais montrés.
    #[cfg(unix)]
    #[test]
    fn hidden_names_counted() {
        let (_dir, _, space) = tmp();
        let names = ["a\nb", "\u{202e}txt", "\u{1b}[31m", "\u{200b}", "-rf"];
        let mut want = blk(&space);
        for name in names {
            write(&space.join(name), 4096);
            want += blk(&space.join(name));
        }
        assert_eq!(run(&space, &[]), whole(want));
    }

    /// Windows : longueurs, sans déduplication des liens (décision 8).
    #[cfg(windows)]
    #[test]
    fn windows_sizes_by_length() {
        let (_dir, _, space) = tmp();
        write(&space.join("a"), 1000);
        fs::hard_link(space.join("a"), space.join("b")).unwrap();
        assert_eq!(run(&space, &[]), whole(2000));
    }

    /// Projets sur une base neuve avec l'espace dossier `w` à `space`.
    fn ctx_with(dir: &Path, space: &Path) -> OpCtx {
        let db = crate::db::open(&dir.join("nyris.db")).unwrap();
        db.group_upsert(&GroupRow {
            id: "g".into(),
            name: "G".into(),
            created_from: "manual".into(),
            ..Default::default()
        })
        .unwrap();
        db.workspace_upsert(&WorkspaceRow {
            id: "w".into(),
            group_id: Some("g".into()),
            path: space.display().to_string(),
            kind: "folder".into(),
            instance_id: "w-i".into(),
            origin: "nyris".into(),
            ..Default::default()
        })
        .unwrap();
        let projects = Projects::new(Arc::new(Mutex::new(db)), broadcast::channel(64).0);
        crate::projects::create::tests::ctx(&projects, dir)
    }

    /// Fin de l'opération `op`.
    async fn done(events: &mut broadcast::Receiver<v1::Event>, op: &str) -> v1::OperationDone {
        loop {
            if let Some(v1::event::Kind::OperationDone(d)) = events.recv().await.unwrap().kind
                && d.op_id == op
            {
                return d;
            }
        }
    }

    fn op_id(r: v1::response::Result) -> String {
        match r {
            v1::response::Result::OperationStarted(s) => s.op_id,
            other => panic!("{other:?}"),
        }
    }

    /// Une mesure qui ne peut rien ranger (arrêt commencé) finit sans erreur : aucune `space_scan` ne
    /// reste, cachée, dans l'instantané. Une `space_scan` interrompue (panique) se ferme.
    #[tokio::test]
    async fn failed_scan_closable() {
        let (dir, root, space) = tmp();
        let ctx = ctx_with(&root, &space);
        ctx.writes.close().await;
        let mut events = ctx.projects.events();
        let op = op_id(scan(&ctx, v1::SpaceScan::default()).unwrap());
        let d = done(&mut events, &op).await;
        assert!(matches!(
            d.outcome,
            Some(v1::operation_done::Outcome::Result(_))
        ));
        assert!(ctx.projects.operations.list().is_empty());
        assert!(ctx.projects.db().space_all().unwrap().is_empty());
        let lost = operations::start(
            &ctx.projects,
            v1::Operation {
                kind: "space_scan".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let id = lost.op_id.clone();
        drop(lost);
        assert!(ctx.projects.operations.list()[0].error.is_some());
        operations::cancel(&ctx.projects, &id).unwrap();
        assert!(ctx.projects.operations.list().is_empty());
        drop(dir);
    }

    /// Arrêt pendant une `space_scan` (qui attend son tour) : elle finit dans le délai de l'arrêt.
    #[tokio::test]
    async fn shutdown_during_space_scan_returns_within_budget() {
        let (_dir, root, space) = tmp();
        let ctx = ctx_with(&root, &space);
        let held = ctx.projects.upkeep.space.turn.lock().await;
        let mut events = ctx.projects.events();
        let op = op_id(scan(&ctx, v1::SpaceScan::default()).unwrap());
        let budget = Duration::from_secs(5);
        tokio::time::timeout(budget, async {
            operations::shutdown(&ctx).await;
            done(&mut events, &op).await;
        })
        .await
        .expect("arrêt dans le délai");
        assert!(ctx.projects.operations.list().is_empty());
        drop(held);
    }

    /// Mesure, ligne rangée, `UpkeepChanged{space}`, `disk_bytes` dans l'instantané.
    #[tokio::test]
    async fn scan_stores_and_announces() {
        let (_dir, root, space) = tmp();
        write(&space.join("a"), 64 * 1024);
        let ctx = ctx_with(&root, &space);
        let mut events = ctx.projects.events();
        let op = op_id(scan(&ctx, v1::SpaceScan::default()).unwrap());
        let mut announced = false;
        loop {
            match events.recv().await.unwrap().kind {
                Some(v1::event::Kind::UpkeepChanged(u)) => {
                    assert_eq!(
                        (u.kinds, u.workspace_ids),
                        (vec!["space".into()], vec!["w".into()])
                    );
                    announced = true;
                }
                Some(v1::event::Kind::OperationDone(d)) if d.op_id == op => break,
                _ => {}
            }
        }
        assert!(announced);
        let report = report(&ctx.projects).unwrap();
        assert_eq!(report.items.len(), 1);
        assert!(report.items[0].bytes >= 64 * 1024);
        assert_eq!(report.total_bytes, report.items[0].bytes);
        let snapshot = ctx.projects.snapshot(&HashMap::new()).unwrap();
        assert_eq!(
            snapshot.workspaces[0].disk_bytes,
            Some(report.items[0].bytes)
        );
    }

    /// Espace effacé : la mesure s'arrête à la première relecture, rien n'est rangé.
    #[tokio::test]
    async fn removed_workspace_stops_walk() {
        let (_dir, root, space) = tmp();
        let ctx = ctx_with(&root, &space);
        ctx.projects.db().workspace_delete("w").unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let m = walk_thread(
            &ctx.projects,
            "w",
            space,
            Vec::new(),
            stop.clone(),
            Walker::default(),
        )
        .await
        .unwrap();
        assert!(m.incomplete && stop.load(Ordering::Relaxed));
    }

    fn set_walker(ctx: &OpCtx, walk: fn(&Path, &[PathBuf], Instant, &dyn Fn() -> bool) -> Measure) {
        *ctx.projects.upkeep.space.walker.lock().unwrap() = Walker {
            walk,
            limit: Duration::from_millis(200),
        };
    }

    /// Parcours qui panique sur l'espace `w`, mesure les autres.
    fn panics_on_w(root: &Path, ex: &[PathBuf], d: Instant, stop: &dyn Fn() -> bool) -> Measure {
        let name = root.file_name().unwrap().to_string_lossy();
        assert!(!name.starts_with("space"), "parcours interrompu");
        measure(root, ex, d, stop)
    }

    /// Appel système bloqué (montage figé) : ne rend la main qu'une fois `stop` levé.
    fn blocked(_: &Path, _: &[PathBuf], _: Instant, stop: &dyn Fn() -> bool) -> Measure {
        while !stop() {
            std::thread::park_timeout(Duration::from_millis(10));
        }
        Measure::default()
    }

    /// Ajoute l'espace dossier `id` à `path`.
    fn add_space(ctx: &OpCtx, id: &str, path: &Path) {
        ctx.projects
            .db()
            .workspace_upsert(&WorkspaceRow {
                id: id.into(),
                group_id: Some("g".into()),
                path: path.display().to_string(),
                kind: "folder".into(),
                instance_id: format!("{id}-i"),
                origin: "nyris".into(),
                ..Default::default()
            })
            .unwrap();
    }

    /// Une mesure en échec : l'espace est noté `incomplete` (sa taille d'avant n'est plus montrée comme
    /// vraie), et les suivants sont mesurés.
    #[tokio::test]
    async fn failed_measure_marked_and_next_measured() {
        let (_dir, root, space) = tmp();
        let other = root.join("autre");
        fs::create_dir(&other).unwrap();
        write(&other.join("f"), 4096);
        let ctx = ctx_with(&root, &space);
        add_space(&ctx, "x", &other);
        // `y` n'a jamais été mesuré : son échec doit paraître quand même.
        let never = root.join("space2");
        fs::create_dir(&never).unwrap();
        add_space(&ctx, "y", &never);
        let old = Measure {
            bytes: 4096,
            reclaimable: 1024,
            incomplete: false,
        };
        ctx.projects.db().space_put("w", &old, 1).unwrap();
        set_walker(&ctx, panics_on_w);
        let mut events = ctx.projects.events();
        let op = op_id(scan(&ctx, v1::SpaceScan::default()).unwrap());
        done(&mut events, &op).await;
        let report = report(&ctx.projects).unwrap();
        let entry = |id: &str| report.items.iter().find(|e| e.workspace_id == id).cloned();
        // T7 m3 : l'ancienne taille n'est pas un minimum de l'actuelle ; montrée comme sans mesure (« — »).
        let w = entry("w").unwrap();
        assert_eq!(
            (w.incomplete, w.bytes, w.scanned_at),
            (true, 0, 0),
            "échec noté"
        );
        assert!(entry("x").is_some_and(|e| e.bytes >= 4096 && !e.incomplete));
        let y = entry("y").expect("échec sans mesure d'avant listé");
        assert_eq!((y.incomplete, y.bytes, y.scanned_at), (true, 0, 0));
        let snapshot = ctx.projects.snapshot(&HashMap::new()).unwrap();
        let w = snapshot.workspaces.iter().find(|w| w.id == "w").unwrap();
        assert_eq!(w.disk_bytes, None, "taille périmée cachée");
    }

    /// Un parcours bloqué dans un appel système : rendu à l'échéance (créneau et tour libérés), espace
    /// noté `incomplete`, `stop` levé pour que le fil sorte au retour de l'appel.
    #[tokio::test]
    async fn blocked_walk_released_at_deadline() {
        let (_dir, root, space) = tmp();
        let ctx = ctx_with(&root, &space);
        set_walker(&ctx, blocked);
        let mut events = ctx.projects.events();
        let op = op_id(scan(&ctx, v1::SpaceScan::default()).unwrap());
        tokio::time::timeout(Duration::from_secs(5), done(&mut events, &op))
            .await
            .expect("mesure rendue à l'échéance");
        assert!(ctx.projects.upkeep.space.incomplete().contains("w"));
        assert!(
            ctx.projects.upkeep.space.turn.try_lock().is_ok(),
            "tour rendu"
        );
    }

    /// Démon qui vient de démarrer (démon de test compris) : aucun passage quotidien avant `START_DELAY`.
    #[tokio::test(start_paused = true)]
    async fn daily_pass_waits_after_start() {
        let (_dir, root, space) = tmp();
        let ctx = ctx_with(&root, &space);
        // Une mesure commencée resterait en cours (tour pris) jusqu'à la fin du test.
        *ctx.projects.upkeep.space.walker.lock().unwrap() = Walker {
            walk: blocked,
            limit: DAILY,
        };
        let pass = tokio::spawn(super::run(ctx.clone()));
        tokio::time::sleep(START_DELAY - Duration::from_secs(1)).await;
        assert!(
            ctx.projects.upkeep.space.turn.try_lock().is_ok(),
            "mesure lancée"
        );
        pass.abort();
    }

    /// Passage quotidien : jamais mesuré, ou il y a plus de 24 h.
    #[test]
    fn daily_pass_picks_stale() {
        let (_dir, root, space) = tmp();
        let ctx = ctx_with(&root, &space);
        let day = 24 * 3600 * 1000;
        assert_eq!(due(&ctx.projects, day).unwrap(), ["w"]);
        let m = Measure::default();
        ctx.projects.db().space_put("w", &m, 10).unwrap();
        assert!(due(&ctx.projects, day).unwrap().is_empty());
        assert_eq!(due(&ctx.projects, day + 10).unwrap(), ["w"]);
    }
}
