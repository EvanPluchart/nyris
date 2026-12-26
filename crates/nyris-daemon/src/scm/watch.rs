//! Cadence des relectures de statut, veille des arbres de travail et récupération périodique (spec J5
//! §5.3). Valeurs d'Orca (MIT, commit `aa011193` :
//! `src/renderer/src/components/right-sidebar/source-control/sync/use-worktree-git-status-observation.ts:42-51`,
//! `src/renderer/src/lib/source-control/refresh/coalesced-poll-runner.ts:26`), code écrit pour Nyris.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::{broadcast, mpsc};
use tokio::task::{JoinHandle, JoinSet};

use super::admission::Queue;
use super::exec::{GitCmd, Kind};
use super::status::{read_status, status_lock};
use crate::projects::Projects;
use crate::terminals::Terminals;

/// Anti-rebond des événements de l'arbre : la première relecture part 125 ms après le premier.
const EVENT_DEBOUNCE: Duration = Duration::from_millis(125);
/// Au moins entre deux relectures d'un espace.
const MIN_GAP: Duration = Duration::from_secs(3);
/// Recul au plus après une relecture lente.
const MAX_GAP: Duration = Duration::from_secs(5 * 60);
/// Relecture de sûreté : espace montré, à terminal vivant, autre.
const SHOWN_SAFETY: Duration = Duration::from_secs(60);
const LIVE_SAFETY: Duration = Duration::from_secs(2 * 60);
const IDLE_SAFETY: Duration = Duration::from_secs(15 * 60);
/// Relecture automatique suspendue (`truncated`) : rien avant un geste.
const SUSPENDED: Duration = Duration::from_secs(365 * 24 * 3600);
/// Résumé republié (`ProjectsChanged`) au plus une fois par…
const SUMMARY_GAP: Duration = Duration::from_secs(2);
/// Événements de l'arbre en attente ; au-delà, perdus et remplacés par une relecture de chaque arbre.
const TREE_EVENTS: usize = 1024;
/// `git.auto_fetch_min` par défaut.
const AUTO_FETCH_MIN: f64 = 10.0;

/// Cadence des relectures d'un espace (pure : l'horloge est passée).
#[derive(Debug, Clone)]
pub(crate) struct Cadence {
    born: Instant,
    /// Fin de la dernière relecture.
    last: Option<Instant>,
    /// Intervalle au moins depuis `last` : `max(3 s, min(durée, 5 min))`.
    gap: Duration,
    /// Premier événement pas encore couvert par une relecture.
    event: Option<Instant>,
    pub shown: bool,
    pub live: bool,
    /// Plus de 1 000 entrées : plus de relecture automatique avant `resume`.
    pub suspended: bool,
}

impl Cadence {
    /// Espace neuf : relu dès `now`.
    pub(crate) fn new(now: Instant) -> Cadence {
        Cadence {
            born: now,
            last: None,
            gap: MIN_GAP,
            event: None,
            shown: false,
            live: false,
            suspended: false,
        }
    }

    /// Un changement dans l'arbre ou dans `.git` : relecture 125 ms après le premier non couvert.
    pub(crate) fn on_event(&mut self, now: Instant) {
        self.event.get_or_insert(now);
    }

    fn safety(&self) -> Duration {
        if self.shown {
            SHOWN_SAFETY
        } else if self.live {
            LIVE_SAFETY
        } else {
            IDLE_SAFETY
        }
    }

    /// Prochaine relecture : `gap` au moins après la dernière, plus tôt sur événement que la sûreté.
    pub(crate) fn next_due(&self) -> Instant {
        let Some(last) = self.last else {
            return self.born;
        };
        if self.suspended {
            return last + SUSPENDED;
        }
        let periodic = last + self.safety().max(self.gap);
        match self.event {
            Some(e) => (e + EVENT_DEBOUNCE).max(last + self.gap).min(periodic),
            None => periodic,
        }
    }

