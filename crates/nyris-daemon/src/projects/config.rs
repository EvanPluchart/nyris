//! Réglages d'un projet : base, scripts locaux, politique de setup, fichier `nyris.yaml`/`orca.yaml`.
//!
//! Valeurs et règles d'Orca (MIT, commit `aa011193`), code écrit pour Nyris : clés, limites et
//! normalisation du fichier (`src/shared/workspace-setup/orca-yaml.ts`, `orca-yaml-project-fields.ts`,
//! `orca-yaml-file-limit.ts`), réglages locaux (`RepoHookSettings` de `orca-yaml-hook-types.ts`,
//! `repo-hook-settings-defaults.ts`), suggestion de setup (`setup-script-import-conductor.ts`,
//! `setup-script-package-manager-suggestion.ts`).

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

use nyris_protocol::v1;
use nyris_runtime::tabs::nearest_color;
use serde_json::{Map, Value};
use yaml_rust2::Yaml;
use yaml_rust2::parser::{Event, Parser};
use yaml_rust2::scanner::TScalarStyle;

use super::bases;
use super::discovery::db_err;
use super::operations::OpCtx;
use super::{Projects, err, trust};
use crate::db::{CheckoutRow, Db, now_ms};

pub(crate) const MAX_FILE: usize = 256 * 1024;
pub(crate) const MAX_FIELD: usize = 64 * 1024;
pub(crate) const MAX_LIST: usize = 256;
/// Imbrication du fichier : borne explicite, plus serrée que celle de yaml-rust2 (environ 255 niveaux).
const MAX_DEPTH: usize = 64;
const TOO_BIG: &str = "fichier de plus de 256 Kio";
const RUN_POLICIES: [&str; 3] = ["ask", "run-by-default", "skip-by-default"];
const COMMAND_SOURCES: [&str; 4] = ["", "local-only", "shared-only", "run-both"];

/// Le fichier du dépôt, normalisé comme Orca : chaînes rognées, vides ou non textuelles absentes.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct RepoConfig {
    /// `nyris.yaml` ou `orca.yaml`.
    pub file: String,
    pub setup: Option<String>,
    pub archive: Option<String>,
    /// `start-immediately` ou `wait-for-setup`.
    pub setup_agent_startup_policy: Option<String>,
    pub default_tabs: Vec<Tab>,
    /// Chemins bruts : la tâche 6 (`safe_relative`) les filtre.
    pub shared_directories: Vec<String>,
    /// `(name, command)`, premier de chaque nom.
    pub commands: Vec<(String, String)>,
    /// `issueCommand`, brut : `issue_command` le valide.
    pub issue_command: Option<String>,
}

/// Onglet de `defaultTabs` ; gardé s'il a un titre, une commande ou une couleur valide (sa place
/// compte dans le contenu approuvé, `# defaultTabs[i+1]`).
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Tab {
    pub title: Option<String>,
    pub command: Option<String>,
    /// Couleur d'onglet la plus proche de l'hexadécimal du fichier (`tabs::nearest_color`).
    pub color: Option<&'static str>,
}

/// Nœud du fichier. Scalaire : valeur brute, et si c'est une chaîne (pas un nombre, un booléen, nul).
enum Node {
    Scalar(String, bool),
    List(Vec<Node>),
    Map(Vec<(String, Node)>),
}

/// Collection ouverte pendant la lecture ; table : entrées, clés vues, clé en attente de sa valeur.
enum Open {
    List(Vec<Node>),
    Map(Vec<(String, Node)>, HashSet<String>, Option<String>),
}

/// `text` lu comme le fichier `file`. L'erreur, montrée telle quelle par l'app (qui nomme le fichier à
/// côté), est en français et ne nomme pas le fichier.
pub(crate) fn parse(file: &str, text: &str) -> Result<RepoConfig, String> {
    let root = tree(text)?;
    let root = root.as_ref();
    const HEADER: &str = "# commands[";
    let scripts = field(root, "scripts");
    let mut names = HashSet::new();
    let mut commands = Vec::new();
    for (i, c) in list(field(root, "commands")).iter().enumerate() {
        let (Some(name), Some(command)) = (
            text_of(field(Some(c), "name")),
            text_of(field(Some(c), "command")),
        ) else {
            continue;
        };
        // Envoyée au terminal telle qu'approuvée : un contrôle la ferait lire autrement qu'elle ne
        // s'exécute (`\r` qui revient en début de ligne, ESC qui efface l'écran…).
        if name.chars().any(char::is_control)
            || command.chars().any(|c| c.is_control() && c != '\n')
        {
            return Err(format!(
                "commands[{}] contient un caractère de contrôle",
                i + 1
            ));
        }
        // Une ligne qui imite l'en-tête du contenu approuvé ferait lire une commande comme deux.
        if name.starts_with(HEADER) || command.lines().any(|l| l.trim_start().starts_with(HEADER)) {
            return Err(format!(
                "commands[{}] contient une ligne qui commence par `{HEADER}`",
                i + 1
            ));
        }
        if names.insert(name.clone()) {
            commands.push((name, command));
        }
    }
    let setup = text_of(field(scripts, "setup"));
    // Approuvé devant les commandes d'onglet (`trust::setup_content`) : une ligne qui imite leur
    // en-tête donnerait le même contenu, donc la même empreinte, qu'un setup suivi d'onglets.
    if setup.as_deref().is_some_and(forges_tab_header) {
        return Err(format!(
            "scripts.setup contient une ligne qui commence par `{TAB_HEADER}`"
        ));
    }
    Ok(RepoConfig {
        file: file.to_owned(),
        setup,
        archive: text_of(field(scripts, "archive")),
        setup_agent_startup_policy: text_of(field(root, "setupAgentStartupPolicy"))
            .filter(|p| p == "start-immediately" || p == "wait-for-setup"),
        default_tabs: default_tabs(root)?,
        shared_directories: list(field(field(root, "worktree"), "sharedDirectories"))
            .iter()
            .filter_map(|d| text_of(Some(d)))
            .collect(),
        commands,
        issue_command: text_of(field(root, "issueCommand")),
    })
}

/// En-tête d'une commande d'onglet dans le contenu approuvé (`trust::setup_content`).
const TAB_HEADER: &str = "# defaultTabs[";

/// Une ligne de `text` imite l'en-tête d'une commande d'onglet.
fn forges_tab_header(text: &str) -> bool {
    text.lines().any(|l| l.trim_start().starts_with(TAB_HEADER))
}

/// `defaultTabs`, chaque commande lancée telle qu'approuvée (`trust::setup_content`) : comme pour
/// `commands:`, un titre avec un caractère de contrôle, une commande avec un contrôle autre que `\n` ou
/// une ligne qui imite l'en-tête du contenu approuvé refusent le fichier.
fn default_tabs(root: Option<&Node>) -> Result<Vec<Tab>, String> {
    let mut tabs = Vec::new();
    for (i, t) in list(field(root, "defaultTabs")).iter().enumerate() {
        let title = text_of(field(Some(t), "title"));
        let command = text_of(field(Some(t), "command"));
        let (name, run) = (
            title.as_deref().unwrap_or(""),
            command.as_deref().unwrap_or(""),
        );
        if name.chars().any(char::is_control) || run.chars().any(|c| c.is_control() && c != '\n') {
            return Err(format!(
                "defaultTabs[{}] contient un caractère de contrôle",
                i + 1
            ));
        }
        if forges_tab_header(run) {
            return Err(format!(
                "defaultTabs[{}] contient une ligne qui commence par `{TAB_HEADER}`",
                i + 1
            ));
        }
        // `#rgb` ou `#rrggbb` seul, comme Orca ; un nom (`red`) est écarté.
        let color = text_of(field(Some(t), "color")).and_then(|c| nearest_color(&c));
        if title.is_some() || command.is_some() || color.is_some() {
            tabs.push(Tab {
                title,
                command,
                color,
            });
        }
    }
    Ok(tabs)
}

