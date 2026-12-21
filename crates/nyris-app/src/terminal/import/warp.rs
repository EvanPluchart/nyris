//! Thèmes de Warp : fichiers YAML de forme fixe (`name`, `background`, `foreground`, `accent`,
//! `cursor`, `details`, `terminal_colors.normal|bright.<couleur>`), lus par un lecteur minimal :
//! clés imbriquées par l'indentation et valeurs simples, sans ancre ni alias (pas de « bombe »
//! d'alias), sans liste. Un dossier est parcouru en [`MAX_SCAN_FILES`] fichiers et [`SCAN_BUDGET`]
//! au plus.
//!
//! Format d'après la documentation publique de Warp (docs.warp.dev, thèmes personnalisés). Repris
//! d'Orca (commit aa011193) : emplacements (`src/main/warp-themes/discovery.ts`), clés lues,
//! curseur repris de `accent`, dégradés et image de fond signalés (`parser.ts`), budget d'analyse
//! (`MAX_PARSE_MS`, `parser.ts`). Copyright (c) 2026 Lovecast Inc., licence MIT (voir
//! `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{
    BG, Builder, CURSOR, Env, FG, Imported, MAX_THEME_BYTES, kv, parse_color, read_capped, short,
    theme_name, xdg,
};
use crate::settings::TerminalSettings;

/// Nom de la source (et du thème sans nom).
pub const NAME: &str = "Warp";

/// Fichiers de thème lus par un parcours.
pub const MAX_SCAN_FILES: usize = 100;
/// Durée d'analyse d'un parcours (Orca `MAX_PARSE_MS`).
pub const SCAN_BUDGET: Duration = Duration::from_secs(1);
/// Profondeur des sous-dossiers parcourus et entrées lues par dossier.
const MAX_DEPTH: usize = 2;
const MAX_DIR_ENTRIES: usize = 1_000;
/// Bornes du lecteur YAML : sans elles, une longue clé répétée en préfixe de chaque feuille
/// (`clé.b`, `clé.b`…) ferait d'un fichier de 256 Kio des gigaoctets de chaînes. La forme des
/// thèmes Warp tient en 3 niveaux (`terminal_colors.normal.black`) et une trentaine d'entrées.
const MAX_KEY_BYTES: usize = 128;
const MAX_NESTING: usize = 4;
const MAX_ENTRIES: usize = 256;

const COLOR_NAMES: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];

/// Thèmes trouvés par [`scan`], et les fichiers non repris avec leur raison.
#[derive(Debug, Default)]
pub struct Scan {
    pub themes: Vec<(PathBuf, Imported)>,
    pub skipped: Vec<String>,
}

/// Dossiers de thèmes de Warp : `~/.warp/themes` (macOS), `$XDG_DATA_HOME/warp-terminal/themes`
/// (Linux, `~/.local/share` par défaut), `%LOCALAPPDATA%\Warp\themes` puis
/// `%APPDATA%\warp\Warp\data\themes` (Windows : le second est celui qu'Orca a relevé).
pub fn theme_dirs(home: &Path, env: Env) -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        vec![home.join(".warp").join("themes")]
    } else if cfg!(windows) {
        let var = |name: &str| env(name).map(PathBuf::from).filter(|p| p.is_absolute());
        let local = var("LOCALAPPDATA").map(|d| d.join("Warp").join("themes"));
        let roaming =
            var("APPDATA").map(|d| d.join("warp").join("Warp").join("data").join("themes"));
        local.into_iter().chain(roaming).collect()
    } else {
        let data = xdg(env, "XDG_DATA_HOME", home.join(".local").join("share"));
        vec![data.join("warp-terminal").join("themes")]
    }
}