    /// Relecture finie à `now`, après `took` : les événements d'avant son début sont couverts.
    pub(crate) fn finished(&mut self, now: Instant, took: Duration) {
        let started = now.checked_sub(took).unwrap_or(now);
        if self.event.is_some_and(|e| e <= started) {
            self.event = None;
        }
        self.last = Some(now);
        self.gap = MIN_GAP.max(took.min(MAX_GAP));
    }

    /// Geste de l'utilisateur : la relecture automatique reprend.
    pub(crate) fn resume(&mut self) {
        self.suspended = false;
    }
}

/// L'arbre de l'espace est surveillé récursivement : montré, ou à terminal vivant hors de Linux (inotify
/// prend une surveillance par dossier, et `node_modules` en épuise la limite).
pub(crate) fn wants_tree_watch(os: &str, shown: bool, live: bool) -> bool {
    shown || (live && os != "linux")
}

/// Veille récursive des arbres de travail : une surveillance par espace voulu, retirée dès qu'il ne l'est
/// plus (oublié, parti, plus montré).
pub(crate) struct TreeWatch {
    watcher: Option<notify::RecommendedWatcher>,
    /// Arbre canonique (les événements arrivent sous ce chemin) → espace.
    trees: HashMap<PathBuf, String>,
}

impl TreeWatch {
    /// Chaque chemin touché part dans `tx` ; file pleine ou débordement : `lost`.
    fn new(tx: mpsc::Sender<PathBuf>, lost: Arc<AtomicBool>) -> TreeWatch {
        let watcher =
            notify::recommended_watcher(move |e: notify::Result<notify::Event>| match e {
                Ok(e) if e.need_rescan() => lost.store(true, Ordering::SeqCst),
                Ok(e) if matches!(e.kind, notify::EventKind::Access(_)) => {}
                Ok(e) => {
                    for path in e.paths {
                        if tx.try_send(path).is_err() {
                            lost.store(true, Ordering::SeqCst);
                        }
                    }
                }
                Err(_) => lost.store(true, Ordering::SeqCst),
            });
        let watcher = watcher
            .inspect_err(|e| tracing::warn!("veille des arbres : {e}"))
            .ok();
        TreeWatch {
            watcher,
            trees: HashMap::new(),
        }
    }

    /// Surveille exactement `wanted` (espace → arbre).
    fn arm(&mut self, wanted: &HashMap<String, PathBuf>) {
        let Some(watcher) = self.watcher.as_mut() else {
            return;
        };
        use notify::Watcher;
        let wanted: HashMap<PathBuf, String> = wanted
            .iter()
            .filter_map(|(id, p)| Some((std::fs::canonicalize(p).ok()?, id.clone())))
            .collect();
        self.trees.retain(|path, id| {
            let keep = wanted.get(path) == Some(id);
            if !keep {
                let _ = watcher.unwatch(path);
            }
            keep
        });
        for (path, id) in wanted {
            if self.trees.contains_key(&path) {
                continue;
            }
            match watcher.watch(&path, notify::RecursiveMode::Recursive) {
                Ok(()) => {
                    self.trees.insert(path, id);
                }
                Err(e) => tracing::warn!("veille de {} : {e}", path.display()),
            }
        }
    }

    /// Espace de `path` : l'arbre le plus profond qui le contient ; rien sous `.git` (la veille de
    /// `discovery` le couvre) ni pour un fichier `*.lock`.
    fn owner(&self, path: &Path) -> Option<&str> {
        if path.extension().is_some_and(|x| x == "lock") {
            return None;
        }
        let (tree, id) = self
            .trees
            .iter()
            .filter(|(tree, _)| path.starts_with(tree))
            .max_by_key(|(tree, _)| tree.as_os_str().len())?;
        let rel = path.strip_prefix(tree).ok()?;
        let in_git = rel
            .components()
            .next()
            .is_some_and(|c| c.as_os_str() == ".git");
        (!in_git).then_some(id.as_str())
    }

    fn ids(&self) -> impl Iterator<Item = &String> {
        self.trees.values()
    }
}

