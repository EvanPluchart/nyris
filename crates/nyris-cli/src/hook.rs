//! `nyris hook <agent> [statusline]` (J6a, spec §5.3), sous-commande cachée lancée par les hooks d'un agent
//! au travers de la commande figée
//! `[ -z "$NYRIS_HOOK" ] || "$NYRIS_HOOK" hook claude >/dev/null 2>&1 || : # nyris-agent-hook`.
//!
//! Elle ne fait **jamais** échouer l'agent : arguments inconnus ignorés, sortie toujours 0, rien sur
//! stdout (une sortie de hook peut être lue comme une décision) ni sur stderr. Hors d'un terminal Nyris
//! (`NYRIS_TERMINAL_ID` vide ou pas un UUID), elle sort aussitôt. Sinon elle lit l'événement sur stdin
//! (8 Mio au plus), le réduit (ni l'invite ni le code ne quittent ce processus : empreintes seulement),
//! l'envoie au démon par `client::connect` (jamais `ensure_daemon` : un hook ne démarre pas de démon) en
//! 300 ms au plus, et sinon l'ajoute au dossier d'attente, que le démon rejoue.

use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nyris_protocol::v1;
use nyris_runtime::Paths;
use nyris_runtime::client::{ClientError, connect};
use prost::Message;
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Délai de l'envoi au démon, puis dossier d'attente.
const SEND_TIMEOUT: Duration = Duration::from_millis(300);
/// Événement lu sur stdin, au plus.
const STDIN_MAX: u64 = 8 << 20;
/// Événement encodé, au plus (avant l'envoi).
const EVENT_MAX: usize = 64 << 10;
/// `message`, en caractères.
const MESSAGE_MAX: usize = 512;
/// Autres textes, en caractères.
const TEXT_MAX: usize = 1024;
/// Chemins, en caractères.
const PATH_MAX: usize = 4096;
/// Titre tiré de l'invite, en caractères.
const TITLE_MAX: usize = 48;
/// Fichier d'attente d'un terminal, au plus : sous le plafond du démon (1 Mio, au-delà le fichier est
/// effacé sans lecture), avec la marge de hooks simultanés qui auraient tous vu de la place.
pub(crate) const SPOOL_FILE_MAX: u64 = (1 << 20) - (256 << 10);
/// Dossier d'attente, au plus.
pub(crate) const SPOOL_DIR_MAX: u64 = 16 << 20;
/// Un envoi de `statusLine` par terminal au plus, dans cet intervalle.
const STATUSLINE_EVERY: Duration = Duration::from_secs(15);

/// Agents dont `nyris hook` reçoit les événements.
const AGENTS: [&str; 3] = ["claude", "codex", "omp"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Un événement de hook (`hook_event_name`).
    Event,
    /// Le JSON du `statusLine` (`nyris hook <agent> statusline`).
    StatusLine,
}

/// Point d'entrée ; ne rend jamais d'erreur.
pub(crate) fn run(args: Vec<OsString>) {
    let stamp_ms = now_ms();
    let mut args = args.into_iter().map(|a| a.to_string_lossy().into_owned());
    let Some(agent) = args.next().filter(|a| AGENTS.contains(&a.as_str())) else {
        return;
    };
    let mode = match args.next().as_deref() {
        Some("statusline") => Mode::StatusLine,
        _ => Mode::Event,
    };
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let Some(terminal) = env("NYRIS_TERMINAL_ID").filter(|t| valid_terminal(t)) else {
        return;
    };
    let Some(token) = env("NYRIS_AGENT_TOKEN")
        .and_then(|t| nyris_runtime::agents::unhex(&t))
        .filter(|t| t.len() == 16)
    else {
        return;
    };
    let Ok(paths) = Paths::resolve() else {
        return;
    };
    let Some(raw) = read_stdin() else {
        return;
    };
    let Some(mut ev) = reduce(&agent, mode, &raw, &env) else {
        return;
    };
    if mode == Mode::StatusLine
        && !statusline_due(&statusline_dir(&paths), &terminal, SystemTime::now())
    {
        return;
    }
    ev.terminal_id = terminal.clone();
    ev.token = token;
    ev.stamp_ms = stamp_ms;
    ev.agent_pid = nyris_runtime::proc::own_parent()
        .and_then(nyris_runtime::proc::parent_pid)
        .unwrap_or_default();
    // Un `statusLine` est périssable : jamais au dossier d'attente (il le remplirait toutes les 15 s).
    if !send(&paths, ev.clone()) && mode == Mode::Event {
        let _ = spool(&spool_dir(&paths), &terminal, &ev);
    }
}

