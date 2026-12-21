//! Configuration de Ghostty : lignes `clé = valeur`, `#` en tête de ligne pour un commentaire,
//! clés répétables (`palette`, `font-family`). Fichiers lus dans l'ordre de Ghostty, le suivant
//! l'emportant ; `config-file` lus après le fichier qui les nomme, `?chemin` facultatif, dans le
//! dossier du fichier de départ seulement ; `theme = <nom>` cherché dans les dossiers de thèmes
//! (couleurs seulement, celles de la configuration l'emportent).
//!
//! Format d'après la documentation publique de Ghostty (ghostty.org/docs/config). Repris d'Orca
//! (commit aa011193), sans code de Ghostty : emplacements (`src/main/ghostty/discovery.ts`), lecture
//! des lignes (`parser.ts`), clés reprises et leurs valeurs (`mapper.ts`, `numeric-config-values.ts`),
//! fusion des fichiers (`index.ts`), dossiers et clés des thèmes (`theme-resolution.ts`). Copyright
//! (c) 2026 Lovecast Inc., licence MIT (voir `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`).

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{
    BG, Builder, CURSOR, CURSOR_TEXT, Colors, Env, FG, Imported, MAX_THEME_BYTES, MISSING,
    SELECTION_BG, SELECTION_FG, font_size, kv, parse_color, parse_number, read_capped, short, xdg,
};
use crate::settings::TerminalSettings;

/// Nom du thème importé.
pub const NAME: &str = "Ghostty";

/// Clés booléennes qu'une ligne sans `=` met à vrai (Orca `GHOSTTY_BARE_TRUE_KEYS`).
const BARE_TRUE: [&str; 2] = ["cursor-style-blink", "focus-follows-mouse"];

/// Fichiers lus par Ghostty, dans l'ordre (le suivant l'emporte) : `config` puis `config.ghostty`
/// de `$XDG_CONFIG_HOME/ghostty` (`~/.config` par défaut), puis, sous macOS, de
/// `~/Library/Application Support/com.mitchellh.ghostty`.
pub fn config_paths(home: &Path, env: Env) -> Vec<PathBuf> {
    let mut dirs = vec![xdg(env, "XDG_CONFIG_HOME", home.join(".config")).join("ghostty")];
    if cfg!(target_os = "macos") {
        dirs.push(home.join("Library/Application Support/com.mitchellh.ghostty"));
    }
    dirs.iter()
        .flat_map(|d| [d.join("config"), d.join("config.ghostty")])
        .collect()
}

/// Dossiers de thèmes de Ghostty, par priorité : ceux de l'utilisateur, puis ceux livrés avec
/// Ghostty (`$GHOSTTY_RESOURCES_DIR/themes`, sinon l'app sous macOS, `$XDG_DATA_DIRS` sous Linux).
pub fn theme_dirs(home: &Path, env: Env) -> Vec<PathBuf> {
    let mut dirs = vec![
        xdg(env, "XDG_CONFIG_HOME", home.join(".config"))
            .join("ghostty")
            .join("themes"),
    ];
    let resources = env("GHOSTTY_RESOURCES_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    if let Some(resources) = resources {
        dirs.push(resources.join("themes"));
    } else if cfg!(target_os = "macos") {
        let bundled = "Ghostty.app/Contents/Resources/ghostty/themes";
        dirs.push(Path::new("/Applications").join(bundled));
        dirs.push(home.join("Applications").join(bundled));
    } else if cfg!(target_os = "linux") {
        let data = env("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        dirs.extend(
            std::env::split_paths(&data)
                .filter(|p| p.is_absolute())
                .chain([home.join(".local/share")])
                .map(|p| p.join("ghostty").join("themes")),
        );
    }
    dirs
}

