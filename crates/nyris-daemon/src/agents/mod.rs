//! Agents (J6a) : catalogue effectif et détection. Le catalogue lui-même vit dans
//! `nyris_runtime::agents`.

pub(crate) mod awake;
pub(crate) mod detect;
pub(crate) mod foreground;
pub(crate) mod hooks;
pub(crate) mod settings;
pub(crate) mod spool;
pub(crate) mod state;
pub(crate) mod status_osc;
pub(crate) mod token;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nyris_protocol::v1;
use nyris_runtime::agents::CATALOG;
use tokio::sync::{Notify, broadcast, watch};
use tokio::time::Instant;

use crate::db::Db;
use crate::terminals::{AgentSignal, Terminals};
use detect::Detection;

/// Âge au-delà duquel une détection est refaite (spec §5.2).
const DETECT_MAX_AGE: Duration = Duration::from_secs(5 * 60);
/// Clé de `daemon_settings` des réglages d'agent importés d'Orca.
pub(crate) const ORCA_SETTINGS_KEY: &str = "agents.orca";

/// Vidage périodique du dossier d'attente, tant qu'il n'est pas vide.
const SPOOL_EVERY: Duration = Duration::from_secs(5);
/// Regroupement des `AgentChanged`.
const PUBLISH_EVERY: Duration = Duration::from_millis(100);
/// Relecture des états sans entrée (repli sur OSC 7501 après le silence des hooks).
const TICK_EVERY: Duration = Duration::from_secs(10);
/// Âge du premier plan lu pour accepter un rapport 7501.
const STATUS_FOREGROUND_AGE: Duration = Duration::from_secs(2);
/// Clé de `daemon_settings` du réglage d'éveil (J6c) ; au-dessus de l'import d'Orca.
pub(crate) const KEEP_AWAKE_KEY: &str = "agents.keep_awake";

/// Réglage d'éveil effectif (J6c) : `agents.keep_awake`, sinon l'import d'Orca (`agents.orca` →
/// `keep_awake`, rangé par J6a depuis `keepComputerAwakeWhileAgentsRun`), sinon faux. Une valeur non
/// booléenne est ignorée.
pub(crate) fn keep_awake(db: &Db) -> bool {
    let read = |key: &str| db.setting_get(key).ok().flatten();
    read(KEEP_AWAKE_KEY)
        .and_then(|v| v.as_bool())
        .or_else(|| read(ORCA_SETTINGS_KEY).and_then(|v| v.get("keep_awake")?.as_bool()))
        .unwrap_or(false)
}

/// Réglages de notification importés d'Orca (`agents.orca` → `notifications`) ; une clé absente ou non
/// booléenne reste absente.
pub(crate) fn imported_notifications(db: &Db) -> v1::NotificationDefaults {
    let orca = db.setting_get(ORCA_SETTINGS_KEY).ok().flatten();
    let n = orca.as_ref().and_then(|o| o.get("notifications"));
    let get = |key: &str| n.and_then(|n| n.get(key)?.as_bool());
    v1::NotificationDefaults {
        enabled: get("enabled"),
        agent_done: get("agentTaskComplete"),
        agent_needs_you: get("agentNeedsInput"),
        terminal_bell: get("terminalBell"),
        suppress_when_focused: get("suppressWhenFocused"),
        dock_badge: get("dockUnreadBadge"),
    }
}

/// Plus d'identifiants dans un `AgentSeen` (J6c).
pub(crate) const SEEN_MAX: usize = 256;

/// L'état vient d'entrer en `done` non vu (J6c : non-lu de l'espace) : `after` est `done` non vu et
/// `before` ne l'était pas (absent compte comme `idle`).
pub(crate) fn entered_done(
    before: Option<&v1::AgentState>,
    after: Option<&v1::AgentState>,
) -> bool {
    let done = v1::AgentStatus::Done as i32;
    after.is_some_and(|a| a.status == done && !a.seen) && before.is_none_or(|b| b.status != done)
}

/// Applique `input` à l'état de `id` dans `trackers` (verrou tenu) : `(changé, entré en done non vu)`.
fn step_in(
    trackers: &mut HashMap<String, state::Tracker>,
    id: &str,
    input: state::Input,
    now_ms: i64,
) -> (bool, bool) {
    let tracker = trackers.entry(id.to_owned()).or_default();
    let before = tracker.state();
    let changed = tracker.step(input, now_ms);
    let done = changed && entered_done(before.as_ref(), tracker.state().as_ref());
    if tracker.state().is_none() {
        trackers.remove(id);
    }
    (changed, done)
}