/// Délai de lecture de stdin : un agent qui laisserait stdin ouvert ne retient pas le hook.
const STDIN_WAIT: Duration = Duration::from_millis(200);

/// L'événement sur stdin, `STDIN_MAX` au plus, en `STDIN_WAIT` au plus ; `None` : stdin est un terminal
/// (le hook volerait des frappes), trop long, en erreur ou en retard (le fil de lecture meurt avec le
/// processus).
fn read_stdin() -> Option<Vec<u8>> {
    use std::io::IsTerminal;
    if io::stdin().is_terminal() {
        return None;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut raw = Vec::new();
        let read = io::stdin().take(STDIN_MAX + 1).read_to_end(&mut raw);
        let _ = tx.send(read.map(|_| raw));
    });
    let raw = rx.recv_timeout(STDIN_WAIT).ok()?.ok()?;
    (raw.len() as u64 <= STDIN_MAX).then_some(raw)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// Identifiant de terminal : un UUID sous sa forme canonique (minuscules, tirets), rien d'autre (ni
/// chemin ni accolades) : il nomme un fichier.
pub(crate) fn valid_terminal(id: &str) -> bool {
    uuid::Uuid::try_parse(id).is_ok_and(|u| u.hyphenated().to_string() == id)
}

pub(crate) fn spool_dir(paths: &Paths) -> PathBuf {
    paths.data_dir.join("agents").join("spool")
}

fn statusline_dir(paths: &Paths) -> PathBuf {
    paths.data_dir.join("agents").join("statusline")
}

/// Envoi au démon en `SEND_TIMEOUT` au plus ; `false` : à mettre au dossier d'attente (démon absent,
/// occupé, qui s'arrête, ou trop ancien). Un refus du démon (`bad_agent_token`…) n'y va pas : il serait
/// refusé encore.
fn send(paths: &Paths, ev: v1::AgentHookEvent) -> bool {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return false;
    };
    rt.block_on(async {
        let sent = tokio::time::timeout(SEND_TIMEOUT, async {
            let conn = connect(paths, v1::ClientKind::Cli).await?;
            conn.agent_hook_event(ev).await
        })
        .await;
        match sent {
            Ok(Ok(())) => true,
            // Arrêt commencé (`db`, barrière d'écriture fermée) ou démon d'avant J6 : plus tard.
            Ok(Err(ClientError::Daemon(e))) => !matches!(e.code.as_str(), "db" | "unknown_method"),
            Ok(Err(_)) | Err(_) => false,
        }
    })
}

/// `s` borné à `max` caractères.
fn bounded(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// Texte de `v[key]` (chaîne), borné.
fn text(v: &Value, key: &str, max: usize) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .map(|s| bounded(s, max))
        .unwrap_or_default()
}

use nyris_runtime::agents::{line_hash, normalize_prompt};

/// Titre tiré de l'invite : la première ligne non vide, `TITLE_MAX` caractères au plus, coupée au mot.
pub(crate) fn prompt_title(prompt: &str) -> String {
    let Some(line) = prompt.lines().map(str::trim).find(|l| !l.is_empty()) else {
        return String::new();
    };
    if line.chars().count() <= TITLE_MAX {
        return line.to_owned();
    }
    let cut: String = line.chars().take(TITLE_MAX).collect();
    match cut.rfind(char::is_whitespace) {
        Some(at) if at > 0 => cut[..at].trim_end().to_owned(),
        _ => cut,
    }
}

