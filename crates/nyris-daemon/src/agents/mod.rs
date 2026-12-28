//! Agents (J6a) : catalogue effectif et détection. Le catalogue lui-même vit dans
//! `nyris_runtime::agents`.

pub(crate) mod claude;
pub(crate) mod codex;
pub(crate) mod codex_rpc;
pub(crate) mod detect;
pub(crate) mod foreground;
pub(crate) mod hooks;
pub(crate) mod integrations;
pub(crate) mod json_file;
pub(crate) mod launch;
pub(crate) mod resume;
pub(crate) mod sessions;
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
use tokio::sync::Notify;
use tokio::time::Instant;

use crate::db::Db;
use crate::server::WriteGate;
use crate::terminals::{AgentSignal, Terminals};
use detect::Detection;
pub(crate) use integrations::AgentHomes;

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
    /// Dossiers des agents et droit d'y écrire (intégrations, J6b).
    homes: AgentHomes,
    /// `$NYRIS_HOME/agents/nyris-claude-statusline.sh`.
    statusline_script: PathBuf,
    /// Plus petite `version` des `statusLine` de Claude reçus.
    claude_statusline_version: Mutex<Option<String>>,
    /// Dernier état des intégrations publié.
    integrations_last: Mutex<Option<Vec<v1::AgentIntegration>>>,
    /// Sérialise les écritures des intégrations, serveur d'app de Codex compris.
    integrations_write: tokio::sync::Mutex<()>,
    /// Projets déjà ouverts depuis le démarrage (confiance de Codex à la première ouverture).
    opened: Mutex<HashSet<String>>,
    /// Session vue vivre dans le shell actuel de chaque terminal (J6b).
    sessions: Mutex<HashMap<String, sessions::Live>>,
    /// Bandeau de chaque terminal qui en a un (`TerminalInfo.banner`, J6b).
    banners: Mutex<HashMap<String, v1::AgentBanner>>,
    /// Terminaux où une commande (reprise, lancement) est en cours d'écriture (`resume::Writing`).
    writing: Mutex<HashSet<String>>,
    /// Lancements d'agents en attente de l'invite ou du setup, par terminal (J6b, `launch.rs`).
    launches: Mutex<HashMap<String, launch::Pending>>,
    /// Choix du lancement d'un agent sans identifiant de session choisi (Codex), rangés dans la première
    /// session qu'il ouvre dans ce terminal.
    chosen: Mutex<HashMap<String, launch::Chosen>>,
    /// Barrière d'écriture du démon : les fins de session venues des terminaux (invite, fermeture)
    /// écrivent sous elle.
    writes: WriteGate,
}

