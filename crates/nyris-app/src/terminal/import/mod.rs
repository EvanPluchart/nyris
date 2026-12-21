//! Import des réglages d'un autre terminal (Ghostty, Kitty, Warp) : lecture seule. Chaque source
//! rend un [`Imported`] (réglages `terminal.*`, thème, clés non reprises) ; l'aperçu et l'écriture
//! sont dans [`preview`].
//!
//! Le fichier lu est une entrée hostile : taille bornée avant lecture ([`read_capped`]), fichier
//! ordinaire seulement (un FIFO bloquerait), clés inconnues ou valeurs invalides rangées dans
//! `ignored` (jamais une erreur), aucune panique sur une ligne malformée. Les fichiers inclus
//! (`config-file` de Ghostty, `include` de Kitty) ne sont suivis que **dans le dossier du fichier
//! de départ**, une fois chacun, [`MAX_FILES`] fichiers et [`MAX_TOTAL_BYTES`] octets au plus.
//!
//! Bornes et règles reprises d'Orca (commit aa011193) : `MAX_CONFIG_BYTES`
//! (`src/main/terminal-config-import/config-file-reader.ts`), `MAX_INCLUDED_FILES` et
//! `MAX_TOTAL_BYTES` (`src/main/kitty/parser.ts`). Copyright (c) 2026 Lovecast Inc., licence MIT
//! (voir `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`).

pub mod ghostty;
pub mod kitty;
pub mod preview;
pub mod warp;

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::component::ThemeMode;
use nyris_ui::contrast;
use serde_json::Value;

use super::external_palette::infer_mode;
use super::theme::{NamedTheme, Rgb, builtin};
use crate::settings::TerminalSettings;

/// Taille d'un fichier de configuration (Orca `MAX_CONFIG_BYTES`).
pub const MAX_FILE_BYTES: u64 = 1_000_000;
/// Taille d'un fichier de thème (Orca `MAX_THEME_BYTES`, `ghostty/theme-resolution.ts`).
pub const MAX_THEME_BYTES: u64 = 262_144;
/// Fichiers lus par un import, inclusions comprises (Orca `MAX_INCLUDED_FILES`).
pub const MAX_FILES: usize = 64;
/// Octets lus par un import, inclusions comprises (Orca `MAX_TOTAL_BYTES`).
pub const MAX_TOTAL_BYTES: usize = 4_000_000;
/// Raison d'une inclusion absente (Ghostty tait celles marquées `?`).
const MISSING: &str = "introuvable";
/// Lignes de `ignored` gardées pour l'aperçu ; au-delà, une ligne de compte.
const MAX_IGNORED: usize = 100;

/// Ce qu'une source apporte. Rien n'est écrit : l'aperçu ([`preview`]) montre chaque réglage
/// « actuel → importé », puis « Appliquer » écrit ceux qui sont cochés.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Imported {
    /// Sous-clés de `terminal` (`font_size`…) et leur valeur, une fois chacune, dans l'ordre de la
    /// source ; chaque valeur est acceptée telle quelle par `Settings::terminal`.
    pub settings: Vec<(String, Value)>,
    /// Palette importée, nom sûr pour `terminal-themes/<nom>.json` ([`theme_name`]).
    pub theme: Option<NamedTheme>,
    /// Clés non reprises (inconnues, valeur refusée, inclusion non suivie), pour l'aperçu.
    pub ignored: Vec<String>,
}

/// Couleurs lues d'une source, chacune facultative : 0–15 ANSI, puis les emplacements ci-dessous.
type Colors = [Option<Rgb>; 22];
const FG: usize = 16;
const BG: usize = 17;
const CURSOR: usize = 18;
const CURSOR_TEXT: usize = 19;
const SELECTION_BG: usize = 20;
const SELECTION_FG: usize = 21;

/// Accumulateur commun aux trois sources : la dernière valeur d'une clé l'emporte.
#[derive(Default)]
struct Builder {
    settings: Vec<(String, Value)>,
    /// Marge horizontale et verticale, lues séparément (Ghostty) ; l'axe absent garde l'actuel.
    padding: (Option<f64>, Option<f64>),
    colors: Colors,
    ignored: Vec<String>,
    seen_ignored: HashSet<String>,
    /// Lignes refusées au-delà de [`MAX_IGNORED`].
    more_ignored: usize,
    /// Fichiers déjà lus (chemins canoniques) et octets lus, pour les inclusions.
    files: HashSet<PathBuf>,
    bytes: usize,
}