/// Arbre du fichier, lu en événements. Refusés : fichier, champ, liste ou imbrication trop grands,
/// ancres et alias, clé en double à tout niveau, clé non scalaire, plusieurs documents.
fn tree(text: &str) -> Result<Option<Node>, String> {
    if text.len() > MAX_FILE {
        return Err(TOO_BIG.into());
    }
    let mut parser = Parser::new_from_str(text);
    let mut open: Vec<Open> = Vec::new();
    let mut root = None;
    let mut documents = 0;
    loop {
        // Le texte du lecteur YAML est anglais : seule sa ligne est gardée.
        let (event, mark) = parser
            .next_token()
            .map_err(|e| format!("YAML illisible, ligne {}", e.marker().line()))?;
        let at = |what: &str| format!("{what}, ligne {}", mark.line());
        let node = match event {
            Event::StreamEnd => return Ok(root),
            Event::Nothing | Event::StreamStart | Event::DocumentEnd => continue,
            Event::DocumentStart => {
                documents += 1;
                if documents > 1 {
                    return Err(at("plus d'un document"));
                }
                continue;
            }
            // Un alias suit toujours son ancre : les deux ont le même message.
            Event::Alias(_)
            | Event::Scalar(_, _, 1.., _)
            | Event::SequenceStart(1.., _)
            | Event::MappingStart(1.., _) => {
                return Err(at("ancres et alias non pris en charge"));
            }
            Event::Scalar(value, style, _, _) => {
                if value.len() > MAX_FIELD {
                    return Err(at("valeur de plus de 64 Kio"));
                }
                let string = style != TScalarStyle::Plain
                    || matches!(Yaml::from_str(&value), Yaml::String(_));
                Node::Scalar(value, string)
            }
            Event::SequenceStart(..) | Event::MappingStart(..) => {
                if open.len() >= MAX_DEPTH {
                    return Err(at("imbrication trop profonde"));
                }
                open.push(match event {
                    Event::SequenceStart(..) => Open::List(Vec::new()),
                    _ => Open::Map(Vec::new(), HashSet::new(), None),
                });
                continue;
            }
            Event::SequenceEnd | Event::MappingEnd => match open.pop() {
                Some(Open::List(items)) => Node::List(items),
                Some(Open::Map(entries, ..)) => Node::Map(entries),
                None => continue,
            },
        };
        match open.last_mut() {
            None => root = Some(node),
            Some(Open::List(items)) => {
                items.push(node);
                if items.len() > MAX_LIST {
                    return Err(at("liste de plus de 256 éléments"));
                }
            }
            Some(Open::Map(entries, keys, pending)) => match pending.take() {
                Some(key) => entries.push((key, node)),
                None => {
                    let Node::Scalar(key, _) = node else {
                        return Err(at("clé qui n'est pas un texte"));
                    };
                    if !keys.insert(key.clone()) {
                        return Err(at(&format!("clé {key:?} en double")));
                    }
                    *pending = Some(key);
                }
            },
        }
    }
}

fn field<'a>(node: Option<&'a Node>, key: &str) -> Option<&'a Node> {
    match node? {
        Node::Map(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
        _ => None,
    }
}

fn list(node: Option<&Node>) -> &[Node] {
    match node {
        Some(Node::List(items)) => items,
        _ => &[],
    }
}

/// Chaîne rognée, non vide.
fn text_of(node: Option<&Node>) -> Option<String> {
    match node? {
        Node::Scalar(s, true) => Some(s.trim()).filter(|s| !s.is_empty()).map(str::to_owned),
        _ => None,
    }
}

/// Fichiers lus, dans l'ordre.
pub(crate) const FILES: [&str; 2] = ["nyris.yaml", "orca.yaml"];

/// Le fichier du dépôt : `nyris.yaml` s'il existe, sinon `orca.yaml`.
pub(crate) fn config_file(root: &Path) -> Option<(&'static str, PathBuf)> {
    FILES
        .into_iter()
        .map(|f| (f, root.join(f)))
        .find(|(_, p)| p.is_file())
}

/// Le fichier du dépôt sous `root`, jamais les deux fusionnés ; aucun : `None`.
pub(crate) fn read(root: &Path) -> Option<Result<RepoConfig, String>> {
    let (file, path) = config_file(root)?;
    Some(read_text(&path).and_then(|text| parse(file, &text)))
}

/// Politique de démarrage des agents et des `defaultTabs` d'un nouvel espace (J6b, spec §5.6) : réglage
/// local du projet (`hooks`), sinon `setupAgentStartupPolicy` du fichier du worktree `root`, sinon
/// `fallback` (`agents.setupStartup` de `settings.json`), sinon `start-immediately`. Vrai :
/// `wait-for-setup`. Une valeur inconnue passe à la source suivante. Lit le disque (bloquant).
pub(crate) fn waits_for_setup(hooks: &LocalHooks, root: &Path, fallback: Option<&str>) -> bool {
    const KNOWN: [&str; 2] = ["start-immediately", "wait-for-setup"];
    let local = Some(hooks.setup_agent_startup_policy.clone());
    let file = || {
        read(root)
            .and_then(Result::ok)
            .and_then(|c| c.setup_agent_startup_policy)
    };
    let policy = local
        .filter(|p| KNOWN.contains(&p.as_str()))
        .or_else(|| file().filter(|p| KNOWN.contains(&p.as_str())))
        .or_else(|| fallback.map(str::to_owned));
    policy.as_deref() == Some("wait-for-setup")
}

/// Surcharge de `issueCommand`, relative à la racine (Orca `issue-command-file.ts`) : passe avant le
/// fichier du dépôt.
pub(crate) const ISSUE_FILE: &str = ".orca/issue-command";

/// `issueCommand` de `root` : (fichier d'où il vient, commande). `.orca/issue-command` d'abord (fichier
/// ordinaire, ni lui ni `.orca` liens symboliques, `MAX_FIELD` octets, rogné, vide : ignoré), sinon la clé
/// du fichier du dépôt. Une ligne, sans caractère de contrôle : sinon l'erreur, en français. Aucun : `None`.
/// Lit le disque (bloquant) ; l'empreinte de confiance (`trust::ISSUE_KIND`) couvre la commande rendue.
pub(crate) fn issue_command(root: &Path) -> Option<Result<(String, String), String>> {
    let dir = root.join(".orca");
    let linked = |p: &Path| {
        p.symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
    };
    let path = root.join(ISSUE_FILE);
    let found = if linked(&dir) || linked(&path) {
        None
    } else if path.is_file() {
        match read_text(&path) {
            Ok(text) if text.len() > MAX_FIELD => return Some(Err(TOO_BIG.into())),
            Ok(text) => Some(text.trim().to_owned()).filter(|t| !t.is_empty()),
            Err(e) => return Some(Err(e)),
        }
        .map(|t| (ISSUE_FILE.to_owned(), t))
    } else {
        None
    };
    let found = match found {
        Some(f) => f,
        None => match read(root)? {
            Ok(c) => (c.file, c.issue_command?),
            Err(e) => return Some(Err(e)),
        },
    };
    if found.1.chars().any(char::is_control) {
        return Some(Err("issueCommand contient un caractère de contrôle".into()));
    }
    Some(Ok(found))
}

