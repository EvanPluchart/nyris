//! Ports à l'écoute par espace : scan toutes les 30 s tant qu'une fenêtre montre un espace, 1 s après
//! qu'une URL locale paraît dans un terminal ou après un arrêt ; recul après un scan en échec.
//! `UpkeepChanged{ports}` seulement si le résultat change ; instantané republié si les ports d'un espace
//! changent. `PortKill` n'arrête qu'un processus du dernier scan, sous la même identité.
//!
//! Recul repris d'Orca (commit aa011193), Copyright (c) 2026 Lovecast Inc., licence MIT (voir
//! `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`) : `src/main/ports/
//! workspace-port-scan-timeout-backoff.ts`.

pub(crate) mod attribute;
pub(crate) mod identity;
pub(crate) mod scan;

use std::collections::{BTreeSet, HashMap};
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use nyris_protocol::upkeep::PORTS_MAX;
use nyris_protocol::v1;
use tokio::sync::Notify;
use tokio::time::Instant;

use crate::projects::{Projects, err};
use scan::{Listener, ScanError};

/// Cadence tant qu'une fenêtre est visible.
const EVERY: Duration = Duration::from_secs(30);
/// Relecture après une URL locale ou un arrêt.
const SOON: Duration = Duration::from_secs(1);
/// Premier recul après un scan en échec, doublé jusqu'à `BACKOFF_MAX`.
const BACKOFF_FIRST: Duration = Duration::from_secs(60);
const BACKOFF_MAX: Duration = Duration::from_secs(300);

/// Recul après un scan trop long ou en échec : 60 s, doublé jusqu'à 5 min, remis à zéro au succès.
#[derive(Debug, Default)]
pub(crate) struct Backoff {
    delay: Option<Duration>,
}

impl Backoff {
    /// Échec à `now` : instant avant lequel on ne relit pas.
    pub(crate) fn record_timeout(&mut self, now: Instant) -> Instant {
        let delay = self
            .delay
            .map_or(BACKOFF_FIRST, |d| (d * 2).min(BACKOFF_MAX));
        self.delay = Some(delay);
        now + delay
    }

    pub(crate) fn success(&mut self) {
        self.delay = None;
    }
}

/// Dernier résultat.
#[derive(Default)]
struct Last {
    ports: v1::Ports,
    /// Ports de chaque espace, triés (`Workspace.ports`).
    by_space: HashMap<String, Vec<u32>>,
}

/// Service des ports, global (`Upkeep::ports`).
#[derive(Default)]
pub(crate) struct PortService {
    last: Mutex<Last>,
    /// Un scan à la fois ; le recul et son échéance.
    turn: tokio::sync::Mutex<(Backoff, Option<Instant>)>,
    /// Relecture dans `SOON` (après un arrêt).
    soon: Notify,
}

impl PortService {
    fn last(&self) -> MutexGuard<'_, Last> {
        self.last.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Ports de l'espace `ws` au dernier scan.
    pub(crate) fn ports_of(&self, ws: &str) -> Vec<u32> {
        self.last().by_space.get(ws).cloned().unwrap_or_default()
    }

    /// Identités des processus à l'écoute de l'espace `ws` au dernier scan.
    pub(crate) fn procs_of(&self, ws: &str) -> Vec<identity::ProcId> {
        let last = self.last();
        let of = last.ports.items.iter().filter(|p| p.workspace_id == ws);
        of.map(|p| identity::ProcId {
            pid: p.pid,
            start: p.start,
        })
        .collect()
    }

    /// Dernier résultat, limité à l'espace `ws` s'il n'est pas vide.
    fn ports(&self, ws: &str) -> v1::Ports {
        let mut ports = self.last().ports.clone();
        if !ws.is_empty() {
            ports.items.retain(|p| p.workspace_id == ws);
        }
        ports
    }