/// Événement réduit, sans terminal, jeton, horodatage ni pid ; `None` : JSON illisible, ou sans nom
/// d'événement.
pub(crate) fn reduce(
    agent: &str,
    mode: Mode,
    raw: &[u8],
    env: &impl Fn(&str) -> Option<String>,
) -> Option<v1::AgentHookEvent> {
    let v: Value = serde_json::from_slice(raw).ok()?;
    if !v.is_object() {
        return None;
    }
    let event = match mode {
        Mode::StatusLine => "StatusLine".to_owned(),
        Mode::Event => text(&v, "hook_event_name", TEXT_MAX),
    };
    if event.is_empty() {
        return None;
    }
    // Claude : `model` du `statusLine` est un objet (`id`, `display_name`).
    let model = match v.get("model") {
        Some(Value::Object(m)) => m
            .get("id")
            .and_then(Value::as_str)
            .map(|s| bounded(s, TEXT_MAX))
            .unwrap_or_default(),
        _ => text(&v, "model", TEXT_MAX),
    };
    // Le `statusLine` porte le nom de la session dans `session_name` : rangé dans le même champ, son
    // événement (`StatusLine`) dit d'où il vient.
    let title = match mode {
        Mode::StatusLine => text(&v, "session_name", TEXT_MAX),
        Mode::Event => text(&v, "session_title", TEXT_MAX),
    };
    let config_dir = match agent {
        "claude" => env("CLAUDE_CONFIG_DIR"),
        "codex" => env("CODEX_HOME"),
        _ => None,
    };
    let prompt = v.get("prompt").and_then(Value::as_str);
    let tool_name = text(&v, "tool_name", TEXT_MAX);
    let mut ev = v1::AgentHookEvent {
        agent: agent.to_owned(),
        event,
        session_id: text(&v, "session_id", TEXT_MAX),
        transcript_path: text(&v, "transcript_path", PATH_MAX),
        cwd: text(&v, "cwd", PATH_MAX),
        permission_mode: text(&v, "permission_mode", TEXT_MAX),
        model,
        source: text(&v, "source", TEXT_MAX),
        reason: text(&v, "reason", MESSAGE_MAX),
        notification_type: text(&v, "notification_type", TEXT_MAX),
        message: text(&v, "message", MESSAGE_MAX),
        session_title: title,
        agent_id: text(&v, "agent_id", TEXT_MAX),
        prompt_hash: prompt
            .map(|p| Sha256::digest(normalize_prompt(p).as_bytes()).to_vec())
            .unwrap_or_default(),
        prompt_title: prompt.map(prompt_title).unwrap_or_default(),
        // Affichage seulement (spec §5.7) : celui d'un outil, d'une skill ou d'`ultrathink`.
        effort: v
            .get("effort")
            .and_then(|e| e.get("level"))
            .and_then(Value::as_str)
            .map(|s| bounded(s, TEXT_MAX))
            .unwrap_or_default(),
        config_dir: config_dir
            .map(|d| bounded(&d, PATH_MAX))
            .unwrap_or_default(),
        version: text(&v, "version", TEXT_MAX),
        tool_name,
        ..Default::default()
    };
    if ev.event == "PostToolUse"
        && let Some(input) = v.get("tool_input")
    {
        ev.lines = line_hashes(&ev.tool_name, input)
            .into_iter()
            .map(|(path, hashes)| {
                // Chemin relatif d'un patch de Codex : contre le dossier de l'événement.
                let path = if Path::new(&path).is_absolute() || ev.cwd.is_empty() {
                    path
                } else {
                    Path::new(&ev.cwd).join(path).to_string_lossy().into_owned()
                };
                v1::LineHashes { path, hashes }
            })
            .collect();
    }
    // Plafond de l'événement encodé : les empreintes d'abord, puis les textes libres.
    if ev.encoded_len() > EVENT_MAX {
        ev.lines.clear();
    }
    if ev.encoded_len() > EVENT_MAX {
        ev.message.clear();
        ev.session_title.clear();
    }
    Some(ev)
}

/// Empreintes gardées par événement, tous fichiers confondus, au plus : au-delà, l'événement dépasserait
/// son plafond et elles seraient jetées ; le calcul s'arrête là (une écriture de 5 Mio ne coûte pas
/// 400 000 SHA-256).
const HASHES_MAX: usize = 6000;

