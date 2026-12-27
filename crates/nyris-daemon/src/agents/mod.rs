//! Agents (J6a) : catalogue effectif et détection. Le catalogue lui-même vit dans
//! `nyris_runtime::agents`.

pub(crate) mod detect;
pub(crate) mod foreground;
pub(crate) mod hooks;
pub(crate) mod settings;
pub(crate) mod spool;
pub(crate) mod token;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nyris_protocol::v1;
use nyris_runtime::agents::CATALOG;
use tokio::time::Instant;

use crate::db::Db;
use crate::terminals::Terminals;
use detect::Detection;

/// Âge au-delà duquel une détection est refaite (spec §5.2).
const DETECT_MAX_AGE: Duration = Duration::from_secs(5 * 60);
/// Clé de `daemon_settings` des réglages d'agent importés d'Orca (tâche 11).
pub(crate) const ORCA_SETTINGS_KEY: &str = "agents.orca";

/// Vidage périodique du dossier d'attente, tant qu'il n'est pas vide.
const SPOOL_EVERY: Duration = Duration::from_secs(5);

/// Agents du démon (dans `State`).
pub(crate) struct Agents {
    terminals: Arc<Terminals>,
    db: Arc<Mutex<Db>>,
    /// `$NYRIS_HOME/agents/spool`.
    spool_dir: PathBuf,
    /// Réception des hooks, par terminal.
    reception: Mutex<HashMap<String, hooks::Reception>>,
    /// Dernier événement appliqué, par terminal (la machine d'état le reprend en tâche 10).
    last_event: Mutex<HashMap<String, v1::AgentHookEvent>>,
    /// Processus au premier plan de chaque terminal.
    #[allow(dead_code)] // Lu en tâche 9 (retiré alors).
    pub(crate) foreground: foreground::ForegroundCache,
    /// Dernière détection, son instant (horloge de tokio) et si l'environnement de connexion était
    /// établi : une détection faite avant (`PATH` du démon, minimal pour une app lancée du Finder) est
    /// refaite à la lecture suivante.
    detection: Mutex<Option<(Instant, Detection, bool)>>,
}

impl Agents {
    pub(crate) fn new(
        terminals: Arc<Terminals>,
        db: Arc<Mutex<Db>>,
        data_dir: &std::path::Path,
    ) -> Arc<Agents> {
        Arc::new(Agents {
            terminals,
            db,
            spool_dir: data_dir.join("agents").join("spool"),
            reception: Mutex::default(),
            last_event: Mutex::default(),
            foreground: foreground::ForegroundCache::default(),
            detection: Mutex::new(None),
        })
    }

    /// Réglages effectifs, `settings.json` au-dessus de l'import d'Orca.
    pub(crate) fn settings(&self) -> settings::AgentSettings {
        let imported = self
            .db
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .setting_get(ORCA_SETTINGS_KEY)
            .inspect_err(|e| tracing::warn!(error = %e, "base : réglages d'agents importés"))
            .ok()
            .flatten();
        settings::read(self.terminals.settings_path(), imported.as_ref())
    }

    /// Détection : refaite si `force`, si jamais faite, si elle a plus de 5 min ou si elle précède
    /// l'environnement de connexion ; sinon la dernière. Bloquant (verrou tenu pendant les lectures du
    /// disque, une détection à la fois) : hors du runtime.
    fn detection(&self, force: bool) -> Detection {
        let mut last = self.detection.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let fresh = last
            .as_ref()
            .is_some_and(|(at, _, settled)| *settled && now.duration_since(*at) < DETECT_MAX_AGE);
        if force || !fresh {
            let settled = self.terminals.login_settled();
            let path = self.terminals.login_path().unwrap_or_default();
            let mut ms = crate::db::now_ms();
            // Toujours croissant : deux détections dans la même milliseconde se distinguent.
            if let Some((_, prev, _)) = last.as_ref() {
                ms = ms.max(prev.at + 1);
            }
            *last = Some((now, detect::detect(&path, ms), settled));
        }
        last.as_ref().map(|(_, d, _)| d.clone()).unwrap_or_default()
    }

