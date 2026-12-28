//! Intégrations des agents (J6b, spec §5.5) : interrupteur par agent et par compte, pose, vérification et
//! retrait des entrées de Nyris dans les réglages de l'agent, état rendu à l'app.
//!
//! Réglage rangé dans `daemon_settings`, clé `agents.integrations` :
//! `{ "<agent>": { "<compte>": { "enabled": bool, "statusline": "<settings.json>" } } }` ; compte vide :
//! celui du système (J6d ajoute les autres). `enabled` absent : actif si l'agent est installé, sauf si
//! l'import d'Orca dit `agentStatusHooksEnabled: false`. `statusline` : fichier où Nyris a enchaîné le
//! `statusLine` ; s'il ne l'est plus, l'utilisateur l'a changé et Nyris n'y touche plus.
//!
//! Garde-fou : avec `NYRIS_AGENT_INTEGRATIONS=0` (tous les processus lancés par cargo,
//! `.cargo/config.toml`), rien n'est jamais écrit chez un agent : l'état se lit seulement.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use nyris_protocol::v1;
use serde::{Deserialize, Serialize};

use super::claude::{self, Slot};
use super::detect::Detection;
use super::json_file;
use super::{Agents, ORCA_SETTINGS_KEY};
use crate::projects;

/// Clé de `daemon_settings` de l'interrupteur des intégrations.
pub(crate) const INTEGRATIONS_KEY: &str = "agents.integrations";
/// Détail sous Windows.
const WINDOWS_DETAIL: &str = "Hooks sous Windows : J14";
/// Agents qui ont une intégration (Codex : tâche 4).
const AGENTS: [&str; 2] = ["claude", "codex"];

/// Dossiers des agents, résolus une fois dans l'environnement du démon (les tests construisent les leurs).
#[derive(Debug, Clone, Default)]
pub(crate) struct AgentHomes {
    /// `$CLAUDE_CONFIG_DIR`, sinon `$HOME/.claude` ; `None` sans l'un ni l'autre.
    pub claude: Option<PathBuf>,
    /// `NYRIS_AGENT_INTEGRATIONS` ne vaut pas `0` : le démon peut écrire chez les agents.
    pub write: bool,
}

impl AgentHomes {
    pub(crate) fn from_env() -> AgentHomes {
        let homes = AgentHomes::from_vars(|k| std::env::var_os(k));
        if !homes.write {
            tracing::info!(
                "intégrations des agents coupées, réglages des agents jamais lus (NYRIS_AGENT_INTEGRATIONS=0)"
            );
        }
        homes
    }

    /// `from_env` sur les variables que rend `get`. `NYRIS_AGENT_INTEGRATIONS=0` : aucun dossier résolu,
    /// rien n'est même lu chez les agents (tests lancés par cargo avec le vrai `HOME`).
    fn from_vars(get: impl Fn(&str) -> Option<OsString>) -> AgentHomes {
        let var = |k: &str| get(k).filter(|v| !v.is_empty());
        if var("NYRIS_AGENT_INTEGRATIONS").is_some_and(|v| v == "0") {
            return AgentHomes {
                claude: None,
                write: false,
            };
        }
        let home = var(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
        let claude = var("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .or_else(|| home.map(|h| PathBuf::from(h).join(".claude")));
        AgentHomes {
            claude,
            write: true,
        }
    }
}

/// Interrupteur d'un agent pour un compte.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Record {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    statusline: Option<String>,
}

/// Agent → compte → interrupteur.
type Records = BTreeMap<String, BTreeMap<String, Record>>;

/// Ce que l'on sait de Claude pour le compte du système.
struct ClaudeSeen {
    installed: bool,
    version: Option<claude::Version>,
}

impl Agents {
    fn records(&self) -> Records {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        match db.setting_get(INTEGRATIONS_KEY) {
            Ok(Some(v)) => serde_json::from_value(v).unwrap_or_else(|e| {
                tracing::warn!(error = %e, "réglage des intégrations illisible : défauts");
                Records::default()
            }),
            Ok(None) => Records::default(),
            Err(e) => {
                tracing::warn!(error = %e, "base : réglage des intégrations");
                Records::default()
            }
        }
    }

    fn put_records(&self, records: &Records) -> Result<(), v1::Error> {
        let v = serde_json::to_value(records).map_err(|e| projects::err("io", e.to_string()))?;
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        db.setting_put(INTEGRATIONS_KEY, &v)
            .map_err(|e| projects::err("db", e.to_string()))
    }

