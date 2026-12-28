//! Réglages des agents (J6a, spec §5.2) : `agents.default`, `agents.disabled`, `agents.<id>.command`,
//! `agents.<id>.args`, `agents.setupStartup` (J6b) dans `settings.json`, clé par clé au-dessus de l'import d'Orca (`daemon_settings`
//! clé `agents.orca`), lui-même au-dessus des défauts. Pas de variables d'environnement par
//! agent (spec, décision 18) : `agents.<id>.env` est ignoré.

use std::collections::HashMap;
use std::path::Path;

use serde_json::{Map, Value};

/// Réglages effectifs ; `None` ou absent : défaut.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AgentSettings {
    pub default: Option<String>,
    pub disabled: Option<Vec<String>>,
    pub commands: HashMap<String, Vec<String>>,
    pub args: HashMap<String, Vec<String>>,
    /// `agents.setupStartup` : `start-immediately` ou `wait-for-setup` (J6b) ; autre valeur ignorée.
    pub setup_startup: Option<String>,
}

impl AgentSettings {
    /// L'agent `def` est désactivé : listé dans `agents.disabled`, ou, sans liste, désactivé par défaut.
    pub(crate) fn disabled(&self, def: &nyris_runtime::agents::AgentDef) -> bool {
        match &self.disabled {
            Some(list) => list.iter().any(|d| d == def.id),
            None => def.default_disabled,
        }
    }
}

/// Mots d'une commande ou d'arguments : un tableau de chaînes, ou une chaîne coupée aux espaces (forme
/// d'Orca, sans guillemets du shell). Autre forme : `None`.
fn words(v: &Value) -> Option<Vec<String>> {
    match v {
        Value::String(s) => Some(s.split_whitespace().map(str::to_owned).collect()),
        Value::Array(items) => items
            .iter()
            .map(|i| i.as_str().map(str::to_owned))
            .collect(),
        _ => None,
    }
}

/// Une source (objet `agents` de `settings.json`, ou l'import d'Orca) posée sur `out`, clé par clé.
fn apply(out: &mut AgentSettings, src: &Map<String, Value>, from: &str) {
    for (key, value) in src {
        match key.as_str() {
            "default" => match value.as_str() {
                Some(s) => out.default = Some(s.to_owned()),
                None => tracing::warn!(from, "agents.default ignoré : chaîne attendue"),
            },
            "disabled" => match value
                .as_array()
                .and_then(|a| a.iter().map(|i| i.as_str().map(str::to_owned)).collect())
            {
                Some(list) => out.disabled = Some(list),
                None => tracing::warn!(from, "agents.disabled ignoré : tableau de chaînes attendu"),
            },
            "setupStartup" => match value.as_str() {
                Some(s @ ("start-immediately" | "wait-for-setup")) => {
                    out.setup_startup = Some(s.to_owned())
                }
                _ => tracing::warn!(from, "agents.setupStartup ignoré : valeur inconnue"),
            },
            // Forme de l'import d'Orca : `commands` et `args`, par agent.
            "commands" | "args" => {
                let Some(map) = value.as_object() else {
                    tracing::warn!(from, key, "réglage d'agents ignoré : objet attendu");
                    continue;
                };
                for (id, v) in map {
                    set(out, key == "commands", id, v, from);
                }
            }
            id => {
                // `agents.<id>.command`, `agents.<id>.args` ; `env` et le reste ignorés.
                let Some(per) = value.as_object() else {
                    continue;
                };
                if let Some(v) = per.get("command") {
                    set(out, true, id, v, from);
                }
                if let Some(v) = per.get("args") {
                    set(out, false, id, v, from);
                }
            }
        }
    }
}

fn set(out: &mut AgentSettings, command: bool, id: &str, v: &Value, from: &str) {
    let Some(w) = words(v) else {
        tracing::warn!(
            from,
            agent = id,
            "commande ou arguments d'agent ignorés : mal typés"
        );
        return;
    };
    let map = if command {
        &mut out.commands
    } else {
        &mut out.args
    };
    if w.is_empty() {
        map.remove(id);
    } else {
        map.insert(id.to_owned(), w);
    }
}

/// Réglages des agents : `settings.json` (`settings`) l'emporte, clé par clé, sur l'import d'Orca
/// (`imported`), qui l'emporte sur le défaut. Une valeur mal typée est ignorée (journalisée), jamais une
/// erreur ; un fichier absent ou illisible vaut défaut.
pub(crate) fn read(settings: &Path, imported: Option<&Value>) -> AgentSettings {
    let mut out = AgentSettings::default();
    if let Some(Value::Object(orca)) = imported {
        apply(&mut out, orca, "import d'Orca");
    }
    if let Some(agents) = crate::terminals::shell::settings_object(settings, "agents") {
        apply(&mut out, &agents, "settings.json");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn file(dir: &Path, v: Value) -> std::path::PathBuf {
        let p = dir.join("settings.json");
        std::fs::write(&p, v.to_string()).unwrap();
        p
    }

    #[test]
    fn settings_win_over_orca_import() {
        let dir = tempfile::tempdir().unwrap();
        let p = file(
            dir.path(),
            json!({"agents": {"default": "codex", "claude": {"args": ["--verbose"]}}}),
        );
        let orca = json!({
            "default": "claude",
            "disabled": ["gemini"],
            "commands": {"claude": "/opt/claude --x"},
            "args": {"claude": "--debug"}
        });
        let s = read(&p, Some(&orca));
        assert_eq!(s.default.as_deref(), Some("codex"));
        assert_eq!(s.disabled, Some(vec!["gemini".to_owned()]));
        assert_eq!(s.commands["claude"], ["/opt/claude", "--x"]);
        assert_eq!(s.args["claude"], ["--verbose"]);
        // Sans fichier : l'import seul ; sans rien : défaut.
        let none = read(&dir.path().join("absent.json"), Some(&orca));
        assert_eq!(none.default.as_deref(), Some("claude"));
        assert_eq!(
            read(&dir.path().join("absent.json"), None),
            AgentSettings::default()
        );
    }

    #[test]
    fn bad_types_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let p = file(
            dir.path(),
            json!({"agents": {"default": 3, "disabled": "gemini", "codex": {"command": 4}}}),
        );
        let s = read(&p, None);
        assert_eq!(s, AgentSettings::default());
        std::fs::write(&p, "{pas du json").unwrap();
        assert_eq!(read(&p, None), AgentSettings::default());
    }

    #[test]
    fn setup_startup_read() {
        let dir = tempfile::tempdir().unwrap();
        let p = file(
            dir.path(),
            json!({"agents": {"setupStartup": "wait-for-setup"}}),
        );
        assert_eq!(
            read(&p, None).setup_startup.as_deref(),
            Some("wait-for-setup")
        );
        let p = file(dir.path(), json!({"agents": {"setupStartup": "plus-tard"}}));
        assert_eq!(read(&p, None).setup_startup, None);
    }

    #[test]
    fn env_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let p = file(
            dir.path(),
            json!({"agents": {"claude": {"env": {"ANTHROPIC_API_KEY": "sk-x"}, "command": "claude"}}}),
        );
        let s = read(&p, None);
        assert_eq!(s.commands["claude"], ["claude"]);
        assert!(!format!("{s:?}").contains("sk-x"));
    }
}