    /// Catalogue effectif (`AgentCatalogGet`, `AgentDetect`) : installés, activés, commande effective, défaut
    /// (`agents.default` s'il est installé et activé, sinon `claude` s'il l'est, sinon le premier installé
    /// et activé). Une surcharge de commande est cherchée elle-même dans le `PATH`. Bloquant (lectures du
    /// disque) : hors du runtime.
    pub(crate) fn catalog(&self, force: bool) -> v1::AgentCatalog {
        let detection = self.detection(force);
        let settings = self.settings();
        let disabled = |id: &str| match &settings.disabled {
            Some(list) => list.iter().any(|d| d == id),
            None => CATALOG.iter().any(|d| d.id == id && d.default_disabled),
        };
        let path = self.terminals.login_path().unwrap_or_default();
        let agents: Vec<v1::AgentInfo> = CATALOG
            .iter()
            .map(|def| {
                let over = settings.commands.get(def.id);
                let mut words: Vec<String> = match over {
                    Some(c) => c.clone(),
                    None => def.launch.iter().map(|&w| w.to_owned()).collect(),
                };
                let installed = match over {
                    Some(c) => detect::which(&c[0], &path).is_some(),
                    None => detection.found.contains_key(def.id),
                };
                words.extend(settings.args.get(def.id).cloned().unwrap_or_default());
                v1::AgentInfo {
                    id: def.id.into(),
                    name: def.name.into(),
                    installed,
                    enabled: !disabled(def.id),
                    command: words.join(" "),
                }
            })
            .collect();
        let usable = |id: &str| {
            agents
                .iter()
                .any(|a| a.id == id && a.installed && a.enabled)
        };
        let default_agent = settings
            .default
            .filter(|d| usable(d))
            .or_else(|| usable("claude").then(|| "claude".to_owned()))
            .or_else(|| {
                agents
                    .iter()
                    .find(|a| a.installed && a.enabled)
                    .map(|a| a.id.clone())
            })
            .unwrap_or_default();
        v1::AgentCatalog {
            agents,
            default_agent,
            detected_at: detection.at,
        }
    }

    /// Groupe au premier plan de `id`, quel qu'il soit, lu au plus `max_age` plus tôt.
    pub(crate) async fn foreground_pid(&self, id: &str, max_age: Duration) -> Option<u32> {
        let terminals = self.terminals.clone();
        let read = |id: String| async move { terminals.foreground_name(&id).await };
        self.foreground.pid(read, id, max_age).await
    }

    /// Un événement appliqué passe à l'état du terminal (machine d'état : tâche 10).
    fn apply(&self, ev: v1::AgentHookEvent, _now_ms: i64) {
        let mut last = self.last_event.lock().unwrap_or_else(|e| e.into_inner());
        last.insert(ev.terminal_id.clone(), ev);
    }

    /// Relit le dossier d'attente (seulement `only` s'il est donné) et passe chaque événement par
    /// `accept` ; un refus est journalisé, jamais rejoué.
    pub(crate) async fn drain_spool(self: &Arc<Self>, only: Option<String>) {
        let dir = self.spool_dir.clone();
        let Ok(events) =
            tokio::task::spawn_blocking(move || spool::drain(&dir, only.as_deref())).await
        else {
            return;
        };
        for ev in events {
            let id = ev.terminal_id.clone();
            match self.accept(ev, crate::db::now_ms()).await {
                Ok(how) => tracing::debug!(terminal = id, ?how, "hook rejoué"),
                Err(e) => tracing::debug!(terminal = id, code = e.code, "hook rejoué refusé"),
            }
        }
    }

    /// Dossier d'attente : vidé au démarrage, puis toutes les 5 s tant qu'il n'est pas vide, jusqu'à
    /// l'abandon de la tâche (arrêt du démon).
    pub(crate) async fn spool_loop(self: Arc<Self>) {
        let mut every = tokio::time::interval(SPOOL_EVERY);
        loop {
            every.tick().await;
            let dir = self.spool_dir.clone();
            let pending = tokio::task::spawn_blocking(move || spool::pending(&dir))
                .await
                .unwrap_or(false);
            if pending {
                self.drain_spool(None).await;
            }
        }
    }

    /// Un `AgentHookEvent` de `id` vient d'être reçu : son dossier d'attente est vidé derrière lui.
    pub(crate) fn after_hook(self: &Arc<Self>, id: &str) {
        let (agents, id) = (self.clone(), id.to_owned());
        tokio::spawn(async move { agents.drain_spool(Some(id)).await });
    }

