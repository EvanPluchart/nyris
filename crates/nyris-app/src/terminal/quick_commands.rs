//! Commandes rapides : liste `quick_commands` de `settings.json`, envoyée au terminal depuis un
//! menu. Bornes (libellé 80, commande 4000 caractères ; une commande du dépôt n'a que celle du démon),
//! défaut `[]`, lignes jointes par `"; "` et Entrée finale d'après Orca
//! (`src/shared/terminal/quick-commands/terminal-quick-commands.ts`).
//!
//! Par projet (spec §5.11) : une entrée qui porte `"project": "<id>"` ne sert qu'aux panneaux des
//! espaces de ce projet, et les `commands` du fichier du dépôt s'y ajoutent une fois approuvées.
//!
//! Commande rapide d'invite (J6b, spec §5.6) : une entrée avec `"agent"` et `"prompt"` à la place de
//! `"command"` ouvre un onglet d'agent avec cette invite dans l'espace du panneau (Orca, MIT,
//! « Copyright (c) 2026 Lovecast Inc. », commit `aa011193` : `action: 'agent-prompt'` de
//! `src/shared/terminal/quick-commands/terminal-quick-command-types.ts`, forme seulement, code écrit
//! pour Nyris). Invite bornée et nettoyée comme dans le dialogue « Nouvel agent… »
//! (`launch_dialog::clean_prompt`) ; montrée seulement si le démon a `agent.v1`.

use gpui::{App, Global};
use nyris_protocol::v1;
use serde_json::Value;

use crate::menus::AppSettings;
use crate::settings::{Loaded, Settings, SettingsPath, load, warnings_toast};

const MAX_LABEL: usize = 80;
const MAX_COMMAND: usize = 4000;
/// Identifiant d'agent d'une commande d'invite, en caractères (ceux du catalogue font moins de 20).
const MAX_AGENT: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub struct QuickCommand {
    pub label: String,
    /// Vide pour une commande d'invite (`agent`).
    pub command: String,
    pub append_enter: bool,
    /// Projet de l'entrée (`"project"`) ; `None` : globale.
    pub project: Option<String>,
    /// Commande du fichier du dépôt : envoyée telle qu'approuvée, fins de ligne en Entrée (voir
    /// `input_bytes`).
    pub verbatim: bool,
    /// Commande d'invite : l'agent lancé (`"agent"`), et son invite nettoyée (`"prompt"`).
    pub agent: Option<String>,
    pub prompt: Option<String>,
}

impl QuickCommand {
    /// Lancement d'une commande d'invite (permission « Défaut ») ; `None` pour une commande du shell.
    pub fn agent_launch(&self) -> Option<v1::AgentLaunch> {
        Some(v1::AgentLaunch {
            agent: self.agent.clone()?,
            prompt: self.prompt.clone().unwrap_or_default(),
            ..Default::default()
        })
    }
}

/// Commandes du fichier du dépôt pas encore approuvées : l'invite de confiance qui les montre.
#[derive(Debug, Clone, PartialEq)]
pub struct Review {
    pub project_id: String,
    pub file: String,
    pub content: String,
    pub hash: String,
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
        if item.get("command").is_some() && item.get("prompt").is_some() {
            warnings.push("quick_commands : command et prompt à la fois, entrée ignorée".into());
            continue;
        }
        match parse(item) {
            Ok(cmd) => out.push(cmd),
            Err(why) => warnings.push(format!("quick_commands[{i}] : {why}, ignorée")),
        }
    }
    (out, warnings)
}

/// Commandes d'un panneau : globales, puis celles du projet `project_id`, puis celles du fichier du
/// dépôt (`file`) si elles sont approuvées (`trusted`), bornées comme les autres.
pub fn for_workspace(
    settings: &Settings,
    project_id: Option<&str>,
    file: &[v1::FileCommand],
    trusted: bool,
) -> Vec<QuickCommand> {
    let (list, _) = quick_commands(settings);
    let (globals, projects): (Vec<_>, Vec<_>) = list.into_iter().partition(|c| c.project.is_none());
    let mine = projects
        .into_iter()
        .filter(|c| project_id.is_some() && c.project.as_deref() == project_id);
    let project = project_id.map(str::to_owned);
    let file = file
        .iter()
        .filter(|_| trusted)
        .enumerate()
        .filter_map(|(i, c)| from_file(i + 1, c, project.clone()));
    globals.into_iter().chain(mine).chain(file).collect()
}