impl Builder {
    fn set(&mut self, key: &str, value: Value) {
        match self.settings.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = value,
            None => self.settings.push((key.to_owned(), value)),
        }
    }

    /// Ligne non reprise (clé inconnue, [`kv`] d'une valeur refusée…), une fois chacune.
    fn ignore(&mut self, line: String) {
        if self.seen_ignored.contains(&line) {
            return;
        }
        if self.ignored.len() >= MAX_IGNORED {
            self.more_ignored += 1;
            return;
        }
        self.seen_ignored.insert(line.clone());
        self.ignored.push(line);
    }

    /// Lit `path` pour une inclusion : une fois par fichier, bornes de l'import respectées.
    /// `Ok(None)` : déjà lu.
    fn read_once(&mut self, path: &Path) -> Result<Option<String>, String> {
        if self.files.contains(path) {
            return Ok(None);
        }
        if self.files.len() >= MAX_FILES {
            return Err(format!("plus de {MAX_FILES} fichiers"));
        }
        // Borne dure : vérifiée avant de lire, et le fichier ne peut dépasser ce qui reste.
        let left = MAX_TOTAL_BYTES.saturating_sub(self.bytes);
        if left == 0 {
            return Err(format!("plus de {MAX_TOTAL_BYTES} octets en tout"));
        }
        self.files.insert(path.to_owned());
        let text = read_capped(path, MAX_FILE_BYTES.min(left as u64))?;
        self.bytes += text.len();
        Ok(Some(text))
    }

    /// Fichier inclus `value` (relatif au fichier `from`), suivi seulement s'il est dans `root`
    /// (chemins canoniques : ni `..` ni lien symbolique n'en sortent). `Ok(None)` : déjà lu ;
    /// `Err` : raison du refus, pour `ignored` ([`MISSING`] s'il n'existe pas).
    fn include(
        &mut self,
        from: &Path,
        value: &str,
        root: &Path,
    ) -> Result<Option<(PathBuf, String)>, String> {
        let target = from.parent().unwrap_or(root).join(value);
        let target = std::fs::canonicalize(&target).map_err(|_| MISSING.to_owned())?;
        if !target.starts_with(root) {
            return Err("hors du dossier de la configuration, non suivi".into());
        }
        Ok(self.read_once(&target)?.map(|text| (target, text)))
    }

    fn finish(mut self, name: &str, current: &TerminalSettings) -> Imported {
        if self.padding != (None, None) {
            let (x, y) = self.padding;
            let x = x.unwrap_or(f64::from(current.padding.0));
            let y = y.unwrap_or(f64::from(current.padding.1));
            self.set("padding", Value::from(vec![number(x), number(y)]));
        }
        if self.more_ignored > 0 {
            self.ignored.push(format!(
                "… et {} autres lignes non reprises",
                self.more_ignored
            ));
        }
        Imported {
            settings: self.settings,
            theme: palette(&self.colors, name),
            ignored: self.ignored,
        }
    }
}

/// Clé ou valeur d'un fichier hostile, raccourcie et sans caractère de contrôle, pour l'aperçu.
fn short(s: &str) -> String {
    const MAX: usize = 48;
    let mut out: String = s
        .chars()
        .take(MAX)
        .map(|c| if c.is_control() { '�' } else { c })
        .collect();
    if s.chars().nth(MAX).is_some() {
        out.push('…');
    }
    out
}

/// `clé = valeur` raccourcies, pour une valeur refusée.
fn kv(key: &str, value: &str) -> String {
    format!("{} = {}", short(key), short(value))
}

/// Nombre fini (`NaN`, `inf` et `1e999` refusés).
fn parse_number(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|n| n.is_finite())
}

/// Nombre JSON : entier sans `.0` quand il l'est.
fn number(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        Value::from(n as i64)
    } else {
        Value::from(n)
    }
}

/// Taille de police ramenée aux bornes de `terminal.font_size` (6 à 72).
fn font_size(n: f64) -> Value {
    number(n.clamp(6.0, 72.0))
}

/// Couleur `#rrggbb` (`#rgb` aussi) ; `#` facultatif quand `bare` (Ghostty).
fn parse_color(value: &str, bare: bool) -> Option<Rgb> {
    let value = value.trim();
    if bare && !value.starts_with('#') {
        return contrast::parse_hex(&format!("#{value}"));
    }
    contrast::parse_hex(value)
}