/// Thèmes YAML de `dirs` (sous-dossiers compris), par nom de fichier, jusqu'à [`MAX_SCAN_FILES`]
/// fichiers ; l'analyse s'arrête à `deadline` (`Instant::now() + SCAN_BUDGET`).
pub fn scan(dirs: &[PathBuf], deadline: Instant) -> Scan {
    let mut files = Vec::new();
    let mut out = Scan::default();
    for dir in dirs {
        if !collect(dir, 0, &mut files, deadline) {
            out.skipped
                .push("délai d'analyse dépassé pendant le parcours des dossiers".into());
            return out;
        }
    }
    if files.len() > MAX_SCAN_FILES {
        files.truncate(MAX_SCAN_FILES);
        out.skipped.push(format!(
            "plus de {MAX_SCAN_FILES} fichiers de thème : les suivants ne sont pas lus"
        ));
    }
    for (i, path) in files.iter().enumerate() {
        if Instant::now() >= deadline {
            out.skipped.push(format!(
                "délai d'analyse dépassé : {} fichiers non lus",
                files.len() - i
            ));
            break;
        }
        match load(path) {
            Ok(theme) => out.themes.push((path.clone(), theme)),
            Err(e) => out.skipped.push(format!("{} : {e}", path.display())),
        }
    }
    out
}

/// Fichiers `.yaml` / `.yml` de `dir`, triés, puis ceux des sous-dossiers ; arrêt au-delà de
/// [`MAX_SCAN_FILES`] (un de plus, pour le signaler). Faux : `deadline` atteinte en chemin (un lien
/// vers un grand dossier ne retient pas le parcours au-delà du budget).
fn collect(dir: &Path, depth: usize, files: &mut Vec<PathBuf>, deadline: Instant) -> bool {
    if Instant::now() >= deadline {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return true;
    };
    let mut entries: Vec<PathBuf> = entries
        .flatten()
        .take(MAX_DIR_ENTRIES)
        .map(|e| e.path())
        .collect();
    entries.sort();
    for path in entries {
        if files.len() > MAX_SCAN_FILES {
            return true;
        }
        let yaml = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("yaml") || e.eq_ignore_ascii_case("yml"));
        if yaml && path.is_file() {
            files.push(path);
        } else if depth < MAX_DEPTH && path.is_dir() && !collect(&path, depth + 1, files, deadline)
        {
            return false;
        }
    }
    true
}

/// Un thème Warp (fichier choisi ou trouvé par [`scan`]).
pub fn load(path: &Path) -> Result<Imported, String> {
    let text = read_capped(path, MAX_THEME_BYTES)?;
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    parse(&text, &stem)
}

/// Thème Warp : `background` et `foreground` requis ; curseur = `cursor`, sinon `accent` ; les
/// couleurs ANSI absentes viennent de l'intégrée du mode. Nom : `name`, sinon `fallback` (nom du
/// fichier), rendu sûr par [`theme_name`].
fn parse(yaml: &str, fallback: &str) -> Result<Imported, String> {
    let entries = flatten(yaml)?;
    let get = |key: &str| {
        entries
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    };
    let mut b = Builder::default();
    // Couleur simple, ou première couleur d'un dégradé (`top`/`bottom`, `left`/`right`).
    let read = |b: &mut Builder, key: &str| {
        if let Some(value) = get(key) {
            let rgb = parse_color(value, false);
            if rgb.is_none() {
                b.ignore(kv(key, value));
            }
            return rgb;
        }
        let rgb = ["top", "left", "bottom", "right"]
            .iter()
            .find_map(|side| get(&format!("{key}.{side}")).and_then(|v| parse_color(v, false)));
        if rgb.is_some() {
            b.ignore(format!("{key} (dégradé : une seule couleur reprise)"));
        }
        rgb
    };
    let (Some(bg), Some(fg)) = (read(&mut b, "background"), read(&mut b, "foreground")) else {
        return Err("« background » et « foreground » attendues".into());
    };
    b.colors[BG] = Some(bg);
    b.colors[FG] = Some(fg);
    b.colors[CURSOR] = if get("cursor").is_some() {
        read(&mut b, "cursor")
    } else {
        read(&mut b, "accent")
    };
    for (bank, offset) in [("normal", 0), ("bright", 8)] {
        for (i, name) in COLOR_NAMES.iter().enumerate() {
            let key = format!("terminal_colors.{bank}.{name}");
            if let Some(value) = get(&key) {
                b.colors[offset + i] = parse_color(value, false);
                if b.colors[offset + i].is_none() {
                    b.ignore(kv(&key, value));
                }
            }
        }
    }
    for (key, _) in &entries {
        let known = [
            "name",
            "details",
            "background",
            "foreground",
            "accent",
            "cursor",
        ]
        .iter()
        .any(|k| key == k || key.starts_with(&format!("{k}.")))
            || key.strip_prefix("terminal_colors.").is_some_and(|rest| {
                rest.split_once('.').is_some_and(|(bank, name)| {
                    ["normal", "bright"].contains(&bank) && COLOR_NAMES.contains(&name)
                })
            });
        if !known {
            b.ignore(short(key));
        }
    }
    let name = theme_name(get("name").unwrap_or(""), &theme_name(fallback, NAME));
    Ok(b.finish(&name, &TerminalSettings::default()))
}