/// Période de la récupération (`git.auto_fetch_min` de `settings.json`, minutes, décimales permises ;
/// 10 par défaut) ; `None` : jamais (0 ou moins).
fn auto_fetch_every(settings: &Path) -> Option<Duration> {
    let git = crate::terminals::shell::settings_object(settings, "git");
    let min = git
        .and_then(|g| g.get("auto_fetch_min")?.as_f64())
        .unwrap_or(AUTO_FETCH_MIN);
    (min > 0.0).then(|| Duration::from_secs_f64(min * 60.0))
}

/// Espace suivi par la cadence.
struct Tracked {
    path: PathBuf,
    checkout_id: String,
    cadence: Cadence,
    /// Une relecture en vol au plus.
    running: bool,
}

/// Relectures en vol au plus : la capacité de la file `Status`. Plus, elles y vieilliraient et passeraient
/// devant les gestes (`admission`).
const READS_MAX: usize = 2;
/// Récupérations en vol au plus : une place réseau reste aux gestes (`NET_CAP` vaut 3).
const FETCHES_MAX: usize = 2;

/// Relectures à lancer : dues, pas en vol, au plus `READS_MAX` en vol en tout ; espaces montrés d'abord,
/// puis les plus en retard.
fn due_reads(spaces: &HashMap<String, Tracked>, now: Instant) -> Vec<String> {
    let running = spaces.values().filter(|t| t.running).count();
    let mut due: Vec<(&String, &Tracked)> = spaces
        .iter()
        .filter(|(_, t)| !t.running && t.cadence.next_due() <= now)
        .collect();
    due.sort_by_key(|(_, t)| (!t.cadence.shown, t.cadence.next_due()));
    let free = READS_MAX.saturating_sub(running);
    due.into_iter()
        .take(free)
        .map(|(id, _)| id.clone())
        .collect()
}

/// Fin d'une tâche de fond.
pub(super) enum Done {
    Read {
        id: String,
        took: Duration,
        truncated: bool,
    },
    Fetch(String),
}

/// Relecture de fond de l'espace `id` : relevé de l'emplacement, puis statut neutralisé, tous deux sous
/// `status_lock` : `git status` tourne toujours sous le relevé de la même section.
pub(super) async fn reread(
    projects: Arc<Projects>,
    id: String,
    path: PathBuf,
    checkout_id: String,
) -> Done {
    let start = Instant::now();
    let read = async {
        let held = status_lock(&path).await?;
        let r = super::read_location(&projects, path.clone(), checkout_id.clone(), Queue::Status)
            .await?;
        let prev = projects.scm.status_of(&id);
        let status = read_status(&path, true, &r.neutral, prev.as_ref(), &held).await?;
        drop(held);
        Ok::<_, nyris_protocol::v1::Error>(projects.scm.record(
            &projects,
            &id,
            &checkout_id,
            status,
        ))
    };
    let truncated = match read.await {
        Ok(s) => s.truncated,
        Err(e) => {
            tracing::debug!(workspace = %id, code = %e.code, "statut non relu : {}", e.message);
            false
        }
    };
    Done::Read {
        id,
        took: start.elapsed(),
        truncated,
    }
}