/// Lit `files` (ceux de [`config_paths`] qui existent, ou un fichier choisi) et leurs
/// `config-file`. Erreur : aucun fichier lisible (la première raison).
pub fn load(
    files: &[PathBuf],
    theme_dirs: &[PathBuf],
    current: &TerminalSettings,
) -> Result<Imported, String> {
    let mut b = Builder::default();
    let mut entries = Vec::new();
    let mut roots: Vec<PathBuf> = Vec::new();
    let mut first_error = None;
    for file in files {
        let read = std::fs::canonicalize(file)
            .map_err(|e| format!("illisible ({e})"))
            .and_then(|path| Ok((b.read_once(&path)?, path)));
        match read {
            Ok((Some(text), path)) => {
                let root = path.parent().unwrap_or(&path).to_owned();
                read_file(&mut b, &path, &text, &root, &mut entries);
                roots.push(root);
            }
            Ok((None, _)) => {}
            Err(e) => {
                first_error.get_or_insert_with(|| format!("{} : {e}", file.display()));
            }
        }
    }
    if roots.is_empty() {
        return Err(first_error.unwrap_or_else(|| "aucun fichier de configuration".into()));
    }
    // Un fichier choisi hors des emplacements habituels : son dossier `themes/` voisin en dernier.
    let dirs: Vec<PathBuf> = theme_dirs
        .iter()
        .cloned()
        .chain(roots.iter().map(|r| r.join("themes")))
        .collect();
    map(&mut b, &entries, &dirs);
    Ok(b.finish(NAME, current))
}

/// Entrées de `text` ajoutées à `entries`, puis celles de ses `config-file` (lus après lui, comme
/// Ghostty) qui restent dans `root`.
fn read_file(
    b: &mut Builder,
    path: &Path,
    text: &str,
    root: &Path,
    entries: &mut Vec<(String, String)>,
) {
    let mut includes = Vec::new();
    for (key, value) in parse(text) {
        if key == "config-file" {
            includes.push(value);
        } else {
            entries.push((key, value));
        }
    }
    for value in includes {
        let (optional, rel) = match value.strip_prefix('?') {
            Some(rel) => (true, rel),
            None => (false, value.as_str()),
        };
        // Une valeur vide vide la liste chez Ghostty : rien à lire.
        if rel.is_empty() {
            continue;
        }
        match b.include(path, rel, root) {
            Ok(Some((target, text))) => read_file(b, &target, &text, root, entries),
            Ok(None) => {}
            Err(e) if optional && e == MISSING => {}
            Err(e) => b.ignore(format!("{} ({e})", kv("config-file", &value))),
        }
    }
}

/// Lignes `clé = valeur` ; guillemets autour de la valeur retirés. `#` ne commente qu'une ligne
/// entière (Ghostty garde un `#` en milieu de valeur).
fn parse(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let (key, value) = match line.split_once('=') {
                Some((key, value)) => (key.trim(), value.trim()),
                None if BARE_TRUE.contains(&line) => (line, "true"),
                None => (line, ""),
            };
            let quoted = value.len() >= 2
                && (value.starts_with('"') && value.ends_with('"')
                    || value.starts_with('\'') && value.ends_with('\''));
            let value = if quoted {
                &value[1..value.len() - 1]
            } else {
                value
            };
            (!key.is_empty()).then(|| (key.to_owned(), value.to_owned()))
        })
        .collect()
}

/// Entrées reprises dans `b`, dans l'ordre (la dernière valeur l'emporte). `font-family` répétée :
/// la première est la police, les suivantes des secours (une valeur vide vide la liste).
fn map(b: &mut Builder, entries: &[(String, String)], theme_dirs: &[PathBuf]) {
    let mut fonts: Vec<&str> = Vec::new();
    let mut theme = None;
    let mut explicit: Colors = [None; 22];
    for (key, value) in entries {
        let (key, value) = (key.as_str(), value.as_str());
        match key {
            "font-family" if value.is_empty() => fonts.clear(),
            "font-family" => fonts.push(value),
            "theme" => theme = Some(value).filter(|v| !v.is_empty()),
            _ => match color(&mut explicit, key, value).or_else(|| setting(b, key, value)) {
                Some(true) => {}
                Some(false) => b.ignore(kv(key, value)),
                None => b.ignore(short(key)),
            },
        }
    }
    if let Some(font) = fonts.first() {
        b.set("font_family", Value::from(*font));
        if fonts.len() > 1 {
            b.ignore("font-family (polices de secours non reprises)".into());
        }
    }
    let mut colors = [None; 22];
    if let Some(name) = theme {
        match theme_colors(name, theme_dirs) {
            Ok(found) => colors = found,
            Err(e) => b.ignore(format!("{} ({e})", kv("theme", name))),
        }
    }
    // Les couleurs écrites dans la configuration l'emportent sur celles du thème.
    for (slot, color) in colors.iter_mut().zip(explicit) {
        if color.is_some() {
            *slot = color;
        }
    }
    b.colors = colors;
}