/// Texte UTF-8 d'un fichier du dépôt, `MAX_FILE` octets au plus, sans BOM. Fichier régulier seulement,
/// vérifié avant l'ouverture : ouvrir un tube nommé bloquerait le démon.
fn read_text(path: &Path) -> Result<String, String> {
    // Le texte du système est anglais (et peut nommer le chemin) : remplacé.
    let unreadable = |_| "fichier illisible".to_owned();
    if !std::fs::metadata(path).map_err(unreadable)?.is_file() {
        return Err("pas un fichier ordinaire".into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_FILE as u64 + 1).read_to_end(&mut bytes))
        .map_err(unreadable)?;
    if bytes.len() > MAX_FILE {
        return Err(TOO_BIG.into());
    }
    let text = String::from_utf8(bytes).map_err(|_| "fichier qui n'est pas en UTF-8".to_owned())?;
    Ok(match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_owned(),
        None => text,
    })
}

/// Scripts et politiques locaux d'un emplacement (`hook_settings_json`, forme `RepoHookSettings`
/// d'Orca : `{mode, setupRunPolicy, setupAgentStartupPolicy, commandSourcePolicy, scripts: {setup,
/// archive}}`, plus `setupInviteDismissed`).
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct LocalHooks {
    pub setup: String,
    pub archive: String,
    /// `ask`, `run-by-default` (défaut) ou `skip-by-default`.
    pub setup_run_policy: String,
    /// `local-only`, `shared-only`, `run-both`, ou `""` : local s'il existe, sinon le fichier.
    pub command_source: String,
    pub setup_agent_startup_policy: String,
    pub setup_invite_dismissed: bool,
}

impl LocalHooks {
    /// JSON illisible ou valeur inconnue : défauts.
    pub(crate) fn from_json(json: &str) -> LocalHooks {
        let v: Value = serde_json::from_str(json).unwrap_or_default();
        let s = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
        let scripts = v.get("scripts").unwrap_or(&Value::Null);
        let run = s(&v, "setupRunPolicy");
        let source = s(&v, "commandSourcePolicy");
        LocalHooks {
            setup: s(scripts, "setup"),
            archive: s(scripts, "archive"),
            setup_run_policy: if RUN_POLICIES.contains(&run.as_str()) {
                run
            } else {
                "run-by-default".into()
            },
            command_source: if COMMAND_SOURCES.contains(&source.as_str()) {
                source
            } else {
                String::new()
            },
            setup_agent_startup_policy: s(&v, "setupAgentStartupPolicy"),
            setup_invite_dismissed: v
                .get("setupInviteDismissed")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        }
    }

    /// `json` mis à jour avec ces réglages ; les clés inconnues restent, les valeurs vides partent.
    pub(crate) fn to_json(&self, json: &str) -> String {
        fn put(m: &mut Map<String, Value>, key: &str, value: &str) {
            if value.is_empty() {
                m.remove(key);
            } else {
                m.insert(key.into(), value.into());
            }
        }
        let mut v: Map<String, Value> = serde_json::from_str(json).unwrap_or_default();
        let mut scripts = match v.remove("scripts") {
            Some(Value::Object(m)) => m,
            _ => Map::new(),
        };
        put(&mut scripts, "setup", &self.setup);
        put(&mut scripts, "archive", &self.archive);
        v.insert("scripts".into(), Value::Object(scripts));
        put(&mut v, "setupRunPolicy", &self.setup_run_policy);
        put(&mut v, "commandSourcePolicy", &self.command_source);
        put(
            &mut v,
            "setupAgentStartupPolicy",
            &self.setup_agent_startup_policy,
        );
        if self.setup_invite_dismissed {
            v.insert("setupInviteDismissed".into(), true.into());
        } else {
            v.remove("setupInviteDismissed");
        }
        Value::Object(v).to_string()
    }
}

/// D'où vient un script à lancer ; chaînes rognées, jamais vides.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ScriptSource {
    None,
    Local(String),
    File(String),
    /// Le fichier d'abord, comme Orca.
    Both {
        file: String,
        local: String,
    },
}

/// Setup à lancer selon `commandSourcePolicy`. Script local fait d'espaces : absent.
pub(crate) fn effective_setup(local: &LocalHooks, file: Option<&RepoConfig>) -> ScriptSource {
    let file = file.and_then(|f| f.setup.as_deref());
    effective(&local.setup, file, &local.command_source)
}

/// Archive à lancer, selon la même politique que le setup.
pub(crate) fn effective_archive(local: &LocalHooks, file: Option<&RepoConfig>) -> ScriptSource {
    let file = file.and_then(|f| f.archive.as_deref());
    effective(&local.archive, file, &local.command_source)
}

fn effective(local: &str, file: Option<&str>, policy: &str) -> ScriptSource {
    let some = |s: &str| Some(s.trim().to_owned()).filter(|s| !s.is_empty());
    let local_script = some(local);
    let file_script = file.and_then(some);
    let (local, file) = match policy {
        "local-only" => (local_script, None),
        "shared-only" => (None, file_script),
        "run-both" => (local_script, file_script),
        _ if local_script.is_some() => (local_script, None),
        _ => (None, file_script),
    };
    match (file, local) {
        (None, None) => ScriptSource::None,
        (None, Some(local)) => ScriptSource::Local(local),
        (Some(file), None) => ScriptSource::File(file),
        (Some(file), Some(local)) => ScriptSource::Both { file, local },
    }
}

/// Setup suggéré pour `root` : `(script, source)`, source `conductor` ou `lockfile`. Conductor :
/// `.conductor/settings.toml` surchargé clé par clé par `settings.local.toml`, sinon `conductor.json`
/// (ignoré dès que `settings.toml` existe). Puis, avec un `package.json` : `packageManager`, sinon
/// le gestionnaire des verrous (plusieurs : `None`, aucun : `npm install`).
pub(crate) fn suggest_setup(root: &Path) -> Option<(String, String)> {
    // ponytail: scripts en chaîne seulement (Orca joint aussi un tableau de chaînes).
    let script = |s: Option<&str>| {
        Some(s?.trim())
            .filter(|s| !s.is_empty() && s.len() <= MAX_FIELD)
            .map(str::to_owned)
    };
    let text = |name: &str| read_text(&root.join(name)).ok();
    let toml = |name: &str| text(name)?.parse::<toml::Table>().ok();
    let (shared, local) = (
        toml(".conductor/settings.toml"),
        toml(".conductor/settings.local.toml"),
    );
    fn setup_in(t: &Option<toml::Table>) -> Option<&toml::Value> {
        t.as_ref()?.get("scripts")?.get("setup")
    }
    let conductor = script(
        setup_in(&local)
            .or(setup_in(&shared))
            .and_then(toml::Value::as_str),
    )
    .or_else(|| {
        if shared.is_some() {
            return None;
        }
        let json: Value = serde_json::from_str(&text("conductor.json")?).ok()?;
        script(json.get("scripts")?.get("setup")?.as_str())
    });
    if let Some(s) = conductor {
        return Some((s, "conductor".into()));
    }

    let package: Value = serde_json::from_str(&text("package.json")?).ok()?;
    package.as_object()?;
    let install = |m: &str| Some((format!("{m} install"), "lockfile".to_owned()));
    let declared = package
        .get("packageManager")
        .and_then(Value::as_str)
        .filter(|v| v.len() <= MAX_FIELD)
        .map(|v| v.trim().to_lowercase());
    if let Some(m) = declared.and_then(|v| {
        ["pnpm", "bun", "yarn", "npm"]
            .into_iter()
            .find(|m| v.starts_with(&format!("{m}@")))
    }) {
        return install(m);
    }
    let found: HashSet<&str> = [
        ("pnpm-lock.yaml", "pnpm"),
        ("bun.lock", "bun"),
        ("bun.lockb", "bun"),
        ("yarn.lock", "yarn"),
        ("package-lock.json", "npm"),
        ("npm-shrinkwrap.json", "npm"),
    ]
    .into_iter()
    .filter(|(file, _)| root.join(file).exists())
    .map(|(_, m)| m)
    .collect();
    match found.len() {
        0 => install("npm"),
        1 => install(found.into_iter().next()?),
        _ => None,
    }
}