/// Récupération périodique de l'emplacement `checkout_id` (`path`) : `fetch --prune --quiet`, file
/// `Background`, emplacement approuvé seulement, crochets coupés quand même (`config::hooks_off`). Échec
/// silencieux. Aucune `Operation` : elle ne touche pas l'arbre. `status_lock` tenu le temps du relevé et
/// de la commande (environnement, `GIT_CONFIG_COUNT`), rendu avant le réseau : un geste n'attend jamais
/// une récupération lente.
pub(super) async fn fetch(projects: Arc<Projects>, checkout_id: String, path: PathBuf) -> Done {
    let fetched = async {
        let held = status_lock(&path).await?;
        let r = super::read_location(&projects, path.clone(), checkout_id.clone(), Queue::Status)
            .await?;
        // Approuvé seulement : sa configuration de transport (mandataire, TLS) est celle qu'on a approuvée.
        if !r.approved {
            return Ok(());
        }
        // Un tirer y serait refusé (inclusion dans un arbre) : la configuration peut changer sous un
        // processus extérieur, pas de récupération de fond non plus. Relevé de cette section.
        let main = Some(path.as_path());
        let refused =
            super::remote::includes_in_tree(&path, main, &r.classified, &r.neutral, false).await;
        if refused.is_err() {
            return Ok(());
        }
        // Jamais dans les sous-modules : leur configuration et leurs crochets ne sont pas relevés.
        let args = ["fetch", "--prune", "--quiet", "--no-recurse-submodules"];
        let mut cmd = GitCmd::new(&path, Queue::Background, Kind::Net, &args);
        r.neutral.apply(&mut cmd);
        cmd.config.extend(super::config::hooks_off(&r.classified));
        // ponytail: fenêtre admise entre le relevé et la lecture de la configuration par git : un geste de
        // Nyris qui change la configuration (tirer, amont) relève sous ce verrou, un processus extérieur ne le
        // prend jamais (même course que git avec lui-même). Tenir le verrou pendant le réseau la fermerait
        // pour les gestes, au prix d'un « occupé » derrière chaque récupération lente.
        drop(held);
        cmd.run(None, |_| {}).await.map(drop)
    };
    if let Err(e) = fetched.await {
        tracing::debug!(checkout = %checkout_id, code = %e.code, "récupération périodique : {}", e.message);
    }
    Done::Fetch(checkout_id)
}

/// Espaces git vivants (espace → (arbre, emplacement)).
fn git_spaces(projects: &Projects) -> HashMap<String, (PathBuf, String)> {
    let db = projects.db();
    let (Ok(workspaces), Ok(checkouts), Ok(list)) =
        (db.workspaces(), db.checkouts(), db.projects())
    else {
        return HashMap::new();
    };
    let git: HashSet<String> = list
        .into_iter()
        .filter(|p| p.kind != "folder")
        .map(|p| p.id)
        .collect();
    let git_checkouts: HashSet<String> = checkouts
        .into_iter()
        .filter(|c| git.contains(&c.project_id))
        .map(|c| c.id)
        .collect();
    workspaces
        .into_iter()
        .filter(|w| w.gone_at.is_none() && w.kind != "folder")
        .filter_map(|w| {
            let c = w.checkout_id.filter(|c| git_checkouts.contains(c))?;
            Some((w.id, (PathBuf::from(w.path), c)))
        })
        .collect()
}

