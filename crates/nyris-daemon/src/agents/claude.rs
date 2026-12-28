//! Intégration de Claude (J6b, spec §5.5) : hooks posés selon la version de Claude, `statusLine` enchaîné.
//!
//! Le fichier de réglages est lu et écrit par `json_file` ; ici, seulement ce qui change dans sa valeur.
//!
//! Repris d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`) :
//! `src/main/claude/hooks/claude-managed-hook-events.ts` et la table de versions qu'il importe
//! (`src/main/claude/cli-capabilities/claude-hook-event-versions.ts` : première version qui connaît chaque
//! événement, `SessionEnd` posé à partir de 2.1.261, version inconnue → plancher du `statusLine`, 1.0.64, et
//! aucun retrait), `src/main/claude/hooks/hook-settings.ts` (groupe ajouté en fin de tableau, tableau vide
//! retiré) et `src/main/claude/hooks/statusline-install.ts` (une seule place pour le `statusLine`).

use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::json_file::{hook_command, is_ours};

/// Version de Claude (`x.y.z`).
pub(crate) type Version = (u32, u32, u32);

/// Événements de Claude et première version qui les connaît (Orca), dans l'ordre de la spec.
/// `SessionEnd` : 2.1.261 (livraison mesurée par Orca, connu du schéma depuis 1.0.85). `Notification`
/// n'est pas dans la table d'Orca : plancher du `statusLine` (Ruling J6b T3). `Interrupt` n'est pas un
/// événement de Claude connu d'Orca : jamais posé (un événement inconnu fait refuser tout le fichier).
const EVENTS: [(&str, Version); 17] = [
    ("SessionStart", (1, 0, 62)),
    ("UserPromptSubmit", (1, 0, 53)),
    ("Stop", (1, 0, 31)),
    ("StopFailure", (2, 1, 78)),
    ("SubagentStart", (2, 0, 43)),
    ("SubagentStop", (1, 0, 41)),
    ("TeammateIdle", (2, 1, 33)),
    ("PreToolUse", (1, 0, 23)),
    ("PostToolUse", (1, 0, 23)),
    ("PostToolUseFailure", (2, 0, 56)),
    ("PostToolBatch", (2, 1, 118)),
    ("PermissionRequest", (2, 0, 45)),
    ("PostCompact", (2, 1, 76)),
    ("Notification", STATUSLINE_FIRST),
    ("SessionEnd", (2, 1, 261)),
    ("Elicitation", (2, 1, 63)),
    ("ElicitationResult", (2, 1, 63)),
];

/// Première version qui connaît `statusLine` ; aussi la version supposée quand elle est inconnue (Orca).
const STATUSLINE_FIRST: Version = (1, 0, 64);

/// Événements dont le hook est `async` (spec) : Claude ne l'attend pas.
const ASYNC_EVENTS: [&str; 3] = ["UserPromptSubmit", "PreToolUse", "PostToolUse"];

/// Délai des hooks, en secondes (figé : Codex le hache).
const HOOK_TIMEOUT_S: u64 = 5;

/// Nom du script du `statusLine` sous `$NYRIS_HOME/agents` (distinct du `claude-statusline.sh` d'Orca).
pub(crate) const STATUSLINE_FILE: &str = "nyris-claude-statusline.sh";

/// Script du `statusLine` enchaîné : lit l'entrée, en passe une copie à `"$NYRIS_HOOK" hook claude
/// statusline` en arrière-plan (sortie et erreurs jetées, jamais attendu), puis lance l'original reçu en
/// premier argument avec la même entrée ; sa sortie et son code sont ceux de l'original.
pub(crate) const STATUSLINE_SCRIPT: &str = r#"#!/bin/sh
# Nyris : statusLine de Claude enchaîné (écrit par le démon à chaque démarrage, ne pas modifier).
in=$(cat)
if [ -n "$NYRIS_HOOK" ]; then
  { printf '%s' "$in" | "$NYRIS_HOOK" hook claude statusline; } </dev/null >/dev/null 2>&1 &
