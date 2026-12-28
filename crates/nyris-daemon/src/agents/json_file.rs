//! Écriture sûre des fichiers de réglages d'agents (J6b, spec §5.5) : `settings.json` de Claude et
//! `hooks.json` de Codex.
//!
//! Lien symbolique résolu (écriture à côté de la cible), mode recopié, `<cible>.nyris-bak` en 0600 à la
//! première écriture, fichier voisin puis `rename`, octets relus et comparés juste avant ; un fichier
//! illisible n'est jamais réécrit. `serde_json` avec `preserve_order` : ordre des clés gardé.
//!
//! Attention : avec `preserve_order`, `Map::remove` est un `swap_remove` (la dernière clé prend la place de
//! la clé retirée). Pour retirer une clé, les appelants utilisent `shift_remove`, qui garde l'ordre.
//!
//! Groupes de hooks de Nyris, communs à Claude et à Codex : même forme, même commande figée, ajoutés en fin
//! de tableau, retirés en place ; un groupe sans la marque n'est jamais touché.
//!
//! Règle reprise d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`) :
//! `src/main/claude/hooks/hook-settings.ts` (groupe ajouté en fin de tableau, tableau vide retiré).

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use nyris_protocol::v1;

use crate::projects;

/// Marque de Nyris : fin de la commande de chacun de ses hooks.
pub(crate) const MARK: &str = "# nyris-agent-hook";

/// Commande figée d'un hook de Nyris (`agent` : `claude` ou `codex`). Codex hache ce texte : il ne change plus.
pub(crate) fn hook_command(agent: &str) -> String {
    format!(r#"[ -z "$NYRIS_HOOK" ] || "$NYRIS_HOOK" hook {agent} >/dev/null 2>&1 || : {MARK}"#)
}

/// Commande posée par Nyris (finit par la marque).
pub(crate) fn is_ours(command: &str) -> bool {
    command.trim_end().ends_with(MARK)
}

/// Événements dont le hook est `async` (spec) : l'agent ne l'attend pas.
pub(crate) const ASYNC_EVENTS: [&str; 3] = ["UserPromptSubmit", "PreToolUse", "PostToolUse"];

/// Délai des hooks, en secondes (figé : Codex le hache).
const HOOK_TIMEOUT_S: u64 = 5;

/// Groupe de Nyris pour `event` (`agent` : `claude` ou `codex`) : un seul hook, sans matcher ni
/// `statusMessage`, `async` sur `ASYNC_EVENTS` seulement.
pub(crate) fn our_group(agent: &str, event: &str) -> serde_json::Value {
    let mut hook = serde_json::json!({
        "type": "command",
        "command": hook_command(agent),
        "timeout": HOOK_TIMEOUT_S,
    });
    if ASYNC_EVENTS.contains(&event) {
        hook["async"] = serde_json::Value::Bool(true);
    }
    serde_json::json!({ "hooks": [hook] })
}

/// Groupe dont chaque commande porte la marque de Nyris (jamais un groupe mêlé ni vide).
pub(crate) fn is_our_group(group: &serde_json::Value) -> bool {
    group["hooks"].as_array().is_some_and(|hooks| {
        !hooks.is_empty()
            && hooks
                .iter()
                .all(|h| h["command"].as_str().is_some_and(is_ours))
    })
}

/// Pose (`enable`) les groupes de Nyris de `agent` pour `events` en fin de tableau, ou les retire ; retire
/// aussi les groupes de Nyris des autres événements. Un groupe de Nyris identique déjà posé reste à sa
/// place. Un tableau vidé par le retrait est retiré, l'objet `hooks` aussi. Rend `true` si `settings` a
/// changé. Racine ou `hooks` d'une autre forme qu'un objet : rien.
pub(crate) fn apply_groups(
    settings: &mut serde_json::Value,
    agent: &str,
    events: &[&str],
    enable: bool,
) -> bool {
    use serde_json::Value;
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
        let desired = our_group(agent, event);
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
                hooks.insert(
                    (*event).to_owned(),
                    Value::Array(vec![our_group(agent, event)]),
                );
                changed = true;
            }
        }
    }
    if hooks.is_empty() && changed {
        root.shift_remove("hooks");
    }
    changed
}