    /// `agentStatusHooksEnabled` importé d'Orca (`None` : non importé).
    fn orca_hooks_enabled(&self) -> Option<bool> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        db.setting_get(ORCA_SETTINGS_KEY).ok().flatten()?["hooks_enabled"].as_bool()
    }

    /// Interrupteur effectif : le choix de l'utilisateur, sinon actif si installé et pas coupé dans Orca.
    fn enabled(&self, record: Option<&Record>, installed: bool) -> bool {
        record
            .and_then(|r| r.enabled)
            .unwrap_or_else(|| installed && self.orca_hooks_enabled() != Some(false))
    }

    fn claude_seen(&self, detection: &Detection) -> ClaudeSeen {
        let binary = detection.found.get("claude");
        let statusline = self
            .claude_statusline_version
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let version = match binary {
            Some(b) => claude::claude_version(b, statusline.as_deref()),
            None => statusline.as_deref().and_then(claude::parse_version),
        };
        ClaudeSeen {
            installed: binary.is_some(),
            version,
        }
    }

    /// Dernière version de Claude lue dans un `statusLine` reçu.
    pub(crate) fn note_claude_version(&self, version: &str) {
        if version.is_empty() {
            return;
        }
        let mut seen = self
            .claude_statusline_version
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if seen.as_deref() != Some(version) {
            *seen = Some(version.to_owned());
        }
    }

    /// Pose (`enable`) ou retire les entrées de Nyris dans `path` ; `record.statusline` suit le
    /// `statusLine` enchaîné. Fichier illisible : `integration_unreadable`, rien d'écrit.
    fn claude_converge(
        &self,
        path: &Path,
        version: Option<claude::Version>,
        enable: bool,
        record: &mut Record,
    ) -> Result<(), v1::Error> {
        let key = path.to_string_lossy().into_owned();
        let line_on = enable && claude::knows_statusline(version);
        let was_chained_here = record.statusline.as_deref() == Some(key.as_str());
        let mut not_object = false;
        let mut slot_after = Slot::Empty;
        json_file::update(path, |v| {
            if !v.is_object() {
                not_object = true;
                return false;
            }
            let events = claude::wanted_events(v, version);
            let mut changed = claude::apply_hooks(v, &events, enable);
            let chained = matches!(claude::statusline_slot(v), Slot::Chained(..));
            // Enchaîné ici par Nyris, puis changé ou effacé par l'utilisateur : Nyris n'y touche plus.
            let left = line_on && was_chained_here && !chained;
            if !left {
                changed |= claude::chain_statusline(v, &self.statusline_script, line_on);
            }
            slot_after = claude::statusline_slot(v);
            changed
        })?;
        if not_object {
            return Err(projects::err(
                "integration_unreadable",
                format!(
                    "réglages illisibles, non modifiés : {} (racine JSON autre qu'un objet)",
                    path.display()
                ),
            ));
        }
        if !line_on {
            record.statusline = None;
        } else if matches!(slot_after, Slot::Chained(..)) {
            record.statusline = Some(key);
        }
        Ok(())
    }