fi
printf '%s' "$in" | sh -c "$1"
"#;

/// `x.y.z` au début de `s` (suffixe ignoré : `2.1.300-beta`, `2.1.300 (Claude Code)`).
pub(crate) fn parse_version(s: &str) -> Option<Version> {
    let mut parts = s.splitn(3, '.');
    let mut num = |last: bool| -> Option<u32> {
        let p = parts.next()?;
        let digits: &str = if last {
            let end = p.find(|c: char| !c.is_ascii_digit()).unwrap_or(p.len());
            &p[..end]
        } else {
            p
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok()
    };
    Some((num(false)?, num(false)?, num(true)?))
}

/// Version de Claude, sans jamais lancer le binaire : cible du lien `binary`, composant qui suit
/// immédiatement `…claude…/versions/` (installation native : `~/.local/share/claude/versions/x.y.z`) ou
/// composant `…claude…@x.y.z` ; jamais celle d'un autre outil (`~/.nodenv/versions/<node>`). Sinon `version`
/// du dernier `statusLine` reçu.
pub(crate) fn claude_version(binary: &Path, statusline: Option<&str>) -> Option<Version> {
    let from_link = dunce::canonicalize(binary).ok().and_then(|target| {
        let parts: Vec<String> = target
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        let native = parts.windows(3).find_map(|w| {
            (w[0].to_ascii_lowercase().contains("claude") && w[1] == "versions")
                .then(|| parse_version(&w[2]))
                .flatten()
        });
        native.or_else(|| {
            parts.iter().find_map(|c| {
                let (name, v) = c.rsplit_once('@')?;
                name.to_ascii_lowercase()
                    .contains("claude")
                    .then(|| parse_version(v))
                    .flatten()
            })
        })
    });
    from_link.or_else(|| statusline.and_then(parse_version))
}

/// Événements que connaît `version` (inconnue : le plancher, la liste la plus courte d'Orca).
pub(crate) fn events_for(version: Option<Version>) -> Vec<&'static str> {
    let v = version.unwrap_or(STATUSLINE_FIRST);
    EVENTS
        .iter()
        .filter(|(_, first)| v >= *first)
        .map(|(e, _)| *e)
        .collect()
}

/// Événements à poser : ceux de `version` ; version inconnue, ceux du plancher plus ceux déjà posés par
/// Nyris (comme Orca : une version inconnue ne retire rien de ce qu'une version connue a posé).
pub(crate) fn wanted_events(settings: &Value, version: Option<Version>) -> Vec<&'static str> {
    let mut events = events_for(version);
    if version.is_none() {
        for (event, _) in EVENTS {
            let posed = settings["hooks"][event]
                .as_array()
                .is_some_and(|groups| groups.iter().any(is_our_group));
            if posed && !events.contains(&event) {
                events.push(event);
            }
        }
    }
    events
}

/// `statusLine` connu de `version` (inconnue : oui, comme Orca).
pub(crate) fn knows_statusline(version: Option<Version>) -> bool {
    version.is_none_or(|v| v >= STATUSLINE_FIRST)
}

/// Groupe de Nyris pour `event`.
fn our_group(event: &str) -> Value {
    let mut hook = json!({
        "type": "command",
        "command": hook_command("claude"),
        "timeout": HOOK_TIMEOUT_S,
    });
    if ASYNC_EVENTS.contains(&event) {
        hook["async"] = Value::Bool(true);
    }
    json!({ "hooks": [hook] })
}

/// Groupe dont chaque commande porte la marque de Nyris (jamais un groupe mêlé ni vide).
fn is_our_group(group: &Value) -> bool {
    group["hooks"].as_array().is_some_and(|hooks| {
        !hooks.is_empty()
            && hooks
                .iter()
                .all(|h| h["command"].as_str().is_some_and(is_ours))
    })
}