/// Agents du démon (dans `State`).
pub(crate) struct Agents {
    terminals: Arc<Terminals>,
    db: Arc<Mutex<Db>>,
    /// `$NYRIS_HOME/agents/spool`.
    spool_dir: PathBuf,
    /// Réception des hooks, par terminal.
    reception: Mutex<HashMap<String, hooks::Reception>>,
    /// Dernier événement appliqué, par terminal (tests).
    #[cfg(test)]
    last_event: Mutex<HashMap<String, v1::AgentHookEvent>>,
    /// État de l'agent de chaque terminal.
    trackers: Mutex<HashMap<String, state::Tracker>>,
    /// Terminaux dont l'état a changé depuis le dernier `AgentChanged`.
    dirty: Mutex<HashSet<String>>,
    dirty_notify: Notify,
    /// Terminaux dont le dossier d'attente est à vider (`after_hook`).
    spool_asked: Mutex<HashSet<String>>,
    spool_notify: Notify,
    /// Processus au premier plan de chaque terminal.
    pub(crate) foreground: foreground::ForegroundCache,
    /// Dernière détection, son instant (horloge de tokio) et si l'environnement de connexion était
    /// établi : une détection faite avant (`PATH` du démon, minimal pour une app lancée du Finder) est
    /// refaite à la lecture suivante.
    detection: Mutex<Option<(Instant, Detection, bool)>>,
    /// Terminal dont l'agent vient d'entrer en `done` non vu (J6c, `finished`).
    finished: broadcast::Sender<String>,
    /// Un agent travaille (J6c : machine éveillée).
    working: watch::Sender<bool>,
    /// Réglage d'éveil effectif (J6c).
    keep_awake: watch::Sender<bool>,
    /// `caffeinate` tient la machine éveillée (J6c) ; faux tant que l'éveil n'est pas démarré.
    awake_held: Mutex<watch::Receiver<bool>>,
}