/// Commandes du menu d'un panneau de l'espace `workspace_id` (`""` : hors projet ou flottant), et
/// l'entrée « revoir » si le fichier du dépôt a des commandes non approuvées. Les réglages du projet
/// sont ceux déjà lus ; l'ouverture les relit pour la suivante (C23).
pub fn menu_commands(workspace_id: &str, cx: &mut App) -> (Vec<QuickCommand>, Option<Review>) {
    let settings = configured_settings(cx);
    let project = crate::sidebar::model::project_settings_of(workspace_id, cx);
    let (project_id, s) = match project {
        Some((id, s)) => (Some(id), s.unwrap_or_default()),
        None => (None, v1::ProjectSettings::default()),
    };
    let mut list = for_workspace(
        &settings,
        project_id.as_deref(),
        &s.commands,
        s.commands_trusted,
    );
    // Sans `agent.v1` : aucune commande d'invite (elle n'aurait aucun effet). Catalogue lu : seulement
    // celles d'un agent installé et activé (le démon refuserait les autres).
    if !crate::agents::supported(cx) {
        list.retain(|c| c.agent.is_none());
    } else if let Some(model) = crate::agents::Catalog::global(cx)
        && let Some(catalog) = model.read(cx).get()
    {
        list.retain(|c| {
            c.agent
                .as_ref()
                .is_none_or(|id| crate::agents::launchable(catalog).any(|a| &a.id == id))
        });
    }
    let review = project_id
        .filter(|_| !s.commands.is_empty() && !s.commands_trusted)
        .map(|project_id| Review {
            project_id,
            file: s.file,
            content: s.commands_content,
            hash: s.commands_hash,
        });
    (list, review)
}

/// Derniers réglages lus d'un `settings.json` valide, et derniers avertissements montrés.
#[derive(Default)]
struct LastQuick {
    settings: Option<Settings>,
    warned: Vec<String>,
}

impl Global for LastQuick {}

/// Avertissements des commandes rapides montrés (chargement, `settings::show_warnings`) : pas
/// remontrés à l'ouverture d'un menu tant qu'ils ne changent pas.
pub(crate) fn warned(warnings: Vec<String>, cx: &mut App) {
    cx.default_global::<LastQuick>().warned = warnings;
}

/// Réglages relus de `settings.json` à chaque ouverture d'un menu : une commande ajoutée sert sans
/// redémarrer. Fichier illisible ou invalide : les derniers lus (sinon ceux du lancement). Entrées
/// ignorées : un toast, seulement si les avertissements ont changé. Sans `SettingsPath` (tests) :
/// les réglages en mémoire.
// ponytail: lecture synchrone d'un petit fichier au clic ; à surveiller s'il devenait gros.
fn configured_settings(cx: &mut App) -> Settings {
    let read = match cx.try_global::<SettingsPath>() {
        Some(path) => match load(&path.0) {
            Loaded::Ok(settings) => Some(settings),
            Loaded::Missing => Some(Settings::default()),
            Loaded::Invalid(_) => None,
        },
        None => cx.try_global::<AppSettings>().map(|s| s.settings.clone()),
    };
    let Some(settings) = read else {
        let last = cx.default_global::<LastQuick>().settings.clone();
        return last.unwrap_or_else(|| {
            cx.try_global::<AppSettings>()
                .map(|s| s.settings.clone())
                .unwrap_or_default()
        });
    };
    let warnings = quick_commands(&settings).1;
    let last = cx.default_global::<LastQuick>();
    last.settings = Some(settings.clone());
    if last.warned != warnings {
        last.warned = warnings.clone();
        let ignored = warnings.len();
        warnings_toast(warnings, ignored, cx);
    }
    settings
}

fn parse(item: &Value) -> Result<QuickCommand, &'static str> {
    let text = |key| item.get(key).and_then(Value::as_str);
    let label = text("label").ok_or("libellé manquant")?;
    if item.get("prompt").is_some() || item.get("agent").is_some() {
        let agent = text("agent").ok_or("agent manquant")?;
        let prompt = text("prompt").ok_or("invite manquante")?;
        return agent_prompt(label, agent, prompt, parse_project(item)?);
    }
    let command = text("command").ok_or("commande manquante")?;
    let append_enter = match item.get("append_enter") {
        None => true,
        Some(v) => v.as_bool().ok_or("append_enter doit être vrai ou faux")?,
    };
    checked(label, command, append_enter, parse_project(item)?)
}