/// Les groupes de Nyris de `agent` sont posés pour chaque événement de `events`.
pub(crate) fn groups_posed(settings: &serde_json::Value, agent: &str, events: &[&str]) -> bool {
    events.iter().all(|event| {
        settings["hooks"][*event]
            .as_array()
            .is_some_and(|groups| groups.contains(&our_group(agent, event)))
    })
}

/// Fichier de réglages lu.
#[derive(Debug)]
pub(crate) enum Read {
    /// Absent : l'écriture le crée (dossier parent compris), en 0600.
    Missing,
    /// Illisible (droits, JSON invalide, lien cassé) : jamais réécrit.
    Unreadable(String /* raison */),
    /// JSON lu. Un fichier vide ou fait d'espaces vaut `{}`.
    Json {
        value: serde_json::Value,
        /// Octets lus, comparés juste avant le `rename`.
        bytes: Vec<u8>,
        /// Fichier réel (lien résolu).
        target: PathBuf,
        /// Mode du fichier (`None` sous Windows).
        mode: Option<u32>,
    },
}

/// Lit `path` (lien symbolique résolu).
pub(crate) fn read(path: &Path) -> Read {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Read::Missing,
        Err(e) => return Read::Unreadable(e.to_string()),
        Ok(_) => {}
    }
    let target = match dunce::canonicalize(path) {
        Ok(t) => t,
        Err(e) => return Read::Unreadable(format!("lien symbolique non résolu : {e}")),
    };
    let meta = match fs::metadata(&target) {
        Ok(m) if m.is_file() => m,
        Ok(_) => return Read::Unreadable("pas un fichier ordinaire".into()),
        Err(e) => return Read::Unreadable(e.to_string()),
    };
    let bytes = match fs::read(&target) {
        Ok(b) => b,
        Err(e) => return Read::Unreadable(e.to_string()),
    };
    let value = if bytes.iter().all(u8::is_ascii_whitespace) {
        serde_json::Value::Object(Default::default())
    } else {
        match serde_json::from_slice(&bytes) {
            Ok(v) => v,
            Err(e) => return Read::Unreadable(format!("JSON invalide : {e}")),
        }
    };
    Read::Json {
        value,
        bytes,
        target,
        mode: mode_of(&meta),
    }
}

#[cfg(unix)]
fn mode_of(meta: &fs::Metadata) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    Some(meta.permissions().mode() & 0o7777)
}

#[cfg(not(unix))]
fn mode_of(_meta: &fs::Metadata) -> Option<u32> {
    None
}

/// Pose `mode` sur `path` (le `umask` ne s'applique pas).
#[cfg(unix)]
fn set_mode(path: &Path, mode: Option<u32>) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    match mode {
        Some(m) => fs::set_permissions(path, fs::Permissions::from_mode(m)),
        None => Ok(()),
    }
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: Option<u32>) -> io::Result<()> {
    Ok(())
}

/// Crée `path` (jamais un fichier existant, jamais à travers un lien) et y écrit `bytes`, au mode `mode`.
fn create_with(path: &Path, bytes: &[u8], mode: Option<u32>) -> io::Result<()> {
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    set_mode(path, mode)
}

/// Crée le dossier parent d'un fichier absent (0700 sous unix).
fn create_parent(dir: &Path) -> io::Result<()> {
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(dir)
}

/// Sérialise les `update` du démon : le fichier voisin a un nom fixe.
static UPDATE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Les octets de la cible sont-ils encore ceux lus ? (`None` : fichier absent à la lecture.)
fn unchanged(target: &Path, bytes: Option<&[u8]>) -> io::Result<bool> {
    match (fs::read(target), bytes) {
        (Ok(now), Some(was)) => Ok(now == was),
        (Err(e), None) if e.kind() == io::ErrorKind::NotFound => {
            // Un lien cassé posé entre-temps serait remplacé par le `rename` : refusé aussi.
            Ok(fs::symlink_metadata(target).is_err())
        }
        (Ok(_), None) => Ok(false),
        (Err(e), Some(_)) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        (Err(e), _) => Err(e),
    }
}