fn hashes_of(text: &str) -> Vec<u64> {
    text.lines()
        .filter_map(line_hash)
        .take(HASHES_MAX)
        .collect()
}

/// Empreintes des lignes écrites par un outil d'écriture, par fichier : Claude `Write` (`content`),
/// `Edit` (`new_string`), `MultiEdit` (`edits[].new_string`), avec `file_path` ; Codex `apply_patch`
/// (lignes `+` de chaque fichier du patch, où qu'il soit dans `tool_input`).
pub(crate) fn line_hashes(tool: &str, input: &Value) -> Vec<(String, Vec<u64>)> {
    let path = || {
        input
            .get("file_path")
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    let found = match tool {
        "Write" => path()
            .zip(s(input, "content"))
            .map(|(p, c)| (p, hashes_of(&c))),
        "Edit" => path()
            .zip(s(input, "new_string"))
            .map(|(p, c)| (p, hashes_of(&c))),
        "MultiEdit" => path().map(|p| {
            let edits = input.get("edits").and_then(Value::as_array);
            let hashes = edits
                .into_iter()
                .flatten()
                .filter_map(|e| s(e, "new_string"))
                .flat_map(|c| hashes_of(&c))
                .take(HASHES_MAX)
                .collect();
            (p, hashes)
        }),
        "apply_patch" => {
            return patch_text(input)
                .map(|p| patch_hashes(&p))
                .unwrap_or_default();
        }
        _ => None,
    };
    found.filter(|(_, h)| !h.is_empty()).into_iter().collect()
}

/// Texte du patch de Codex dans `tool_input` : la première chaîne qui contient `*** Begin Patch`
/// (`input`, `command`, ou un élément d'`argv`).
fn patch_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if s.contains("*** Begin Patch") => Some(s.clone()),
        Value::Array(items) => items.iter().find_map(patch_text),
        Value::Object(map) => map.values().find_map(patch_text),
        _ => None,
    }
}

/// Lignes ajoutées (`+`) de chaque fichier d'un patch de Codex (`*** Add File:`, `*** Update File:`,
/// renommé par `*** Move to:`).
fn patch_hashes(patch: &str) -> Vec<(String, Vec<u64>)> {
    let mut out: Vec<(String, Vec<u64>)> = Vec::new();
    // `HASHES_MAX` pour tout le patch.
    let mut total = 0;
    for line in patch.lines() {
        let header = ["*** Add File: ", "*** Update File: ", "*** Move to: "]
            .iter()
            .find_map(|h| line.strip_prefix(h));
        if let Some(path) = header {
            let path = path.trim().to_owned();
            if line.starts_with("*** Move to: ")
                && let Some(last) = out.last_mut()
            {
                last.0 = path;
            } else {
                out.push((path, Vec::new()));
            }
        } else if line.starts_with("*** ") {
            continue;
        } else if let (Some(added), Some(last)) = (line.strip_prefix('+'), out.last_mut())
            && let Some(h) = line_hash(added)
        {
            last.1.push(h);
            total += 1;
            if total == HASHES_MAX {
                break;
            }
        }
    }
    out.retain(|(_, h)| !h.is_empty());
    out
}

/// Un envoi de `statusLine` est dû pour `terminal` : jamais envoyé, ou le dernier a 15 s ou plus. Dû :
/// l'heure est notée (`<terminal>.at`, en ms).
pub(crate) fn statusline_due(dir: &Path, terminal: &str, now: SystemTime) -> bool {
    if !valid_terminal(terminal) {
        return false;
    }
    let now_ms = now
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    let file = dir.join(format!("{terminal}.at"));
    let last: Option<u64> = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| t.trim().parse().ok());
    let every = STATUSLINE_EVERY.as_millis() as u64;
    if last.is_some_and(|l| now_ms.saturating_sub(l) < every && l <= now_ms) {
        return false;
    }
    if private_dir(dir).is_ok()
        && let Ok(mut f) = open_private(&file, false)
    {
        let _ = f.set_len(0);
        let _ = f.write_all(now_ms.to_string().as_bytes());
    }
    true
}