    /// Relit les ports par `scan`, sauf pendant un recul ; rend le résultat retenu.
    pub(crate) async fn refresh<F, Fut>(&self, projects: &Projects, scan: &F)
    where
        F: Fn() -> Fut,
        Fut: Future<Output = Result<Vec<Listener>, ScanError>>,
    {
        let mut turn = self.turn.lock().await;
        let now = Instant::now();
        if turn.1.is_some_and(|until| now < until) {
            return;
        }
        match scan().await {
            Ok(found) => {
                turn.0.success();
                turn.1 = None;
                let ports = attributed(projects, found, identity::start_of);
                self.store(projects, ports);
            }
            Err(e) => {
                let until = turn.0.record_timeout(now);
                turn.1 = Some(until);
                tracing::warn!(error = ?e, "scan des ports en échec, recul jusqu'à {until:?}");
                let left = until.saturating_duration_since(now).as_millis();
                self.last().ports.backoff_until =
                    crate::db::now_ms().saturating_add(i64::try_from(left).unwrap_or(i64::MAX));
            }
        }
    }

    /// Retient `ports` : `UpkeepChanged{ports}` s'il change, instantané republié si les ports d'un
    /// espace changent.
    fn store(&self, projects: &Projects, ports: v1::Ports) {
        let mut by_space: HashMap<String, Vec<u32>> = HashMap::new();
        for p in &ports.items {
            by_space
                .entry(p.workspace_id.clone())
                .or_default()
                .push(p.port);
        }
        for list in by_space.values_mut() {
            list.sort_unstable();
            list.dedup();
        }
        let (changed, spaces_changed) = {
            let mut last = self.last();
            let changed: BTreeSet<String> = touched(&last.ports.items, &ports.items);
            let spaces_changed = last.by_space != by_space;
            last.ports = ports;
            last.by_space = by_space;
            (changed, spaces_changed)
        };
        if !changed.is_empty() {
            projects.publish(v1::event::Kind::UpkeepChanged(v1::UpkeepChanged {
                kinds: vec!["ports".into()],
                workspace_ids: changed.into_iter().collect(),
                ..Default::default()
            }));
        }
        if spaces_changed {
            projects.changed();
        }
    }

    /// `PortKill` : seulement un PID du dernier scan, sous la même identité, relue juste avant le signal.
    /// PID hors table, ≤ 1 ou du démon : `invalid_argument` ; identité changée : `not_found`.
    pub(crate) fn kill(&self, req: &v1::PortKill) -> Result<(), v1::Error> {
        identity::target(req.pid)?;
        let known = self
            .last()
            .ports
            .items
            .iter()
            .find(|p| p.pid == req.pid)
            .map(|p| p.start);
        match known {
            None => {
                return Err(err(
                    "invalid_argument",
                    format!("PID {} : aucun port d'espace", req.pid),
                ));
            }
            Some(start) if start != req.start => {
                return Err(err("not_found", format!("process gone: {}", req.pid)));
            }
            Some(_) => {}
        }
        identity::terminate(identity::ProcId {
            pid: req.pid,
            start: req.start,
        })?;
        self.soon.notify_one();
        Ok(())
    }
}

/// Espaces dont la liste de ports a changé entre `old` et `new` (ajout, retrait, autre processus).
fn touched(old: &[v1::Port], new: &[v1::Port]) -> BTreeSet<String> {
    let key = |p: &v1::Port| (p.workspace_id.clone(), p.port, p.pid, p.start);
    let old: BTreeSet<_> = old.iter().map(key).collect();
    let new: BTreeSet<_> = new.iter().map(key).collect();
    old.symmetric_difference(&new)
        .map(|k| k.0.clone())
        .collect()
}

/// Espaces vivants : (identifiant, chemin) résolu, et tel que rangé s'il diffère (une ligne de commande
/// garde le chemin non résolu).
fn spaces(projects: &Projects) -> Vec<(String, PathBuf)> {
    let rows = match projects.db().workspaces() {
        Ok(rows) => rows,
        Err(e) => {
            tracing::warn!(error = %e, "ports : espaces illisibles");
            return Vec::new();
        }
    };
    let mut spaces = Vec::new();
    for w in rows
        .into_iter()
        .filter(|w| w.gone_at.is_none() && !w.path.is_empty())
    {
        let stored = PathBuf::from(&w.path);
        let resolved = attribute::resolve(&stored);
        if resolved != stored {
            spaces.push((w.id.clone(), stored));
        }
        spaces.push((w.id, resolved));
    }
    spaces
}

