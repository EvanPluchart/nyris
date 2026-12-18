//! `settings.json` : réglages de l'utilisateur. Un fichier illisible n'est jamais écrasé et les
//! clés inconnues (écrites par une autre version) survivent à la sauvegarde.

use std::io::{self, Write};
use std::path::Path;

use nyris_ui::ThemeChoice;
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings {
    pub theme: ThemeChoice,
    /// Clés non reconnues, réécrites telles quelles.
    rest: Map<String, Value>,
}

#[derive(Debug, PartialEq)]
pub enum Loaded {
    Missing,
    Ok(Settings),
    /// Fichier présent mais inutilisable : l'appelant garde les défauts et n'écrit pas.
    Invalid(String),
}

pub fn load(path: &Path) -> Loaded {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Loaded::Missing,
        Err(e) => return Loaded::Invalid(e.to_string()),
    };
    // Certains éditeurs écrivent un BOM UTF-8, que `serde_json` refuse.
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let Ok(Value::Object(mut rest)) = serde_json::from_str(text) else {
        return Loaded::Invalid("JSON invalide ou racine qui n'est pas un objet".into());
    };
    // `shift_remove` : `remove` (= `swap_remove`) déplacerait la dernière clé à la place de `theme`.
    let theme = match rest.shift_remove("theme") {
        None => ThemeChoice::default(),
        Some(value) => match serde_json::from_value(value) {
            Ok(theme) => theme,
            Err(e) => return Loaded::Invalid(format!("theme : {e}")),
        },
    };
    Loaded::Ok(Settings { theme, rest })
}

/// Écrit dans un fichier temporaire du même dossier, puis `rename` : le fichier existant n'est
/// jamais vu à moitié écrit.
pub fn save(settings: &Settings, path: &Path) -> io::Result<()> {
    let mut object = settings.rest.clone();
    object.insert("theme".into(), serde_json::to_value(settings.theme)?);
    write_atomic(path, serde_json::to_string_pretty(&object)?.as_bytes())
}

/// Écriture atomique de `bytes` dans `path` (dossier créé au besoin) : fichier temporaire voisin,
/// `sync`, puis `rename` ; le temporaire est supprimé si l'écriture échoue. Un lien symbolique est
/// gardé (on écrit à côté de sa cible, qu'on remplace) et les droits du fichier existant passent
/// au nouveau.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let path = match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_symlink() => std::fs::canonicalize(path)?,
        _ => path.to_path_buf(),
    };
    let permissions = std::fs::metadata(&path).map(|m| m.permissions()).ok();
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let written = write_synced(&tmp, bytes)
        .and_then(|()| match permissions {
            Some(permissions) => std::fs::set_permissions(&tmp, permissions),
            None => Ok(()),
        })
        .and_then(|()| std::fs::rename(&tmp, &path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, content: &str) -> std::path::PathBuf {
        let path = dir.join("settings.json");
        std::fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn missing_file() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(&dir.path().join("settings.json")), Loaded::Missing);
    }

    #[test]
    fn reads_theme() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), r#"{"theme":"dark"}"#);
        let Loaded::Ok(settings) = load(&path) else {
            panic!("réglages attendus");
        };
        assert_eq!(settings.theme, ThemeChoice::Dark);
    }

    #[test]
    fn invalid_json_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), r#"{"theme":"#);
        assert!(matches!(load(&path), Loaded::Invalid(_)));
    }

    #[test]
    fn non_object_is_invalid() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "[1, 2]");
        assert!(matches!(load(&path), Loaded::Invalid(_)));
    }

    #[test]
    fn unknown_theme_value_is_invalid() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), r#"{"theme":"blue"}"#);
        assert!(matches!(load(&path), Loaded::Invalid(_)));
    }

    #[test]
    fn unknown_keys_survive_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), r#"{"theme":"light","editor":{"x":1}}"#);
        let Loaded::Ok(mut settings) = load(&path) else {
            panic!("réglages attendus");
        };
        settings.theme = ThemeChoice::Dark;
        save(&settings, &path).unwrap();

        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved["editor"]["x"], 1);
        assert_eq!(saved["theme"], "dark");
    }

    #[test]
    fn save_creates_file_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("settings.json");
        save(&Settings::default(), &path).unwrap();

        let names: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["settings.json"]);
        assert!(matches!(load(&path), Loaded::Ok(s) if s == Settings::default()));
    }

    /// Certains éditeurs écrivent un BOM UTF-8, que `serde_json` refuse : le fichier reste lisible.
    #[test]
    fn utf8_bom_is_stripped() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "\u{feff}{\"theme\":\"dark\"}");
        let Loaded::Ok(settings) = load(&path) else {
            panic!("réglages attendus");
        };
        assert_eq!(settings.theme, ThemeChoice::Dark);
    }

    /// Retirer `theme` à la lecture ne doit pas déplacer les autres clés (`swap_remove` mettrait
    /// la dernière à sa place) : l'ordre de l'utilisateur survit à un changement de thème.
    #[test]
    fn key_order_survives_theme_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), r#"{"theme":"light","a":1,"b":2,"c":3,"d":4}"#);
        let Loaded::Ok(mut settings) = load(&path) else {
            panic!("réglages attendus");
        };
        settings.theme = ThemeChoice::Dark;
        save(&settings, &path).unwrap();

        let saved: Map<String, Value> =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let others: Vec<_> = saved.keys().filter(|k| *k != "theme").collect();
        assert_eq!(others, ["a", "b", "c", "d"]);
        assert_eq!(saved["theme"], "dark");
    }

    /// Un lien symbolique est gardé : l'écriture met sa cible à jour au lieu de le remplacer.
    #[cfg(unix)]
    #[test]
    fn write_atomic_keeps_a_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("dotfiles");
        std::fs::create_dir(&real).unwrap();
        let target = real.join("keybindings.json");
        std::fs::write(&target, "[]").unwrap();
        let link = dir.path().join("keybindings.json");
        std::os::unix::fs::symlink("dotfiles/keybindings.json", &link).unwrap();

        write_atomic(&link, b"[1]").unwrap();

        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "[1]");
        // Pas de temporaire oublié, ni à côté du lien ni à côté de la cible.
        for folder in [dir.path(), real.as_path()] {
            let names: Vec<_> = std::fs::read_dir(folder)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            assert!(names.iter().all(|n| !n.ends_with(".tmp")), "{names:?}");
        }
    }

    /// Les droits du fichier existant (ici 0600) passent au nouveau.
    #[cfg(unix)]
    #[test]
    fn write_atomic_keeps_permissions() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "{}");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();

        write_atomic(&path, b"{\"theme\":\"dark\"}").unwrap();

        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