impl Agents {
    pub(crate) fn new(
        terminals: Arc<Terminals>,
        db: Arc<Mutex<Db>>,
        data_dir: &std::path::Path,
        homes: AgentHomes,
        writes: WriteGate,
    ) -> Arc<Agents> {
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
            homes,
            statusline_script: data_dir.join("agents").join(claude::STATUSLINE_FILE),
            claude_statusline_version: Mutex::default(),
            integrations_last: Mutex::default(),
            integrations_write: tokio::sync::Mutex::default(),
            opened: Mutex::default(),
            sessions: Mutex::default(),
            banners: Mutex::default(),
            writing: Mutex::default(),
            launches: Mutex::default(),
            chosen: Mutex::default(),
            writes,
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
                    enabled: !settings.disabled(def),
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

    /// Un événement de hook appliqué passe à l'état du terminal, avec la session courante qui en résulte
    /// (`None` : inchangée).
    fn apply(&self, ev: v1::AgentHookEvent, now_ms: i64, session: Option<(String, String)>) {
        #[cfg(test)]
        self.last_event
            .lock()
            .unwrap()
            .insert(ev.terminal_id.clone(), ev.clone());
        let id = ev.terminal_id.clone();
        self.step_with(&id, state::Input::Hook(Box::new(ev)), now_ms, |t| {
            if let Some((session_id, title)) = session {
                t.set_session(session_id, title);
            }
        });
    }

    /// Applique `input` à l'état de `id` ; un changement est publié (regroupé sur 100 ms).
    fn step(&self, id: &str, input: state::Input, now_ms: i64) {
        self.step_with(id, input, now_ms, |_| {});
    }

    /// `step`, `before` appliqué au suivi d'abord.
    fn step_with(
        &self,
        id: &str,
        input: state::Input,
        now_ms: i64,
        before: impl FnOnce(&mut state::Tracker),
    ) {
        let changed = {
            let mut trackers = self.trackers.lock().unwrap_or_else(|e| e.into_inner());
            let tracker = trackers.entry(id.to_owned()).or_default();
            before(tracker);
            let changed = tracker.step(input, now_ms);
            if tracker.idle() {
                trackers.remove(id);
            }
            changed
        };
        if changed {
            self.mark_changed(id);
        }
    }

    fn mark_changed(&self, id: &str) {
        let mut dirty = self.dirty.lock().unwrap_or_else(|e| e.into_inner());
        dirty.insert(id.to_owned());
        self.dirty_notify.notify_one();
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
            // Shell neuf : rien de l'ancien processus ne vaut plus ; après la perte du PTY, la session
            // restée ouverte est reprise.
            AgentSignal::Reborn(id, lost) => {
                self.forget_terminal(&id);
                if lost {
                    let agents = self.clone();
                    tokio::spawn(async move { agents.resume_restored(&id).await });
                }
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
                    self.launch_ran(&c.terminal_id);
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
                    // Session courante à l'arrivée du repère : seule elle peut être close par lui.
                    // Celle d'un lancement dont la commande n'a pas encore tourné, jamais : cette
                    // invite précède l'agent.
                    let unarmed = self.launch_unarmed(&id);
                    let row = match unarmed {
                        true => None,
                        false => self.current_row(&id),
                    };
                    tokio::spawn(async move {
                        let shell = matches!(
                            agents.foreground_lookup(&id, Duration::ZERO).await,
                            Some((_, None))
                        );
                        if shell
                            && matches!(agents.terminals.probe(&id).await, Ok(v1::ProbeState::Idle))
                        {
                            agents.step(&id, state::Input::Prompt, now);
                            agents.prompt_back(&id, !unarmed);
                            agents.prompt_returned(&id, row).await;
                        }
                    });
                }
                _ => {}
            },
            Some(Kind::TerminalExited(e)) => self.forget_terminal(&e.terminal_id),
            _ => {}
        }
    }

    /// Terminaux sortis ou oubliés dont quelque chose reste (sortie manquée) : effacés, tout ce qui les
    /// concerne oublié. Un terminal restauré avec un shell neuf vit : son état et la session vue vivre
    /// en lui sont gardés (l'ancien processus a été oublié au lancement du shell neuf, signal `Reborn`).
    fn sweep(&self) {
        // Tout ce qui est tenu par terminal : états, bandeaux, lancements, choix, sessions vues vivre.
        let mut ids: HashSet<String> = HashSet::new();
        ids.extend(
            self.trackers
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .keys()
                .cloned(),
        );
        ids.extend(
            self.banners
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .keys()
                .cloned(),
        );
        ids.extend(
            self.launches
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .keys()
                .cloned(),
        );
        ids.extend(
            self.chosen
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .keys()
                .cloned(),
        );
        ids.extend(
            self.sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .keys()
                .cloned(),
        );
        for id in ids {
            if self.terminals.gone(&id) {
                self.forget_terminal(&id);
            }
        }
    }

    /// Repli sur OSC 7501 après le silence des hooks : sans entrée nouvelle, l'état peut changer.
    fn tick(&self) {
        let now = crate::db::now_ms();
        let changed: Vec<String> = {
            let mut trackers = self.trackers.lock().unwrap_or_else(|e| e.into_inner());
            trackers
                .iter_mut()
                .filter_map(|(id, t)| t.tick(now).then(|| id.clone()))
                .collect()
        };
        for id in changed {
            self.mark_changed(&id);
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

    /// Agents sur des terminaux nus et une base sous `dir` ; aucun dossier d'agent, rien d'écrit chez eux.
    pub(crate) fn bare(dir: &std::path::Path) -> Arc<Agents> {
        bare_with(dir, AgentHomes::default())
    }

    /// `bare`, avec les dossiers d'agents `homes`.
    pub(crate) fn bare_with(dir: &std::path::Path, homes: AgentHomes) -> Arc<Agents> {
        let db = Arc::new(Mutex::new(crate::db::open(&dir.join("nyris.db")).unwrap()));
        let terminals = crate::terminals::tests::bare_with_settings(dir.join("settings.json"));
        Agents::new(Arc::new(terminals), db, dir, homes, WriteGate::default())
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

    /// Le balayage voit tout ce qui est tenu par terminal (bandeau, choix d'un lancement), pas seulement
    /// les états : un terminal inconnu ou sorti n'en garde rien.
    #[tokio::test]
    async fn sweep_forgets_every_map() {
        let dir = tempfile::tempdir().unwrap();
        let agents = bare(dir.path());
        let b = resume::banner(v1::BannerKind::NotResumed, "x".into());
        agents.set_banner("parti-1", Some(b));
        agents
            .chosen
            .lock()
            .unwrap()
            .insert("parti-2".into(), launch::Chosen::default());
        agents.sweep();
        assert!(agents.banner_of("parti-1").is_none());
        assert!(agents.chosen.lock().unwrap().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn detect_force_redetects() {
        let dir = tempfile::tempdir().unwrap();
        let agents = bare(dir.path());
        let first = agents.catalog(false).detected_at;
        assert!(agents.catalog(true).detected_at > first);
    }
}