/// Statut vivant : relectures selon `Cadence` (événements de l'arbre et de `.git`, sûreté, recul), résumé
/// republié au plus toutes les 2 s, récupération périodique des emplacements montrés. Jusqu'à son
/// interruption ; ses tâches (relectures, récupérations) partent avec elle (un git réseau finit seul).
pub(crate) fn spawn(
    projects: Arc<Projects>,
    terminals: Arc<Terminals>,
    settings: PathBuf,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let (tx, mut tree_events) = mpsc::channel(TREE_EVENTS);
        let lost = Arc::new(AtomicBool::new(false));
        let mut tree = TreeWatch::new(tx, lost.clone());
        let mut events = projects.events();
        let mut spaces: HashMap<String, Tracked> = HashMap::new();
        let mut tasks: JoinSet<Done> = JoinSet::new();
        let mut fetching: HashSet<String> = HashSet::new();
        let mut last_fetch = Instant::now();
        let mut every = None;
        let mut published: Option<Instant> = None;
        let mut summary_due: Option<Instant> = None;
        let mut resync = true;
        loop {
            let now = Instant::now();
            if resync {
                resync = false;
                every = auto_fetch_every(&settings);
                let found = git_spaces(&projects);
                let live = terminals.live_by_workspace();
                let shown = projects.scm.shown();
                spaces.retain(|id, _| found.contains_key(id));
                projects.scm.forget_except(&found.keys().cloned().collect());
                let mut wanted = HashMap::new();
                for (id, (path, checkout_id)) in found {
                    let t = spaces.entry(id.clone()).or_insert_with(|| Tracked {
                        path: path.clone(),
                        checkout_id: checkout_id.clone(),
                        cadence: Cadence::new(now),
                        running: false,
                    });
                    t.path = path;
                    t.checkout_id = checkout_id;
                    t.cadence.shown = shown.contains(&id);
                    t.cadence.live = live.get(&id).is_some_and(|&n| n > 0);
                    if wants_tree_watch(std::env::consts::OS, t.cadence.shown, t.cadence.live) {
                        wanted.insert(id, t.path.clone());
                    }
                }
                tree.arm(&wanted);
            }
            for id in projects.scm.take_pokes() {
                if let Some(t) = spaces.get_mut(&id) {
                    t.cadence.on_event(now);
                }
            }
            for id in projects.scm.take_resumed() {
                if let Some(t) = spaces.get_mut(&id) {
                    t.cadence.resume();
                }
            }
            if lost.swap(false, Ordering::SeqCst) {
                for id in tree.ids() {
                    if let Some(t) = spaces.get_mut(id) {
                        t.cadence.on_event(now);
                    }
                }
            }
            for id in due_reads(&spaces, now) {
                let t = spaces.get_mut(&id).expect("espace suivi");
                t.running = true;
                let (p, path, c) = (projects.clone(), t.path.clone(), t.checkout_id.clone());
                tasks.spawn(reread(p, id, path, c));
            }
            // Résumé : au plus une fois par `SUMMARY_GAP`, le dernier changement jamais perdu.
            if projects.scm.take_summary_dirty() && summary_due.is_none() {
                summary_due = Some(published.map_or(now, |p| (p + SUMMARY_GAP).max(now)));
            }
            if summary_due.is_some_and(|d| d <= now) {
                summary_due = None;
                published = Some(now);
                projects.changed();
            }
            // Récupération : tant qu'une connexion montre un espace, ses emplacements.
            let shown = projects.scm.shown();
            let fetch_due = every.filter(|_| !shown.is_empty()).map(|e| last_fetch + e);
            if fetch_due.is_some_and(|d| d <= now) {
                last_fetch = now;
                let mut checkouts: HashMap<String, PathBuf> = HashMap::new();
                for id in &shown {
                    if let Some(t) = spaces.get(id) {
                        checkouts.entry(t.checkout_id.clone()).or_default();
                    }
                }
                let paths = checkout_paths(&projects);
                for (id, _) in checkouts {
                    // Celle d'avant vit encore (un git réseau n'est jamais tué) : ce tour est sauté.
                    // ponytail: au-delà de `FETCHES_MAX`, un emplacement attend le tour suivant, sans
                    // rotation ; une file d'attente si des emplacements montrés restent sans récupération.
                    let Some(path) = paths.get(&id).filter(|_| !fetching.contains(&id)) else {
                        continue;
                    };
                    if fetching.len() >= FETCHES_MAX {
                        break;
                    }
                    fetching.insert(id.clone());
                    tasks.spawn(fetch(projects.clone(), id, path.clone()));
                }
            }
            // Plein : la fin d'une relecture réveille la boucle, pas l'échéance (déjà passée) des suivantes.
            let reads_open = spaces.values().filter(|t| t.running).count() < READS_MAX;
            let deadline = spaces
                .values()
                .filter(|t| reads_open && !t.running)
                .map(|t| t.cadence.next_due())
                .chain(summary_due)
                .chain(every.filter(|_| !shown.is_empty()).map(|e| last_fetch + e))
                .min();
            tokio::select! {
                Some(path) = tree_events.recv() => {
                    if let Some(t) = tree.owner(&path).and_then(|id| spaces.get_mut(id)) {
                        t.cadence.on_event(Instant::now());
                    }
                }
                event = events.recv() => match event {
                    Ok(nyris_protocol::v1::Event {
                        kind: Some(nyris_protocol::v1::event::Kind::ProjectsChanged(_)),
                    })
                    | Err(broadcast::error::RecvError::Lagged(_)) => resync = true,
                    Ok(_) => {}
                    Err(broadcast::error::RecvError::Closed) => return,
                },
                () = projects.scm.wake.notified() => resync = true,
                Some(done) = tasks.join_next(), if !tasks.is_empty() => match done {
                    Ok(Done::Read { id, took, truncated }) => {
                        if let Some(t) = spaces.get_mut(&id) {
                            t.running = false;
                            t.cadence.finished(Instant::now(), took);
                            t.cadence.suspended |= truncated;
                        }
                    }
                    Ok(Done::Fetch(id)) => {
                        fetching.remove(&id);
                    }
                    Err(e) => tracing::error!("tâche de statut : {e}"),
                },
                () = sleep_until(deadline) => {}
            }
        }
    })
}