/// Palette complète depuis les couleurs lues, comme `parse_external` : l'intégrée du mode (déduit
/// du fond, sombre sans fond), puis les couleurs lues ; texte sous le curseur = fond et texte
/// sélectionné = premier plan s'ils manquent. `None` : aucune couleur lue.
fn palette(colors: &Colors, name: &str) -> Option<NamedTheme> {
    if colors.iter().all(Option::is_none) {
        return None;
    }
    let mode = colors[BG].map_or(ThemeMode::Dark, infer_mode);
    let mut p = *builtin(mode).palette;
    for (slot, color) in p.ansi.iter_mut().zip(colors) {
        if let Some(color) = color {
            *slot = *color;
        }
    }
    p.fg = colors[FG].unwrap_or(p.fg);
    p.bg = colors[BG].unwrap_or(p.bg);
    p.cursor = colors[CURSOR].unwrap_or(p.cursor);
    p.cursor_text = colors[CURSOR_TEXT].unwrap_or(p.bg);
    p.selection_bg = colors[SELECTION_BG].unwrap_or(p.selection_bg);
    p.selection_fg = colors[SELECTION_FG].unwrap_or(p.fg);
    Some(NamedTheme {
        name: name.to_owned(),
        mode,
        palette: Arc::new(p),
    })
}

/// Nom de thème sûr comme nom de fichier (`terminal-themes/<nom>.json`) : sans séparateur, ni
/// caractère de contrôle ou réservé sous Windows, ni point en tête, 64 caractères au plus ; vide
/// ou nom de périphérique de Windows (`NUL`, `COM1`…), `fallback`.
pub fn theme_name(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control() && !r#"/\:*?"<>|"#.contains(*c))
        .take(64)
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.').trim();
    // Noms de périphériques de Windows, réservés quelle que soit l'extension (`NUL.json`).
    let stem = cleaned
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    if cleaned.is_empty() || reserved {
        fallback.to_owned()
    } else {
        cleaned.to_owned()
    }
}

/// Lit un fichier ordinaire de `cap` octets au plus, en texte (octets invalides remplacés, BOM
/// retiré). La taille est vérifiée avant la lecture, puis la lecture s'arrête à `cap + 1` octets
/// (un fichier qui grandit entre-temps est refusé aussi).
pub fn read_capped(path: &Path, cap: u64) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("illisible ({e})"))?;
    if !meta.is_file() {
        return Err("pas un fichier ordinaire".into());
    }
    let too_big = || format!("trop gros (plus de {cap} octets)");
    if meta.len() > cap {
        return Err(too_big());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(cap + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("illisible ({e})"))?;
    if bytes.len() as u64 > cap {
        return Err(too_big());
    }
    let text = String::from_utf8_lossy(&bytes);
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned())
}

/// Variables d'environnement, passées aux fonctions de découverte (testables).
pub type Env<'a> = &'a dyn Fn(&str) -> Option<OsString>;

