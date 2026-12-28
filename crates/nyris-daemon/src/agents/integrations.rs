//! Intégrations des agents (J6b, spec §5.5) : interrupteur par agent et par compte, pose, vérification et
//! retrait des entrées de Nyris dans les réglages de l'agent, état rendu à l'app.
//!
//! Réglage rangé dans `daemon_settings`, clé `agents.integrations` :
//! `{ "<agent>": { "<compte>": { "enabled": bool, "statusline": "<settings.json>", "trusted": [clé] } } }` ;
//! compte vide : celui du système (J6d ajoute les autres). `enabled` absent : actif si l'agent est installé,
//! sauf si l'import d'Orca dit `agentStatusHooksEnabled: false`. `statusline` (Claude) : fichier où Nyris a
//! enchaîné le `statusLine` ; s'il ne l'est plus, l'utilisateur l'a changé et Nyris n'y touche plus.
//! `trusted` (Codex) : clés d'approbation des hooks de Nyris approuvés par le serveur d'app de Codex ; des
//! hooks posés à d'autres clés sont « à approuver », et la vérification suivante les approuve.
//!
//! Écritures sérialisées par `Agents::integrations_write` ; tout ce qui lance `codex` est `async`, le reste
//! (détection, fichiers, base) hors du runtime.
//!
//! Garde-fou : avec `NYRIS_AGENT_INTEGRATIONS=0` (tous les processus lancés par cargo,
//! `.cargo/config.toml`), rien n'est jamais écrit chez un agent : l'état se lit seulement.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nyris_protocol::v1;
use serde::{Deserialize, Serialize};

use super::claude::{self, Slot};
use super::codex::{self, APPROVE_DETAIL};
use super::codex_rpc::CodexRpc;
use super::detect::{self, Detection};
use super::json_file;
use super::{Agents, ORCA_SETTINGS_KEY};
use crate::projects;
use crate::terminals::shell;

/// Clé de `daemon_settings` de l'interrupteur des intégrations.
pub(crate) const INTEGRATIONS_KEY: &str = "agents.integrations";
/// Détail sous Windows.
const WINDOWS_DETAIL: &str = "Hooks sous Windows : J14";
/// Détail de Codex quand l'intégration au shell (`terminal.shell_integration`) est coupée : sans la fonction
/// `codex`, la TUI partage un serveur d'app et ses hooks partent avec l'environnement d'un seul terminal.
const SHELL_OFF_DETAIL: &str = "Intégration au shell désactivée : Codex sans état par hook";
/// Agents qui ont une intégration.
const AGENTS: [&str; 2] = ["claude", "codex"];