/// Chemin de chaque emplacement.
fn checkout_paths(projects: &Projects) -> HashMap<String, PathBuf> {
    let checkouts = projects.db().checkouts().unwrap_or_default();
    checkouts
        .into_iter()
        .map(|c| (c.id, PathBuf::from(c.path)))
        .collect()
}

async fn sleep_until(deadline: Option<Instant>) {
    match deadline {
        Some(d) => tokio::time::sleep_until(d.into()).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dix espaces dus, trois montrés : deux relectures au plus, les montrées d'abord ; aucune si deux volent.
    #[test]
    fn reads_capped_shown_first() {
        let now = Instant::now();
        let mut spaces = HashMap::new();
        for i in 0..10 {
            let mut cadence = Cadence::new(now - Duration::from_secs(1));
            cadence.shown = i % 4 == 3;
            let t = Tracked {
                path: PathBuf::new(),
                checkout_id: String::new(),
                cadence,
                running: false,
            };
            spaces.insert(format!("e{i}"), t);
        }
        let picked = due_reads(&spaces, now);
        assert_eq!(picked.len(), 2, "{picked:?}");
        assert!(
            picked.iter().all(|id| spaces[id].cadence.shown),
            "{picked:?}"
        );
        for id in &picked {
            spaces.get_mut(id).unwrap().running = true;
        }
        assert!(due_reads(&spaces, now).is_empty());
    }

    #[test]
    fn cadence_rules() {
        let t0 = Instant::now();
        let ms = Duration::from_millis;
        let s = Duration::from_secs;
        let mut c = Cadence::new(t0);
        assert_eq!(c.next_due(), t0);
        c.finished(t0 + ms(10), ms(10));
        // Sans événement, ni montré ni terminal : 15 min.
        assert_eq!(c.next_due(), t0 + ms(10) + s(15 * 60));
        // 100 événements en 2 s : une relecture 125 ms après le premier, la suivante 3 s au moins après.
        let first = t0 + s(10);
        for i in 0..100 {
            c.on_event(first + ms(20 * i));
            if i == 0 {
                assert_eq!(c.next_due(), first + ms(125));
            }
        }
        assert_eq!(c.next_due(), first + ms(125));
        let end = first + ms(125) + ms(50);
        c.finished(end, ms(50));
        c.on_event(end + ms(20));
        assert_eq!(c.next_due(), end + s(3));
        // Une relecture de 4 s : la suivante 4 s au moins après.
        let end = end + s(10);
        c.finished(end, s(4));
        c.on_event(end + ms(1));
        assert_eq!(c.next_due(), end + s(4));
        // Montré sans événement : 60 s ; terminal vivant : 2 min.
        let mut c = Cadence::new(t0);
        c.finished(t0, ms(1));
        c.shown = true;
        assert_eq!(c.next_due(), t0 + s(60));
        c.shown = false;
        c.live = true;
        assert_eq!(c.next_due(), t0 + s(120));
        // Tronqué : plus rien avant un geste.
        c.suspended = true;
        c.on_event(t0 + s(1));
        assert!(c.next_due() > t0 + s(3600));
        c.resume();
        assert_eq!(c.next_due(), t0 + s(3));
    }

    #[test]
    fn linux_watches_shown_only() {
        for os in ["macos", "windows"] {
            assert!(wants_tree_watch(os, true, false));
            assert!(wants_tree_watch(os, false, true));
            assert!(!wants_tree_watch(os, false, false));
        }
        assert!(wants_tree_watch("linux", true, false));
        assert!(!wants_tree_watch("linux", false, true));
    }
}
