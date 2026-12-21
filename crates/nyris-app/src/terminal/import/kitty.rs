//! Configuration de Kitty (`kitty.conf`) : lignes `clé valeur`, `#` en tête de ligne pour un
//! commentaire, ligne commençant par `\` jointe à la précédente, dernière valeur gagnante.
//! `include` lu sur place, dans le dossier du fichier de départ seulement ; `globinclude`,
//! `geninclude` (lance un programme) et `envinclude` jamais suivis.
//!
//! Format d'après la documentation publique de Kitty (sw.kovidgoyal.net/kitty/conf). Repris d'Orca
//! (commit aa011193), sans code de Kitty : emplacements (`src/main/kitty/discovery.ts`), lecture des
//! lignes et inclusions (`parser.ts`), clés reprises et leurs valeurs (`mapper.ts`). Copyright (c)
//! 2026 Lovecast Inc., licence MIT (voir `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`).

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{
    BG, Builder, CURSOR, CURSOR_TEXT, Colors, Env, FG, Imported, SELECTION_BG, SELECTION_FG,
    font_size, kv, parse_color, parse_number, short, xdg,
};
use crate::settings::TerminalSettings;

/// Nom du thème importé.
pub const NAME: &str = "Kitty";

/// `kitty.conf` possibles, par priorité (Kitty lit le premier présent) :
/// `$KITTY_CONFIG_DIRECTORY` seul s'il est défini, sinon `$XDG_CONFIG_HOME/kitty`, `~/.config/kitty`,
/// et sous macOS `~/Library/Preferences/kitty`.
pub fn config_paths(home: &Path, env: Env) -> Vec<PathBuf> {
    let explicit =
        env("KITTY_CONFIG_DIRECTORY")
            .map(PathBuf::from)
            .map(|dir| match dir.strip_prefix("~") {
                Ok(rest) => home.join(rest),
                Err(_) => dir,
            });
    if let Some(dir) = explicit.filter(|d| d.is_absolute()) {
        return vec![dir.join("kitty.conf")];
    }
    let mut dirs = vec![
        xdg(env, "XDG_CONFIG_HOME", home.join(".config")).join("kitty"),
        home.join(".config").join("kitty"),
    ];
    if cfg!(target_os = "macos") {
        dirs.push(home.join("Library/Preferences/kitty"));
    }
    dirs.dedup();
    dirs.into_iter().map(|d| d.join("kitty.conf")).collect()
}

/// Lit `path` et ses `include`. Erreur : `path` illisible.
pub fn load(path: &Path, current: &TerminalSettings) -> Result<Imported, String> {
    let mut b = Builder::default();
    let path = std::fs::canonicalize(path).map_err(|e| format!("illisible ({e})"))?;
    let root = path.parent().unwrap_or(&path).to_owned();
    let text = b.read_once(&path)?.unwrap_or_default();
    read_file(&mut b, &path, &text, &root);
    Ok(b.finish(NAME, current))
}

/// Entrées de `text` reprises dans `b`, chaque `include` lu à sa place s'il reste dans `root`.
fn read_file(b: &mut Builder, path: &Path, text: &str, root: &Path) {
    for (key, value) in parse(text) {
        match key.as_str() {
            "include" => match b.include(path, &value, root) {
                Ok(Some((target, text))) => read_file(b, &target, &text, root),
                Ok(None) => {}
                Err(e) => b.ignore(format!("{} ({e})", kv("include", &value))),
            },
            "globinclude" | "geninclude" | "envinclude" => {
                b.ignore(format!("{} (non suivi)", kv(&key, &value)));
            }
            _ => entry(b, &key, &value),
        }
    }
}

/// Lignes `clé valeur` (clé : lettre, puis lettres, chiffres, `_`, `-`) ; une ligne qui commence
/// par `\` continue la précédente.
fn parse(text: &str) -> Vec<(String, String)> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim_start();
        match (line.strip_prefix('\\'), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(line.to_owned()),
        }
    }
    lines
        .iter()
        .filter_map(|line| {
            let line = line.trim();
            if !line.starts_with(|c: char| c.is_ascii_alphabetic()) {
                return None;
            }
            let end = line
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
                .unwrap_or(line.len());
            let (key, rest) = line.split_at(end);
            let value = rest.strip_prefix(char::is_whitespace)?.trim();
            (!value.is_empty()).then(|| (key.to_owned(), value.to_owned()))
        })
        .collect()
}

/// Une entrée reprise, ou rangée dans `ignored`.
fn entry(b: &mut Builder, key: &str, value: &str) {
    match color(&mut b.colors, key, value).or_else(|| setting(b, key, value)) {
        Some(true) => {}
        Some(false) => b.ignore(kv(key, value)),
        None => b.ignore(short(key)),
    }
}