    /// État de l'intégration de Claude (compte du système), lu sans rien écrire.
    fn claude_state(&self, seen: &ClaudeSeen, record: Option<&Record>) -> v1::AgentIntegration {
        use v1::IntegrationState as S;
        let mut item = v1::AgentIntegration {
            agent: "claude".into(),
            account_id: String::new(),
            enabled: self.enabled(record, seen.installed),
            hooks: S::Absent.into(),
            statusline: S::Absent.into(),
            shell_function: S::Unspecified.into(),
            path: String::new(),
            detail: String::new(),
        };
        if cfg!(windows) {
            item.hooks = S::Unsupported.into();
            item.statusline = S::Unsupported.into();
            item.detail = WINDOWS_DETAIL.into();
            return item;
        }
        if !self.homes.write {
            item.detail =
                "Intégrations coupées dans cet environnement, réglages de Claude non lus \
                           (NYRIS_AGENT_INTEGRATIONS=0)"
                    .into();
            return item;
        }
        let Some(dir) = &self.homes.claude else {
            item.detail = "Dossier de Claude inconnu : ni CLAUDE_CONFIG_DIR ni HOME".into();
            return item;
        };
        let path = claude::settings_path(dir);
        item.path = path.to_string_lossy().into_owned();
        let mut details = Vec::new();
        if !seen.installed {
            details.push("Claude n'est pas installé".to_owned());
        }
        let unreadable = |why: &str| {
            format!(
                "Réglages illisibles, jamais réécrits : {} ({why})",
                path.display()
            )
        };
        match json_file::read(&path) {
            json_file::Read::Missing => {}
            json_file::Read::Unreadable(why) => {
                item.hooks = S::Unreadable.into();
                item.statusline = S::Unreadable.into();
                details.insert(0, unreadable(&why));
            }
            json_file::Read::Json { value, .. } if !value.is_object() => {
                item.hooks = S::Unreadable.into();
                item.statusline = S::Unreadable.into();
                details.insert(0, unreadable("racine JSON autre qu'un objet"));
            }
            json_file::Read::Json { value, .. } => {
                let events = claude::wanted_events(&value, seen.version);
                if claude::hooks_posed(&value, &events) {
                    item.hooks = S::Posed.into();
                }
                match claude::statusline_slot(&value) {
                    Slot::Chained(..) => item.statusline = S::Posed.into(),
                    Slot::Foreign => details
                        .push("statusLine d'un autre type que « command » : non enchaîné".into()),
                    Slot::Plain(_) | Slot::Empty
                        if record.and_then(|r| r.statusline.as_deref())
                            == Some(item.path.as_str()) =>
                    {
                        details.push(
                            "statusLine changé à la main : Nyris n'y touche plus (couper puis \
                             rallumer l'intégration pour l'enchaîner)"
                                .into(),
                        );
                    }
                    Slot::Plain(c) if !claude::chainable(&c) => details
                        .push("statusLine non enchaîné : sa commande finit par « \\ »".into()),
                    Slot::Plain(_) | Slot::Empty => {}
                }
            }
        }
        item.detail = details.join(" ; ");
        item
    }

    fn integrations_of(
        &self,
        detection: &Detection,
        records: &Records,
    ) -> Vec<v1::AgentIntegration> {
        let seen = self.claude_seen(detection);
        let record = records.get("claude").and_then(|a| a.get(""));
        vec![self.claude_state(&seen, record)]
    }

    /// État des intégrations (`AgentIntegrationGet`). Bloquant (détection, lectures) : hors du runtime.
    pub(crate) fn integrations(&self) -> Vec<v1::AgentIntegration> {
        let detection = self.detection(false);
        let _guard = self
            .integrations_last
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.integrations_of(&detection, &self.records())
    }

    /// Publie `AgentIntegrationsChanged` si l'état a changé depuis la dernière lecture publiée ; rend l'état.
    fn refresh(
        &self,
        last: &mut Option<Vec<v1::AgentIntegration>>,
        detection: &Detection,
        records: &Records,
    ) -> Vec<v1::AgentIntegration> {
        let items = self.integrations_of(detection, records);
        if last.as_ref() != Some(&items) {
            if last.is_some() {
                self.terminals
                    .publish(v1::event::Kind::AgentIntegrationsChanged(
                        v1::AgentIntegrationsChanged {},
                    ));
            }
            *last = Some(items.clone());
        }
        items
    }

    /// Active ou coupe l'intégration de `agent` (`AgentIntegrationSet`) : rangé, puis posé ou retiré tout de
    /// suite. Bloquant : hors du runtime, sous la barrière d'écriture.
    pub(crate) fn set_integration(
        &self,
        agent: &str,
        account_id: &str,
        enabled: bool,
    ) -> Result<Vec<v1::AgentIntegration>, v1::Error> {
        if !AGENTS.contains(&agent) {
            return Err(projects::err(
                "invalid_argument",
                format!("agent sans intégration : {agent}"),
            ));
        }
        if !account_id.is_empty() {
            return Err(projects::err(
                "invalid_argument",
                format!("compte inconnu : {account_id}"),
            ));
        }
        let detection = self.detection(false);
        let mut last = self
            .integrations_last
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut records = self.records();
        let record = records
            .entry(agent.to_owned())
            .or_default()
            .entry(account_id.to_owned())
            .or_default();
        record.enabled = Some(enabled);
        let mut result = Ok(());
        if agent == "claude"
            && self.homes.write
            && !cfg!(windows)
            && let Some(dir) = &self.homes.claude
        {
            let seen = self.claude_seen(&detection);
            // Retirer est toujours sûr ; poser attend que Claude soit installé.
            if !enabled || seen.installed {
                result = self.claude_converge(
                    &claude::settings_path(dir),
                    seen.version,
                    enabled,
                    record,
                );
            }
        }
        self.put_records(&records)?;
        let items = self.refresh(&mut last, &detection, &records);
        result.map(|()| items)
    }