fn changed() -> io::Error {
    io::Error::new(
        io::ErrorKind::WouldBlock,
        "fichier modifié depuis sa lecture",
    )
}

/// Écrit `new` à la place de ce que `read` a lu de `path` : sauvegarde `<cible>.nyris-bak` (0600) à la
/// première écriture, fichier voisin `.<nom>.nyris-tmp` au mode d'origine (0600 si absent) puis `rename`.
/// Octets changés depuis la lecture → `WouldBlock`, rien d'écrit. `Unreadable` → refusé.
///
/// Le fichier voisin a un nom fixe : `write` seul suppose un appelant unique ; sinon passer par `update`, qui
/// prend le verrou du module.
pub(crate) fn write(read: &Read, path: &Path, new: &serde_json::Value) -> io::Result<()> {
    let (target, bytes, mode) = match read {
        Read::Unreadable(why) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("fichier illisible, jamais réécrit : {why}"),
            ));
        }
        Read::Missing => (path.to_path_buf(), None, Some(0o600)),
        Read::Json {
            bytes,
            target,
            mode,
            ..
        } => (target.clone(), Some(bytes.as_slice()), *mode),
    };
    let name = target
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "chemin sans nom de fichier"))?
        .to_string_lossy()
        .into_owned();
    let dir = target.parent().unwrap_or(Path::new("."));
    // Premier contrôle avant toute trace (sauvegarde, dossier, fichier voisin).
    if !unchanged(&target, bytes)? {
        return Err(changed());
    }
    if bytes.is_none() {
        create_parent(dir)?;
    }
    if let Some(bytes) = bytes {
        let bak = dir.join(format!("{name}.nyris-bak"));
        match create_with(&bak, bytes, Some(0o600)) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            r => r?,
        }
    }
    let mut text = serde_json::to_vec_pretty(new).map_err(io::Error::other)?;
    text.push(b'\n');
    let tmp = dir.join(format!(".{name}.nyris-tmp"));
    // Reste d'une écriture interrompue : retiré (jamais suivi s'il est un lien).
    match fs::remove_file(&tmp) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let done = create_with(&tmp, &text, mode).and_then(|()| {
        // Juste avant le `rename` : les octets n'ont pas bougé.
        if !unchanged(&target, bytes)? {
            return Err(changed());
        }
        fs::rename(&tmp, &target)
    });
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}