/// Clé de couleur : `Some(reprise)`, `None` si `key` n'en est pas une. Une couleur `#…` s'arrête au
/// premier blanc (`#ff0000 # rouge`).
fn color(colors: &mut Colors, key: &str, value: &str) -> Option<bool> {
    let slot = match key {
        "foreground" => FG,
        "background" => BG,
        "cursor" => CURSOR,
        "cursor_text_color" => CURSOR_TEXT,
        "selection_background" => SELECTION_BG,
        "selection_foreground" => SELECTION_FG,
        _ => (0..16).find(|i| key == format!("color{i}"))?,
    };
    let value = if value.starts_with('#') {
        value.split_whitespace().next().unwrap_or(value)
    } else {
        value
    };
    let rgb = parse_color(value, false);
    if rgb.is_some() {
        colors[slot] = rgb;
    }
    Some(rgb.is_some())
}

/// `font_family` : un nom, ou la forme `family="Nom" style=…` ; `monospace` et `auto` (choix de
/// Kitty) et les autres sélecteurs (`postscript_name=`…) refusés.
fn font_family(value: &str) -> Option<&str> {
    let spec = value
        .match_indices("family=")
        .find(|(i, _)| *i == 0 || value[..*i].ends_with(char::is_whitespace))
        .map(|(i, _)| &value[i + "family=".len()..]);
    let family = match spec {
        Some(rest) => match rest.chars().next() {
            Some(q @ ('"' | '\'')) => rest[1..].split(q).next().unwrap_or(""),
            _ => rest.split_whitespace().next().unwrap_or(""),
        },
        None if value
            .split_whitespace()
            .next()
            .is_some_and(|w| w.contains('=')) =>
        {
            return None;
        }
        None => value,
    }
    .trim();
    (!family.is_empty() && family != "monospace" && family != "auto").then_some(family)
}

/// `window_padding_width` : 1 à 4 valeurs (haut, droite, bas, gauche, comme en CSS), 0 à 512 ;
/// marge horizontale = moyenne gauche/droite, verticale = moyenne haut/bas.
fn padding(value: &str) -> Option<(f64, f64)> {
    let sides: Vec<f64> = value
        .split_whitespace()
        .map(|s| parse_number(s).filter(|n| (0.0..=512.0).contains(n)))
        .collect::<Option<_>>()?;
    let (top, right, bottom, left) = match sides[..] {
        [all] => (all, all, all, all),
        [v, h] => (v, h, v, h),
        [t, h, b] => (t, h, b, h),
        [t, r, b, l] => (t, r, b, l),
        _ => return None,
    };
    Some(((left + right) / 2.0, (top + bottom) / 2.0))
}