/// Paires (`a.b.c`, valeur) d'un YAML limité aux tables imbriquées par l'indentation (espaces) et
/// aux valeurs d'une ligne ; listes sautées. Erreur : ligne qui n'est pas `clé: valeur`, ou
/// au-delà de [`MAX_KEY_BYTES`], [`MAX_NESTING`] ou [`MAX_ENTRIES`] (mémoire bornée par l'entrée).
fn flatten(yaml: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    let mut stack: Vec<(usize, String)> = Vec::new();
    for (n, raw) in yaml.lines().enumerate() {
        let line = strip_comment(raw);
        let body = line.trim();
        if body.is_empty() || body == "---" || body == "..." || body.starts_with('-') {
            continue;
        }
        let indent = &line[..line.len() - line.trim_start().len()];
        if indent.contains('\t') {
            return Err(format!("ligne {} : tabulation dans l'indentation", n + 1));
        }
        let Some((key, value)) = split_entry(body) else {
            return Err(format!("ligne {} : « clé: valeur » attendue", n + 1));
        };
        if key.len() > MAX_KEY_BYTES {
            return Err(format!(
                "ligne {} : clé de plus de {MAX_KEY_BYTES} octets",
                n + 1
            ));
        }
        while stack.last().is_some_and(|(i, _)| *i >= indent.len()) {
            stack.pop();
        }
        if stack.len() >= MAX_NESTING {
            return Err(format!("ligne {} : plus de {MAX_NESTING} niveaux", n + 1));
        }
        if value.is_empty() {
            stack.push((indent.len(), key));
        } else {
            if out.len() >= MAX_ENTRIES {
                return Err(format!("plus de {MAX_ENTRIES} entrées"));
            }
            let path: Vec<&str> = stack
                .iter()
                .map(|(_, k)| k.as_str())
                .chain([key.as_str()])
                .collect();
            out.push((path.join("."), unquote(value)));
        }
    }
    Ok(out)
}

/// Ligne sans son commentaire : `#` hors guillemets, en tête ou après un blanc. Exception
/// tolérée : `clé: #rrggbb` sans guillemets (Warp les met toujours) reste une couleur.
fn strip_comment(line: &str) -> &str {
    let mut quote = None;
    let mut prev = ' ';
    for (i, c) in line.char_indices() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '#') if prev.is_whitespace() => {
                let value_start = line[..i].trim_end().ends_with(':');
                let hex = line[i + 1..].starts_with(|c: char| c.is_ascii_hexdigit());
                if !(value_start && hex) {
                    return &line[..i];
                }
            }
            _ => {}
        }
        prev = c;
    }
    line
}