/// Projet de l'entrée (`"project"`) ; absent ou `null` : globale.
fn parse_project(item: &Value) -> Result<Option<String>, &'static str> {
    Ok(match item.get("project") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_str()
                .filter(|p| !p.is_empty())
                .ok_or("project doit être l'identifiant d'un projet")?
                .to_owned(),
        ),
    })
}

/// Commande d'invite bornée : libellé comme les autres, agent non vide sans contrôle, invite non vide
/// qui passe la règle du dialogue (4 000 caractères, ni tabulation, ni `\`, ni contrôle autre que
/// `\n`).
fn agent_prompt(
    label: &str,
    agent: &str,
    prompt: &str,
    project: Option<String>,
) -> Result<QuickCommand, &'static str> {
    let label = nyris_protocol::term::sanitize_title(label);
    if label.is_empty() {
        return Err("libellé vide");
    }
    if label.chars().count() > MAX_LABEL {
        return Err("libellé de plus de 80 caractères");
    }
    let agent = agent.trim();
    if agent.is_empty() || agent.chars().count() > MAX_AGENT || agent.chars().any(char::is_control)
    {
        return Err("agent invalide");
    }
    let prompt = crate::agents::launch_dialog::clean_prompt(prompt, agent)?;
    if prompt.is_empty() {
        return Err("invite vide");
    }
    Ok(QuickCommand {
        label,
        command: String::new(),
        append_enter: false,
        project,
        verbatim: false,
        agent: Some(agent.to_owned()),
        prompt: Some(prompt),
    })
}

/// Commande du dépôt `n` (son numéro dans le contenu approuvé, `# commands[n]`), telle qu'approuvée : ni
/// rognée ni jointe (`input_bytes`), sans borne de longueur ici (le démon borne le champ à 64 Kio), refusée
/// si elle porte un contrôle autre que `\n` (son nom, aucun). Le démon refuse déjà un tel fichier ; refusée
/// ici aussi, une commande approuvée ne s'exécute jamais autrement qu'elle ne se lit. Nom vide une fois
/// nettoyé : « Commande n » ; trop long : coupé. Une commande approuvée n'est jamais perdue en silence.
fn from_file(n: usize, c: &v1::FileCommand, project: Option<String>) -> Option<QuickCommand> {
    let controls = c.name.chars().any(char::is_control)
        || c.command.chars().any(|ch| ch.is_control() && ch != '\n');
    if controls || c.command.trim().is_empty() {
        return None;
    }
    let mut label = nyris_protocol::term::sanitize_title(&c.name);
    if label.is_empty() {
        label = format!("Commande {n}");
    } else if label.chars().count() > MAX_LABEL {
        label = label.chars().take(MAX_LABEL - 1).chain(['…']).collect();
    }
    Some(QuickCommand {
        label,
        command: c.command.clone(),
        append_enter: true,
        project,
        verbatim: true,
        agent: None,
        prompt: None,
    })
}

/// Entrée bornée : libellé affiché sans contrôles ni bidi (`sanitize_title`), commande rognée en fin.
fn checked(
    label: &str,
    command: &str,
    append_enter: bool,
    project: Option<String>,
) -> Result<QuickCommand, &'static str> {
    let label = nyris_protocol::term::sanitize_title(label);
    let command = command.trim_end();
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
        project,
        verbatim: false,
        agent: None,
        prompt: None,
    })
}