/// Lit `path`, applique `edit` (sur `{}` si le fichier est absent), écrit si `edit` rend `true` et que la
/// valeur a changé. Rend `true` si le fichier a été écrit. Octets changés pendant l'écriture : une seule
/// nouvelle tentative.
pub(crate) fn update(
    path: &Path,
    mut edit: impl FnMut(&mut serde_json::Value) -> bool,
) -> Result<bool, v1::Error> {
    let _guard = UPDATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut retried = false;
    loop {
        let r = read(path);
        let start = match &r {
            Read::Unreadable(why) => {
                return Err(projects::err(
                    "integration_unreadable",
                    format!(
                        "réglages illisibles, non modifiés : {} ({why})",
                        path.display()
                    ),
                ));
            }
            Read::Missing => serde_json::Value::Object(Default::default()),
            Read::Json { value, .. } => value.clone(),
        };
        let mut value = start.clone();
        // Rien de changé (fichier absent compris) : rien d'écrit, rien de créé.
        if !edit(&mut value) || value == start {
            return Ok(false);
        }
        match write(&r, path, &value) {
            Ok(()) => return Ok(true),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock && !retried => retried = true,
            Err(e) => {
                return Err(projects::err(
                    "io",
                    format!("écriture de {} impossible : {e}", path.display()),
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn add_key(v: &mut serde_json::Value) -> bool {
        v.as_object_mut()
            .unwrap()
            .insert("nyris".into(), json!(true));
        true
    }

    #[test]
    fn hook_command_frozen() {
        assert_eq!(
            hook_command("claude"),
            r#"[ -z "$NYRIS_HOOK" ] || "$NYRIS_HOOK" hook claude >/dev/null 2>&1 || : # nyris-agent-hook"#
        );
        assert_eq!(
            hook_command("codex"),
            r#"[ -z "$NYRIS_HOOK" ] || "$NYRIS_HOOK" hook codex >/dev/null 2>&1 || : # nyris-agent-hook"#
        );
        assert!(is_ours(&hook_command("claude")));
        assert!(!is_ours("echo hi"));
    }

    #[cfg(unix)]
    #[test]
    fn symlink_kept() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("dot")).unwrap();
        let real = dir.path().join("dot/settings.json");
        fs::write(&real, b"{\"a\":1}\n").unwrap();
        let link = dir.path().join("settings.json");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        assert!(update(&link, add_key).unwrap());
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        let v: serde_json::Value = serde_json::from_slice(&fs::read(&real).unwrap()).unwrap();
        assert_eq!(v, json!({"a": 1, "nyris": true}));
        // Sauvegarde et fichier voisin à côté de la cible, pas du lien.
        assert!(dir.path().join("dot/settings.json.nyris-bak").exists());
        assert!(!dir.path().join("settings.json.nyris-bak").exists());
        assert!(!dir.path().join("dot/.settings.json.nyris-tmp").exists());
    }

    #[cfg(unix)]
    #[test]
    fn mode_kept() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hooks.json");
        fs::write(&path, b"{}").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(update(&path, add_key).unwrap());
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o7777;
        assert_eq!(mode, 0o644);

        // Fichier absent : créé en 0600.
        let fresh = dir.path().join("sub/settings.json");
        assert!(update(&fresh, add_key).unwrap());
        let mode = fs::metadata(&fresh).unwrap().permissions().mode() & 0o7777;
        assert_eq!(mode, 0o600);
        assert!(!dir.path().join("sub/settings.json.nyris-bak").exists());
    }

    #[cfg(unix)]
    #[test]
    fn backup_0600_once() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let first = b"{\"env\":{\"KEY\":\"x\"}}";
        fs::write(&path, first).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();

        assert!(update(&path, add_key).unwrap());
        assert!(
            update(&path, |v| {
                v["second"] = json!(2);
                true
            })
            .unwrap()
        );

        let bak = dir.path().join("settings.json.nyris-bak");
        assert_eq!(fs::read(&bak).unwrap(), first);
        let mode = fs::metadata(&bak).unwrap().permissions().mode() & 0o7777;
        assert_eq!(mode, 0o600);
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 2, "{names:?}");
    }

    #[test]
    fn changed_bytes_abort() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, b"{\"a\":1}").unwrap();
        let r = read(&path);
        assert!(matches!(r, Read::Json { .. }));
        // Un autre programme réécrit le fichier entre la lecture et l'écriture.
        fs::write(&path, b"{\"a\":2}").unwrap();

        let err = write(&r, &path, &json!({"a": 1, "nyris": true})).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
        assert_eq!(fs::read(&path).unwrap(), b"{\"a\":2}");
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(
            names.len(),
            1,
            "ni sauvegarde ni fichier voisin : {names:?}"
        );

        // Fichier absent à la lecture, créé entre-temps : pas écrasé non plus.
        let other = dir.path().join("hooks.json");
        let r = read(&other);
        assert!(matches!(r, Read::Missing));
        fs::write(&other, b"{}").unwrap();
        let err = write(&r, &other, &json!({"nyris": true})).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
        assert_eq!(fs::read(&other).unwrap(), b"{}");
    }

    #[test]
    fn unreadable_never_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, b"{").unwrap();
        assert!(matches!(read(&path), Read::Unreadable(_)));
        let err = update(&path, add_key).unwrap_err();
        assert_eq!(err.code, "integration_unreadable");
        assert!(
            err.message.contains(&path.display().to_string()),
            "{}",
            err.message
        );
        assert!(write(&read(&path), &path, &json!({})).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"{");
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1, "{names:?}");
    }

    #[test]
    fn key_order_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, b"{\"z\":1,\"a\":2}").unwrap();
        assert!(update(&path, add_key).unwrap());
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text, "{\n  \"z\": 1,\n  \"a\": 2,\n  \"nyris\": true\n}\n");
    }

    #[test]
    fn blank_is_empty_object() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hooks.json");
        fs::write(&path, b" \n").unwrap();
        assert!(update(&path, add_key).unwrap());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "{\n  \"nyris\": true\n}\n"
        );
        assert_eq!(
            fs::read(dir.path().join("hooks.json.nyris-bak")).unwrap(),
            b" \n"
        );
    }

    #[test]
    fn unchanged_not_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, b"{\"a\":1}").unwrap();
        assert!(!update(&path, |_| false).unwrap());
        assert!(!update(&path, |_| true).unwrap());
        assert_eq!(fs::read(&path).unwrap(), b"{\"a\":1}");
        assert!(!dir.path().join("settings.json.nyris-bak").exists());
    }

    #[test]
    fn missing_unchanged_creates_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("sub");
        let path = sub.join("settings.json");
        assert!(!update(&path, |_| true).unwrap());
        assert!(!update(&path, |_| false).unwrap());
        assert!(!sub.exists());
    }

    #[cfg(unix)]
    #[test]
    fn parent_created_0700() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("a/b");
        assert!(update(&sub.join("hooks.json"), add_key).unwrap());
        for d in [dir.path().join("a"), sub] {
            let mode = fs::metadata(&d).unwrap().permissions().mode() & 0o7777;
            assert_eq!(mode, 0o700, "{}", d.display());
        }
    }

    #[test]
    fn retried_once_then_succeeds() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, b"{\"a\":1}").unwrap();
        let mut calls = 0;
        let ok = update(&path, |v| {
            calls += 1;
            if calls == 1 {
                // Un autre programme écrit pendant la première tentative.
                fs::write(&path, b"{\"a\":2}").unwrap();
            }
            add_key(v)
        })
        .unwrap();
        assert!(ok);
        assert_eq!(calls, 2);
        let v: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(v, json!({"a": 2, "nyris": true}));
    }

    #[test]
    fn retried_once_then_fails() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, b"{}").unwrap();
        let mut calls = 0;
        let err = update(&path, |v| {
            calls += 1;
            fs::write(&path, format!("{{\"n\":{calls}}}")).unwrap();
            add_key(v)
        })
        .unwrap_err();
        assert_eq!(err.code, "io");
        assert_eq!(calls, 2);
        assert_eq!(fs::read(&path).unwrap(), b"{\"n\":2}");
    }

    #[cfg(unix)]
    #[test]
    fn broken_link_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("settings.json");
        std::os::unix::fs::symlink(dir.path().join("absent.json"), &link).unwrap();
        assert!(matches!(read(&link), Read::Unreadable(_)));
        assert_eq!(
            update(&link, add_key).unwrap_err().code,
            "integration_unreadable"
        );
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(!dir.path().join("absent.json").exists());
    }

    #[cfg(unix)]
    #[test]
    fn stale_tmp_link_removed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, b"{}").unwrap();
        let victim = dir.path().join("victim");
        fs::write(&victim, b"intact").unwrap();
        let tmp = dir.path().join(".settings.json.nyris-tmp");
        std::os::unix::fs::symlink(&victim, &tmp).unwrap();
        assert!(update(&path, add_key).unwrap());
        assert!(fs::symlink_metadata(&tmp).is_err());
        assert_eq!(fs::read(&victim).unwrap(), b"intact");
        assert!(
            !fs::symlink_metadata(&path)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }
}