/// Pose (`enable`) les groupes de Nyris des `events` en fin de tableau, ou les retire ; retire aussi les
/// groupes de Nyris des autres événements. Un groupe sans la marque n'est jamais touché ; un tableau vidé
/// par le retrait est retiré, l'objet `hooks` aussi. Rend `true` si `settings` a changé. Racine ou `hooks`
/// d'une autre forme qu'un objet : rien.
pub(crate) fn apply_hooks(settings: &mut Value, events: &[&str], enable: bool) -> bool {
    let Some(root) = settings.as_object_mut() else {
        return false;
    };
    if !root.contains_key("hooks") {
        if !enable || events.is_empty() {
            return false;
        }
        root.insert("hooks".into(), Value::Object(Default::default()));
    }
    let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) else {
        return false;
    };
    let mut changed = false;
    let mut emptied = Vec::new();
    for (event, groups) in hooks.iter_mut() {
        let Some(groups) = groups.as_array_mut() else {
            continue;
        };
        let wanted = enable && events.contains(&event.as_str());
        let desired = our_group(event);
        let mut kept_ours = false;
        let before = groups.len();
        groups.retain(|g| {
            if !is_our_group(g) {
                return true;
            }
            // Le premier groupe de Nyris identique reste à sa place ; les autres partent.
            let keep = wanted && !kept_ours && *g == desired;
            kept_ours |= keep;
            keep
        });
        changed |= groups.len() != before;
        if wanted && !kept_ours {
            groups.push(desired);
            changed = true;
        }
        if groups.is_empty() && before > 0 {
            emptied.push(event.clone());
        }
    }
    for event in emptied {
        hooks.shift_remove(&event);
    }
    if enable {
        for event in events {
            if !hooks.contains_key(*event) {
                hooks.insert((*event).to_owned(), Value::Array(vec![our_group(event)]));
                changed = true;
            }
        }
    }
    if hooks.is_empty() && changed {
        root.shift_remove("hooks");
    }
    changed
}

/// Les groupes de Nyris de chaque événement de `events` sont posés.
pub(crate) fn hooks_posed(settings: &Value, events: &[&str]) -> bool {
    events.iter().all(|event| {
        settings["hooks"][*event]
            .as_array()
            .is_some_and(|groups| groups.contains(&our_group(event)))
    })
}

/// Mot cité pour `sh`, toujours entre apostrophes (une apostrophe devient `'\''`).
fn sq(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

/// Mot cité par `sq` au début de `s` : le mot et la suite.
fn unsq(s: &str) -> Option<(String, &str)> {
    let mut rest = s.strip_prefix('\'')?;
    let mut word = String::new();
    loop {
        let end = rest.find('\'')?;
        word.push_str(&rest[..end]);
        rest = &rest[end + 1..];
        match rest.strip_prefix(r"\''") {
            Some(next) => {
                word.push('\'');
                rest = next;
            }
            None => return Some((word, rest)),
        }
    }
}

/// Partie fixe de la commande enchaînée, entre le script et l'original.
const CHAIN_MIDDLE: &str = r#"; if [ -n "$NYRIS_HOOK" ] && [ -x "$f" ]; then exec "$f" "#;

/// Commande du `statusLine` enchaîné (gabarit de la spec) : sans `NYRIS_HOOK` ou sans script, l'original
/// tel quel (rien pour une place vide). `fi` est sur sa propre ligne : un original qui finit par un
/// commentaire, `;` ou `&` ne casse pas la commande.
fn chained(script: &str, original: &str) -> String {
    let fallback = if original.trim().is_empty() {
        ":"
    } else {
        original
    };
    format!(
        "f={}{CHAIN_MIDDLE}{}; else {fallback}\nfi",
        sq(script),
        sq(original)
    )
}

/// Script et original d'une commande enchaînée par Nyris (inverse exact de `chained`) ; `None` : la
/// commande ne suit plus le gabarit au caractère près, elle a été changée (Nyris n'y touche plus).
pub(crate) fn parse_chained(command: &str) -> Option<(String, String)> {
    let (script, rest) = unsq(command.strip_prefix("f=")?)?;
    let (original, _) = unsq(rest.strip_prefix(CHAIN_MIDDLE)?)?;
    (chained(&script, &original) == command).then_some((script, original))
}

/// Place du `statusLine` dans `settings`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Slot {
    /// Absente, ou commande vide.
    Empty,
    /// Commande enchaînée par Nyris (script, original).
    Chained(String, String),
    /// Commande d'un autre (utilisateur, Orca).
    Plain(String),
    /// D'un autre type que `command`, ou d'une autre forme : jamais touchée.
    Foreign,
}