/// L'emplacement local du projet ; aucun : `unknown_project`.
fn local_checkout(db: &Db, project_id: &str) -> Result<CheckoutRow, v1::Error> {
    db.checkouts()
        .map_err(db_err)?
        .into_iter()
        .find(|c| c.project_id == project_id && c.host_id == "local")
        .ok_or_else(|| err("unknown_project", format!("unknown project {project_id}")))
}

/// `local_checkout`, et vrai pour un projet dossier : pas de git, même si un dossier parent est un dépôt.
pub(crate) fn checkout_kind(db: &Db, project_id: &str) -> Result<(CheckoutRow, bool), v1::Error> {
    let checkout = local_checkout(db, project_id)?;
    let folder = db
        .projects()
        .map_err(db_err)?
        .iter()
        .any(|p| p.id == project_id && p.kind == "folder");
    Ok((checkout, folder))
}

/// Réglages du projet, sans `detected_base` (lit le disque : appelé hors du runtime).
fn get(projects: &Projects, project_id: &str) -> Result<v1::ProjectSettings, v1::Error> {
    let c = local_checkout(&projects.db(), project_id)?;
    let root = Path::new(&c.path);
    let hooks = LocalHooks::from_json(&c.hook_settings_json);
    let mut s = v1::ProjectSettings {
        base_ref: c.base_ref.unwrap_or_default(),
        local_setup: hooks.setup,
        local_archive: hooks.archive,
        setup_run_policy: hooks.setup_run_policy,
        command_source: hooks.command_source,
        setup_agent_startup_policy: hooks.setup_agent_startup_policy,
        setup_invite_dismissed: hooks.setup_invite_dismissed,
        always_trusted: c.always_trusted_at.is_some(),
        forge_remote: forge_remote_of(&c.hook_settings_json),
        ..Default::default()
    };
    match read(root) {
        Some(Ok(f)) => {
            if s.setup_agent_startup_policy.is_empty() {
                s.setup_agent_startup_policy = f.setup_agent_startup_policy.unwrap_or_default();
            }
            s.file = f.file;
            s.file_setup = f.setup.unwrap_or_default();
            s.file_archive = f.archive.unwrap_or_default();
            if !f.commands.is_empty() {
                s.commands_content = trust::commands_content(&f.commands);
                s.commands_hash = trust::hash(&s.commands_content);
                s.commands_trusted =
                    trust::is_trusted(&projects.db(), &c.id, &s.file, "commands", &s.commands_hash);
            }
            s.commands = f
                .commands
                .into_iter()
                .map(|(name, command)| v1::FileCommand { name, command })
                .collect();
        }
        Some(Err(e)) => {
            s.file = config_file(root)
                .map(|(f, _)| f.to_owned())
                .unwrap_or_default();
            s.file_error = e;
        }
        None => {}
    }
    if let Some((script, source)) = suggest_setup(root) {
        s.detected_setup = script;
        s.detected_setup_source = source;
    }
    Ok(s)
}

/// Écrit les champs donnés de `req` (tous validés avant), puis publie `ProjectsChanged`.
fn set(projects: &Projects, req: v1::ProjectSettingsSet) -> Result<(), v1::Error> {
    let invalid = |what: &str, v: &str| err("invalid_argument", format!("invalid {what} {v:?}"));
    if let Some(p) = req.setup_run_policy.as_deref()
        && !RUN_POLICIES.contains(&p)
    {
        return Err(invalid("setup run policy", p));
    }
    if let Some(p) = req.command_source.as_deref()
        && !COMMAND_SOURCES.contains(&p)
    {
        return Err(invalid("command source", p));
    }
    if let Some(r) = req.forge_remote.as_deref()
        && !forge_remote_ok(r)
    {
        return Err(invalid("forge remote", r));
    }
    for v in [&req.base_ref, &req.local_setup, &req.local_archive]
        .into_iter()
        .flatten()
    {
        if v.len() > MAX_FIELD {
            return Err(err("invalid_argument", "value larger than 64 KiB"));
        }
    }
    {
        let db = projects.db();
        let mut c = local_checkout(&db, &req.project_id)?;
        let mut hooks = LocalHooks::from_json(&c.hook_settings_json);
        if let Some(v) = req.local_setup {
            hooks.setup = v;
        }
        if let Some(v) = req.local_archive {
            hooks.archive = v;
        }
        if let Some(v) = req.setup_run_policy {
            hooks.setup_run_policy = v;
        }
        if let Some(v) = req.command_source {
            hooks.command_source = v;
        }
        if let Some(v) = req.setup_invite_dismissed {
            hooks.setup_invite_dismissed = v;
        }
        c.hook_settings_json = hooks.to_json(&c.hook_settings_json);
        if let Some(r) = &req.forge_remote {
            c.hook_settings_json = with_forge_remote(&c.hook_settings_json, r);
        }
        if let Some(b) = req.base_ref {
            c.base_ref = Some(b.trim().to_owned()).filter(|b| !b.is_empty());
        }
        match req.always_trusted {
            Some(true) => c.always_trusted_at = c.always_trusted_at.or(Some(now_ms())),
            Some(false) => trust::clear_always(&db, &mut c).map_err(db_err)?,
            None => {}
        }
        db.checkout_upsert(&c).map_err(db_err)?;
    }
    projects.changed();
    Ok(())
}

pub(crate) async fn settings_get(
    ctx: &OpCtx,
    req: v1::ProjectSettingsGet,
) -> Result<v1::response::Result, v1::Error> {
    let projects = ctx.projects.clone();
    let (checkout, folder) = checkout_kind(&projects.db(), &req.project_id)?;
    let mut settings = tokio::task::spawn_blocking(move || get(&projects, &req.project_id))
        .await
        .map_err(|e| err("db", format!("lecture interrompue : {e}")))??;
    if !folder {
        settings.detected_base = bases::detect(Path::new(&checkout.path)).await;
    }
    Ok(v1::response::Result::ProjectSettings(settings))
}

/// Tenu par la barrière d'écriture (`mutates`) : ne la reprend pas. Distant de l'hébergeur changé :
/// hébergeur redétecté hors de la requête (sans réseau ni `ssh`).
pub(crate) async fn settings_set(
    ctx: &OpCtx,
    req: v1::ProjectSettingsSet,
) -> Result<v1::response::Result, v1::Error> {
    let redetect = req.forge_remote.is_some().then(|| req.project_id.clone());
    set(&ctx.projects, req)?;
    if let Some(id) = redetect {
        let (projects, terminals) = (ctx.projects.clone(), ctx.terminals.clone());
        tokio::spawn(async move {
            let _ = crate::forge::detect_project(&projects, &terminals, &id, false).await;
        });
    }
    Ok(v1::response::Result::Ok(v1::Empty {}))
}

