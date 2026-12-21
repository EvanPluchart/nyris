//! Commandes rapides : liste globale `quick_commands` de `settings.json`, envoyée au terminal depuis
//! un menu. Bornes (libellé 80, commande 4000 caractères), défaut `[]`, lignes jointes par `"; "` et
//! Entrée finale d'après Orca (`src/shared/terminal/quick-commands/terminal-quick-commands.ts`).

use gpui::{App, Global};
use serde_json::Value;

use crate::menus::AppSettings;
use crate::settings::{Loaded, Settings, SettingsPath, load, warnings_toast};

const MAX_LABEL: usize = 80;
const MAX_COMMAND: usize = 4000;

#[derive(Debug, Clone, PartialEq)]
pub struct QuickCommand {
    pub label: String,
    pub command: String,
    pub append_enter: bool,
}

/// Commandes valides et avertissements (une entrée invalide ou trop longue est ignorée).
/// `append_enter` absent vaut vrai (Orca : `appendEnter !== false`).
pub fn quick_commands(settings: &Settings) -> (Vec<QuickCommand>, Vec<String>) {
    let mut warnings = Vec::new();
    let items = match settings.root_value("quick_commands") {
        None | Some(Value::Null) => return (Vec::new(), warnings),
        Some(Value::Array(items)) => items,
        Some(_) => {
            warnings.push("quick_commands : liste attendue, ignorée".into());
            return (Vec::new(), warnings);
        }
    };
    let mut out = Vec::new();
    for (i, item) in items.iter().enumerate() {
        match parse(item) {
            Ok(cmd) => out.push(cmd),
            Err(why) => warnings.push(format!("quick_commands[{i}] : {why}, ignorée")),
        }
    }
    (out, warnings)
}

/// Dernière liste lue d'un `settings.json` valide, et derniers avertissements montrés.
#[derive(Default)]
struct LastQuick {
    list: Option<Vec<QuickCommand>>,
    warned: Vec<String>,
}

impl Global for LastQuick {}

/// Avertissements des commandes rapides montrés (chargement, `settings::show_warnings`) : pas
/// remontrés à l'ouverture d'un menu tant qu'ils ne changent pas.
pub(crate) fn warned(warnings: Vec<String>, cx: &mut App) {
    cx.default_global::<LastQuick>().warned = warnings;
}

/// Commandes valides, relues de `settings.json` à chaque ouverture d'un menu : une commande
/// ajoutée sert sans redémarrer. Fichier illisible ou invalide : la dernière liste lue (sinon
/// celle du lancement). Entrées ignorées : un toast, seulement si les avertissements ont changé.
/// Sans `SettingsPath` (tests) : les réglages en mémoire.
// ponytail: lecture synchrone d'un petit fichier au clic ; à surveiller s'il devenait gros.
pub fn configured_quick_commands(cx: &mut App) -> Vec<QuickCommand> {
    let read = match cx.try_global::<SettingsPath>() {
        Some(path) => match load(&path.0) {
            Loaded::Ok(settings) => Some(quick_commands(&settings)),
            Loaded::Missing => Some((Vec::new(), Vec::new())),
            Loaded::Invalid(_) => None,
        },
        None => cx
            .try_global::<AppSettings>()
            .map(|s| quick_commands(&s.settings)),
    };
    let Some((list, warnings)) = read else {
        let last = cx.default_global::<LastQuick>().list.clone();
        return last.unwrap_or_else(|| {
            cx.try_global::<AppSettings>()
                .map(|s| quick_commands(&s.settings).0)
                .unwrap_or_default()
        });
    };
    let last = cx.default_global::<LastQuick>();
    last.list = Some(list.clone());
    if last.warned != warnings {
        last.warned = warnings.clone();
        let ignored = warnings.len();
        warnings_toast(warnings, ignored, cx);
    }
    list
}