/// Octets envoyés. Commande du dépôt (`verbatim`) : elle-même, lignes comprises, puis une fin de
/// ligne qui l'exécute ; chaque fin de ligne part comme Entrée (`\r`, comme le clavier : sous ConPTY
/// un `\n` n'exécute pas la ligne). C'est, `\n` pour `\r` un à un, le corps que montre et hache le
/// contenu approuvé (`commands_content` du démon) ; `\r` est refusé dans le fichier, donc rien ne se
/// confond. Sinon : une seule ligne telle quelle (une espace en tête garde la commande hors de
/// l'historique du shell) ; plusieurs lignes coupées, vides retirées, jointes par `"; "` (une seule
/// liste de commandes : un programme au premier plan ne lit pas les suivantes) ; puis `\r` si
/// `append_enter`.
pub fn input_bytes(cmd: &QuickCommand) -> Vec<u8> {
    if cmd.verbatim {
        // ponytail: les lignes après la première partent en frappe anticipée, lues par ce que la
        // première lance (`ssh hôte` puis une commande) ; refuser les commandes multilignes du dépôt,
        // ou montrer et hacher la forme jointe par `"; "`, si ce cas compte.
        return format!("{}\r", cmd.command.replace('\n', "\r")).into_bytes();
    }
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
pub(crate) mod tests {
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
            project: None,
            verbatim: false,
            agent: None,
            prompt: None,
        }
    }

    fn settings(json: &str) -> Settings {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, json).unwrap();
        let crate::settings::Loaded::Ok(settings) = crate::settings::load(&path) else {
            panic!("réglages attendus");
        };
        settings
    }

    fn file(name: &str, command: &str) -> v1::FileCommand {
        v1::FileCommand {
            name: name.into(),
            command: command.into(),
        }
    }

    const LIST: &str = r#"{"quick_commands":[
        {"label":"P1","command":"p1","project":"p1"},
        {"label":"G","command":"g"},
        {"label":"P2","command":"p2","project":"p2"}
    ]}"#;

    fn labels(list: &[QuickCommand]) -> Vec<&str> {
        list.iter().map(|c| c.label.as_str()).collect()
    }

    /// Globales, puis celles du projet de l'espace, puis celles du fichier approuvé ; jamais celles
    /// d'un autre projet. Hors projet : les globales seules.
    #[test]
    fn project_entries_follow_globals() {
        let s = settings(LIST);
        let files = [file("Lint", "pnpm lint"), file("a\u{202e}b", "make")];
        let list = for_workspace(&s, Some("p1"), &files, true);
        assert_eq!(labels(&list), ["G", "P1", "Lint", "ab"]);
        assert_eq!(list[1].project.as_deref(), Some("p1"));
        assert_eq!(
            input_bytes(&list[2]),
            b"pnpm lint\r",
            "telle qu'approuvée, puis \\r"
        );
        assert_eq!(labels(&for_workspace(&s, None, &[], false)), ["G"]);
        let (_, warnings) = of(r#"{"quick_commands":[{"label":"L","command":"x","project":3}]}"#);
        assert_eq!(warnings.len(), 1, "project non textuel : {warnings:?}");
    }

    /// Commande du dépôt : les octets envoyés sont ceux montrés sous son en-tête dans le contenu
    /// approuvé (`commands_content` du démon), chaque fin de ligne envoyée comme Entrée (`\r`), sans
    /// rien de rogné ni joint.
    #[test]
    fn file_command_sent_as_reviewed() {
        let s = settings("{}");
        let multi = file("Build", "make\n  make test");
        let list = for_workspace(&s, Some("p1"), std::slice::from_ref(&multi), true);
        let sent = input_bytes(&list[0]);
        assert_eq!(sent, b"make\r  make test\r");
        assert_sent_as_reviewed(
            "# commands[1] Build (16 octets)\nmake\n  make test\n",
            &sent,
        );
    }

    /// `sent` est le corps de la commande unique de `content` (après son en-tête), `\n` en `\r`,
    /// autant d'octets que l'en-tête en annonce, plus l'Entrée finale.
    pub(crate) fn assert_sent_as_reviewed(content: &str, sent: &[u8]) {
        let (header, body) = content.split_once('\n').unwrap();
        assert_eq!(sent, body.replace('\n', "\r").as_bytes(), "{content:?}");
        let n: usize = header
            .rsplit_once(" (")
            .and_then(|(_, n)| n.strip_suffix(" octets)"))
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(sent.len(), n + 1, "{header}");
    }

    /// Contrôle autre que `\n` dans une commande du dépôt (`\r`, ESC, tabulation, C1) : jamais
    /// envoyée, même approuvée (le démon refuse déjà le fichier).
    #[test]
    fn file_command_with_controls_refused() {
        let s = settings("{}");
        for command in ["a\u{1b}[2Jb", "a\rb", "a\tb", "a\u{85}b"] {
            let list = for_workspace(&s, Some("p1"), &[file("A", command)], true);
            assert!(list.is_empty(), "{command:?}");
        }
        let list = for_workspace(&s, Some("p1"), &[file("A\nB", "x")], true);
        assert!(list.is_empty(), "contrôle dans le nom");
    }

    /// Commande du dépôt approuvée : jamais perdue en silence. Plus de 4000 caractères : gardée entière
    /// (le démon borne le champ à 64 Kio). Nom vide une fois nettoyé : « Commande N », N son numéro dans
    /// le contenu approuvé (`# commands[N]`). Nom de plus de 80 caractères : coupé.
    #[test]
    fn file_commands_never_dropped() {
        let s = settings("{}");
        let long = "x".repeat(5000);
        let files = [
            file("Long", &long),
            file("\u{202e}", "ls"),
            file(&"é".repeat(100), "pwd"),
        ];
        let list = for_workspace(&s, Some("p1"), &files, true);
        assert_eq!(labels(&list)[..2], ["Long", "Commande 2"]);
        assert_eq!(list[0].command, long);
        assert_eq!(input_bytes(&list[0]).len(), 5001);
        assert_eq!(list[2].label.chars().count(), 80);
        assert!(list[2].label.ends_with('…'), "{}", list[2].label);
        assert_eq!(list[2].command, "pwd");
    }

    /// Fichier non approuvé : ses commandes n'apparaissent pas.
    #[test]
    fn untrusted_file_commands_hidden() {
        let s = settings(LIST);
        let list = for_workspace(&s, Some("p1"), &[file("Lint", "pnpm lint")], false);
        assert_eq!(labels(&list), ["G", "P1"]);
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

    /// Entrée d'invite : `"agent"` et `"prompt"` sans `"command"`, invite nettoyée comme dans le
    /// dialogue ; bornes de J2c1 (libellé 80, invite 4 000) et règle de l'invite du dialogue. Montrée
    /// au menu avec `agent.v1` seulement ; lancée, un `TerminalCreate.agent` dans la zone du panneau.
    #[gpui::test]
    fn agent_prompt_entry(cx: &mut gpui::TestAppContext) {
        let json = serde_json::json!({ "quick_commands": [
            {"label": "Revue", "agent": "claude", "prompt": "  Relis la PR\r\npuis résume  "},
            {"label": "L", "agent": "codex", "prompt": "x".repeat(4000)},
            {"label": "L", "agent": "codex", "prompt": "x".repeat(4001)},
            {"label": "é".repeat(81), "agent": "claude", "prompt": "p"},
            {"label": "L", "agent": "claude", "prompt": "a\tb"},
            {"label": "L", "agent": "claude", "prompt": "C:\\tmp"},
            {"label": "L", "agent": "claude", "prompt": "  "},
            {"label": "L", "agent": "", "prompt": "p"},
            {"label": "L", "agent": "a".repeat(65), "prompt": "p"},
            {"label": "L", "agent": "a".repeat(64), "prompt": "p"},
            {"label": "L", "prompt": "p"},
            {"label": "L", "agent": "claude"},
        ]});
        let (list, warnings) = of(&json.to_string());
        assert_eq!(list.len(), 3, "{list:?}");
        assert_eq!(list[2].agent.as_ref().map(String::len), Some(64));
        let revue = &list[0];
        assert_eq!(revue.agent.as_deref(), Some("claude"));
        assert_eq!(revue.prompt.as_deref(), Some("Relis la PR\npuis résume"));
        assert!(revue.command.is_empty());
        assert_eq!(list[1].prompt.as_ref().map(String::len), Some(4000));
        assert_eq!(warnings.len(), 9, "{warnings:?}");
        assert!(warnings[0].starts_with("quick_commands[2] : 4 000 caractères"));
        assert!(warnings[1].starts_with("quick_commands[3] : libellé de plus"));
        assert_eq!(
            revue.agent_launch(),
            Some(v1::AgentLaunch {
                agent: "claude".into(),
                prompt: "Relis la PR\npuis résume".into(),
                ..Default::default()
            })
        );
        assert_eq!(cmd("ls", true).agent_launch(), None);

        // Au menu du panneau : avec `agent.v1` seulement ; lancée, un onglet d'agent.
        use crate::view_slot::daemon_tests::fake_with;
        const ONE: &str = r#"{"v":2,"tabs":[{"id":"A","tree":{"terminal":"a","active":true}}],
            "active":"A","mru":["A"]}"#;
        let caps = [
            "mux.v1",
            nyris_protocol::CAP_LAYOUT_TABS,
            nyris_protocol::CAP_AGENT,
        ];
        let mut f = fake_with(cx, ONE, &["a"], &caps);
        f.wait("panneau", |f| {
            f.area.read_with(f.cx, |a, _| a.views.contains_key("a"))
        });
        let entries = settings(&json.to_string());
        f.cx.update(|_, cx| cx.global_mut::<AppSettings>().settings = entries);
        let labels_now = |f: &mut crate::view_slot::daemon_tests::Fake| {
            f.cx.update(|_, cx| menu_commands("", cx))
                .0
                .into_iter()
                .map(|c| c.label)
                .collect::<Vec<_>>()
        };
        let link =
            f.cx.update(|_, cx| crate::daemon_link::Link::global(cx).unwrap());
        link.update(f.cx, |l, _| l.drop_connection());
        assert!(labels_now(&mut f).is_empty(), "sans démon à `agent.v1`");
        let fake_conn = f.conn.clone();
        link.update(f.cx, |l, _| l.set_connection(fake_conn));
        let shown = f.cx.update(|_, cx| menu_commands("", cx)).0;
        assert_eq!(labels(&shown), ["Revue", "L", "L"]);
        let view = f.area.read_with(f.cx, |a, _| a.views["a"].clone());
        view.update_in(f.cx, |v, window, cx| {
            v.run_quick_command(&shown[0], window, cx)
        });
        f.wait("onglet d'agent demandé", |f| {
            f.created().iter().any(|c| c.agent.is_some())
        });
        let launch = f.created().into_iter().find_map(|c| c.agent).unwrap();
        assert_eq!(launch.agent, "claude");
        assert_eq!(launch.prompt, "Relis la PR\npuis résume");
        assert!(f.inputs().is_empty(), "rien tapé dans le shell");
    }

    /// Catalogue lu : une commande d'invite d'un agent désactivé (Aider) n'est pas au menu. Lancée du
    /// clic droit d'un panneau qui n'est pas l'actif : son dossier, pas celui du panneau actif.
    #[gpui::test]
    fn agent_prompt_follows_catalog_and_clicked_pane(cx: &mut gpui::TestAppContext) {
        use crate::view_slot::daemon_tests::fake_with;
        const TWO: &str = r#"{"v":2,"tabs":[{"id":"A","tree":{"split":"h","ratio":0.5,
            "children":[{"terminal":"a","active":true},{"terminal":"b"}]}}],
            "active":"A","mru":["A"]}"#;
        let caps = [
            "mux.v1",
            nyris_protocol::CAP_LAYOUT_TABS,
            nyris_protocol::CAP_AGENT,
        ];
        let mut f = fake_with(cx, TWO, &["a", "b"], &caps);
        f.wait("panneaux", |f| {
            f.area.read_with(f.cx, |a, _| {
                a.views.contains_key("a") && a.views.contains_key("b")
            })
        });
        let json = serde_json::json!({ "quick_commands": [
            {"label": "Revue", "agent": "claude", "prompt": "Relis"},
            {"label": "Aide", "agent": "aider", "prompt": "Aide-moi"},
        ]});
        let entries = settings(&json.to_string());
        f.cx.update(|_, cx| cx.global_mut::<AppSettings>().settings = entries);
        let catalog =
            f.cx.update(|_, cx| crate::agents::Catalog::global(cx).unwrap());
        let conn = f.conn.clone();
        catalog.update(f.cx, |m, cx| m.connected(conn, cx));
        f.wait("catalogue lu", |f| {
            catalog.read_with(f.cx, |m, _| m.get().is_some())
        });
        let shown = f.cx.update(|_, cx| menu_commands("", cx)).0;
        assert_eq!(labels(&shown), ["Revue"]);
        let (a, b) = f
            .area
            .read_with(f.cx, |a, _| (a.views["a"].clone(), a.views["b"].clone()));
        a.update(f.cx, |v, _| v.cwd = Some("/actif".into()));
        b.update(f.cx, |v, _| v.cwd = Some("/clique".into()));
        b.update_in(f.cx, |v, window, cx| {
            v.run_quick_command(&shown[0], window, cx)
        });
        f.wait("onglet d'agent demandé", |f| {
            f.created().iter().any(|c| c.agent.is_some())
        });
        let created = f.created().into_iter().find(|c| c.agent.is_some()).unwrap();
        assert_eq!(created.cwd, "/clique");
    }

    /// `"command"` et `"prompt"` ensemble : entrée ignorée, avec l'avertissement du plan.
    #[test]
    fn command_and_prompt_rejected() {
        let (list, warnings) = of(r#"{"quick_commands":[
            {"label":"A","command":"ls","agent":"claude","prompt":"p"},
            {"label":"B","command":"pwd"}
        ]}"#);
        assert_eq!(labels(&list), ["B"]);
        assert_eq!(
            warnings,
            ["quick_commands : command et prompt à la fois, entrée ignorée"]
        );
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