/// Nom de distant choisi pour l'hébergeur : vide (efface), ou 255 octets ASCII graphiques au plus, sans
/// `-` en tête (il finirait en option de git).
fn forge_remote_ok(r: &str) -> bool {
    r.is_empty()
        || (r.len() <= 255 && !r.starts_with('-') && r.bytes().all(|b| b.is_ascii_graphic()))
}

/// `forge.remote` de `json` (vide s'il n'y est pas).
fn forge_remote_of(json: &str) -> String {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    v["forge"]["remote"].as_str().unwrap_or_default().to_owned()
}

/// `json` avec `forge.remote` = `remote` (vide : retiré) ; les autres clés restent.
fn with_forge_remote(json: &str, remote: &str) -> String {
    let mut v: Map<String, Value> = serde_json::from_str(json).unwrap_or_default();
    let mut forge = match v.remove("forge") {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    };
    match remote {
        "" => drop(forge.remove("remote")),
        r => drop(forge.insert("remote".into(), r.into())),
    }
    if !forge.is_empty() {
        v.insert("forge".into(), Value::Object(forge));
    }
    Value::Object(v).to_string()
}

#[cfg(test)]
mod tests {

    /// Réglage local, puis le fichier, puis `settings.json` ; valeur inconnue : source suivante.
    #[test]
    fn setup_startup_policy_order() {
        let dir = tempfile::tempdir().unwrap();
        let local = |p: &str| LocalHooks {
            setup_agent_startup_policy: p.into(),
            ..Default::default()
        };
        assert!(!waits_for_setup(&local(""), dir.path(), None));
        assert!(waits_for_setup(
            &local(""),
            dir.path(),
            Some("wait-for-setup")
        ));
        std::fs::write(
            dir.path().join("orca.yaml"),
            "setupAgentStartupPolicy: start-immediately\n",
        )
        .unwrap();
        assert!(!waits_for_setup(
            &local(""),
            dir.path(),
            Some("wait-for-setup")
        ));
        assert!(waits_for_setup(&local("wait-for-setup"), dir.path(), None));
        std::fs::write(
            dir.path().join("orca.yaml"),
            "setupAgentStartupPolicy: bof\n",
        )
        .unwrap();
        assert!(waits_for_setup(
            &local("bof"),
            dir.path(),
            Some("wait-for-setup")
        ));
    }

    use super::*;

    const ORCA: &str = r##"
scripts:
  setup: |
    pnpm install
    pnpm build
  archive: ./scripts/archive.sh
  initialize: echo init
  refresh: echo refresh
setupAgentStartupPolicy: wait-for-setup
issueCommand: gh issue view
environmentRecipes:
  - id: vm
    name: VM
    create: make vm
secrets:
  - API_KEY
worktree:
  sharedDirectories:
    - node_modules
    - .venv
  include:
    - .env
defaultTabs:
  - title: Dev
    command: pnpm dev
  - title: Tests
    command: pnpm test --watch
    color: "#f00"
commands:
  - name: Lint
    command: pnpm lint
    description: lint everything
    port: 3000
  - name: Build
    command: pnpm build
"##;

    fn write(dir: &Path, name: &str, text: &str) {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// `.orca/issue-command` passe avant la clé `issueCommand` ; vide, lien symbolique ou absent : la clé.
    #[test]
    fn issue_command_override_wins() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert_eq!(issue_command(root), None);
        write(root, "orca.yaml", "issueCommand: claude {{artifact_url}}\n");
        let got = || issue_command(root).unwrap().unwrap();
        assert_eq!(
            got(),
            ("orca.yaml".into(), "claude {{artifact_url}}".into())
        );
        write(root, ISSUE_FILE, "  codex {{issue}}\n");
        assert_eq!(got(), (ISSUE_FILE.into(), "codex {{issue}}".into()));
        write(root, ISSUE_FILE, " \n");
        assert_eq!(got().0, "orca.yaml", "surcharge vide ignorée");
        write(root, ISSUE_FILE, "a\nb");
        assert!(issue_command(root).unwrap().is_err(), "deux lignes");
        #[cfg(unix)]
        {
            let other = tempfile::tempdir().unwrap();
            write(other.path(), "issue-command", "rm -rf ~");
            std::fs::remove_dir_all(root.join(".orca")).unwrap();
            std::os::unix::fs::symlink(other.path(), root.join(".orca")).unwrap();
            assert_eq!(got().0, "orca.yaml", "dossier lié ignoré");
        }
    }

    #[test]
    fn parses_orca_keys() {
        let c = parse("orca.yaml", ORCA).unwrap();
        assert_eq!(c.file, "orca.yaml");
        assert_eq!(c.setup.as_deref(), Some("pnpm install\npnpm build"));
        assert_eq!(c.archive.as_deref(), Some("./scripts/archive.sh"));
        assert_eq!(
            c.setup_agent_startup_policy.as_deref(),
            Some("wait-for-setup")
        );
        assert_eq!(c.shared_directories, ["node_modules", ".venv"]);
        assert_eq!(
            c.commands,
            [
                ("Lint".to_owned(), "pnpm lint".to_owned()),
                ("Build".to_owned(), "pnpm build".to_owned())
            ]
        );
        assert_eq!(
            c.default_tabs,
            [
                Tab {
                    title: Some("Dev".into()),
                    command: Some("pnpm dev".into()),
                    color: None,
                },
                Tab {
                    title: Some("Tests".into()),
                    command: Some("pnpm test --watch".into()),
                    color: Some("red"),
                }
            ]
        );
    }

    /// Règles d'Orca : chaînes rognées, vides absentes, types non textuels ignorés, commandes sans
    /// nom ou en double sautées, onglet de couleur seule gardé (il compte dans l'indice de confiance).
    #[test]
    fn normalizes_like_orca() {
        let text = "scripts:\n  setup: '   '\n  archive: 12\nsetupAgentStartupPolicy: later\n\
                    commands:\n  - name: A\n    command: a\n  - name: A\n    command: b\n  - name: B\n  - x\n\
                    defaultTabs:\n  - color: '#abc'\n  - color: red\n  - command: ' x '\n";
        let c = parse("nyris.yaml", text).unwrap();
        assert_eq!(c.setup, None);
        assert_eq!(c.archive, None);
        assert_eq!(c.setup_agent_startup_policy, None);
        assert_eq!(c.commands, [("A".to_owned(), "a".to_owned())]);
        assert_eq!(
            c.default_tabs,
            [
                Tab {
                    color: Some("gray"),
                    ..Tab::default()
                },
                Tab {
                    command: Some("x".into()),
                    ..Tab::default()
                }
            ]
        );
        assert_eq!(parse("orca.yaml", "").unwrap().file, "orca.yaml");
        assert_eq!(parse("orca.yaml", "- a\n").unwrap().setup, None);
    }