/// Dossier privé (0700 sous Unix), créé au besoin ; un lien à sa place est refusé.
fn private_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dir)?;
    }
    if std::fs::symlink_metadata(dir)?.file_type().is_symlink() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(())
}

/// Fichier privé (0600) ouvert sans suivre de lien (`O_NOFOLLOW`), créé au besoin.
fn open_private(path: &Path, append: bool) -> io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.create(true);
    if append {
        options.append(true);
    } else {
        options.write(true);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    #[cfg(not(unix))]
    {
        if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(file)
}

/// Taille totale des fichiers de `dir`.
fn dir_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

/// Ajoute `ev` au fichier d'attente de `terminal` (`<terminal>.jsonl` de `dir`) : nom validé comme UUID,
/// dossier 0700, fichier 0600 sans suivre de lien ; refusé au-delà de 1 Mio pour le fichier ou de
/// 16 Mio pour le dossier.
pub(crate) fn spool(dir: &Path, terminal: &str, ev: &v1::AgentHookEvent) -> io::Result<()> {
    if !valid_terminal(terminal) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    private_dir(dir)?;
    let mut line = nyris_runtime::agents::spool_line(ev);
    line.push('\n');
    if dir_size(dir) + line.len() as u64 > SPOOL_DIR_MAX {
        return Err(io::ErrorKind::StorageFull.into());
    }
    let mut file = open_private(&dir.join(format!("{terminal}.jsonl")), true)?;
    if file.metadata()?.len() + line.len() as u64 > SPOOL_FILE_MAX {
        return Err(io::ErrorKind::StorageFull.into());
    }
    file.write_all(line.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn no_env(_: &str) -> Option<String> {
        None
    }

    fn reduced(agent: &str, v: Value) -> v1::AgentHookEvent {
        reduce(agent, Mode::Event, v.to_string().as_bytes(), &no_env).unwrap()
    }

    /// Charges de la documentation des hooks de Claude.
    #[test]
    fn reduce_claude_fixtures() {
        let start = reduced(
            "claude",
            json!({
                "session_id": "abc", "transcript_path": "/h/.claude/projects/x/abc.jsonl",
                "cwd": "/r", "hook_event_name": "SessionStart", "source": "resume",
                "model": "claude-opus", "session_title": "Corriger le test"
            }),
        );
        assert_eq!(start.event, "SessionStart");
        assert_eq!(start.source, "resume");
        assert_eq!(start.session_title, "Corriger le test");
        assert_eq!(start.model, "claude-opus");
        let note = reduced(
            "claude",
            json!({
                "session_id": "abc", "hook_event_name": "Notification",
                "notification_type": "permission_prompt", "message": "x".repeat(2000)
            }),
        );
        assert_eq!(note.notification_type, "permission_prompt");
        assert_eq!(note.message.chars().count(), MESSAGE_MAX);
        let prompt = reduced(
            "claude",
            json!({
                "session_id": "abc", "hook_event_name": "UserPromptSubmit",
                "prompt": "a\r\nb  \n"
            }),
        );
        assert_eq!(
            prompt.prompt_hash,
            Sha256::digest(b"a\nb\n").to_vec(),
            "invite normalisée"
        );
        assert_eq!(prompt.prompt_title, "a");
        let encoded = prompt.encode_to_vec();
        assert!(!encoded.windows(3).any(|w| w == b"a\nb"), "texte d'invite");
        let tool = reduced(
            "claude",
            json!({"hook_event_name": "PreToolUse", "tool_name": "Bash",
                   "tool_input": {"command": "rm -rf /"}, "effort": {"level": "high"}}),
        );
        assert_eq!(
            (tool.tool_name.as_str(), tool.effort.as_str()),
            ("Bash", "high")
        );
        assert!(!tool.encode_to_vec().windows(5).any(|w| w == b"rm -r"));
        // `CLAUDE_CONFIG_DIR` joint.
        let env = |k: &str| (k == "CLAUDE_CONFIG_DIR").then(|| "/cfg".to_owned());
        let raw = json!({"hook_event_name": "Stop"}).to_string();
        let ev = reduce("claude", Mode::Event, raw.as_bytes(), &env).unwrap();
        assert_eq!(ev.config_dir, "/cfg");
        // Illisible, sans nom, pas un objet : rien.
        assert!(reduce("claude", Mode::Event, b"{pas du json", &no_env).is_none());
        assert!(reduce("claude", Mode::Event, b"{}", &no_env).is_none());
        assert!(reduce("claude", Mode::Event, b"[1]", &no_env).is_none());
        // `statusLine` : `model` objet, `version`.
        let status = reduce(
            "claude",
            Mode::StatusLine,
            json!({"session_id": "abc", "version": "2.1.90", "model": {"id": "opus", "display_name": "Opus"},
                   "session_name": "Corriger le test", "effort": {"level": "high"}})
                .to_string()
                .as_bytes(),
            &no_env,
        )
        .unwrap();
        assert_eq!(
            (
                status.event.as_str(),
                status.model.as_str(),
                status.version.as_str(),
                status.session_title.as_str(),
                status.effort.as_str()
            ),
            ("StatusLine", "opus", "2.1.90", "Corriger le test", "high")
        );
    }

    /// Schéma des hooks de Codex (`codex-rs/hooks/src/schema.rs` : mêmes clés communes).
    #[test]
    fn reduce_codex_fixtures() {
        let env = |k: &str| (k == "CODEX_HOME").then(|| "/codex".to_owned());
        let start = json!({"session_id": "s", "transcript_path": "/codex/sessions/s.jsonl",
                           "cwd": "/r", "hook_event_name": "SessionStart", "model": "gpt-5",
                           "permission_mode": "default", "source": "startup"});
        let ev = reduce("codex", Mode::Event, start.to_string().as_bytes(), &env).unwrap();
        assert_eq!(
            (
                ev.event.as_str(),
                ev.source.as_str(),
                ev.config_dir.as_str()
            ),
            ("SessionStart", "startup", "/codex")
        );
        let perm = reduced(
            "codex",
            json!({"session_id": "s", "hook_event_name": "PermissionRequest", "tool_name": "shell"}),
        );
        assert_eq!(perm.event, "PermissionRequest");
        let interrupt = reduced(
            "codex",
            json!({"session_id": "s", "hook_event_name": "Interrupt"}),
        );
        assert_eq!(interrupt.event, "Interrupt");
    }

    /// `PostToolUse` d'un `Write` de 5 Mio : encodé sous 64 Kio, aucun octet du contenu.
    #[test]
    fn write_of_5_mib_is_reduced() {
        let content: String = (0..420_000).map(|i| format!("ligne {i:07}\n")).collect();
        assert!(content.len() > 5 << 20);
        for event in ["PreToolUse", "PostToolUse"] {
            let ev = reduced(
                "claude",
                json!({"hook_event_name": event, "tool_name": "Write",
                       "tool_input": {"file_path": "/r/a.txt", "content": content}}),
            );
            let encoded = ev.encode_to_vec();
            assert!(encoded.len() <= EVENT_MAX, "{}", encoded.len());
            assert!(!encoded.windows(6).any(|w| w == b"ligne "));
        }
    }

    /// Plafond par événement, tous fichiers ou morceaux confondus : `MultiEdit` à trois morceaux de
    /// 3 000 lignes, patch de deux fichiers de 4 000 lignes.
    #[test]
    fn line_hashes_capped_per_event() {
        let block = |n: usize, tag: &str| {
            (0..n)
                .map(|i| format!("ligne {tag} {i}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let edits: Vec<Value> = ["a", "b", "c"]
            .iter()
            .map(|t| json!({"new_string": block(3000, t)}))
            .collect();
        let multi = line_hashes(
            "MultiEdit",
            &json!({"file_path": "/p/a.rs", "edits": edits}),
        );
        assert_eq!(multi[0].1.len(), HASHES_MAX);
        let plus = |t: &str| {
            block(4000, t)
                .lines()
                .map(|l| format!("+{l}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let patch = format!(
            "*** Begin Patch\n*** Add File: a.rs\n{}\n*** Add File: b.rs\n{}\n*** End Patch",
            plus("a"),
            plus("b")
        );
        let codex = line_hashes("apply_patch", &json!({"input": patch}));
        let total: usize = codex.iter().map(|(_, h)| h.len()).sum();
        assert_eq!(total, HASHES_MAX);
    }

    #[test]
    fn line_hashes_rules() {
        assert_eq!(line_hash("}"), None);
        assert_eq!(line_hash("  */"), None);
        assert_eq!(line_hash("let x = 1;  "), line_hash("let x = 1;"));
        assert!(line_hash("let x = 1;").is_some());
        let multi = line_hashes(
            "MultiEdit",
            &json!({"file_path": "/r/m.rs", "edits": [
                {"old_string": "a", "new_string": "let a = 1;"},
                {"old_string": "b", "new_string": "let b = 2;\n}"}
            ]}),
        );
        assert_eq!(multi.len(), 1);
        assert_eq!(multi[0].0, "/r/m.rs");
        assert_eq!(multi[0].1.len(), 2);
        let edit = line_hashes(
            "Edit",
            &json!({"file_path": "/r/e.rs", "new_string": "fn main() {}"}),
        );
        assert_eq!(edit[0].1, vec![line_hash("fn main() {}").unwrap()]);
        let patch = "*** Begin Patch\n*** Add File: src/a.rs\n+fn a() {}\n+}\n*** Update File: b.rs\n@@\n-old line\n+new line here\n context\n*** End Patch\n";
        let codex = line_hashes("apply_patch", &json!({"command": ["apply_patch", patch]}));
        assert_eq!(codex.len(), 2);
        assert_eq!(
            codex[0],
            ("src/a.rs".to_owned(), vec![line_hash("fn a() {}").unwrap()])
        );
        assert_eq!(codex[1].0, "b.rs");
        assert_eq!(codex[1].1, vec![line_hash("new line here").unwrap()]);
        // Patch relatif : contre le dossier de l'événement.
        let ev = reduced(
            "codex",
            json!({"hook_event_name": "PostToolUse", "tool_name": "apply_patch", "cwd": "/r",
                   "tool_input": {"input": patch}}),
        );
        let joined = Path::new("/r").join("src/a.rs");
        assert_eq!(ev.lines[0].path, joined.to_string_lossy());
        assert!(line_hashes("Bash", &json!({"command": "ls"})).is_empty());
    }

    #[test]
    fn statusline_throttled() {
        let dir = tempfile::tempdir().unwrap();
        let t = "01890a5d-ac96-774b-bcce-b302099a8057";
        let at = |s: u64| UNIX_EPOCH + Duration::from_secs(1_000_000 + s);
        assert!(statusline_due(dir.path(), t, at(0)));
        assert!(!statusline_due(dir.path(), t, at(10)));
        assert!(statusline_due(dir.path(), t, at(16)));
        assert!(!statusline_due(dir.path(), "../x", at(100)));
    }

    #[test]
    fn prompt_title_cut_at_word() {
        assert_eq!(
            prompt_title("\n\n  Corrige le test  \nsuite"),
            "Corrige le test"
        );
        let long =
            "Réécris entièrement le module de détection des agents pour qu'il soit plus rapide";
        let title = prompt_title(long);
        assert!(
            title.chars().count() <= TITLE_MAX && long.starts_with(&title),
            "{title}"
        );
        assert!(!title.ends_with(' '));
        assert_eq!(normalize_prompt("a\r\nb  \n"), "a\nb\n");
    }

    #[test]
    fn terminal_ids_must_be_canonical_uuids() {
        assert!(valid_terminal("01890a5d-ac96-774b-bcce-b302099a8057"));
        for bad in [
            "",
            "../../x",
            "01890A5D-AC96-774B-BCCE-B302099A8057",
            "{01890a5d-ac96-774b-bcce-b302099a8057}",
            "01890a5dac96774bbcceb302099a8057",
        ] {
            assert!(!valid_terminal(bad), "{bad}");
        }
    }
}