/// Couleurs du thème `name` : premier fichier `name` trouvé dans `dirs`, ses clés de couleur
/// seulement. Un nom seul : ni chemin (`/`, `\`, `~`), ni paire `light:…,dark:…`.
fn theme_colors(name: &str, dirs: &[PathBuf]) -> Result<Colors, String> {
    if name.contains([',', ':', '=']) {
        return Err("paire clair/sombre non reprise".into());
    }
    if name.contains(['/', '\\']) || name.starts_with('~') || name == "." || name == ".." {
        return Err("chemin non suivi, nom de thème attendu".into());
    }
    let Some(path) = dirs.iter().map(|d| d.join(name)).find(|p| p.is_file()) else {
        return Err("thème introuvable".into());
    };
    let text = read_capped(&path, MAX_THEME_BYTES)?;
    let mut colors = [None; 22];
    for (key, value) in parse(&text) {
        color(&mut colors, &key, &value);
    }
    Ok(colors)
}

/// Clé de couleur : `Some(reprise)`, `None` si `key` n'en est pas une. `palette = N=#hex` pour les
/// 16 premières couleurs (au-delà, refusée).
fn color(colors: &mut Colors, key: &str, value: &str) -> Option<bool> {
    let slot = match key {
        "foreground" => FG,
        "background" => BG,
        "cursor-color" => CURSOR,
        "cursor-text" => CURSOR_TEXT,
        "selection-background" => SELECTION_BG,
        "selection-foreground" => SELECTION_FG,
        "palette" => {
            let entry = value.split_once('=').and_then(|(index, color)| {
                let index = index.trim().parse::<usize>().ok().filter(|i| *i < 16)?;
                Some((index, parse_color(color, true)?))
            });
            if let Some((index, rgb)) = entry {
                colors[index] = Some(rgb);
            }
            return Some(entry.is_some());
        }
        _ => return None,
    };
    let rgb = parse_color(value, true);
    if rgb.is_some() {
        colors[slot] = rgb;
    }
    Some(rgb.is_some())
}

/// Booléen de Ghostty (`true`/`t`/`1`, `false`/`f`/`0`).
fn boolean(value: &str) -> Option<bool> {
    match value {
        "true" | "t" | "T" | "1" => Some(true),
        "false" | "f" | "F" | "0" => Some(false),
        _ => None,
    }
}

/// Marge d'un axe : `n` ou `gauche,droite` (entiers 0 à 512), moyenne des deux.
fn padding(value: &str) -> Option<f64> {
    let parts: Vec<&str> = value.split(',').collect();
    if parts.len() > 2 {
        return None;
    }
    let mut sum = 0.0;
    for part in &parts {
        sum += f64::from(part.trim().parse::<u16>().ok().filter(|n| *n <= 512)?);
    }
    Some(sum / parts.len() as f64)
}