pub(crate) fn statusline_slot(settings: &Value) -> Slot {
    let line = &settings["statusLine"];
    if line.is_null() {
        return Slot::Empty;
    }
    let Some(obj) = line.as_object() else {
        return Slot::Foreign;
    };
    if obj.get("type").is_some_and(|t| t != "command") {
        return Slot::Foreign;
    }
    match obj.get("command") {
        None => Slot::Empty,
        Some(Value::String(c)) if c.trim().is_empty() => Slot::Empty,
        Some(Value::String(c)) => match parse_chained(c) {
            Some((script, original)) => Slot::Chained(script, original),
            None => Slot::Plain(c.clone()),
        },
        Some(_) => Slot::Foreign,
    }
}

/// Enchaîne (`enable`) le `statusLine` de `settings` derrière `script`, ou remet l'original lu dans la
/// commande. Une commande d'un autre, au retrait, n'est jamais touchée (changée par l'utilisateur) ; un
/// `statusLine` d'un autre type non plus. Place vide enchaînée puis retirée : la clé est retirée. Rend
/// `true` si `settings` a changé.
pub(crate) fn chain_statusline(settings: &mut Value, script: &Path, enable: bool) -> bool {
    let script = script.to_string_lossy();
    let slot = statusline_slot(settings);
    let Some(root) = settings.as_object_mut() else {
        return false;
    };
    // Seule `command` change dans un objet existant (jamais de `type` ajouté) ; un objet créé par Nyris
    // porte `type`.
    let set_command = |root: &mut serde_json::Map<String, Value>, command: String| match root
        .get_mut("statusLine")
        .and_then(Value::as_object_mut)
    {
        Some(line) => {
            line.insert("command".into(), command.into());
        }
        None => {
            root.insert(
                "statusLine".into(),
                json!({ "type": "command", "command": command }),
            );
        }
    };
    match (enable, slot) {
        (_, Slot::Foreign) | (false, Slot::Empty | Slot::Plain(_)) => false,
        (true, Slot::Plain(original)) if !chainable(&original) => false,
        (true, Slot::Empty) => {
            set_command(root, chained(&script, ""));
            true
        }
        (true, Slot::Plain(original)) => {
            set_command(root, chained(&script, &original));
            true
        }
        (true, Slot::Chained(at, original)) => {
            // Script déplacé (autre `NYRIS_HOME`) : même original, nouveau chemin.
            if at == script {
                return false;
            }
            set_command(root, chained(&script, &original));
            true
        }
        (false, Slot::Chained(_, original)) if original.trim().is_empty() => {
            // Objet créé par Nyris (exactement `type` et `command`) : retiré ; sinon `command` seule.
            let created = root["statusLine"]
                .as_object()
                .is_some_and(|line| line.len() == 2 && line.contains_key("type"));
            if created {
                root.shift_remove("statusLine");
            } else if let Some(line) = root["statusLine"].as_object_mut() {
                line.shift_remove("command");
            }
            true
        }
        (false, Slot::Chained(_, original)) => {
            set_command(root, original);
            true
        }
    }
}

/// Un original qui finit par `\` joindrait la ligne de `fi` (continuation) : jamais enchaîné.
pub(crate) fn chainable(original: &str) -> bool {
    !original.ends_with('\\')
}