fn parse(item: &Value) -> Result<QuickCommand, &'static str> {
    let text = |key| item.get(key).and_then(Value::as_str);
    // Libellé affiché : sans contrôles ni bidi (`sanitize_title`).
    let label = nyris_protocol::term::sanitize_title(text("label").ok_or("libellé manquant")?);
    let command = text("command").ok_or("commande manquante")?.trim_end();
    let append_enter = match item.get("append_enter") {
        None => true,
        Some(v) => v.as_bool().ok_or("append_enter doit être vrai ou faux")?,
    };
    if label.is_empty() || command.trim().is_empty() {
        return Err("libellé ou commande vide");
    }
    if label.chars().count() > MAX_LABEL {
        return Err("libellé de plus de 80 caractères");
    }
    if command.chars().count() > MAX_COMMAND {
        return Err("commande de plus de 4000 caractères");
    }
    Ok(QuickCommand {
        label,
        command: command.to_owned(),
        append_enter,
    })
}

/// Octets envoyés : une seule ligne telle quelle (une espace en tête garde la commande hors de
/// l'historique du shell) ; plusieurs lignes coupées, vides retirées, jointes par `"; "` (une seule
/// liste de commandes : un programme au premier plan ne lit pas les suivantes) ; puis `\r` si
/// `append_enter`.
pub fn input_bytes(cmd: &QuickCommand) -> Vec<u8> {
    let mut text = if cmd.command.contains(['\r', '\n']) {
        cmd.command
            .split(['\r', '\n'])
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("; ")
    } else {
        cmd.command.clone()
    };
    if cmd.append_enter {
        text.push('\r');
    }
    text.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(json: &str) -> (Vec<QuickCommand>, Vec<String>) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, json).unwrap();
        let crate::settings::Loaded::Ok(settings) = crate::settings::load(&path) else {
            panic!("réglages attendus");
        };
        quick_commands(&settings)
    }

    fn cmd(command: &str, append_enter: bool) -> QuickCommand {
        QuickCommand {
            label: "x".into(),
            command: command.into(),
            append_enter,
        }
    }

    #[test]
    fn quick_command_multiline_joined() {
        assert_eq!(
            input_bytes(&cmd("  cd src \r\n\n make\r\rls  ", false)),
            b"cd src; make; ls"
        );
        assert_eq!(input_bytes(&cmd("git status", false)), b"git status");
        // Une ligne : intacte, espace de tête comprise (hors de l'historique du shell).
        assert_eq!(input_bytes(&cmd(" secret", true)), b" secret\r");
    }

    #[test]
    fn quick_command_append_enter() {
        assert_eq!(input_bytes(&cmd("ls", true)), b"ls\r");
        assert_eq!(input_bytes(&cmd("a\nb", true)), b"a; b\r");
        let (list, warnings) = of(r#"{"quick_commands":[{"label":"L","command":"ls"}]}"#);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(list[0].append_enter, "absent : vrai (Orca)");
    }

    #[test]
    fn quick_command_limits_enforced() {
        assert_eq!(of("{}"), (Vec::new(), Vec::new()), "défaut : []");
        let long_label = "é".repeat(81);
        let long_command = "x".repeat(4001);
        let json = serde_json::json!({ "quick_commands": [
            {"label": "é".repeat(80), "command": "x".repeat(4000), "append_enter": false},
            {"label": long_label, "command": "ls"},
            {"label": "L", "command": long_command},
            {"label": "L"},
            {"label": 3, "command": "ls"},
            {"label": "L", "command": "ls", "append_enter": "oui"},
            {"label": "  ", "command": "ls"},
            {"label": "L", "command": " \n "},
            {"label": "\u{202e}\u{7}", "command": "ls"},
            "ls",
            {"label": "a\u{202e}b\u{1b}", "command": "ls"},
        ]});
        let (list, warnings) = of(&json.to_string());
        assert_eq!(list.len(), 2, "{list:?}");
        assert_eq!(list[0].label.chars().count(), 80);
        assert_eq!(list[0].command.len(), 4000);
        assert!(!list[0].append_enter);
        assert_eq!(list[1].label, "ab", "contrôles et bidi retirés");
        assert_eq!(warnings.len(), 9, "{warnings:?}");
        assert!(warnings[0].starts_with("quick_commands[1] : libellé"));
        assert!(warnings[1].starts_with("quick_commands[2] : commande de plus"));
        let (list, warnings) = of(r#"{"quick_commands":{"label":"L"}}"#);
        assert!(list.is_empty());
        assert_eq!(warnings.len(), 1);
    }
}