impl Agents {
    pub(crate) fn new(
        terminals: Arc<Terminals>,
        db: Arc<Mutex<Db>>,
        data_dir: &std::path::Path,
    ) -> Arc<Agents> {
        let keep = keep_awake(&db.lock().unwrap_or_else(|e| e.into_inner()));
        Arc::new(Agents {
            terminals,
            db,
            spool_dir: data_dir.join("agents").join("spool"),
            reception: Mutex::default(),
            #[cfg(test)]
            last_event: Mutex::default(),
            trackers: Mutex::default(),
            dirty: Mutex::default(),
            dirty_notify: Notify::new(),
            spool_asked: Mutex::default(),
            spool_notify: Notify::new(),
            foreground: foreground::ForegroundCache::default(),
            detection: Mutex::new(None),
            finished: broadcast::channel(64).0,
            working: watch::channel(false).0,
            keep_awake: watch::channel(keep).0,
            awake_held: Mutex::new(watch::channel(false).1),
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
            let path = self.terminals.login_path_now().unwrap_or_default();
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
        let path = self.terminals.login_path_now().unwrap_or_default();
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

    /// Groupe au premier plan de `id` et l'agent du catalogue qu'il est, lu au plus `max_age` plus tôt ;
    /// `None` : inconnu.
    pub(crate) async fn foreground_lookup(
        &self,
        id: &str,
        max_age: Duration,
    ) -> Option<(u32, Option<&'static nyris_runtime::agents::AgentDef>)> {
        let terminals = self.terminals.clone();
        let read = |id: String| async move { terminals.foreground_name(&id).await };
        self.foreground.lookup(read, id, max_age).await
    }

    /// Un événement de hook appliqué passe à l'état du terminal.
    fn apply(&self, ev: v1::AgentHookEvent, now_ms: i64) {
        #[cfg(test)]
        self.last_event
            .lock()
            .unwrap()
            .insert(ev.terminal_id.clone(), ev.clone());
        let id = ev.terminal_id.clone();
        self.step(&id, state::Input::Hook(Box::new(ev)), now_ms);
    }

    /// Applique `input` à l'état de `id` ; un changement est publié (regroupé sur 100 ms), une entrée en
    /// `done` non vu annoncée à `finished`.
    fn step(&self, id: &str, input: state::Input, now_ms: i64) {
        let outcome = {
            let mut trackers = self.trackers.lock().unwrap_or_else(|e| e.into_inner());
            step_in(&mut trackers, id, input, now_ms)
        };
        self.after_step(id, outcome);
    }

    /// Publie un changement rendu par `step_in` : `(changé, entré en done)`.
    fn after_step(&self, id: &str, (changed, done): (bool, bool)) {
        if changed {
            self.mark_changed(id);
        }
        if done {
            // Personne n'écoute (tests) : rien.
            let _ = self.finished.send(id.to_owned());
        }
    }

    /// Événement de hook `event` de l'agent `claude` appliqué à `id`, sans jeton (tests d'autres modules).
    #[cfg(test)]
    pub(crate) fn test_hook(&self, id: &str, event: &str) {
        let ev = v1::AgentHookEvent {
            terminal_id: id.into(),
            agent: "claude".into(),
            event: event.into(),
            ..Default::default()
        };
        self.step(id, state::Input::Hook(Box::new(ev)), crate::db::now_ms());
    }

    /// Terminaux dont l'agent entre en `done` non vu (J6c : non-lu de l'espace, `activity::run`).
    pub(crate) fn finished(&self) -> broadcast::Receiver<String> {
        self.finished.subscribe()
    }

    /// `AgentSeen` (J6c) : ces terminaux sont montrés à l'écran par un client ; un `done` non vu y devient
    /// `idle`, vu. Plus de `SEEN_MAX` identifiants : `invalid_argument` ; inconnu ou sans état : ignoré.
    pub(crate) fn seen(&self, ids: &[String]) -> Result<(), v1::Error> {
        if ids.len() > SEEN_MAX {
            return Err(crate::projects::err(
                "invalid_argument",
                format!("too many terminals: {} (max {SEEN_MAX})", ids.len()),
            ));
        }
        let now = crate::db::now_ms();
        // Un seul passage sous le verrou ; publications après l'avoir rendu.
        let outcomes: Vec<(&String, (bool, bool))> = {
            let mut trackers = self.trackers.lock().unwrap_or_else(|e| e.into_inner());
            let mut out = Vec::new();
            for id in ids {
                if trackers.contains_key(id) {
                    out.push((id, step_in(&mut trackers, id, state::Input::Seen, now)));
                }
            }
            out
        };
        for (id, outcome) in outcomes {
            self.after_step(id, outcome);
        }
        Ok(())
    }

    fn mark_changed(&self, id: &str) {
        {
            let mut dirty = self.dirty.lock().unwrap_or_else(|e| e.into_inner());
            dirty.insert(id.to_owned());
        }
        self.dirty_notify.notify_one();
        // Calculé et publié sous le verrou : deux changements concurrents ne publient pas dans le
        // désordre.
        let trackers = self.trackers.lock().unwrap_or_else(|e| e.into_inner());
        let working = trackers.values().any(|t| {
            t.state()
                .is_some_and(|s| !s.agent.is_empty() && s.status() == v1::AgentStatus::Working)
        });
        self.working
            .send_if_modified(|w| std::mem::replace(w, working) != working);
    }

    /// Un agent travaille (J6c), recalculé à chaque changement d'état.
    pub(crate) fn working(&self) -> watch::Receiver<bool> {
        self.working.subscribe()
    }

    /// Démarre l'éveil (J6c) avec `program` : `AwakeChanged` publié à chaque changement de « tenu ».
    /// Rend les deux tâches (l'éveil et sa publication), à arrêter avec le démon.
    pub(crate) fn awake_start(
        self: &Arc<Self>,
        program: PathBuf,
        timing: awake::Timing,
    ) -> [tokio::task::JoinHandle<()>; 2] {
        let (mut held, task) =
            awake::start(program, timing, self.working(), self.keep_awake.subscribe());
        *self.awake_held.lock().unwrap_or_else(|e| e.into_inner()) = held.clone();
        let terminals = self.terminals.clone();
        let publish = tokio::spawn(async move {
            while held.changed().await.is_ok() {
                let held = *held.borrow_and_update();
                terminals.publish(v1::event::Kind::AwakeChanged(v1::AwakeChanged { held }));
            }
        });
        [task, publish]
    }

    /// Réglages d'attention (J6c, `AttentionGet`).
    pub(crate) fn attention(&self) -> v1::Attention {
        let imported = imported_notifications(&self.db.lock().unwrap_or_else(|e| e.into_inner()));
        v1::Attention {
            keep_awake: *self.keep_awake.borrow(),
            awake_held: *self
                .awake_held
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .borrow(),
            imported: Some(imported),
        }
    }

    /// `AwakeSet` (J6c) : réglage écrit (`agents.keep_awake`) puis appliqué ; rend les réglages.
    pub(crate) fn awake_set(&self, enabled: bool) -> Result<v1::Attention, v1::Error> {
        self.db
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .setting_put(KEEP_AWAKE_KEY, &serde_json::Value::Bool(enabled))
            .map_err(|e| crate::projects::err("db", e.to_string()))?;
        self.keep_awake.send_replace(enabled);
        Ok(self.attention())
    }

    /// État de l'agent de chaque terminal qui en a un (`AgentStatesGet`).
    pub(crate) fn states(&self) -> Vec<v1::TerminalAgent> {
        let trackers = self.trackers.lock().unwrap_or_else(|e| e.into_inner());
        let mut items: Vec<v1::TerminalAgent> = trackers
            .iter()
            .filter_map(|(id, t)| {
                Some(v1::TerminalAgent {
                    terminal_id: id.clone(),
                    state: Some(t.state()?),
                })
            })
            .collect();
        items.sort_by(|a, b| a.terminal_id.cmp(&b.terminal_id));
        items
    }

    /// Un agent travaille ou attend l'utilisateur dans l'un de ces terminaux (J6c : bloquant `live-agent`
    /// du nettoyage).
    pub(crate) fn live_agent(&self, terminal_ids: &[String]) -> bool {
        let trackers = self.trackers.lock().unwrap_or_else(|e| e.into_inner());
        terminal_ids.iter().any(|id| {
            trackers
                .get(id)
                .and_then(state::Tracker::state)
                .is_some_and(|s| {
                    !s.agent.is_empty()
                        && matches!(
                            s.status(),
                            v1::AgentStatus::Working | v1::AgentStatus::Blocked
                        )
                })
        })
    }

    /// État de l'agent du terminal `id` (`TerminalInfo.agent`).
    pub(crate) fn state_of(&self, id: &str) -> Option<v1::AgentState> {
        let trackers = self.trackers.lock().unwrap_or_else(|e| e.into_inner());
        trackers.get(id)?.state()
    }

    /// Relit le dossier d'attente (seulement `only` s'il est donné) et passe chaque événement par
    /// `accept`, chaque fichier effacé après ses événements ; un refus est journalisé, jamais rejoué. Un vidage à la fois (`spool_loop` seule).
    async fn drain_spool(self: &Arc<Self>, only: Option<String>) {
        let dir = self.spool_dir.clone();
        let Ok(batches) =
            tokio::task::spawn_blocking(move || spool::drain(&dir, only.as_deref())).await
        else {
            return;
        };
        for mut batch in batches {
            let mut events = std::mem::take(&mut batch.events);
            while !events.is_empty() {
                for ev in events {
                    let id = ev.terminal_id.clone();
                    match self.accept(ev, crate::db::now_ms()).await {
                        Ok(how) => tracing::debug!(terminal = id, ?how, "hook rejoué"),
                        Err(e) => {
                            tracing::debug!(terminal = id, code = e.code, "hook rejoué refusé")
                        }
                    }
                }
                // Lignes ajoutées depuis la lecture : appliquées avant l'effacement.
                events = spool::rest(&mut batch);
            }
            // Effacé une fois appliqué : un arrêt pendant la relecture la refait au démarrage (les
            // doublons sont jetés par l'ordre de la session).
            spool::done(&batch);
        }
    }

    /// Dossier d'attente, seule tâche qui le vide : une fois les terminaux restaurés (un événement d'un
    /// terminal pas encore restauré serait refusé), puis toutes les 5 s tant qu'il n'est pas vide, et
    /// derrière chaque `AgentHookEvent` reçu (`after_hook`). Arrêtée avec le démon, avant la barrière
    /// d'écriture.
    pub(crate) async fn spool_loop(self: Arc<Self>) {
        self.terminals.wait_restored().await;
        let mut every = tokio::time::interval(SPOOL_EVERY);
        loop {
            let only = tokio::select! {
                _ = every.tick() => None,
                () = self.spool_notify.notified() => {
                    let mut asked = self.spool_asked.lock().unwrap_or_else(|e| e.into_inner());
                    // Plusieurs terminaux demandés : un vidage complet.
                    match asked.len() {
                        1 => asked.drain().next(),
                        _ => {
                            asked.clear();
                            None
                        }
                    }
                }
            };
            let dir = self.spool_dir.clone();
            let pending = tokio::task::spawn_blocking(move || spool::pending(&dir))
                .await
                .unwrap_or(false);
            if pending {
                self.drain_spool(only).await;
            }
        }
    }

    /// Un `AgentHookEvent` de `id` vient d'être reçu : son dossier d'attente sera vidé derrière lui.
    pub(crate) fn after_hook(&self, id: &str) {
        let mut asked = self.spool_asked.lock().unwrap_or_else(|e| e.into_inner());
        asked.insert(id.to_owned());
        self.spool_notify.notify_one();
    }

    /// Groupe au premier plan de `id` s'il est un agent du catalogue, lu au plus `max_age` plus tôt.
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
    /// le temps qu'un agent remplace son lanceur, et passé à l'état.
    fn after_command(self: &Arc<Self>, id: &str) {
        let (agents, id) = (self.clone(), id.to_owned());
        tokio::spawn(async move {
            for wait in [Duration::from_millis(500), Duration::from_millis(2500)] {
                tokio::time::sleep(wait).await;
                if !agents.terminals.knows(&id) {
                    return;
                }
                let terminals = agents.terminals.clone();
                let read = |id: String| async move { terminals.foreground_name(&id).await };
                // Premier plan inconnu : rien n'en est conclu (Q15).
                if let Some((_, def)) = agents.foreground.lookup(read, &id, Duration::ZERO).await {
                    agents.step(&id, state::Input::Foreground(def), crate::db::now_ms());
                }
            }
        });
    }

    /// Repères d'agent des terminaux (OSC 7501, 9, 777), titres, phases du shell et sorties, jusqu'à
    /// l'abandon de la tâche (arrêt du démon) ; publication regroupée de `AgentChanged`.
    pub(crate) async fn run(self: Arc<Self>) {
        let Some(mut signals) = self.terminals.take_agent_signals() else {
            return;
        };
        let mut events = self.terminals.events();
        let publisher = tokio::spawn(self.clone().publish_loop());
        let mut tick = tokio::time::interval(TICK_EVERY);
        loop {
            tokio::select! {
                Some(signal) = signals.recv() => self.signal(signal).await,
                event = events.recv() => match event {
                    Ok(event) => self.terminal_event(event).await,
                    // Des sorties ont pu passer : les terminaux sortis sont retrouvés au balayage.
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => self.sweep(),
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                },
                _ = tick.tick() => {
                    self.sweep();
                    self.tick();
                }
            }
        }
        publisher.abort();
    }

    /// Un repère d'agent lu dans le flux : la sonde et les rapports ne valent que pour un agent du
    /// catalogue au premier plan (spec §5.4 a).
    async fn signal(self: &Arc<Self>, signal: AgentSignal) {
        let now = crate::db::now_ms();
        match signal {
            // Chaque sonde dans sa propre tâche : la lecture du pty-host d'un terminal ne retarde pas le
            // verdict d'un autre.
            AgentSignal::StatusQuery(id, seq) => {
                let agents = self.clone();
                tokio::spawn(async move {
                    let agent = agents.foreground_agent(&id, Duration::ZERO).await;
                    agents.terminals.status_verdict(&id, seq, agent.is_some());
                    if let Some((_, def)) = agent {
                        agents.step(&id, state::Input::Foreground(Some(def)), now);
                    }
                });
            }
            AgentSignal::Status(id, report) => {
                // Racine seulement : les enregistrements `id=…` sont des tâches filles.
                if report.id.is_some() {
                    return;
                }
                if let Some((_, def)) = self.foreground_agent(&id, STATUS_FOREGROUND_AGE).await {
                    self.step(&id, state::Input::Status(report, def), now);
                }
            }
            AgentSignal::Notify(id, title, body) => {
                self.step(&id, state::Input::Notify(title, body), now);
            }
        }
    }

    /// Titre, phase du shell, sortie d'un terminal.
    async fn terminal_event(self: &Arc<Self>, event: v1::Event) {
        use v1::event::Kind;
        let now = crate::db::now_ms();
        match event.kind {
            Some(Kind::TerminalTitle(t)) => {
                let title = t.title.unwrap_or_default();
                self.step(&t.terminal_id, state::Input::Title(title), now);
            }
            Some(Kind::TerminalCommand(c)) => match c.phase() {
                v1::CommandPhase::Running => {
                    self.foreground.forget(&c.terminal_id);
                    self.after_command(&c.terminal_id);
                }
                v1::CommandPhase::Finished => self.foreground.forget(&c.terminal_id),
                // Une invite ne clôt l'état que si la sonde dit le shell revenu au premier plan : un
                // OSC 133 A forgé pendant que l'agent travaille ne compte pas (spec §5.4 b).
                // Le premier plan doit être connu et hors catalogue : sans lui (Windows, pty-host
                // ancien, inspection en échec), la sonde se fierait à la phase que le repère forgé
                // vient d'écrire. Dans sa propre tâche : l'aller-retour au pty-host ne retarde pas les
                // verdicts des sondes 7501.
                v1::CommandPhase::Prompt => {
                    self.foreground.forget(&c.terminal_id);
                    let (agents, id) = (self.clone(), c.terminal_id);
                    tokio::spawn(async move {
                        let shell = matches!(
                            agents.foreground_lookup(&id, Duration::ZERO).await,
                            Some((_, None))
                        );
                        if shell
                            && matches!(agents.terminals.probe(&id).await, Ok(v1::ProbeState::Idle))
                        {
                            agents.step(&id, state::Input::Prompt, now);
                        }
                    });
                }
                _ => {}
            },
            Some(Kind::TerminalExited(e)) => self.forget_terminal(&e.terminal_id),
            _ => {}
        }
    }

    /// Terminaux sortis ou oubliés dont un état reste (sortie manquée) : effacés, tout ce qui les
    /// concerne oublié.
    fn sweep(&self) {
        let ids: Vec<String> = {
            let trackers = self.trackers.lock().unwrap_or_else(|e| e.into_inner());
            trackers.keys().cloned().collect()
        };
        for id in ids {
            // `ended` : `Some` une fois sorti, ou terminal oublié.
            if self.terminals.ended(&id).is_some() {
                self.forget_terminal(&id);
            }
        }
    }

    /// Repli sur OSC 7501 après le silence des hooks : sans entrée nouvelle, l'état peut changer (une
    /// entrée en `done` comprise).
    fn tick(&self) {
        let now = crate::db::now_ms();
        let changed: Vec<(String, bool)> = {
            let mut trackers = self.trackers.lock().unwrap_or_else(|e| e.into_inner());
            trackers
                .iter_mut()
                .filter_map(|(id, t)| {
                    let before = t.state();
                    t.tick(now).then(|| {
                        (
                            id.clone(),
                            entered_done(before.as_ref(), t.state().as_ref()),
                        )
                    })
                })
                .collect()
        };
        for (id, done) in changed {
            self.mark_changed(&id);
            if done {
                let _ = self.finished.send(id);
            }
        }
    }

    /// `AgentChanged`, au plus un toutes les 100 ms, avec chaque terminal changé une fois.
    async fn publish_loop(self: Arc<Self>) {
        loop {
            self.dirty_notify.notified().await;
            tokio::time::sleep(PUBLISH_EVERY).await;
            let mut terminal_ids: Vec<String> = {
                let mut dirty = self.dirty.lock().unwrap_or_else(|e| e.into_inner());
                dirty.drain().collect()
            };
            if terminal_ids.is_empty() {
                continue;
            }
            terminal_ids.sort();
            self.terminals
                .publish(v1::event::Kind::AgentChanged(v1::AgentChanged {
                    terminal_ids,
                }));
        }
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

    /// Dix changements en 50 ms : un seul `AgentChanged`, le terminal une fois.
    #[tokio::test(start_paused = true)]
    async fn agent_changed_batched() {
        let dir = tempfile::tempdir().unwrap();
        let agents = bare(dir.path());
        let mut events = agents.terminals.events();
        tokio::spawn(agents.clone().publish_loop());
        for i in 0..10 {
            let ev = if i % 2 == 0 {
                "UserPromptSubmit"
            } else {
                "Stop"
            };
            let ev = v1::AgentHookEvent {
                terminal_id: "t".into(),
                agent: "claude".into(),
                event: ev.into(),
                ..Default::default()
            };
            agents.step("t", state::Input::Hook(Box::new(ev)), i);
            tokio::time::advance(Duration::from_millis(5)).await;
        }
        tokio::time::advance(Duration::from_millis(200)).await;
        let first = events.recv().await.unwrap();
        let Some(v1::event::Kind::AgentChanged(c)) = first.kind else {
            panic!("{first:?}")
        };
        assert_eq!(c.terminal_ids, ["t"]);
        tokio::time::advance(Duration::from_millis(500)).await;
        assert!(events.try_recv().is_err(), "un seul AgentChanged");
    }

    fn hook_ev(event: &str) -> state::Input {
        state::Input::Hook(Box::new(v1::AgentHookEvent {
            agent: "claude".into(),
            event: event.into(),
            ..Default::default()
        }))
    }

    fn status_of(agents: &Agents, id: &str) -> Option<(v1::AgentStatus, bool)> {
        agents.state_of(id).map(|s| (s.status(), s.seen))
    }

    /// `done` non vu, puis `AgentSeen` : `idle`, vu, et un `AgentChanged`.
    #[tokio::test(start_paused = true)]
    async fn seen_turns_done_idle() {
        let dir = tempfile::tempdir().unwrap();
        let agents = bare(dir.path());
        agents.step("t", hook_ev("Stop"), 1);
        assert_eq!(
            status_of(&agents, "t"),
            Some((v1::AgentStatus::Done, false))
        );
        tokio::spawn(agents.clone().publish_loop());
        let mut events = agents.terminals.events();
        agents.seen(&["t".into()]).unwrap();
        assert_eq!(status_of(&agents, "t"), Some((v1::AgentStatus::Idle, true)));
        tokio::time::advance(Duration::from_millis(200)).await;
        let ev = events.recv().await.unwrap();
        assert!(
            matches!(&ev.kind, Some(v1::event::Kind::AgentChanged(c)) if c.terminal_ids == ["t"]),
            "{ev:?}"
        );
    }

    /// Identifiant inconnu : `Ok`, aucun état créé ; `working` reste `working`.
    #[test]
    fn seen_ignores_unknown_and_working() {
        let dir = tempfile::tempdir().unwrap();
        let agents = bare(dir.path());
        agents.step("w", hook_ev("UserPromptSubmit"), 1);
        agents.seen(&["inconnu".into(), "w".into()]).unwrap();
        assert_eq!(agents.state_of("inconnu"), None);
        assert!(agents.trackers.lock().unwrap().get("inconnu").is_none());
        assert_eq!(
            status_of(&agents, "w"),
            Some((v1::AgentStatus::Working, false))
        );
    }

    /// 257 identifiants : `invalid_argument` ; 256 : accepté.
    #[test]
    fn seen_bounds() {
        let dir = tempfile::tempdir().unwrap();
        let agents = bare(dir.path());
        let ids: Vec<String> = (0..=SEEN_MAX).map(|i| i.to_string()).collect();
        assert_eq!(agents.seen(&ids).unwrap_err().code, "invalid_argument");
        assert!(agents.seen(&ids[..SEEN_MAX]).is_ok());
    }

    #[test]
    fn entered_done_cases() {
        let st = |status: v1::AgentStatus, seen: bool| v1::AgentState {
            agent: "claude".into(),
            status: status as i32,
            seen,
            ..Default::default()
        };
        let (working, done) = (
            st(v1::AgentStatus::Working, false),
            st(v1::AgentStatus::Done, false),
        );
        assert!(entered_done(Some(&working), Some(&done)));
        assert!(!entered_done(Some(&done), Some(&done)));
        assert!(!entered_done(
            Some(&working),
            Some(&st(v1::AgentStatus::Done, true))
        ));
        assert!(entered_done(None, Some(&done)));
        assert!(!entered_done(Some(&done), None));
    }

    /// `Stop` annoncé une fois à `finished` ; un second `Stop` (déjà `done`) ne l'est pas.
    #[test]
    fn finished_announces_entry_in_done() {
        let dir = tempfile::tempdir().unwrap();
        let agents = bare(dir.path());
        let mut finished = agents.finished();
        agents.step("t", hook_ev("UserPromptSubmit"), 1);
        agents.step("t", hook_ev("Stop"), 2);
        agents.step("t", hook_ev("Stop"), 3);
        assert_eq!(finished.try_recv().unwrap(), "t");
        assert!(finished.try_recv().is_err());
    }

    #[test]
    fn keep_awake_precedence() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::open(&dir.path().join("nyris.db")).unwrap();
        assert!(!keep_awake(&db), "rien");
        db.setting_put(ORCA_SETTINGS_KEY, &serde_json::json!({"keep_awake": true}))
            .unwrap();
        assert!(keep_awake(&db), "import seul");
        db.setting_put(KEEP_AWAKE_KEY, &serde_json::json!(false))
            .unwrap();
        assert!(!keep_awake(&db), "réglage Nyris au-dessus");
        db.setting_put(KEEP_AWAKE_KEY, &serde_json::json!("oui"))
            .unwrap();
        assert!(keep_awake(&db), "non booléen ignoré : l'import");
        db.setting_put(ORCA_SETTINGS_KEY, &serde_json::json!({"keep_awake": "oui"}))
            .unwrap();
        assert!(!keep_awake(&db));
    }

    #[test]
    fn imported_notifications_maps_orca_keys() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::open(&dir.path().join("nyris.db")).unwrap();
        assert_eq!(
            imported_notifications(&db),
            v1::NotificationDefaults::default()
        );
        db.setting_put(
            ORCA_SETTINGS_KEY,
            &serde_json::json!({"notifications": {
                "enabled": true, "agentTaskComplete": false, "agentNeedsInput": true,
                "terminalBell": "oui", "suppressWhenFocused": false, "dockUnreadBadge": true
            }}),
        )
        .unwrap();
        assert_eq!(
            imported_notifications(&db),
            v1::NotificationDefaults {
                enabled: Some(true),
                agent_done: Some(false),
                agent_needs_you: Some(true),
                terminal_bell: None,
                suppress_when_focused: Some(false),
                dock_badge: Some(true),
            }
        );
    }

    /// `working` suit l'existence d'un agent `working`.
    #[test]
    fn working_follows_states() {
        let dir = tempfile::tempdir().unwrap();
        let agents = bare(dir.path());
        let working = agents.working();
        agents.step("t", hook_ev("UserPromptSubmit"), 1);
        assert!(*working.borrow());
        agents.step("t", hook_ev("Stop"), 2);
        assert!(!*working.borrow());
    }

    /// `AwakeSet` écrit le réglage et le relit ; « tenu » faux sans éveil démarré.
    #[test]
    fn awake_set_persists() {
        let dir = tempfile::tempdir().unwrap();
        let agents = bare(dir.path());
        assert!(!agents.attention().keep_awake);
        let a = agents.awake_set(true).unwrap();
        assert!(a.keep_awake && !a.awake_held);
        assert!(keep_awake(&agents.db.lock().unwrap()));
    }

    /// Éveil démarré avec un faux programme : un agent qui travaille → `AwakeChanged { held: true }`,
    /// lu aussi par `attention()`.
    #[tokio::test]
    async fn awake_changed_published() {
        let dir = tempfile::tempdir().unwrap();
        let agents = bare(dir.path());
        let prog = dir.path().join("caffeinate");
        std::fs::write(&prog, "#!/bin/sh\nexec sleep 600\n").unwrap();
        std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
        agents.awake_set(true).unwrap();
        let mut events = agents.terminals.events();
        let timing = awake::Timing {
            release_after: Duration::from_secs(600),
            retry_base: Duration::from_secs(600),
        };
        let tasks = agents.awake_start(prog, timing);
        agents.step("t", hook_ev("UserPromptSubmit"), 1);
        let ev = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if let Some(v1::event::Kind::AwakeChanged(a)) = events.recv().await.unwrap().kind {
                    return a;
                }
            }
        })
        .await
        .expect("AwakeChanged attendu");
        assert!(ev.held);
        assert!(agents.attention().awake_held);
        for t in tasks {
            t.abort();
        }
    }

    #[test]
    fn live_agent_cases() {
        let dir = tempfile::tempdir().unwrap();
        let agents = bare(dir.path());
        let ids = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(!agents.live_agent(&ids(&["aucun"])), "aucun état");
        for (event, live) in [
            ("UserPromptSubmit", true),
            ("PermissionRequest", true),
            ("Stop", false),
            ("SessionStart", false),
            ("StopFailure", false),
        ] {
            agents.step("t", hook_ev(event), 1);
            assert_eq!(agents.live_agent(&ids(&["x", "t"])), live, "{event}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn detect_force_redetects() {
        let dir = tempfile::tempdir().unwrap();
        let agents = bare(dir.path());
        let first = agents.catalog(false).detected_at;
        assert!(agents.catalog(true).detected_at > first);
    }
}