/// `settings.json` de Claude sous son dossier.
pub(crate) fn settings_path(claude_dir: &Path) -> PathBuf {
    claude_dir.join("settings.json")
}

/// Écrit le script du `statusLine` (0700) sous `$NYRIS_HOME/agents` : fichier voisin puis `rename`, un
/// Claude qui le lit au même instant voit l'ancien ou le nouveau. Rien sous Windows (J14). Rend son chemin.
pub(crate) fn write_script(data_dir: &Path) -> io::Result<PathBuf> {
    let dir = data_dir.join("agents");
    let path = dir.join(STATUSLINE_FILE);
    if cfg!(windows) {
        return Ok(path);
    }
    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join(format!(".{STATUSLINE_FILE}.tmp"));
    std::fs::write(&tmp, STATUSLINE_SCRIPT)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o700))?;
    }
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script() -> PathBuf {
        PathBuf::from("/data/Nyris Home/agents/nyris-claude-statusline.sh")
    }

    #[cfg(unix)]
    #[test]
    fn version_from_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let versions = dir.path().join("share/claude/versions");
        std::fs::create_dir_all(&versions).unwrap();
        std::fs::write(versions.join("2.1.300"), "").unwrap();
        let bin = dir.path().join("claude");
        std::os::unix::fs::symlink(versions.join("2.1.300"), &bin).unwrap();
        assert_eq!(claude_version(&bin, Some("1.0.0")), Some((2, 1, 300)));
        // Forme `paquet@x.y.z` sous `versions`.
        let pkg = dir.path().join("pkg/versions/claude-code@2.0.50/bin");
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::write(pkg.join("claude"), "").unwrap();
        let bin2 = dir.path().join("claude2");
        std::os::unix::fs::symlink(pkg.join("claude"), &bin2).unwrap();
        assert_eq!(claude_version(&bin2, None), Some((2, 0, 50)));
        // Jamais la version d'un Node (nodenv, nvm) : celle du `statusLine`, sinon aucune.
        for node in [
            ".nodenv/versions/20.11.0/bin",
            ".nvm/versions/node/v20.11.0/bin",
        ] {
            let d = dir.path().join(node);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("claude"), "").unwrap();
            assert_eq!(claude_version(&d.join("claude"), None), None, "{node}");
            assert_eq!(
                claude_version(&d.join("claude"), Some("2.1.7")),
                Some((2, 1, 7))
            );
        }
        // Sans version dans le chemin : celle du `statusLine`.
        let plain = dir.path().join("plain");
        std::fs::write(&plain, "").unwrap();
        assert_eq!(claude_version(&plain, Some("2.1.5")), Some((2, 1, 5)));
        assert_eq!(claude_version(&plain, Some("abc")), None);
        assert_eq!(claude_version(&plain, None), None);
    }

    #[test]
    fn events_gated_by_version() {
        let old = events_for(Some((2, 1, 200)));
        assert!(!old.contains(&"SessionEnd"));
        assert!(old.contains(&"PostToolBatch"));
        let new = events_for(Some((2, 1, 261)));
        assert!(new.contains(&"SessionEnd"));
        assert_eq!(new.len(), EVENTS.len());
        assert!(!new.contains(&"Interrupt"));
        let unknown = events_for(None);
        assert_eq!(
            unknown,
            [
                "SessionStart",
                "UserPromptSubmit",
                "Stop",
                "SubagentStop",
                "PreToolUse",
                "PostToolUse",
                "Notification"
            ]
        );
        // Version inconnue : ce que Nyris a déjà posé reste voulu.
        let mut s = json!({});
        apply_hooks(&mut s, &events_for(Some((2, 1, 300))), true);
        let wanted = wanted_events(&s, None);
        assert_eq!(wanted.len(), EVENTS.len());
        assert!(!apply_hooks(&mut s, &wanted, true), "rien de retiré");
        // Version connue plus ancienne : les événements qu'elle ignore sont retirés.
        assert!(apply_hooks(&mut s, &events_for(Some((2, 1, 200))), true));
        assert!(s["hooks"].get("SessionEnd").is_none());
    }

    #[test]
    fn apply_hooks_idempotent() {
        let events = events_for(Some((2, 1, 300)));
        let mut s = json!({ "model": "opus" });
        assert!(apply_hooks(&mut s, &events, true));
        let once = s.clone();
        assert!(!apply_hooks(&mut s, &events, true));
        assert_eq!(s, once);
        assert!(hooks_posed(&s, &events));
        assert!(apply_hooks(&mut s, &events, false));
        assert_eq!(s, json!({ "model": "opus" }));
        assert!(!apply_hooks(&mut s, &events, false));
    }

    #[test]
    fn async_only_on_three_events() {
        let events = events_for(Some((2, 1, 300)));
        let mut s = json!({});
        apply_hooks(&mut s, &events, true);
        for event in &events {
            let hook = &s["hooks"][*event][0]["hooks"][0];
            assert_eq!(hook["command"], hook_command("claude"));
            assert_eq!(hook["timeout"], 5);
            assert!(s["hooks"][*event][0].get("matcher").is_none());
            let async_ = hook.get("async") == Some(&Value::Bool(true));
            assert_eq!(async_, ASYNC_EVENTS.contains(event), "{event}");
        }
    }

    #[test]
    fn orca_entry_untouched() {
        let orca = json!({ "hooks": [{
            "type": "command",
            "command": "/bin/sh \"$HOME/.orca/agent-hooks/x.sh\"",
            "timeout": 10,
        }]});
        let user =
            json!({ "matcher": "Bash", "hooks": [{ "type": "command", "command": "echo hi" }] });
        let original = json!({
            "env": { "A": "1" },
            "hooks": { "Stop": [orca.clone()], "PreToolUse": [user.clone()] },
        });
        let events = events_for(Some((2, 1, 300)));
        let mut s = original.clone();
        assert!(apply_hooks(&mut s, &events, true));
        assert_eq!(s["hooks"]["Stop"][0], orca);
        assert_eq!(s["hooks"]["Stop"][1], our_group("Stop"));
        assert_eq!(s["hooks"]["PreToolUse"][0], user);
        assert!(apply_hooks(&mut s, &events, false));
        assert_eq!(s, original);
        // Ordre des clés gardé.
        let keys: Vec<&String> = s["hooks"].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["Stop", "PreToolUse"]);
    }

    #[test]
    fn chain_roundtrip() {
        for original in [
            "bunx ccstatus --x 'a b'",
            "ccstatus",
            "echo x # note",
            "a & ",
        ] {
            let mut s =
                json!({ "statusLine": { "type": "command", "command": original, "padding": 0 } });
            assert!(chain_statusline(&mut s, &script(), true));
            let command = s["statusLine"]["command"].as_str().unwrap().to_owned();
            assert!(command.starts_with("f='/data/Nyris Home/agents/nyris-claude-statusline.sh'; if [ -n \"$NYRIS_HOOK\" ] && [ -x \"$f\" ]; then exec \"$f\" '"));
            assert_eq!(
                parse_chained(&command).map(|p| p.1).as_deref(),
                Some(original)
            );
            assert_eq!(s["statusLine"]["padding"], 0);
            assert!(!chain_statusline(&mut s, &script(), true), "idempotent");
            assert!(chain_statusline(&mut s, &script(), false));
            assert_eq!(
                s,
                json!({ "statusLine": { "type": "command", "command": original, "padding": 0 } })
            );
        }
        // Place vide : la branche `else` n'affiche rien ; au retrait, la clé part.
        let mut s = json!({ "a": 1 });
        assert!(chain_statusline(&mut s, &script(), true));
        let command = s["statusLine"]["command"].as_str().unwrap();
        assert!(command.ends_with("; else :\nfi"), "{command}");
        assert_eq!(parse_chained(command).map(|p| p.1).as_deref(), Some(""));
        assert!(chain_statusline(&mut s, &script(), false));
        assert_eq!(s, json!({ "a": 1 }));
    }

    #[test]
    fn user_changed_statusline_left_alone() {
        let mut s = json!({ "statusLine": { "type": "command", "command": "ccstatus" } });
        chain_statusline(&mut s, &script(), true);
        let command = s["statusLine"]["command"].as_str().unwrap().to_owned();
        let changed = command.replace("else ccstatus", "else ccstatus --v2");
        assert_eq!(parse_chained(&changed), None);
        assert_eq!(parse_chained(&format!("{command} ")), None);
        s["statusLine"]["command"] = changed.clone().into();
        let before = s.clone();
        assert!(!chain_statusline(&mut s, &script(), false));
        assert_eq!(s, before);
        assert_eq!(statusline_slot(&s), Slot::Plain(changed));
        // Un autre type n'est jamais touché.
        let mut other = json!({ "statusLine": { "type": "static", "text": "x" } });
        assert!(!chain_statusline(&mut other, &script(), true));
        assert_eq!(statusline_slot(&other), Slot::Foreign);
    }

    /// Au retrait, seul ce que Nyris a posé part : objet sans `type`, avec `padding`, sans `command`.
    #[test]
    fn statusline_removal_exact() {
        for original in [
            json!({ "statusLine": { "command": "ccstatus", "padding": 0 } }),
            json!({ "statusLine": { "padding": 2 } }),
            json!({ "statusLine": { "type": "command", "padding": 1 } }),
            json!({ "x": 1 }),
        ] {
            let mut s = original.clone();
            assert!(chain_statusline(&mut s, &script(), true), "{original}");
            assert!(matches!(statusline_slot(&s), Slot::Chained(..)));
            if original["statusLine"].is_object() {
                assert_eq!(
                    s["statusLine"].get("type"),
                    original["statusLine"].get("type"),
                    "jamais de `type` ajouté"
                );
            }
            assert!(chain_statusline(&mut s, &script(), false));
            assert_eq!(s, original);
        }
    }

    /// Un original qui finit par `\` n'est pas enchaîné.
    #[test]
    fn trailing_backslash_not_chained() {
        let mut s = json!({ "statusLine": { "type": "command", "command": "echo a \\" } });
        let before = s.clone();
        assert!(!chain_statusline(&mut s, &script(), true));
        assert_eq!(s, before);
    }

    /// Script déplacé (autre `NYRIS_HOME`) : même original, nouveau chemin.
    #[test]
    fn moved_script_rechained() {
        let mut s = json!({ "statusLine": { "type": "command", "command": "ccstatus" } });
        chain_statusline(&mut s, &script(), true);
        assert!(chain_statusline(&mut s, Path::new("/autre/x.sh"), true));
        assert_eq!(
            statusline_slot(&s),
            Slot::Chained("/autre/x.sh".into(), "ccstatus".into())
        );
    }

    /// Le script lancé par `sh` : sortie et code de l'original, copie de l'entrée passée à `NYRIS_HOOK`.
    #[cfg(unix)]
    #[test]
    fn script_runs_original() {
        use std::io::Write as _;
        use std::process::{Command, Stdio};
        let dir = tempfile::tempdir().unwrap();
        let path = write_script(dir.path()).unwrap();
        let mode = std::os::unix::fs::PermissionsExt::mode(
            &std::fs::metadata(&path).unwrap().permissions(),
        );
        assert_eq!(mode & 0o777, 0o700);
        let mut child = Command::new(&path)
            .arg("cat; echo; exit 3")
            .env_remove("NYRIS_HOOK")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(b"{\"a\":1}").unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(3));
        assert_eq!(out.stdout, b"{\"a\":1}\n");
    }
}