    /// Groupe au premier plan de `id` s'il est un agent du catalogue, lu au plus `max_age` plus tôt.
    #[allow(dead_code)] // Appelants : tâches 8 et 9 (retiré alors).
    pub(crate) async fn foreground_agent(
        &self,
        id: &str,
        max_age: Duration,
    ) -> Option<(u32, &'static nyris_runtime::agents::AgentDef)> {
        let terminals = self.terminals.clone();
        let read = |id: String| async move { terminals.foreground_name(&id).await };
        self.foreground.agent(read, id, max_age).await
    }

    /// Un programme vient d'être lancé au shell de `id` (OSC 133 C) : premier plan relu à +500 ms et +3 s,
    /// le temps qu'un agent remplace son lanceur.
    #[allow(dead_code)] // Appelant : tâche 9 (retiré alors).
    pub(crate) fn after_command(self: &Arc<Self>, id: &str) {
        let (agents, id) = (self.clone(), id.to_owned());
        tokio::spawn(async move {
            for wait in [Duration::from_millis(500), Duration::from_millis(2500)] {
                tokio::time::sleep(wait).await;
                if !agents.terminals.knows(&id) {
                    return;
                }
                let terminals = agents.terminals.clone();
                let read = |id: String| async move { terminals.foreground_name(&id).await };
                agents.foreground.refresh(read, &id).await;
            }
        });
    }

    /// Une app se connecte : redétection si la dernière a plus de 5 min (hors du runtime).
    pub(crate) fn on_app_connected(self: &Arc<Self>) {
        let agents = self.clone();
        tokio::task::spawn_blocking(move || drop(agents.detection(false)));
    }
}

#[cfg(all(test, unix))]
pub(crate) mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// Agents sur des terminaux nus et une base sous `dir`.
    pub(crate) fn bare(dir: &std::path::Path) -> Arc<Agents> {
        let db = Arc::new(Mutex::new(crate::db::open(&dir.join("nyris.db")).unwrap()));
        let terminals = crate::terminals::tests::bare_with_settings(dir.join("settings.json"));
        Agents::new(Arc::new(terminals), db, dir)
    }

    /// Défaut : `agents.default` installé et activé, sinon `claude`, sinon le premier installé.
    #[test]
    fn default_agent_rules() {
        let dir = tempfile::tempdir().unwrap();
        let agents = bare(dir.path());
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        for name in ["codex", "gemini"] {
            let p = bin.join(name);
            std::fs::write(&p, "").unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = bin.as_os_str().to_owned();
        *agents.detection.lock().unwrap() = Some((Instant::now(), detect::detect(&path, 1), true));
        let catalog = agents.catalog(false);
        assert_eq!(catalog.default_agent, "codex", "premier installé");
        let settings = agents.terminals.settings_path().to_owned();
        std::fs::write(
            &settings,
            r#"{"agents": {"default": "gemini", "disabled": ["codex"]}}"#,
        )
        .unwrap();
        let catalog = agents.catalog(false);
        assert_eq!(catalog.default_agent, "gemini");
        let codex = catalog.agents.iter().find(|a| a.id == "codex").unwrap();
        assert!(codex.installed && !codex.enabled);
        assert_eq!(codex.command, "codex --no-daemon");
        std::fs::write(&settings, r#"{"agents": {"default": "aider"}}"#).unwrap();
        assert_eq!(
            agents.catalog(false).default_agent,
            "codex",
            "défaut absent : repli"
        );
    }

    /// Deux lectures à 4 min d'écart : même détection ; à 6 min : une nouvelle.
    #[tokio::test(start_paused = true)]
    async fn catalog_redetects_after_five_minutes() {
        let dir = tempfile::tempdir().unwrap();
        let agents = bare(dir.path());
        let first = agents.catalog(false).detected_at;
        tokio::time::advance(Duration::from_secs(4 * 60)).await;
        assert_eq!(agents.catalog(false).detected_at, first);
        tokio::time::advance(Duration::from_secs(2 * 60)).await;
        assert!(agents.catalog(false).detected_at > first);
    }

    #[tokio::test(start_paused = true)]
    async fn detect_force_redetects() {
        let dir = tempfile::tempdir().unwrap();
        let agents = bare(dir.path());
        let first = agents.catalog(false).detected_at;
        assert!(agents.catalog(true).detected_at > first);
    }
}