/// `clé: valeur` (clé entre guillemets possible ; `:` suivi d'un blanc ou en fin de ligne).
fn split_entry(body: &str) -> Option<(String, &str)> {
    let (key, rest) = match body.chars().next() {
        Some(q @ ('"' | '\'')) => {
            let end = body[1..].find(q)? + 1;
            (
                body[1..end].to_owned(),
                body[end + 1..].trim_start().strip_prefix(':')?,
            )
        }
        _ => {
            let colon = body
                .char_indices()
                .find(|&(i, c)| {
                    c == ':' && body[i + 1..].chars().next().is_none_or(char::is_whitespace)
                })?
                .0;
            (body[..colon].trim().to_owned(), &body[colon + 1..])
        }
    };
    let rest_ok = rest.is_empty() || rest.starts_with(char::is_whitespace);
    (rest_ok && !key.is_empty()).then(|| (key, rest.trim()))
}

/// Valeur sans ses guillemets (`''` vaut `'` entre apostrophes).
fn unquote(value: &str) -> String {
    let inner = |q: char| {
        value
            .strip_prefix(q)
            .and_then(|v| v.strip_suffix(q))
            .filter(|_| value.len() >= 2)
    };
    if let Some(v) = inner('\'') {
        v.replace("''", "'")
    } else if let Some(v) = inner('"') {
        v.to_owned()
    } else {
        value.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use gpui_kit::component::ThemeMode;

    use super::super::tests::hostile_inputs;
    use super::*;
    use crate::terminal::theme::TANGO_LIGHT;

    const SOLARIZED: &str = "\
# Thème d'exemple
accent: '#268bd2'
background: \"#fdf6e3\"  # clair
details: lighter
foreground: '#657b83'
name: 'Solarized ''Light'''
terminal_colors:
  bright:
    black: '#002b36'
    red: '#cb4b16'
  normal:
    black: '#073642'
    red: '#dc322f'
    blue: bleu
background_image:
  path: image.png
";

    #[test]
    fn warp_theme_parses() {
        let imported = parse(SOLARIZED, "fichier").unwrap();
        assert!(imported.settings.is_empty());
        assert_eq!(
            imported.ignored,
            [
                "terminal_colors.normal.blue = bleu",
                "background_image.path"
            ]
        );
        let theme = imported.theme.unwrap();
        assert_eq!(theme.name, "Solarized 'Light'");
        assert_eq!(theme.mode, ThemeMode::Light);
        let p = *theme.palette;
        assert_eq!(p.bg, [0xfd, 0xf6, 0xe3]);
        assert_eq!(p.fg, [0x65, 0x7b, 0x83]);
        assert_eq!(p.cursor, [0x26, 0x8b, 0xd2]);
        assert_eq!(p.ansi[0], [0x07, 0x36, 0x42]);
        assert_eq!(p.ansi[1], [0xdc, 0x32, 0x2f]);
        assert_eq!(p.ansi[8], [0x00, 0x2b, 0x36]);
        assert_eq!(p.ansi[9], [0xcb, 0x4b, 0x16]);
        // Absentes : l'intégrée du mode clair.
        assert_eq!(p.ansi[4], TANGO_LIGHT.ansi[4]);

        // Dégradé : première couleur ; sans nom, celui du fichier ; `#hex` sans guillemets toléré.
        let gradient = "background:\n  top: '#000000'\n  bottom: '#ffffff'\nforeground: #ffffff\n";
        let imported = parse(gradient, "../Mon thème").unwrap();
        let theme = imported.theme.unwrap();
        assert_eq!(
            (theme.name.as_str(), theme.palette.bg),
            ("Mon thème", [0; 3])
        );
        assert_eq!(
            imported.ignored,
            ["background (dégradé : une seule couleur reprise)"]
        );

        assert!(parse("foreground: '#ffffff'\n", "x").is_err());
        assert!(parse("background: '#000'\n\tforeground: '#fff'\n", "x").is_err());
    }

    #[test]
    fn warp_scan_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("sous-dossier");
        std::fs::create_dir(&sub).unwrap();
        let theme = "background: '#000000'\nforeground: '#ffffff'\n";
        for i in 0..(MAX_SCAN_FILES + 20) {
            std::fs::write(sub.join(format!("t{i:03}.yaml")), theme).unwrap();
        }
        std::fs::write(
            dir.path().join("a-invalide.yml"),
            "pas: du: yaml: valide\n  - [",
        )
        .unwrap();
        std::fs::write(dir.path().join("notes.txt"), theme).unwrap();
        // Budget large : la machine de test peut être chargée.
        let far = Instant::now() + SCAN_BUDGET * 60;
        let scan = scan(&[dir.path().to_owned()], far);
        // Fichiers du dossier d'abord, triés ; 100 lus, le `.txt` jamais.
        assert_eq!(scan.themes.len(), MAX_SCAN_FILES - 1);
        assert_eq!(scan.themes[0].1.theme.as_ref().unwrap().name, "t000");
        assert_eq!(scan.skipped.len(), 2, "{:?}", scan.skipped);
        assert!(scan.skipped[0].starts_with("plus de 100"));
        assert!(scan.skipped[1].contains("a-invalide.yml"));

        // Délai déjà dépassé : aucun dossier parcouru, la raison est dite.
        let expired = super::scan(&[dir.path().to_owned()], Instant::now());
        assert!(expired.themes.is_empty());
        assert_eq!(
            expired.skipped,
            ["délai d'analyse dépassé pendant le parcours des dossiers"]
        );
        assert!(
            super::scan(&[dir.path().join("absent")], far)
                .themes
                .is_empty()
        );
    }

    #[test]
    fn warp_hostile_yaml_does_not_panic() {
        for input in hostile_inputs() {
            let _ = parse(&input, "x");
        }
        // Ni ancre ni alias : la valeur reste un texte, refusée comme couleur.
        let alias = "background: &a '#000000'\nforeground: *a\n";
        assert!(parse(alias, "x").is_err());
    }

    #[test]
    fn warp_flatten_bounded() {
        // Clé trop longue, imbrication trop profonde, trop d'entrées : refus net.
        assert!(flatten(&format!("{}: 1\n", "k".repeat(MAX_KEY_BYTES + 1))).is_err());
        assert!(flatten(&format!("{}: 1\n", "k".repeat(MAX_KEY_BYTES))).is_ok());
        assert!(flatten("a:\n b:\n  c:\n   d: 1\n").is_ok());
        assert!(flatten("a:\n b:\n  c:\n   d:\n    e: 1\n").is_err());
        let many: String = (0..=MAX_ENTRIES).map(|i| format!("k{i}: 1\n")).collect();
        assert!(flatten(&many).is_err());
        // Cas de la revue : une clé de 128 Kio puis `  b: 1` jusqu'à la taille maximale d'un thème
        // donnaient 18 724 entrées et environ 2,45 Go de chaînes ; refusé dès la première ligne.
        let mut yaml = format!("{}:\n", "a".repeat(128 * 1024));
        while yaml.len() + 7 <= MAX_THEME_BYTES as usize {
            yaml.push_str("  b: 1\n");
        }
        assert!(flatten(&yaml).is_err());
        // Même forme sous les bornes de clé : arrêtée par le nombre d'entrées.
        let mut yaml = format!("{}:\n", "a".repeat(MAX_KEY_BYTES));
        while yaml.len() + 7 <= MAX_THEME_BYTES as usize {
            yaml.push_str("  b: 1\n");
        }
        assert!(flatten(&yaml).is_err());
    }

    #[test]
    fn warp_dirs() {
        let base = std::env::temp_dir();
        let home = base.join("home");
        let env = |k: &str| match k {
            "XDG_DATA_HOME" | "LOCALAPPDATA" | "APPDATA" => Some(OsString::from(base.join(k))),
            _ => None,
        };
        let dirs = theme_dirs(&home, &env);
        let expected = if cfg!(target_os = "macos") {
            vec![home.join(".warp").join("themes")]
        } else if cfg!(windows) {
            vec![
                base.join("LOCALAPPDATA").join("Warp").join("themes"),
                base.join("APPDATA")
                    .join("warp")
                    .join("Warp")
                    .join("data")
                    .join("themes"),
            ]
        } else {
            vec![
                base.join("XDG_DATA_HOME")
                    .join("warp-terminal")
                    .join("themes"),
            ]
        };
        assert_eq!(dirs, expected);
    }
}