/// Dossiers des agents, résolus une fois dans l'environnement du démon (les tests construisent les leurs).
#[derive(Debug, Clone, Default)]
pub(crate) struct AgentHomes {
    /// `$CLAUDE_CONFIG_DIR`, sinon `$HOME/.claude` ; `None` sans l'un ni l'autre.
    pub claude: Option<PathBuf>,
    /// `$CODEX_HOME`, sinon `$HOME/.codex` ; `None` sans l'un ni l'autre.
    pub codex: Option<PathBuf>,
    /// `codex` vient de `CODEX_HOME` : seul ce cas le pose au serveur d'app de Codex (Codex canonise un
    /// `CODEX_HOME` posé, et ses clés d'approbation ne seraient plus celles d'un `~/.codex` en lien).
    pub codex_from_env: bool,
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
                codex: None,
                codex_from_env: false,
                write: false,
            };
        }
        let home = var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
        let claude = var("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| h.join(".claude")));
        let codex_env = var("CODEX_HOME").map(PathBuf::from);
        let codex_from_env = codex_env.is_some();
        let codex = codex_env.or_else(|| home.as_ref().map(|h| h.join(".codex")));
        AgentHomes {
            claude,
            codex,
            codex_from_env,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    trusted: Vec<String>,
    /// Approbations tierces décalées pas encore déplacées (serveur d'app en échec) : refaites à la
    /// vérification suivante.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    moves: Vec<(String, String)>,
}

/// Agent → compte → interrupteur.
type Records = BTreeMap<String, BTreeMap<String, Record>>;

/// Ce que l'on sait de Claude pour le compte du système.
struct ClaudeSeen {
    installed: bool,
    version: Option<claude::Version>,
}

/// Approbation à demander au serveur d'app de Codex après l'écriture de `hooks.json`.
struct CodexJob {
    binary: PathBuf,
    home: PathBuf,
    /// `CODEX_HOME` posé au serveur d'app (`AgentHomes::codex_from_env`).
    set_home: bool,
    /// Chemins de `hooks.json`, écrit et résolu.
    sources: Vec<PathBuf>,
    /// Approbations tierces décalées : (ancienne clé, nouvelle clé).
    moves: Vec<(String, String)>,
    /// Clés des hooks de Nyris après l'écriture (`Record::trusted` une fois approuvés).
    keys: Vec<String>,
    /// `keys` sous chacun des chemins `sources` : seuls hooks que Nyris approuve.
    ours: Vec<String>,
}

/// `pending` suivi de `new` : un décalage en chaîne (a → b puis b → c) devient a → c.
fn chain_moves(pending: &[(String, String)], new: Vec<(String, String)>) -> Vec<(String, String)> {
    let mut used = vec![false; new.len()];
    let mut out: Vec<(String, String)> = pending
        .iter()
        .map(
            |(old, mid)| match new.iter().position(|(from, _)| from == mid) {
                Some(i) => {
                    used[i] = true;
                    (old.clone(), new[i].1.clone())
                }
                None => (old.clone(), mid.clone()),
            },
        )
        .collect();
    out.extend(
        new.into_iter()
            .zip(used)
            .filter(|(_, u)| !u)
            .map(|(m, _)| m),
    );
    out.retain(|(old, new)| old != new);
    out
}

/// Ce qu'une écriture laisse à faire hors du runtime bloquant : l'approbation de Codex, puis la
/// publication de l'état.
struct Pending {
    detection: Detection,
    records: Records,
    result: Result<(), v1::Error>,
    codex: Option<CodexJob>,
}

/// `f` hors du runtime.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, v1::Error> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| projects::err("io", e.to_string()))
}

/// Interrupteur du compte du système de `agent`, créé au besoin.
fn record_mut<'a>(records: &'a mut Records, agent: &str) -> &'a mut Record {
    records
        .entry(agent.to_owned())
        .or_default()
        .entry(String::new())
        .or_default()
}