/// Les écouteurs attribués à un espace, avec l'identité de leur processus ; `PORTS_MAX` au plus.
/// `start_of` relit le départ après les preuves.
fn attributed(
    projects: &Projects,
    found: Vec<Listener>,
    start_of: impl Fn(u32) -> Option<u64>,
) -> v1::Ports {
    let spaces = spaces(projects);
    let mut items: Vec<v1::Port> = found
        .into_iter()
        .filter_map(|l| {
            let (workspace_id, matched_by) = attribute::attribute(&l, &spaces)?;
            // Parti entre-temps, ou PID réattribué pendant le scan (départ changé depuis la lecture
            // d'avant les preuves) : rien à montrer ni à arrêter.
            let start = start_of(l.pid).filter(|&s| l.start == Some(s))?;
            Some(v1::Port {
                workspace_id,
                port: u32::from(l.port),
                address: l.address,
                pid: l.pid,
                start,
                process: l.process,
                command: l.command.unwrap_or_default(),
                matched_by: matched_by.into(),
            })
        })
        .collect();
    items.sort_by(|a, b| (&a.workspace_id, a.port, a.pid).cmp(&(&b.workspace_id, b.port, b.pid)));
    let truncated = items.len() > PORTS_MAX;
    items.truncate(PORTS_MAX);
    v1::Ports {
        items,
        scanned_at: crate::db::now_ms(),
        backoff_until: 0,
        truncated,
    }
}

/// `PortsList` : relu d'abord si `rescan` (sauf recul), limité à l'espace demandé.
pub(crate) async fn list(projects: &Projects, req: v1::PortsList) -> v1::Ports {
    let service = &projects.upkeep.ports;
    if req.rescan {
        service.refresh(projects, &scan::scan).await;
    }
    service.ports(&req.workspace_id)
}