    /// Vérifie les intégrations (démarrage du démon, chaque `AgentDetect`) : un agent installé a ses
    /// entrées posées si l'interrupteur est actif (une entrée retirée par l'utilisateur est remise),
    /// retirées sinon ; `AgentIntegrationsChanged` si un état change. Bloquant : hors du runtime.
    pub(crate) fn verify_integrations(&self) {
        let detection = self.detection(false);
        let mut last = self
            .integrations_last
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut records = self.records();
        let seen = self.claude_seen(&detection);
        if self.homes.write
            && !cfg!(windows)
            && seen.installed
            && let Some(dir) = &self.homes.claude
        {
            let before = records.clone();
            let record = records
                .entry("claude".into())
                .or_default()
                .entry(String::new())
                .or_default();
            let enabled = self.enabled(Some(record), true);
            let path = claude::settings_path(dir);
            if let Err(e) = self.claude_converge(&path, seen.version, enabled, record) {
                tracing::warn!(
                    code = e.code,
                    error = e.message,
                    "intégration de Claude non vérifiée"
                );
            }
            // Rien d'ajouté pour un interrupteur jamais touché.
            if let Some(accounts) = records.get_mut("claude") {
                if accounts.get("") == Some(&Record::default()) {
                    accounts.remove("");
                }
                if accounts.is_empty() {
                    records.remove("claude");
                }
            }
            if records != before
                && let Err(e) = self.put_records(&records)
            {
                tracing::warn!(error = e.message, "base : réglage des intégrations");
            }
        }
        self.refresh(&mut last, &detection, &records);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use serde_json::json;

    use super::*;

    /// Agents dont Claude est installé (lien vers `versions/2.1.300`), `CLAUDE_CONFIG_DIR` sous `dir`.
    fn agents(dir: &Path, write: bool) -> std::sync::Arc<Agents> {
        let homes = AgentHomes {
            claude: Some(dir.join("claude-config")),
            write,
        };
        let agents = super::super::tests::bare_with(dir, homes);
        let versions = dir.join("share/claude/versions");
        std::fs::create_dir_all(&versions).unwrap();
        let bin = versions.join("2.1.300");
        std::fs::write(&bin, "").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = dir.join("bin");
        std::fs::create_dir_all(&path).unwrap();
        std::os::unix::fs::symlink(&bin, path.join("claude")).unwrap();
        let detection = super::super::detect::detect(path.as_os_str(), 1);
        *agents.detection.lock().unwrap() = Some((tokio::time::Instant::now(), detection, true));
        agents
    }

    fn settings(dir: &Path) -> PathBuf {
        dir.join("claude-config/settings.json")
    }

    #[tokio::test]
    async fn default_on_when_installed() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path(), true);
        agents.verify_integrations();
        let items = agents.integrations();
        assert_eq!(items.len(), 1);
        assert!(items[0].enabled);
        assert_eq!(items[0].hooks(), v1::IntegrationState::Posed);
        assert_eq!(items[0].statusline(), v1::IntegrationState::Posed);
        assert_eq!(items[0].shell_function(), v1::IntegrationState::Unspecified);
        let v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(settings(dir.path())).unwrap()).unwrap();
        assert!(
            v["hooks"]["SessionEnd"].is_array(),
            "2.1.300 connaît SessionEnd"
        );
    }

    #[tokio::test]
    async fn orca_off_respected() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path(), true);
        agents
            .db
            .lock()
            .unwrap()
            .setting_put(ORCA_SETTINGS_KEY, &json!({ "hooks_enabled": false }))
            .unwrap();
        agents.verify_integrations();
        assert!(!settings(dir.path()).exists());
        assert!(!agents.integrations()[0].enabled);
    }

    /// `NYRIS_AGENT_INTEGRATIONS=0` : rien d'écrit, ni à la vérification ni à l'activation.
    #[tokio::test]
    async fn read_only_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path(), false);
        agents.verify_integrations();
        let items = agents.set_integration("claude", "", true).unwrap();
        assert!(!settings(dir.path()).exists());
        assert!(!dir.path().join("claude-config").exists());
        assert_eq!(items[0].hooks(), v1::IntegrationState::Absent);
        assert!(items[0].detail.contains("NYRIS_AGENT_INTEGRATIONS"));
    }

    /// Variable à `0` : aucun dossier d'agent résolu, même avec `HOME` et `CLAUDE_CONFIG_DIR` ; sinon
    /// `CLAUDE_CONFIG_DIR`, puis `HOME/.claude`.
    #[test]
    fn from_vars_off_resolves_nothing() {
        let vars = |off: Option<&'static str>, config: Option<&'static str>| {
            move |k: &str| -> Option<OsString> {
                match k {
                    "NYRIS_AGENT_INTEGRATIONS" => off.map(OsString::from),
                    "CLAUDE_CONFIG_DIR" => config.map(OsString::from),
                    "HOME" => Some("/home/u".into()),
                    _ => None,
                }
            }
        };
        let off = AgentHomes::from_vars(vars(Some("0"), Some("/c")));
        assert!(off.claude.is_none() && !off.write);
        let on = AgentHomes::from_vars(vars(Some("1"), Some("/c")));
        assert_eq!(on.claude.as_deref(), Some(Path::new("/c")));
        assert!(on.write);
        let home = AgentHomes::from_vars(vars(None, Some("")));
        assert_eq!(home.claude.as_deref(), Some(Path::new("/home/u/.claude")));
        // Coupé : rien n'est lu, l'état le dit.
        let dir = tempfile::tempdir().unwrap();
        let agents = super::super::tests::bare_with(dir.path(), off);
        let item = &agents.integrations()[0];
        assert!(item.path.is_empty());
        assert!(
            item.detail.contains("NYRIS_AGENT_INTEGRATIONS=0"),
            "{}",
            item.detail
        );
    }

    #[tokio::test]
    async fn set_validates_and_reports_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path(), true);
        for (agent, account) in [("aider", ""), ("", ""), ("claude", "x")] {
            let e = agents.set_integration(agent, account, true).unwrap_err();
            assert_eq!(e.code, "invalid_argument", "{agent}");
        }
        std::fs::create_dir_all(dir.path().join("claude-config")).unwrap();
        std::fs::write(settings(dir.path()), "{").unwrap();
        let e = agents.set_integration("claude", "", true).unwrap_err();
        assert_eq!(e.code, "integration_unreadable");
        assert_eq!(std::fs::read(settings(dir.path())).unwrap(), b"{");
        let item = &agents.integrations()[0];
        assert_eq!(item.hooks(), v1::IntegrationState::Unreadable);
        assert!(item.detail.contains("settings.json"), "{}", item.detail);
        std::fs::write(settings(dir.path()), "[]").unwrap();
        let e = agents.set_integration("claude", "", false).unwrap_err();
        assert_eq!(e.code, "integration_unreadable");
    }

    /// `statusLine` changé à la main après l'enchaînement : jamais réenchaîné, détail dit ; couper puis
    /// rallumer l'enchaîne de nouveau.
    #[tokio::test]
    async fn changed_statusline_not_rechained() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path(), true);
        agents.set_integration("claude", "", true).unwrap();
        let path = settings(dir.path());
        let mut v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        v["statusLine"]["command"] = "mine".into();
        std::fs::write(&path, v.to_string()).unwrap();
        agents.verify_integrations();
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(v["statusLine"]["command"], "mine");
        let item = &agents.integrations()[0];
        assert_eq!(item.statusline(), v1::IntegrationState::Absent);
        assert_eq!(item.hooks(), v1::IntegrationState::Posed);
        assert!(item.detail.contains("changé à la main"), "{}", item.detail);
        agents.set_integration("claude", "", false).unwrap();
        let items = agents.set_integration("claude", "", true).unwrap();
        assert_eq!(items[0].statusline(), v1::IntegrationState::Posed);
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let command = v["statusLine"]["command"].as_str().unwrap();
        assert_eq!(
            claude::parse_chained(command).map(|p| p.1).as_deref(),
            Some("mine")
        );
    }

    /// Un état qui change publie `AgentIntegrationsChanged`.
    #[tokio::test]
    async fn change_published() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path(), true);
        agents.verify_integrations();
        let mut events = agents.terminals.events();
        agents.verify_integrations();
        assert!(events.try_recv().is_err(), "rien de changé");
        agents.set_integration("claude", "", false).unwrap();
        let ev = events.try_recv().unwrap();
        assert!(matches!(
            ev.kind,
            Some(v1::event::Kind::AgentIntegrationsChanged(_))
        ));
    }
}