/// Rien de rangé pour un interrupteur jamais touché.
fn prune(records: &mut Records) {
    records.retain(|_, accounts| {
        accounts.retain(|_, r| *r != Record::default());
        !accounts.is_empty()
    });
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

    /// Plus petite version de Claude lue dans les `statusLine` reçus : plusieurs Claude peuvent tourner
    /// (comptes, binaires), les événements posés doivent valoir pour le plus ancien. Illisible : ignorée.
    pub(crate) fn note_claude_version(&self, version: &str) {
        let Some(v) = claude::parse_version(version) else {
            return;
        };
        let mut seen = self
            .claude_statusline_version
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if seen
            .as_deref()
            .and_then(claude::parse_version)
            .is_none_or(|old| v < old)
        {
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

    /// Binaire de Codex : la surcharge de commande (`agents.commands.codex`, cherchée dans le `PATH`), sinon
    /// celui de la détection. Jamais lancé ici.
    fn codex_binary(&self, detection: &Detection) -> Option<PathBuf> {
        match self
            .settings()
            .commands
            .get("codex")
            .and_then(|c| c.first())
        {
            Some(command) => {
                let path = self.terminals.login_path_now().unwrap_or_default();
                detect::which(command, &path)
            }
            None => detection.found.get("codex").cloned(),
        }
    }

    /// Pose (`enable`) ou retire les groupes de Nyris dans le `hooks.json` de `home` ; rend l'approbation à
    /// demander à `binary` : approbations tierces décalées par l'écriture, ou hooks de Nyris posés à des clés
    /// pas encore approuvées. Fichier illisible : `integration_unreadable`, rien d'écrit.
    fn codex_converge(
        &self,
        home: &Path,
        binary: Option<&Path>,
        enable: bool,
        record: &mut Record,
    ) -> Result<Option<CodexJob>, v1::Error> {
        // Dossier absent (Codex jamais lancé) : rien à poser ni à retirer, et Codex n'est pas lancé.
        if !home.is_dir() {
            return Ok(None);
        }
        let path = codex::hooks_path(home);
        let mut not_object = false;
        let mut seen = None;
        let written = json_file::update(&path, |v| {
            if !v.is_object() {
                not_object = true;
                return false;
            }
            let before = v.clone();
            let changed = codex::apply_hooks(v, enable);
            seen = Some((before, v.clone()));
            changed
        })?;
        if not_object {
            return Err(projects::err(
                "integration_unreadable",
                format!(
                    "hooks illisibles, non modifiés : {} (racine JSON autre qu'un objet)",
                    path.display()
                ),
            ));
        }
        let Some((before, after)) = seen else {
            return Ok(None);
        };
        // Codex nomme le fichier par son chemin écrit ou résolu : les deux sont déplacés. Les déplacements
        // d'une approbation précédente en échec passent avant.
        let sources = codex::source_paths(&path);
        let new: Vec<(String, String)> = if written {
            sources
                .iter()
                .flat_map(|p| codex::shifted(&before, &after, p))
                .collect()
        } else {
            Vec::new()
        };
        let moves = chain_moves(&record.moves, new);
        record.moves.clone_from(&moves);
        let keys = codex::our_keys(&after, &path);
        let ours = sources
            .iter()
            .flat_map(|p| codex::our_keys(&after, p))
            .collect();
        if !enable {
            record.trusted.clear();
        }
        let wanted = !moves.is_empty() || (!keys.is_empty() && keys != record.trusted);
        Ok(match binary {
            Some(binary) if wanted => Some(CodexJob {
                binary: binary.to_path_buf(),
                home: home.to_path_buf(),
                set_home: self.homes.codex_from_env,
                sources,
                moves,
                keys,
                ours,
            }),
            _ => None,
        })
    }

    /// État de l'intégration de Codex (compte du système), lu sans rien écrire ni lancer : hooks, et
    /// fonction `codex` des scripts d'intégration au shell, posée quand `terminal.shell_integration` est
    /// actif.
    fn codex_state(&self, installed: bool, record: Option<&Record>) -> v1::AgentIntegration {
        use v1::IntegrationState as S;
        let mut item = self.codex_hooks_state(installed, record);
        if cfg!(windows) {
            item.shell_function = S::Unsupported.into();
        } else if shell::integration_enabled(self.terminals.settings_path()) {
            item.shell_function = S::Posed.into();
        } else {
            item.shell_function = S::Absent.into();
            item.detail = if item.detail.is_empty() {
                SHELL_OFF_DETAIL.into()
            } else {
                format!("{} ; {SHELL_OFF_DETAIL}", item.detail)
            };
        }
        item
    }

    /// Hooks de Codex dans `hooks.json` ; `shell_function` laissé à `codex_state`.
    fn codex_hooks_state(&self, installed: bool, record: Option<&Record>) -> v1::AgentIntegration {
        use v1::IntegrationState as S;
        let mut item = v1::AgentIntegration {
            agent: "codex".into(),
            account_id: String::new(),
            enabled: self.enabled(record, installed),
            hooks: S::Absent.into(),
            statusline: S::Unspecified.into(),
            shell_function: S::Unspecified.into(),
            path: String::new(),
            detail: String::new(),
        };
        if cfg!(windows) {
            item.hooks = S::Unsupported.into();
            item.detail = WINDOWS_DETAIL.into();
            return item;
        }
        if !self.homes.write {
            item.detail = "Intégrations coupées dans cet environnement, réglages de Codex non lus \
                           (NYRIS_AGENT_INTEGRATIONS=0)"
                .into();
            return item;
        }
        let Some(dir) = &self.homes.codex else {
            item.detail = "Dossier de Codex inconnu : ni CODEX_HOME ni HOME".into();
            return item;
        };
        let path = codex::hooks_path(dir);
        item.path = path.to_string_lossy().into_owned();
        let mut details = Vec::new();
        if !installed {
            details.push("Codex n'est pas installé".to_owned());
        }
        if !dir.is_dir() {
            details.push(format!(
                "Dossier de Codex absent : {} (Codex jamais lancé ; rien de posé)",
                dir.display()
            ));
            item.detail = details.join(" ; ");
            return item;
        }
        let unreadable = |why: &str| {
            format!(
                "Hooks illisibles, jamais réécrits : {} ({why})",
                path.display()
            )
        };
        match json_file::read(&path) {
            json_file::Read::Missing => {}
            json_file::Read::Unreadable(why) => {
                item.hooks = S::Unreadable.into();
                details.insert(0, unreadable(&why));
            }
            json_file::Read::Json { value, .. } if !value.is_object() => {
                item.hooks = S::Unreadable.into();
                details.insert(0, unreadable("racine JSON autre qu'un objet"));
            }
            json_file::Read::Json { value, .. } => {
                if codex::hooks_posed(&value) {
                    let trusted = record.map(|r| r.trusted.as_slice()).unwrap_or_default();
                    if codex::our_keys(&value, &path) == trusted {
                        item.hooks = S::Posed.into();
                    } else {
                        item.hooks = S::NeedsApproval.into();
                        details.push(APPROVE_DETAIL.into());
                    }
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
        let record = |agent: &str| records.get(agent).and_then(|a| a.get(""));
        let codex_installed = self.codex_binary(detection).is_some();
        vec![
            self.claude_state(&seen, record("claude")),
            self.codex_state(codex_installed, record("codex")),
        ]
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

    /// Approuve au serveur d'app de Codex (`job`) puis range les clés approuvées et publie l'état.
    async fn finish(
        self: &Arc<Self>,
        pending: Pending,
    ) -> (Result<(), v1::Error>, Vec<v1::AgentIntegration>) {
        let Pending {
            detection,
            mut records,
            mut result,
            codex,
        } = pending;
        let mut approved_now = false;
        if let Some(job) = codex {
            let approved = async {
                let mut rpc = CodexRpc::spawn(&job.binary, &job.home, job.set_home).await?;
                codex::approve(&mut rpc, &job.sources, &job.ours, &job.moves).await
            }
            .await;
            match approved {
                Ok(()) => {
                    let record = record_mut(&mut records, "codex");
                    record.trusted = job.keys;
                    record.moves.clear();
                    approved_now = true;
                }
                Err(e) => {
                    tracing::warn!(
                        code = e.code,
                        error = e.message,
                        "hooks de Codex non approuvés"
                    );
                    result = result.and(Err(e));
                }
            }
        }
        let this = self.clone();
        let items = blocking(move || {
            if approved_now && let Err(e) = this.put_records(&records) {
                tracing::warn!(error = e.message, "base : réglage des intégrations");
            }
            let mut last = this
                .integrations_last
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            this.refresh(&mut last, &detection, &records)
        })
        .await;
        match items {
            Ok(items) => (result, items),
            Err(e) => (result.and(Err(e)), Vec::new()),
        }
    }

    /// Active ou coupe l'intégration de `agent` (`AgentIntegrationSet`) : rangé, puis posé ou retiré tout de
    /// suite ; pour Codex, approuvé par son serveur d'app (`integration_needs_approval` si Codex est trop
    /// ancien). À appeler sous la barrière d'écriture.
    pub(crate) async fn set_integration(
        self: &Arc<Self>,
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
        let _serial = self.integrations_write.lock().await;
        let (this, agent) = (self.clone(), agent.to_owned());
        let pending = blocking(move || this.set_now(&agent, enabled)).await?;
        let (result, items) = self.finish(pending).await;
        result.map(|()| items)
    }

    /// Partie de `set_integration` hors du runtime : interrupteur rangé, fichier écrit.
    fn set_now(&self, agent: &str, enabled: bool) -> Pending {
        let detection = self.detection(false);
        let mut records = self.records();
        let record = record_mut(&mut records, agent);
        record.enabled = Some(enabled);
        let writable = self.homes.write && !cfg!(windows);
        let mut result = Ok(());
        let mut codex = None;
        if agent == "claude"
            && writable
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
        if agent == "codex"
            && writable
            && let Some(dir) = &self.homes.codex
        {
            let binary = self.codex_binary(&detection);
            // Codex absent : rien à approuver, les déplacements sont perdus (son retrait seul est écrit).
            if !enabled || binary.is_some() {
                match self.codex_converge(dir, binary.as_deref(), enabled, record) {
                    Ok(job) => codex = job,
                    Err(e) => result = Err(e),
                }
            }
        }
        if let Err(e) = self.put_records(&records) {
            result = result.and(Err(e));
        }
        Pending {
            detection,
            records,
            result,
            codex,
        }
    }

    /// Vérifie les intégrations (démarrage du démon, chaque `AgentDetect`) : un agent installé a ses
    /// entrées posées si l'interrupteur est actif (une entrée retirée par l'utilisateur est remise, des hooks
    /// de Codex pas encore approuvés le sont), retirées sinon ; `AgentIntegrationsChanged` si un état change.
    /// Échecs journalisés. À appeler sous la barrière d'écriture.
    pub(crate) async fn verify_integrations(self: &Arc<Self>) {
        let _serial = self.integrations_write.lock().await;
        let this = self.clone();
        let Ok(pending) = blocking(move || this.verify_now()).await else {
            return;
        };
        let _ = self.finish(pending).await;
    }

    /// Partie de `verify_integrations` hors du runtime.
    fn verify_now(&self) -> Pending {
        let detection = self.detection(false);
        let mut records = self.records();
        let before = records.clone();
        let writable = self.homes.write && !cfg!(windows);
        let seen = self.claude_seen(&detection);
        if writable
            && seen.installed
            && let Some(dir) = &self.homes.claude
        {
            let record = record_mut(&mut records, "claude");
            let enabled = self.enabled(Some(record), true);
            let path = claude::settings_path(dir);
            if let Err(e) = self.claude_converge(&path, seen.version, enabled, record) {
                tracing::warn!(
                    code = e.code,
                    error = e.message,
                    "intégration de Claude non vérifiée"
                );
            }
        }
        let mut codex = None;
        if writable
            && let Some(binary) = self.codex_binary(&detection)
            && let Some(dir) = &self.homes.codex
        {
            let record = record_mut(&mut records, "codex");
            let enabled = self.enabled(Some(record), true);
            match self.codex_converge(dir, Some(&binary), enabled, record) {
                Ok(job) => codex = job,
                Err(e) => tracing::warn!(
                    code = e.code,
                    error = e.message,
                    "intégration de Codex non vérifiée"
                ),
            }
        }
        prune(&mut records);
        let result = if records == before {
            Ok(())
        } else {
            self.put_records(&records)
        };
        if let Err(e) = &result {
            tracing::warn!(error = e.message, "base : réglage des intégrations");
        }
        Pending {
            detection,
            records,
            result: Ok(()),
            codex,
        }
    }

    /// Codex fait confiance à `root` (racine du checkout principal d'un projet `pre-trust`), si son
    /// intégration est active, Codex installé, son dossier présent et les intégrations permises dans cet
    /// environnement ; rend `true` une fois la confiance posée (ou déjà là), `false` sans rien lancer sinon. Jamais bloquant pour l'appelant qui le lance dans sa propre tâche.
    pub(crate) async fn trust_codex_project(
        self: &Arc<Self>,
        root: PathBuf,
    ) -> Result<bool, v1::Error> {
        if !self.homes.write || cfg!(windows) {
            return Ok(false);
        }
        let _serial = self.integrations_write.lock().await;
        let this = self.clone();
        let target = blocking(move || {
            let dir = this.homes.codex.clone().filter(|d| d.is_dir())?;
            let binary = this.codex_binary(&this.detection(false))?;
            let records = this.records();
            let record = records.get("codex").and_then(|a| a.get(""));
            this.enabled(record, true).then_some((binary, dir))
        })
        .await?;
        let Some((binary, dir)) = target else {
            return Ok(false);
        };
        let mut rpc = CodexRpc::spawn(&binary, &dir, self.homes.codex_from_env).await?;
        codex::trust_project(&mut rpc, &root).await?;
        Ok(true)
    }

    /// La confiance de Codex de `project_id` a été posée depuis le démarrage du démon.
    pub(crate) fn opened(&self, project_id: &str) -> bool {
        self.opened
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(project_id)
    }

    /// Retient la confiance de Codex posée pour `project_id` (première ouverture faite).
    pub(crate) fn mark_opened(&self, project_id: &str) {
        self.opened
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(project_id.to_owned());
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use serde_json::json;

    use super::*;

    /// Versions des `statusLine` : la plus petite lisible est gardée (plusieurs Claude à la fois).
    #[test]
    fn smallest_statusline_version_kept() {
        let dir = tempfile::tempdir().unwrap();
        let agents = super::super::tests::bare(dir.path());
        let seen = || agents.claude_statusline_version.lock().unwrap().clone();
        agents.note_claude_version("2.1.300");
        agents.note_claude_version("2.0.9");
        agents.note_claude_version("2.1.400");
        agents.note_claude_version("pas une version");
        agents.note_claude_version("");
        assert_eq!(seen().as_deref(), Some("2.0.9"));
        agents.note_claude_version("1.0.64");
        assert_eq!(seen().as_deref(), Some("1.0.64"));
    }

    /// Agents dont Claude est installé (lien vers `versions/2.1.300`), `CLAUDE_CONFIG_DIR` sous `dir`.
    fn agents(dir: &Path, write: bool) -> std::sync::Arc<Agents> {
        let homes = AgentHomes {
            claude: Some(dir.join("claude-config")),
            codex: Some(dir.join("codex-home")),
            codex_from_env: true,
            write,
        };
        let agents = super::super::tests::bare_with(dir, homes);
        std::fs::create_dir_all(dir.join("codex-home")).unwrap();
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
        agents.verify_integrations().await;
        let items = agents.integrations();
        assert_eq!(items.len(), 2);
        assert!(items[0].enabled);
        // Codex absent : coupé, rien d'écrit.
        assert_eq!(items[1].agent, "codex");
        assert!(!items[1].enabled);
        assert_eq!(items[1].hooks(), v1::IntegrationState::Absent);
        assert_eq!(items[1].detail, "Codex n'est pas installé");
        assert!(!dir.path().join("codex-home/hooks.json").exists());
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
        agents.verify_integrations().await;
        assert!(!settings(dir.path()).exists());
        assert!(!agents.integrations()[0].enabled);
    }

    /// `NYRIS_AGENT_INTEGRATIONS=0` : rien d'écrit, ni à la vérification ni à l'activation.
    #[tokio::test]
    async fn read_only_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path(), false);
        agents.verify_integrations().await;
        let items = agents.set_integration("claude", "", true).await.unwrap();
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
            let e = agents
                .set_integration(agent, account, true)
                .await
                .unwrap_err();
            assert_eq!(e.code, "invalid_argument", "{agent}");
        }
        std::fs::create_dir_all(dir.path().join("claude-config")).unwrap();
        std::fs::write(settings(dir.path()), "{").unwrap();
        let e = agents
            .set_integration("claude", "", true)
            .await
            .unwrap_err();
        assert_eq!(e.code, "integration_unreadable");
        assert_eq!(std::fs::read(settings(dir.path())).unwrap(), b"{");
        let item = &agents.integrations()[0];
        assert_eq!(item.hooks(), v1::IntegrationState::Unreadable);
        assert!(item.detail.contains("settings.json"), "{}", item.detail);
        std::fs::write(settings(dir.path()), "[]").unwrap();
        let e = agents
            .set_integration("claude", "", false)
            .await
            .unwrap_err();
        assert_eq!(e.code, "integration_unreadable");
    }

    /// `statusLine` changé à la main après l'enchaînement : jamais réenchaîné, détail dit ; couper puis
    /// rallumer l'enchaîne de nouveau.
    #[tokio::test]
    async fn changed_statusline_not_rechained() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path(), true);
        agents.set_integration("claude", "", true).await.unwrap();
        let path = settings(dir.path());
        let mut v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        v["statusLine"]["command"] = "mine".into();
        std::fs::write(&path, v.to_string()).unwrap();
        agents.verify_integrations().await;
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(v["statusLine"]["command"], "mine");
        let item = &agents.integrations()[0];
        assert_eq!(item.statusline(), v1::IntegrationState::Absent);
        assert_eq!(item.hooks(), v1::IntegrationState::Posed);
        assert!(item.detail.contains("changé à la main"), "{}", item.detail);
        agents.set_integration("claude", "", false).await.unwrap();
        let items = agents.set_integration("claude", "", true).await.unwrap();
        assert_eq!(items[0].statusline(), v1::IntegrationState::Posed);
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let command = v["statusLine"]["command"].as_str().unwrap();
        assert_eq!(
            claude::parse_chained(command).map(|p| p.1).as_deref(),
            Some("mine")
        );
    }

    /// Fonction `codex` du shell : posée tant que `terminal.shell_integration` est actif (défaut), absente
    /// sinon avec son détail, qui suit celui des hooks.
    #[test]
    fn codex_shell_function_state() {
        let dir = tempfile::tempdir().unwrap();
        let on = agents(dir.path(), true);
        let codex = |a: &Agents| a.integrations().remove(1);
        let item = codex(&on);
        assert_eq!(item.shell_function(), v1::IntegrationState::Posed);
        assert_eq!(item.detail, "Codex n'est pas installé");
        std::fs::write(
            dir.path().join("settings.json"),
            r#"{"terminal": {"shell_integration": false}}"#,
        )
        .unwrap();
        let item = codex(&on);
        assert_eq!(item.shell_function(), v1::IntegrationState::Absent);
        assert_eq!(
            item.detail,
            format!("Codex n'est pas installé ; {SHELL_OFF_DETAIL}")
        );
        // Sans dossier lisible (intégrations coupées), le détail du shell reste dit.
        let off = tempfile::tempdir().unwrap();
        let off_agents = agents(off.path(), false);
        std::fs::write(
            off.path().join("settings.json"),
            r#"{"terminal": {"shell_integration": false}}"#,
        )
        .unwrap();
        let item = codex(&off_agents);
        assert_eq!(item.shell_function(), v1::IntegrationState::Absent);
        assert!(item.detail.ends_with(SHELL_OFF_DETAIL), "{}", item.detail);
    }

    /// Un état qui change publie `AgentIntegrationsChanged`.
    #[tokio::test]
    async fn change_published() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path(), true);
        agents.verify_integrations().await;
        let mut events = agents.terminals.events();
        agents.verify_integrations().await;
        assert!(events.try_recv().is_err(), "rien de changé");
        agents.set_integration("claude", "", false).await.unwrap();
        let ev = events.try_recv().unwrap();
        assert!(matches!(
            ev.kind,
            Some(v1::event::Kind::AgentIntegrationsChanged(_))
        ));
    }
}