/// Réglage : `Some(repris)`, `None` si `key` n'est pas une clé reprise.
fn setting(b: &mut Builder, key: &str, value: &str) -> Option<bool> {
    let mut set = |nyris: &str, v: Option<Value>| v.map(|v| b.set(nyris, v)).is_some();
    let ok = match key {
        "font-size" => set(
            "font_size",
            parse_number(value).filter(|n| *n > 0.0).map(font_size),
        ),
        "cursor-style" => set(
            "cursor_style",
            ["block", "bar", "underline"]
                .contains(&value)
                .then(|| value.into()),
        ),
        "cursor-style-blink" => set("cursor_blink", boolean(value).map(Value::from)),
        "focus-follows-mouse" => set("focus_follows_mouse", boolean(value).map(Value::from)),
        // `left` / `right` (un seul côté) n'ont pas d'équivalent : refusés plutôt qu'élargis.
        "macos-option-as-alt" => set("option_as_alt", boolean(value).map(Value::from)),
        "window-padding-x" => padding(value).map(|n| b.padding.0 = Some(n)).is_some(),
        "window-padding-y" => padding(value).map(|n| b.padding.1 = Some(n)).is_some(),
        _ => return None,
    };
    Some(ok)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use gpui_kit::component::ThemeMode;
    use serde_json::json;

    use super::super::tests::{hostile_inputs, read_back};
    use super::*;
    use crate::settings::CursorStyle;
    use crate::terminal::theme::ONE_DARK;

    fn write(path: &Path, text: &str) -> PathBuf {
        std::fs::write(path, text).unwrap();
        path.to_owned()
    }

    #[test]
    fn ghostty_maps_known_keys() {
        let dir = tempfile::tempdir().unwrap();
        let themes = dir.path().join("themes-ghostty");
        std::fs::create_dir(&themes).unwrap();
        // Un thème n'apporte que des couleurs : sa taille de police est ignorée.
        write(
            &themes.join("Essai"),
            "background = 101010\nforeground = #eeeeee\npalette = 1=#aa0000\nfont-size = 30\n",
        );
        let config = write(
            &dir.path().join("config"),
            "# Commentaire\n\
             font-family = \"Iosevka Term\"\n\
             font-family = Symbols Nerd Font\n\
             font-size = 13.5\n\
             cursor-style = bar\n\
             cursor-style-blink = false\n\
             macos-option-as-alt = true\n\
             window-padding-x = 4,6\n\
             focus-follows-mouse\n\
             theme = Essai\n\
             palette = 0=#000000\n\
             palette = 9=ff5555\n\
             palette = 200=#123456\n\
             foreground = #c0c0c0\n\
             selection-background = #334455\n\
             keybind = cmd+t=new_tab\n\
             background-opacity = 0.9\n\
             cursor-color = rouge\n",
        );
        let imported = load(&[config], &[themes], &TerminalSettings::default()).unwrap();
        assert_eq!(
            imported.settings,
            [
                ("font_size", json!(13.5)),
                ("cursor_style", json!("bar")),
                ("cursor_blink", json!(false)),
                ("option_as_alt", json!(true)),
                ("focus_follows_mouse", json!(true)),
                ("font_family", json!("Iosevka Term")),
                // Axe vertical absent : la marge actuelle (6) reste.
                ("padding", json!([5, 6])),
            ]
            .map(|(k, v)| (k.to_owned(), v))
        );
        assert_eq!(
            imported.ignored,
            [
                "palette = 200=#123456",
                "keybind",
                "background-opacity",
                "cursor-color = rouge",
                "font-family (polices de secours non reprises)",
            ]
        );
        let theme = imported.theme.as_ref().unwrap();
        assert_eq!((theme.name.as_str(), theme.mode), (NAME, ThemeMode::Dark));
        let p = *theme.palette;
        // Thème, puis couleurs de la configuration par-dessus ; le reste vient de One Dark.
        assert_eq!(p.bg, [0x10; 3]);
        assert_eq!(p.fg, [0xc0; 3]);
        assert_eq!(p.ansi[0], [0; 3]);
        assert_eq!(p.ansi[1], [0xaa, 0, 0]);
        assert_eq!(p.ansi[9], [0xff, 0x55, 0x55]);
        assert_eq!(p.ansi[2], ONE_DARK.ansi[2]);
        assert_eq!(p.selection_bg, [0x33, 0x44, 0x55]);
        assert_eq!(p.cursor, ONE_DARK.cursor);
        assert_eq!((p.cursor_text, p.selection_fg), (p.bg, p.fg));
        // Chaque valeur est acceptée telle quelle par la lecture des réglages.
        let read = read_back(&imported);
        assert_eq!(read.font_size, 13.5);
        assert_eq!(read.cursor_style, CursorStyle::Bar);
        assert_eq!(read.padding, (5.0, 6.0));
        assert_eq!(read.font_family.as_deref(), Some("Iosevka Term"));
    }

    #[test]
    fn ghostty_follows_config_file_once() {
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("outside.conf"), "font-size = 30\n");
        let ghostty = dir.path().join("ghostty");
        std::fs::create_dir(&ghostty).unwrap();
        let config = write(
            &ghostty.join("config"),
            "font-family = A\n\
             font-size = 10\n\
             config-file = extra\n\
             config-file = ?absent-facultatif\n\
             config-file = absent\n\
             config-file = ../outside.conf\n\
             cursor-style = block\n",
        );
        // `extra` se renomme et renomme `config` : chacun n'est lu qu'une fois, sans boucle.
        write(
            &ghostty.join("extra"),
            "font-size = 12\nconfig-file = config\nconfig-file = extra\n",
        );
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut expected_ignored = vec![
            "config-file = absent (introuvable)".to_owned(),
            "config-file = ../outside.conf (hors du dossier de la configuration, non suivi)"
                .to_owned(),
        ];
        // Un lien symbolique ne sort pas non plus du dossier.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.path().join("outside.conf"), ghostty.join("lien"))
                .unwrap();
            let mut text = std::fs::read_to_string(&config).unwrap();
            text.push_str("config-file = lien\n");
            std::fs::write(&config, text).unwrap();
            expected_ignored
                .push("config-file = lien (hors du dossier de la configuration, non suivi)".into());
        }
        let imported = load(&[config], &[], &TerminalSettings::default()).unwrap();
        // `extra` est lu après `config` : sa taille l'emporte ; la police n'est pas doublée.
        assert_eq!(
            imported.settings,
            [
                ("font_size", json!(12)),
                ("cursor_style", json!("block")),
                ("font_family", json!("A")),
            ]
            .map(|(k, v)| (k.to_owned(), v))
        );
        assert_eq!(imported.ignored, expected_ignored);
    }

    #[test]
    fn ghostty_later_file_wins() {
        let dir = tempfile::tempdir().unwrap();
        let a = write(
            &dir.path().join("config"),
            "font-size = 10\npalette = 1=#010101\n",
        );
        let b = write(
            &dir.path().join("config.ghostty"),
            "font-size = 20\npalette = 2=#020202\n",
        );
        let missing = dir.path().join("absent");
        let imported = load(&[a, missing.clone(), b], &[], &TerminalSettings::default()).unwrap();
        assert_eq!(imported.settings, [("font_size".to_owned(), json!(20))]);
        let p = imported.theme.unwrap().palette;
        assert_eq!((p.ansi[1], p.ansi[2]), ([1; 3], [2; 3]));
        // Aucun fichier lisible : erreur nommant le premier.
        let err = load(&[missing], &[], &TerminalSettings::default()).unwrap_err();
        assert!(err.contains("absent"), "{err}");
    }

    #[test]
    fn ghostty_theme_name_is_not_a_path() {
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("secret"), "background = #ffffff\n");
        let themes = dir.path().join("themes");
        std::fs::create_dir(&themes).unwrap();
        for (name, why) in [
            ("../secret", "chemin non suivi"),
            ("~/secret", "chemin non suivi"),
            ("light:A,dark:B", "paire clair/sombre"),
            ("Absent", "introuvable"),
        ] {
            let mut b = Builder::default();
            map(
                &mut b,
                &[("theme".into(), name.into())],
                std::slice::from_ref(&themes),
            );
            let imported = b.finish(NAME, &TerminalSettings::default());
            assert_eq!(imported.theme, None, "{name}");
            assert!(imported.ignored[0].contains(why), "{:?}", imported.ignored);
        }
    }

    #[test]
    fn ghostty_hostile_lines_do_not_panic() {
        for input in hostile_inputs() {
            let mut b = Builder::default();
            map(&mut b, &parse(&input), &[]);
            let imported = b.finish(NAME, &TerminalSettings::default());
            for (key, value) in &imported.settings {
                assert!(!key.is_empty() && !value.is_null(), "{input:?}");
            }
        }
    }

    #[test]
    fn ghostty_paths_follow_xdg() {
        let base = std::env::temp_dir();
        let home = base.join("home");
        let xdg_home = base.join("xdg");
        let env = |k: &str| -> Option<OsString> {
            match k {
                "XDG_CONFIG_HOME" => Some(xdg_home.clone().into()),
                "GHOSTTY_RESOURCES_DIR" => Some(base.join("res").into()),
                _ => None,
            }
        };
        let paths = config_paths(&home, &env);
        assert_eq!(
            paths[..2],
            [
                xdg_home.join("ghostty").join("config"),
                xdg_home.join("ghostty").join("config.ghostty")
            ]
        );
        assert_eq!(paths.len(), if cfg!(target_os = "macos") { 4 } else { 2 });
        assert_eq!(
            theme_dirs(&home, &env),
            [
                xdg_home.join("ghostty").join("themes"),
                base.join("res").join("themes")
            ]
        );
        // Variable XDG relative : ignorée, `~/.config`.
        let relative = |k: &str| (k == "XDG_CONFIG_HOME").then(|| OsString::from("rel"));
        assert_eq!(
            config_paths(&home, &relative)[0],
            home.join(".config").join("ghostty").join("config")
        );
    }
}