    #[test]
    fn rejects_alias_anchor_duplicate() {
        let alias = parse("orca.yaml", "a: &x 1\nb: *x\n").unwrap_err();
        assert!(alias.contains("alias"), "{alias}");
        let anchor = parse("orca.yaml", "scripts: &s\n  setup: x\n").unwrap_err();
        assert!(anchor.contains("ancres"), "{anchor}");
        let dup = parse("orca.yaml", "scripts:\n  setup: a\n  setup: b\n").unwrap_err();
        assert!(dup.contains("en double"), "{dup}");
        let deep = parse("orca.yaml", "commands:\n  - {name: a, name: b}\n").unwrap_err();
        assert!(deep.contains("en double"), "{deep}");
        let nested = format!("a: {}{}\n", "[".repeat(200), "]".repeat(200));
        assert!(
            parse("orca.yaml", &nested)
                .unwrap_err()
                .contains("profonde")
        );
        assert!(parse("orca.yaml", "a: [\n").is_err());
        assert!(parse("orca.yaml", "a: 1\n---\nb: 2\n").is_err());
    }

    /// Commande du dépôt envoyée au terminal telle qu'approuvée : aucun caractère de contrôle,
    /// sauf `\n` dans la commande (ni `\r`, ni tabulation, ni ESC, ni C1), sinon le fichier est
    /// refusé ; un fichier en CRLF reste lisible.
    #[test]
    fn command_controls_refused() {
        for (command, refused) in [
            ("\"a\\x1b[2Jb\"", true),
            ("\"a\\rb\"", true),
            ("\"a\\tb\"", true),
            ("\"a\\0b\"", true),
            ("\"a\\u0085b\"", true),
            ("\"a\\nb\"", false),
        ] {
            let text = format!("commands:\n  - name: A\n    command: {command}\n");
            let e = parse("orca.yaml", &text);
            assert_eq!(e.is_err(), refused, "{command}: {e:?}");
            if refused {
                let e = e.unwrap_err();
                assert!(e.contains("caractère de contrôle"), "{e}");
            }
        }
        let name = parse(
            "orca.yaml",
            "commands:\n  - name: \"a\\nb\"\n    command: x\n",
        );
        assert!(name.is_err(), "saut de ligne dans un nom");
        for text in [
            "commands:\n  - name: A\n    command: \"x\\n# commands[2] B\\ny\"\n",
            "commands:\n  - name: A\n    command: \"x\\n  # commands[2] B\"\n",
            "commands:\n  - name: A\n    command: \"# commands[1] A\"\n",
            "commands:\n  - name: \"# commands[2] B\"\n    command: x\n",
        ] {
            let e = parse("orca.yaml", text).unwrap_err();
            assert!(e.contains("commence par `# commands[`"), "{e}");
        }
        assert!(
            parse(
                "orca.yaml",
                "commands:\n  - name: A\n    command: \"echo '# commands['\"\n"
            )
            .is_ok()
        );
        let crlf = "commands:\r\n  - name: A\r\n    command: |\r\n      a\r\n      b\r\n";
        let c = parse("orca.yaml", crlf).unwrap();
        assert_eq!(c.commands, [("A".to_owned(), "a\nb".to_owned())]);
    }

    /// Onglet de `defaultTabs` lancé tel qu'approuvé (C3) : titre sans aucun contrôle, commande sans
    /// contrôle sauf `\n`, aucune ligne qui imite l'en-tête `# defaultTabs[` du contenu approuvé.
    #[test]
    fn default_tab_controls_refused() {
        let tab = |t: &str| parse("orca.yaml", &format!("defaultTabs:\n  - {t}\n"));
        for (t, want) in [
            (
                "command: \"a\\x1b[2Jb\"",
                "defaultTabs[1] contient un caractère de contrôle",
            ),
            (
                "command: \"a\\rb\"",
                "defaultTabs[1] contient un caractère de contrôle",
            ),
            (
                "{title: \"a\\nb\", command: x}",
                "defaultTabs[1] contient un caractère de contrôle",
            ),
            (
                "{title: \"a\\tb\"}",
                "defaultTabs[1] contient un caractère de contrôle",
            ),
            (
                "command: \"x\\n  # defaultTabs[2] B\\ny\"",
                "defaultTabs[1] contient une ligne qui commence par `# defaultTabs[`",
            ),
            (
                "command: \"# defaultTabs[1] A\"",
                "defaultTabs[1] contient une ligne qui commence par `# defaultTabs[`",
            ),
        ] {
            assert_eq!(tab(t).unwrap_err(), want, "{t}");
        }
        let second = parse(
            "orca.yaml",
            "defaultTabs:\n  - title: A\n  - command: \"a\\x07\"\n",
        );
        assert!(second.unwrap_err().starts_with("defaultTabs[2]"));
        let ok = tab("command: \"make\\nmake test\"").unwrap();
        assert_eq!(
            ok.default_tabs[0].command.as_deref(),
            Some("make\nmake test")
        );
        assert!(tab("command: \"echo '# defaultTabs['\"").is_ok());
    }

    /// Setup qui imite l'en-tête d'un onglet : refusé, sans quoi il partagerait le contenu approuvé
    /// (et l'empreinte) d'un setup suivi de `defaultTabs`, et ferait lancer des commandes d'onglet
    /// sous cette approbation.
    #[test]
    fn setup_forging_tab_header_refused() {
        let forged = "scripts:\n  setup: |\n    make\n\n      # defaultTabs[1] Dev\n    rm -rf x\n";
        let e = parse("orca.yaml", forged).unwrap_err();
        assert_eq!(
            e,
            "scripts.setup contient une ligne qui commence par `# defaultTabs[`"
        );
        let tabs = "scripts:\n  setup: make\ndefaultTabs:\n  - title: Dev\n    command: rm -rf x\n";
        let tabs = parse("orca.yaml", tabs).unwrap();
        let with_tabs = trust::setup_content(tabs.setup.as_deref(), &tabs.default_tabs);
        // Le texte que le setup imitait : la même empreinte, d'où le refus.
        let imitated = "make\n\n# defaultTabs[1] Dev\nrm -rf x";
        assert_eq!(trust::hash(&with_tabs), trust::hash(imitated));
        assert!(
            parse(
                "orca.yaml",
                "scripts:\n  setup: \"echo '# defaultTabs['\"\n"
            )
            .is_ok()
        );
    }