/// Dossier XDG `var`, s'il est défini et absolu ; sinon `default` (spécification XDG).
fn xdg(env: Env, var: &str, default: PathBuf) -> PathBuf {
    env(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lignes malformées, puis octets au hasard (xorshift, graine fixe) : aucune ne doit faire
    /// paniquer un lecteur.
    pub(super) fn hostile_inputs() -> Vec<String> {
        let mut inputs: Vec<String> = [
            "",
            "=",
            "==",
            " = x",
            "palette = 999=#fff",
            "palette = -1=#fff",
            "palette = 5",
            "palette",
            "font-size = 1e999",
            "font-size = NaN",
            "font_size inf",
            "window-padding-x = 1,2,3",
            "window_padding_width 1 2 3 4 5",
            "font-family = \"",
            "font-family = \"\"",
            "\\",
            "\\\n\\",
            "a = 1\r\nb = 2\r\n",
            "\0 = \0",
            "clé = 🎨",
            "background:",
            "background: '",
            "background: \"#fff",
            "'name: x",
            "  - item",
            "\tkey: v",
            "terminal_colors:\n  normal:\n    black: '#000000'\n  bright:",
            "a:\n        b:\n  c: d",
            ": x",
            "include",
            "config-file =",
            "#",
        ]
        .map(str::to_owned)
        .to_vec();
        let alphabet: Vec<char> = "ab=#: \n\r\\\"'-.09f\t\0é{}?/,&*|>".chars().collect();
        let words = [
            "palette",
            "font-family",
            "background",
            "terminal_colors",
            "include",
            "color3",
        ];
        let mut state: u64 = 0x2545_f491_4f6c_dd1d;
        for _ in 0..400 {
            let mut s = String::new();
            for _ in 0..(state % 200) {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                if state.is_multiple_of(9) {
                    s.push_str(words[(state >> 8) as usize % words.len()]);
                } else {
                    s.push(alphabet[(state >> 16) as usize % alphabet.len()]);
                }
            }
            inputs.push(s);
        }
        inputs
    }

    /// Réglages importés relus par `Settings::terminal` : aucun avertissement (valeur refusée ou
    /// ramenée dans ses bornes).
    pub(super) fn read_back(imported: &Imported) -> TerminalSettings {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let table: serde_json::Map<String, Value> = imported.settings.iter().cloned().collect();
        std::fs::write(&path, serde_json::json!({ "terminal": table }).to_string()).unwrap();
        let crate::settings::Loaded::Ok(settings) = crate::settings::load(&path) else {
            panic!("réglages attendus");
        };
        let (terminal, warnings) = settings.terminal();
        assert!(warnings.is_empty(), "{warnings:?}");
        terminal
    }

    #[test]
    fn ignored_is_deduplicated_and_bounded() {
        let mut b = Builder::default();
        for i in 0..(MAX_IGNORED + 10) {
            b.ignore(format!("clé{i}"));
            b.ignore(format!("clé{i}"));
        }
        let imported = b.finish("X", &TerminalSettings::default());
        assert_eq!(imported.ignored.len(), MAX_IGNORED + 1);
        assert_eq!(
            imported.ignored[MAX_IGNORED],
            "… et 20 autres lignes non reprises"
        );
    }

    #[test]
    fn total_bytes_is_a_hard_cap() {
        let dir = tempfile::tempdir().unwrap();
        let mut b = Builder::default();
        // 4 fichiers de 1 Mo atteignent la borne ; le suivant n'est plus lu du tout.
        for i in 0..4 {
            let path = dir.path().join(format!("f{i}"));
            std::fs::write(&path, vec![b'a'; MAX_FILE_BYTES as usize]).unwrap();
            assert!(b.read_once(&path).unwrap().is_some());
        }
        let last = dir.path().join("dernier");
        std::fs::write(&last, "a = 1\n").unwrap();
        assert!(b.read_once(&last).unwrap_err().contains("octets en tout"));
        assert!(b.bytes <= MAX_TOTAL_BYTES, "{} octets lus", b.bytes);
    }

    #[test]
    fn theme_name_is_safe_as_file_name() {
        assert_eq!(theme_name("Solarized Dark", "x"), "Solarized Dark");
        assert_eq!(theme_name("../../etc/passwd", "x"), "etcpasswd");
        assert_eq!(theme_name("..", "Warp"), "Warp");
        assert_eq!(theme_name(" \u{7}a\u{0}b:c*?\n", "x"), "abc");
        assert_eq!(theme_name("C:\\Windows", "x"), "CWindows");
        assert_eq!(theme_name("", "Kitty"), "Kitty");
        assert_eq!(theme_name("nul", "Warp"), "Warp");
        assert_eq!(theme_name("Com7.dark", "Warp"), "Warp");
        assert_eq!(theme_name("Console", "x"), "Console");
        assert_eq!(theme_name(&"é".repeat(500), "x").chars().count(), 64);
    }

    #[test]
    fn read_capped_bounds_and_kinds() {
        let dir = tempfile::tempdir().unwrap();
        let ok = dir.path().join("ok");
        std::fs::write(&ok, b"\xef\xbb\xbfa = 1\n\xff\n").unwrap();
        assert_eq!(read_capped(&ok, 100).unwrap(), "a = 1\n\u{fffd}\n");
        let big = dir.path().join("big");
        std::fs::write(&big, vec![b'a'; 101]).unwrap();
        assert!(read_capped(&big, 100).unwrap_err().contains("trop gros"));
        assert!(
            read_capped(dir.path(), 100)
                .unwrap_err()
                .contains("ordinaire")
        );
        assert!(read_capped(&dir.path().join("absent"), 100).is_err());
    }

    #[test]
    fn short_strips_controls_and_truncates() {
        assert_eq!(short("a\u{1b}[31m"), "a�[31m");
        assert_eq!(short(&"x".repeat(60)).chars().count(), 49);
    }

    #[test]
    fn palette_from_partial_colors() {
        assert_eq!(palette(&[None; 22], "X"), None);
        let mut colors = [None; 22];
        colors[BG] = Some([0xfa; 3]);
        colors[3] = Some([1, 2, 3]);
        let theme = palette(&colors, "X").unwrap();
        // Fond clair : base Tango Light ; texte sous le curseur = fond, sélection = premier plan.
        assert_eq!(theme.mode, ThemeMode::Light);
        let base = *builtin(ThemeMode::Light).palette;
        let p = *theme.palette;
        assert_eq!(
            (p.bg, p.ansi[3], p.ansi[4]),
            ([0xfa; 3], [1, 2, 3], base.ansi[4])
        );
        assert_eq!((p.cursor_text, p.selection_fg), (p.bg, base.fg));
    }
}