/// Réglage : `Some(repris)`, `None` si `key` n'est pas une clé reprise.
fn setting(b: &mut Builder, key: &str, value: &str) -> Option<bool> {
    let lower = value.to_ascii_lowercase();
    let mut set = |nyris: &str, v: Option<Value>| v.map(|v| b.set(nyris, v)).is_some();
    let ok = match key {
        "font_family" => set("font_family", font_family(value).map(Value::from)),
        "font_size" => set(
            "font_size",
            parse_number(value).filter(|n| *n > 0.0).map(font_size),
        ),
        "cursor_shape" => set(
            "cursor_style",
            match lower.as_str() {
                "block" => Some("block"),
                "beam" => Some("bar"),
                "underline" => Some("underline"),
                _ => None,
            }
            .map(Value::from),
        ),
        // Secondes : 0 coupe le clignotement, négatif suit le système ; une courbe peut suivre.
        "cursor_blink_interval" => set(
            "cursor_blink",
            value
                .split_whitespace()
                .next()
                .and_then(parse_number)
                .map(|n| Value::from(n != 0.0)),
        ),
        // `left` / `right` (un seul côté) n'ont pas d'équivalent : refusés plutôt qu'élargis.
        "macos_option_as_alt" => set(
            "option_as_alt",
            match lower.as_str() {
                "y" | "yes" | "true" | "both" => Some(true),
                "n" | "no" | "false" | "none" => Some(false),
                _ => None,
            }
            .map(Value::from),
        ),
        "window_padding_width" => padding(value)
            .map(|(x, y)| b.padding = (Some(x), Some(y)))
            .is_some(),
        _ => return None,
    };
    Some(ok)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use serde_json::json;

    use super::super::tests::{hostile_inputs, read_back};
    use super::*;
    use crate::terminal::theme::ONE_DARK;

    #[test]
    fn kitty_maps_known_keys() {
        let dir = tempfile::tempdir().unwrap();
        let conf = dir.path().join("kitty.conf");
        std::fs::write(
            &conf,
            "# Commentaire\n\
             font_family      family=\"JetBrains Mono\" style=Light\n\
             font_size 12.0\n\
             font_size 15\n\
             cursor_shape beam\n\
             cursor_blink_interval 0 ease-in\n\
             macos_option_as_alt both\n\
             window_padding_width 2 4\n\
             foreground #dddddd\n\
             background   #1e1e2e # sombre\n\
             color1 #f38ba8\n\
             color12 #89b4fa\n\
             color200 #000000\n\
             cursor none\n\
             selection_background #45475a\n\
             map ctrl+c copy_to_clipboard\n\
             tab_bar_style powerline\n\
             \\ ignored-continuation\n\
             include theme.conf\n\
             color1 #f38ba8\n\
             geninclude script.py\n",
        )
        .unwrap();
        // Inclus sur place : il l'emporte sur ce qui précède, pas sur ce qui suit.
        std::fs::write(
            dir.path().join("theme.conf"),
            "background #000000\ncolor1 #ff0000\ncursor_text_color #111111\n",
        )
        .unwrap();
        let imported = load(&conf, &TerminalSettings::default()).unwrap();
        assert_eq!(
            imported.settings,
            [
                ("font_family", json!("JetBrains Mono")),
                ("font_size", json!(15)),
                ("cursor_style", json!("bar")),
                ("cursor_blink", json!(false)),
                ("option_as_alt", json!(true)),
                ("padding", json!([4, 2])),
            ]
            .map(|(k, v)| (k.to_owned(), v))
        );
        assert_eq!(
            imported.ignored,
            [
                "color200",
                "cursor = none",
                "map",
                "tab_bar_style",
                "geninclude = script.py (non suivi)",
            ]
        );
        let theme = imported.theme.as_ref().unwrap();
        assert_eq!(theme.name, NAME);
        let p = *theme.palette;
        assert_eq!(p.fg, [0xdd; 3]);
        assert_eq!(p.bg, [0; 3]);
        assert_eq!(p.ansi[1], [0xf3, 0x8b, 0xa8]);
        assert_eq!(p.ansi[12], [0x89, 0xb4, 0xfa]);
        assert_eq!(p.ansi[0], ONE_DARK.ansi[0]);
        assert_eq!(p.cursor_text, [0x11; 3]);
        assert_eq!(p.selection_bg, [0x45, 0x47, 0x5a]);
        let read = read_back(&imported);
        assert_eq!((read.font_size, read.padding), (15.0, (4.0, 2.0)));
        assert!(!read.cursor_blink && read.option_as_alt);
    }

    #[test]
    fn kitty_include_stays_in_dir() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("outside.conf"), "font_size 30\n").unwrap();
        let kitty = dir.path().join("kitty");
        std::fs::create_dir(&kitty).unwrap();
        let conf = kitty.join("kitty.conf");
        std::fs::write(
            &conf,
            "include ../outside.conf\ninclude kitty.conf\ninclude absent.conf\n\
             include sub/more.conf\nglobinclude *.conf\n",
        )
        .unwrap();
        std::fs::create_dir(kitty.join("sub")).unwrap();
        // Relatif au fichier qui l'inclut, et de nouveau `kitty.conf` : lu une fois.
        std::fs::write(
            kitty.join("sub/more.conf"),
            "font_size 11\ninclude ../kitty.conf\n",
        )
        .unwrap();
        let imported = load(&conf, &TerminalSettings::default()).unwrap();
        assert_eq!(imported.settings, [("font_size".to_owned(), json!(11))]);
        assert_eq!(
            imported.ignored,
            [
                "include = ../outside.conf (hors du dossier de la configuration, non suivi)",
                "include = absent.conf (introuvable)",
                "globinclude = *.conf (non suivi)",
            ]
        );
        assert!(load(&kitty.join("absent"), &TerminalSettings::default()).is_err());
    }

    #[test]
    fn kitty_hostile_lines_do_not_panic() {
        for input in hostile_inputs() {
            let mut b = Builder::default();
            for (key, value) in parse(&input) {
                entry(&mut b, &key, &value);
            }
            b.finish(NAME, &TerminalSettings::default());
        }
        assert_eq!(font_family("postscript_name=Foo-Bold"), None);
        assert_eq!(font_family("family='Fira Code'"), Some("Fira Code"));
        assert_eq!(font_family("monospace"), None);
        assert_eq!(padding("1 2 3 4 5"), None);
        assert_eq!(padding("1 nan"), None);
    }

    #[test]
    fn kitty_paths() {
        let base = std::env::temp_dir();
        let home = base.join("home");
        let xdg_home = base.join("xdg");
        let env = |k: &str| (k == "XDG_CONFIG_HOME").then(|| OsString::from(&xdg_home));
        let paths = config_paths(&home, &env);
        assert_eq!(
            paths[..2],
            [
                xdg_home.join("kitty").join("kitty.conf"),
                home.join(".config").join("kitty").join("kitty.conf")
            ]
        );
        assert_eq!(paths.len(), if cfg!(target_os = "macos") { 3 } else { 2 });
        let explicit = |k: &str| (k == "KITTY_CONFIG_DIRECTORY").then(|| OsString::from("~/kc"));
        assert_eq!(
            config_paths(&home, &explicit),
            [home.join("kc").join("kitty.conf")]
        );
    }
}