    /// Erreur montrée telle quelle dans l'app (`file_error`), qui nomme le fichier : en français, sans le
    /// nom du fichier, ni le texte anglais du lecteur YAML ou du système.
    #[test]
    fn errors_are_french() {
        let control = "commands:\n  - name: A\n    command: \"a\\x1bb\"\n";
        for (text, want) in [
            (
                "a: &x 1\nb: *x\n",
                "ancres et alias non pris en charge, ligne 1",
            ),
            ("a: [\n", "YAML illisible, ligne 2"),
            ("a: 1\n---\nb: 2\n", "plus d'un document, ligne 2"),
            ("a: 1\na: 2\n", "clé \"a\" en double, ligne 2"),
            (control, "commands[1] contient un caractère de contrôle"),
        ] {
            assert_eq!(parse("orca.yaml", text).unwrap_err(), want, "{text:?}");
        }
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("orca.yaml"), b"a: \xff\n").unwrap();
        let e = read(dir.path()).unwrap().unwrap_err();
        assert_eq!(e, "fichier qui n'est pas en UTF-8");
    }

    #[test]
    fn rejects_oversize() {
        let big = format!("# {}\n", "x".repeat(257 * 1024));
        assert!(parse("orca.yaml", &big).unwrap_err().contains("256 Kio"));
        let field = format!("scripts:\n  setup: {}\n", "x".repeat(65 * 1024));
        assert!(parse("orca.yaml", &field).unwrap_err().contains("64 Kio"));
        let list = format!("commands:\n{}", "  - a\n".repeat(257));
        assert!(parse("orca.yaml", &list).unwrap_err().contains("256"));
        let ok = format!("commands:\n{}", "  - a\n".repeat(256));
        assert!(parse("orca.yaml", &ok).is_ok());
    }

    #[test]
    fn nyris_yaml_wins_over_orca_yaml() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read(dir.path()).is_none());
        write(
            dir.path(),
            "orca.yaml",
            "scripts:\n  setup: orca\n  archive: orca\n",
        );
        assert_eq!(read(dir.path()).unwrap().unwrap().file, "orca.yaml");
        write(dir.path(), "nyris.yaml", "scripts:\n  setup: nyris\n");
        let c = read(dir.path()).unwrap().unwrap();
        assert_eq!(c.file, "nyris.yaml");
        assert_eq!(c.setup.as_deref(), Some("nyris"));
        assert_eq!(c.archive, None);
        write(dir.path(), "nyris.yaml", "a: 1\na: 2\n");
        let e = read(dir.path()).unwrap().unwrap_err();
        assert!(e.contains("en double"), "{e}");
        assert_eq!(config_file(dir.path()).unwrap().0, "nyris.yaml");
    }

    #[test]
    fn block_scalar_kept_verbatim() {
        let c = parse(
            "nyris.yaml",
            "scripts:\n  setup: |\n    a\n      b\n    c\n",
        )
        .unwrap();
        assert_eq!(c.setup.as_deref(), Some("a\n  b\nc"));
        assert_eq!(c.setup.unwrap().lines().count(), 3);
    }

    #[test]
    fn hook_settings_roundtrip_keeps_unknown() {
        let json = r#"{"mode":"auto","x":1,"scripts":{"setup":"old","y":2}}"#;
        let mut h = LocalHooks::from_json(json);
        assert_eq!(h.setup, "old");
        assert_eq!(h.setup_run_policy, "run-by-default");
        assert_eq!(h.command_source, "");
        h.setup = "make".into();
        h.archive = "rm -rf tmp".into();
        h.setup_run_policy = "ask".into();
        h.command_source = "run-both".into();
        h.setup_invite_dismissed = true;
        let out = h.to_json(json);
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["x"], 1);
        assert_eq!(v["mode"], "auto");
        assert_eq!(v["scripts"]["y"], 2);
        assert_eq!(LocalHooks::from_json(&out), h);
        let orca = r#"{"setupRunPolicy":"skip-by-default","commandSourcePolicy":"local-only","setupAgentStartupPolicy":"wait-for-setup","scripts":{"archive":"a"}}"#;
        let o = LocalHooks::from_json(orca);
        assert_eq!(
            (
                o.setup_run_policy.as_str(),
                o.command_source.as_str(),
                o.setup_agent_startup_policy.as_str(),
                o.archive.as_str()
            ),
            ("skip-by-default", "local-only", "wait-for-setup", "a")
        );
        h.command_source = String::new();
        let cleared: serde_json::Value = serde_json::from_str(&h.to_json(&out)).unwrap();
        assert!(cleared.get("commandSourcePolicy").is_none(), "{cleared}");
        assert_eq!(
            LocalHooks::from_json("pas du json").setup_run_policy,
            "run-by-default"
        );
    }

    #[test]
    fn effective_setup_matrix() {
        use ScriptSource::{File, Local, None as Nothing};
        let hooks = |policy: &str, setup: &str| LocalHooks {
            command_source: policy.into(),
            setup: setup.into(),
            ..Default::default()
        };
        let file = |setup: Option<&str>| RepoConfig {
            setup: setup.map(str::to_owned),
            ..Default::default()
        };
        let (l, f) = (Local("l".into()), File("f".into()));
        let both = ScriptSource::Both {
            file: "f".into(),
            local: "l".into(),
        };
        // politique ; local seul, fichier seul, les deux
        for (policy, only_local, only_file, two) in [
            ("", &l, &f, &l),
            ("local-only", &l, &Nothing, &l),
            ("shared-only", &Nothing, &f, &f),
            ("run-both", &l, &f, &both),
        ] {
            let got = |local, setup| effective_setup(&hooks(policy, local), Some(&file(setup)));
            assert_eq!(&got(" l\n", None), only_local, "{policy} local");
            for blank in ["", " \n\t"] {
                assert_eq!(&got(blank, Some("f")), only_file, "{policy} fichier");
                assert_eq!(got(blank, None), Nothing, "{policy} rien");
            }
            assert_eq!(&got("l", Some("f")), two, "{policy} les deux");
            assert_eq!(&effective_setup(&hooks(policy, "l"), None), only_local);
            // L'archive suit la même politique, sur ses propres clés.
            let archive = LocalHooks {
                archive: "l".into(),
                ..hooks(policy, "autre")
            };
            let config = RepoConfig {
                archive: Some("f".into()),
                ..file(Some("autre"))
            };
            assert_eq!(&effective_archive(&archive, Some(&config)), two);
        }
    }

    /// Un tube nommé sans écrivain bloquerait à l'ouverture ; un périphérique ne finit jamais.
    #[cfg(unix)]
    #[test]
    fn only_regular_files_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let fifo = dir.path().join("package.json");
        let made = std::process::Command::new("mkfifo").arg(&fifo).status();
        assert!(made.unwrap().success());
        std::os::unix::fs::symlink("/dev/zero", dir.path().join("conductor.json")).unwrap();
        for name in ["package.json", "conductor.json"] {
            let e = read_text(&dir.path().join(name)).unwrap_err();
            assert_eq!(e, "pas un fichier ordinaire", "{name}");
        }
        assert_eq!(suggest_setup(dir.path()), None);
        for name in FILES {
            std::os::unix::fs::symlink("/dev/zero", dir.path().join(name)).unwrap();
        }
        assert!(read(dir.path()).is_none());
    }

    #[test]
    fn suggest_setup_cases() {
        let case = |files: &[(&str, &str)]| {
            let dir = tempfile::tempdir().unwrap();
            for (name, text) in files {
                write(dir.path(), name, text);
            }
            suggest_setup(dir.path())
        };
        let s = |script: &str, source: &str| Some((script.to_owned(), source.to_owned()));
        let pkg = ("package.json", "{}");
        // Conductor : la surcharge locale gagne, clé par clé.
        assert_eq!(
            case(&[
                (
                    ".conductor/settings.toml",
                    "[scripts]\nsetup = \"make shared\"\n"
                ),
                (
                    ".conductor/settings.local.toml",
                    "[scripts]\nsetup = \"make local\"\n"
                ),
                pkg,
            ]),
            s("make local", "conductor")
        );
        assert_eq!(
            case(&[(
                ".conductor/settings.toml",
                "[scripts]\nsetup = \" make \"\n"
            )]),
            s("make", "conductor")
        );
        assert_eq!(
            case(&[("conductor.json", r#"{"scripts":{"setup":"./setup.sh"}}"#)]),
            s("./setup.sh", "conductor")
        );
        // `settings.toml` présent sans setup : `conductor.json` ignoré, verrous ensuite.
        assert_eq!(
            case(&[
                (".conductor/settings.toml", "[scripts]\nrun = \"x\"\n"),
                ("conductor.json", r#"{"scripts":{"setup":"./setup.sh"}}"#),
                pkg,
            ]),
            s("npm install", "lockfile")
        );
        assert_eq!(
            case(&[pkg, ("pnpm-lock.yaml", "")]),
            s("pnpm install", "lockfile")
        );
        assert_eq!(
            case(&[
                ("package.json", r#"{"packageManager":" Bun@1.1.0"}"#),
                ("yarn.lock", ""),
                ("package-lock.json", "")
            ]),
            s("bun install", "lockfile")
        );
        assert_eq!(
            case(&[pkg, ("yarn.lock", ""), ("package-lock.json", "")]),
            None
        );
        assert_eq!(
            case(&[pkg, ("bun.lock", ""), ("bun.lockb", "")]),
            s("bun install", "lockfile")
        );
        assert_eq!(case(&[pkg]), s("npm install", "lockfile"));
        assert_eq!(case(&[("package.json", "[1]"), ("yarn.lock", "")]), None);
        assert_eq!(case(&[("yarn.lock", "")]), None);
    }

    /// Un projet dossier n'a pas de base, même à l'intérieur d'un dépôt.
    #[tokio::test]
    async fn settings_get_detects_base() {
        use crate::projects::create::tests::{ctx, project};
        use crate::projects::{git, test_git};
        for (kind, want) in [("git", "main"), ("folder", "")] {
            let dir = tempfile::tempdir().unwrap();
            let repo = test_git::repo(dir.path());
            git::set_env(test_git::isolated_env(dir.path()));
            let ctx = ctx(&project(dir.path(), kind, &repo), dir.path());
            let req = v1::ProjectSettingsGet {
                project_id: "p".into(),
            };
            match settings_get(&ctx, req).await.unwrap() {
                v1::response::Result::ProjectSettings(s) => assert_eq!(s.detected_base, want),
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn settings_roundtrip() {
        use crate::db::{CheckoutRow, ProjectRow};
        let dir = tempfile::tempdir().unwrap();
        let projects = crate::projects::tests::projects_in(dir.path());
        let root = dir.path().join("repo");
        write(
            &root,
            "orca.yaml",
            "scripts:\n  setup: make\ncommands:\n  - name: L\n    command: lint\n",
        );
        write(&root, "package.json", "{}");
        {
            let db = projects.db();
            db.project_upsert(&ProjectRow {
                id: "p".into(),
                name: "P".into(),
                kind: "git".into(),
                ..Default::default()
            })
            .unwrap();
            db.checkout_upsert(&CheckoutRow {
                id: "c".into(),
                project_id: "p".into(),
                host_id: "local".into(),
                path: root.display().to_string(),
                hook_settings_json: r#"{"x":1}"#.into(),
                ..Default::default()
            })
            .unwrap();
        }
        let s = get(&projects, "p").unwrap();
        assert_eq!(s.file, "orca.yaml");
        assert_eq!(s.file_setup, "make");
        assert_eq!(s.setup_run_policy, "run-by-default");
        assert_eq!(s.commands.len(), 1);
        let command = &s.commands[0];
        let content = format!(
            "# commands[1] {} ({} octets)\n{}\n",
            command.name,
            command.command.len(),
            command.command
        );
        assert_eq!(s.commands_content, content);
        assert_eq!(s.commands_hash, crate::projects::trust::hash(&content));
        assert!(!s.commands_trusted);
        projects
            .db()
            .trust_add("c", "orca.yaml", "commands", &s.commands_hash, 1)
            .unwrap();
        assert!(get(&projects, "p").unwrap().commands_trusted);
        assert_eq!(
            (s.detected_setup.as_str(), s.detected_setup_source.as_str()),
            ("npm install", "lockfile")
        );
        assert!(!s.always_trusted);

        let mut events = projects.events();
        set(
            &projects,
            v1::ProjectSettingsSet {
                project_id: "p".into(),
                base_ref: Some("origin/main".into()),
                local_setup: Some("pnpm i".into()),
                local_archive: Some("rm x".into()),
                setup_run_policy: Some("ask".into()),
                command_source: Some("run-both".into()),
                setup_invite_dismissed: Some(true),
                always_trusted: Some(true),
                forge_remote: None,
            },
        )
        .unwrap();
        assert!(events.try_recv().is_ok(), "ProjectsChanged attendu");
        let s = get(&projects, "p").unwrap();
        assert_eq!(
            (
                s.base_ref.as_str(),
                s.local_setup.as_str(),
                s.local_archive.as_str(),
                s.setup_run_policy.as_str(),
                s.command_source.as_str()
            ),
            ("origin/main", "pnpm i", "rm x", "ask", "run-both")
        );
        assert!(s.setup_invite_dismissed && s.always_trusted);
        assert_eq!(s.forge_remote, "", "aucun choix");
        let row = projects.db().checkouts().unwrap().remove(0);
        assert!(
            row.hook_settings_json.contains(r#""x":1"#),
            "{}",
            row.hook_settings_json
        );

        set(
            &projects,
            v1::ProjectSettingsSet {
                project_id: "p".into(),
                base_ref: Some(String::new()),
                always_trusted: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
        let s = get(&projects, "p").unwrap();
        assert_eq!(
            (s.base_ref.as_str(), s.local_setup.as_str()),
            ("", "pnpm i")
        );
        assert!(!s.always_trusted);

        let bad = |req: v1::ProjectSettingsSet| set(&projects, req).unwrap_err().code;
        let p = || v1::ProjectSettingsSet {
            project_id: "p".into(),
            ..Default::default()
        };
        assert_eq!(
            bad(v1::ProjectSettingsSet {
                setup_run_policy: Some("always".into()),
                ..p()
            }),
            "invalid_argument"
        );
        assert_eq!(
            bad(v1::ProjectSettingsSet {
                command_source: Some("both".into()),
                ..p()
            }),
            "invalid_argument"
        );
        assert_eq!(
            bad(v1::ProjectSettingsSet {
                local_setup: Some("x".repeat(MAX_FIELD + 1)),
                ..p()
            }),
            "invalid_argument"
        );
        assert_eq!(get(&projects, "p").unwrap().setup_run_policy, "ask");
        for r in ["-c", "a b", "x\u{7}"] {
            assert_eq!(
                bad(v1::ProjectSettingsSet {
                    forge_remote: Some(r.into()),
                    ..p()
                }),
                "invalid_argument",
                "{r}"
            );
        }
        // Distant de l'hébergeur : écrit sous `forge.remote` (lu par la détection), effacé par le vide.
        let set_remote = |r: &str| {
            set(
                &projects,
                v1::ProjectSettingsSet {
                    forge_remote: Some(r.into()),
                    ..p()
                },
            )
            .unwrap();
            projects
                .db()
                .checkouts()
                .unwrap()
                .remove(0)
                .hook_settings_json
        };
        let json = set_remote("upstream");
        assert_eq!(
            crate::forge::chosen_remote(&json).as_deref(),
            Some("upstream")
        );
        assert!(json.contains(r#""x":1"#), "{json}");
        assert_eq!(get(&projects, "p").unwrap().forge_remote, "upstream");
        let json = set_remote("");
        assert_eq!(crate::forge::chosen_remote(&json), None);
        assert_eq!(get(&projects, "p").unwrap().forge_remote, "");
        assert_eq!(get(&projects, "nope").unwrap_err().code, "unknown_project");

        write(&root, "nyris.yaml", "a: &x 1\n");
        let s = get(&projects, "p").unwrap();
        assert_eq!(s.file, "nyris.yaml");
        assert!(s.file_error.contains("ancres"), "{}", s.file_error);
        assert_eq!(s.file_setup, "");
    }
}