/// Tâche du service : 30 s tant qu'un espace est montré, `SOON` après une URL locale (`local_url`) ou
/// un arrêt.
pub(crate) async fn run<F, Fut>(projects: Arc<Projects>, local_url: Arc<Notify>, scan: F)
where
    F: Fn() -> Fut,
    Fut: Future<Output = Result<Vec<Listener>, ScanError>>,
{
    let service = &projects.upkeep.ports;
    let mut every = tokio::time::interval(EVERY);
    every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let soon = tokio::select! {
            _ = every.tick() => {
                if !super::visible(&projects) {
                    continue;
                }
                false
            }
            () = local_url.notified() => true,
            () = service.soon.notified() => true,
        };
        if soon {
            tokio::time::sleep(SOON).await;
        }
        service.refresh(&projects, &scan).await;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tokio::sync::broadcast;

    use super::*;

    fn projects_in(dir: &std::path::Path) -> Arc<Projects> {
        let db = crate::db::open(&dir.join("nyris.db")).unwrap();
        Projects::new(Arc::new(Mutex::new(db)), broadcast::channel(64).0)
    }

    type Scanned = std::future::Ready<Result<Vec<Listener>, ScanError>>;

    /// Scanner compté qui rend `found`.
    fn counted(found: Vec<Listener>) -> (Arc<AtomicUsize>, impl Fn() -> Scanned) {
        let n = Arc::new(AtomicUsize::new(0));
        let seen = n.clone();
        (n, move || {
            seen.fetch_add(1, Ordering::SeqCst);
            std::future::ready(Ok(found.clone()))
        })
    }

    #[test]
    fn backoff_60s_to_5min() {
        let now = Instant::now();
        let mut b = Backoff::default();
        let delays: Vec<u64> = (0..5)
            .map(|_| (b.record_timeout(now) - now).as_secs())
            .collect();
        assert_eq!(delays, [60, 120, 240, 300, 300]);
        b.success();
        assert_eq!((b.record_timeout(now) - now).as_secs(), 60);
    }

    /// Aucun scan tant que rien n'est montré ; un toutes les 30 s ensuite.
    #[tokio::test(start_paused = true)]
    async fn cadence_30s_only_when_visible() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        let (n, scan) = counted(Vec::new());
        let task = tokio::spawn(run(projects.clone(), Arc::new(Notify::new()), scan));
        tokio::time::sleep(Duration::from_secs(95)).await;
        assert_eq!(n.load(Ordering::SeqCst), 0);
        projects.active.lock().unwrap().insert(1, "w".into());
        tokio::time::sleep(Duration::from_secs(30)).await;
        assert_eq!(n.load(Ordering::SeqCst), 1);
        tokio::time::sleep(Duration::from_secs(30)).await;
        assert_eq!(n.load(Ordering::SeqCst), 2);
        task.abort();
    }

    /// Une URL locale dans un terminal : relecture 1 s après, pas avant, même sans espace montré.
    #[tokio::test(start_paused = true)]
    async fn local_url_rescans_after_1s() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        let (n, scan) = counted(Vec::new());
        let url = Arc::new(Notify::new());
        let task = tokio::spawn(run(projects.clone(), url.clone(), scan));
        tokio::time::sleep(Duration::from_secs(2)).await;
        url.notify_one();
        tokio::time::sleep(Duration::from_millis(999)).await;
        assert_eq!(n.load(Ordering::SeqCst), 0);
        tokio::time::sleep(Duration::from_millis(2)).await;
        assert_eq!(n.load(Ordering::SeqCst), 1);
        task.abort();
    }

    /// Même résultat deux fois : un seul `UpkeepChanged` et un seul `ProjectsChanged`. Port retiré :
    /// de nouveau les deux, pour cet espace.
    #[tokio::test]
    async fn unchanged_result_is_silent() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        let space = dir.path().join("space");
        std::fs::create_dir(&space).unwrap();
        {
            let db = projects.db();
            db.group_upsert(&crate::db::GroupRow {
                id: "g".into(),
                name: "G".into(),
                created_from: "manual".into(),
                ..Default::default()
            })
            .unwrap();
            db.workspace_upsert(&crate::db::WorkspaceRow {
                id: "w".into(),
                group_id: Some("g".into()),
                path: space.display().to_string(),
                kind: "folder".into(),
                instance_id: "i".into(),
                origin: "nyris".into(),
                ..Default::default()
            })
            .unwrap();
        }
        // Preuve que le scanner de la plateforme rend : sous Windows l'image seule, jamais le dossier
        // courant. Chemins réels : un chemin absent ne se résout pas (8.3 `RUNNER~1` gardé).
        let src = space.join("src");
        std::fs::create_dir(&src).unwrap();
        let image = src.join("server.exe");
        std::fs::write(&image, b"").unwrap();
        let me = Listener {
            pid: std::process::id(),
            port: 4321,
            address: "127.0.0.1".into(),
            process: "test".into(),
            cwd: (!cfg!(windows)).then_some(src),
            image: cfg!(windows).then_some(image),
            start: identity::start_of(std::process::id()),
            ..Listener::default()
        };
        let evidence = if cfg!(windows) { "image" } else { "cwd" };
        let mut events = projects.events();
        let service = &projects.upkeep.ports;
        let kinds = |events: &mut broadcast::Receiver<v1::Event>| {
            let mut kinds = Vec::new();
            while let Ok(e) = events.try_recv() {
                kinds.push(match e.kind {
                    Some(v1::event::Kind::UpkeepChanged(u)) => {
                        format!("upkeep {:?} {:?}", u.kinds, u.workspace_ids)
                    }
                    Some(v1::event::Kind::ProjectsChanged(_)) => "projects".into(),
                    other => format!("{other:?}"),
                });
            }
            kinds
        };
        let (_, found) = counted(vec![me.clone()]);
        service.refresh(&projects, &found).await;
        assert_eq!(
            kinds(&mut events),
            [r#"upkeep ["ports"] ["w"]"#, "projects"]
        );
        assert_eq!(service.ports_of("w"), [4321]);
        let listed = service.ports("");
        assert_eq!(listed.items.len(), 1);
        let p = &listed.items[0];
        assert_eq!(
            (p.matched_by.as_str(), p.pid),
            (evidence, std::process::id())
        );
        assert_eq!(Some(p.start), identity::start_of(std::process::id()));
        service.refresh(&projects, &found).await;
        assert!(kinds(&mut events).is_empty());
        let (_, empty) = counted(Vec::new());
        service.refresh(&projects, &empty).await;
        assert_eq!(
            kinds(&mut events),
            [r#"upkeep ["ports"] ["w"]"#, "projects"]
        );
        assert!(service.ports_of("w").is_empty());
    }

    /// PID réattribué entre les deux lectures du départ (avant et après les preuves), ou parti : écarté,
    /// donc jamais arrêtable. Même départ : gardé.
    #[test]
    fn reassigned_pid_during_scan_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        let space = dir.path().join("space");
        std::fs::create_dir(&space).unwrap();
        {
            let db = projects.db();
            db.group_upsert(&crate::db::GroupRow {
                id: "g".into(),
                name: "G".into(),
                created_from: "manual".into(),
                ..Default::default()
            })
            .unwrap();
            db.workspace_upsert(&crate::db::WorkspaceRow {
                id: "w".into(),
                group_id: Some("g".into()),
                path: space.display().to_string(),
                kind: "folder".into(),
                instance_id: "i".into(),
                origin: "nyris".into(),
                ..Default::default()
            })
            .unwrap();
        }
        let listener = |start| Listener {
            pid: 4242,
            port: 3000,
            cwd: Some(space.clone()),
            start,
            ..Listener::default()
        };
        let kept =
            |l: Listener, now: Option<u64>| attributed(&projects, vec![l], |_| now).items.len();
        assert_eq!(kept(listener(Some(5)), Some(5)), 1);
        assert_eq!(kept(listener(Some(5)), Some(6)), 0, "PID réattribué");
        assert_eq!(kept(listener(Some(5)), None), 0, "parti");
        assert_eq!(kept(listener(None), Some(5)), 0, "départ jamais lu");
    }

    /// Recul : pas de scan avant l'échéance, `backoff_until` posé ; le résultat d'avant reste.
    #[tokio::test(start_paused = true)]
    async fn failed_scan_backs_off() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        let service = &projects.upkeep.ports;
        let n = AtomicUsize::new(0);
        let failing = || {
            n.fetch_add(1, Ordering::SeqCst);
            std::future::ready(Err(ScanError::TimedOut))
        };
        service.refresh(&projects, &failing).await;
        service.refresh(&projects, &failing).await;
        assert_eq!(n.load(Ordering::SeqCst), 1);
        assert!(service.ports("").backoff_until > 0);
        tokio::time::sleep(BACKOFF_FIRST).await;
        service.refresh(&projects, &failing).await;
        assert_eq!(n.load(Ordering::SeqCst), 2);
    }

    /// PID hors table, ≤ 1, `u32::MAX` (qui deviendrait -1) : refusés avant tout appel système, même
    /// présents dans la table ; identité périmée : `not_found`.
    #[test]
    fn kill_needs_attributed_identity() {
        let service = PortService::default();
        let port = |pid, start| v1::Port {
            workspace_id: "w".into(),
            pid,
            start,
            ..Default::default()
        };
        service.last().ports.items = vec![port(u32::MAX, 7), port(1, 7), port(424_242, 7)];
        let code = |pid, start| service.kill(&v1::PortKill { pid, start }).unwrap_err().code;
        assert_eq!(code(u32::MAX, 7), "invalid_argument");
        assert_eq!(code(1, 7), "invalid_argument");
        assert_eq!(code(0, 7), "invalid_argument");
        assert_eq!(code(std::process::id(), 7), "invalid_argument");
        assert_eq!(code(424_243, 7), "invalid_argument");
        assert_eq!(code(424_242, 8), "not_found");
    }
}
