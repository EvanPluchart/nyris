//! Couleurs du terminal : palettes, thèmes nommés (intégrés et fichiers de l'utilisateur),
//! résolution des couleurs empaquetées d'une cellule, contraste minimal.
//!
//! Palettes reprises d'Orca (commit aa011193) : « One Dark » de
//! `src/shared/terminal-themes/popular-dark-core.ts` et « Builtin Tango Light » de
//! `src/shared/terminal-themes/defaults.ts`. Copyright (c) 2026 Lovecast Inc., licence MIT (voir
//! `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`). Le format des fichiers de thème est propre
//! à Nyris.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use gpui::{App, Global};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, ThemeMode, WindowExt as _};
use notify::Watcher as _;
use nyris_protocol::term::{Color, flags, unpack_color};
use nyris_ui::contrast;
use serde_json::Value;
#[cfg(test)]
use serde_json::json;

use super::external_palette::NAME as EXTERNAL;
use crate::menus::{AppSettings, has_root, show_toast};
use crate::settings::{CursorStyle, TerminalSettings};

pub type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TermPalette {
    /// Noir, rouge, vert, jaune, bleu, magenta, cyan, blanc, puis leurs versions vives.
    pub ansi: [Rgb; 16],
    pub fg: Rgb,
    pub bg: Rgb,
    pub cursor: Rgb,
    /// Texte sous le curseur bloc (`cursorAccent` d'Orca).
    pub cursor_text: Rgb,
    pub selection_bg: Rgb,
    pub selection_fg: Rgb,
}

pub const ONE_DARK: TermPalette = TermPalette {
    ansi: [
        [0x28, 0x2c, 0x34],
        [0xe0, 0x6c, 0x75],
        [0x98, 0xc3, 0x79],
        [0xe5, 0xc0, 0x7b],
        [0x61, 0xaf, 0xef],
        [0xc6, 0x78, 0xdd],
        [0x56, 0xb6, 0xc2],
        [0xab, 0xb2, 0xbf],
        [0x5c, 0x63, 0x70],
        [0xe0, 0x6c, 0x75],
        [0x98, 0xc3, 0x79],
        [0xe5, 0xc0, 0x7b],
        [0x61, 0xaf, 0xef],
        [0xc6, 0x78, 0xdd],
        [0x56, 0xb6, 0xc2],
        [0xff, 0xff, 0xff],
    ],
    fg: [0xab, 0xb2, 0xbf],
    bg: [0x28, 0x2c, 0x34],
    cursor: [0x52, 0x8b, 0xff],
    cursor_text: [0x28, 0x2c, 0x34],
    selection_bg: [0x3e, 0x44, 0x51],
    selection_fg: [0xab, 0xb2, 0xbf],
};

pub const TANGO_LIGHT: TermPalette = TermPalette {
    ansi: [
        [0x2e, 0x34, 0x36],
        [0xcc, 0x00, 0x00],
        [0x4e, 0x9a, 0x06],
        [0x8e, 0x77, 0x00],
        [0x34, 0x65, 0xa4],
        [0x75, 0x50, 0x7b],
        [0x05, 0x72, 0x7e],
        [0x6a, 0x6a, 0x6a],
        [0x55, 0x57, 0x53],
        [0xef, 0x29, 0x29],
        [0x1b, 0x7a, 0x1b],
        [0x6d, 0x5a, 0x00],
        [0x20, 0x4a, 0x87],
        [0xad, 0x7f, 0xa8],
        [0x03, 0x4b, 0x50],
        [0x3d, 0x3d, 0x3d],
    ],
    fg: [0x2e, 0x34, 0x34],
    bg: [0xff, 0xff, 0xff],
    cursor: [0x2e, 0x34, 0x34],
    cursor_text: [0xff, 0xff, 0xff],
    selection_bg: [0xac, 0xce, 0xf7],
    selection_fg: [0x2e, 0x34, 0x34],
};

/// Thème du terminal nommé : palette intégrée ou fichier de `terminal-themes/`.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedTheme {
    pub name: String,
    /// Mode visé par le thème (indicatif : `terminal.theme_dark` peut nommer un thème clair).
    pub mode: ThemeMode,
    pub palette: Arc<TermPalette>,
}

/// Palettes intégrées, créées une fois : leur `Arc` reste le même (comparé par `Arc::ptr_eq`).
static BUILTINS: LazyLock<[NamedTheme; 2]> = LazyLock::new(|| {
    [
        NamedTheme {
            name: "One Dark".into(),
            mode: ThemeMode::Dark,
            palette: Arc::new(ONE_DARK),
        },
        NamedTheme {
            name: "Tango Light".into(),
            mode: ThemeMode::Light,
            palette: Arc::new(TANGO_LIGHT),
        },
    ]
});

/// Thème intégré du mode : One Dark en sombre, Tango Light en clair.
pub(crate) fn builtin(mode: ThemeMode) -> &'static NamedTheme {
    &BUILTINS[usize::from(mode == ThemeMode::Light)]
}

/// Thèmes du terminal connus : les intégrés, puis les fichiers valides de `terminal-themes/`, relus
/// à chaque changement du dossier ([`watch_themes`]), et la palette « Externe »
/// ([`super::external_palette`], suivie à part). Global de l'app ; absent (tests), les intégrés.
#[derive(Clone, Debug, PartialEq)]
pub struct TermThemes {
    themes: Vec<NamedTheme>,
    /// « fichier.json : raison », un par fichier ignoré.
    errors: Vec<String>,
    /// Palette « Externe » ; `None` : aucun fichier (l'intégrée du mode la remplace).
    external: Option<NamedTheme>,
    /// Fichier externe refusé (la dernière bonne palette reste).
    external_error: Option<String>,
}

impl Global for TermThemes {}

impl Default for TermThemes {
    fn default() -> Self {
        Self {
            themes: BUILTINS.to_vec(),
            errors: Vec::new(),
            external: None,
            external_error: None,
        }
    }
}

impl TermThemes {
    /// Intégrés, puis les `*.json` de `dir` par ordre de nom de fichier. Un fichier invalide, ou dont
    /// le nom de thème est déjà pris (intégré ou fichier précédent), est ignoré et noté. Dossier
    /// absent : les intégrés seuls.
    pub fn load(dir: &Path) -> Self {
        let mut out = Self::default();
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == ErrorKind::NotFound => return out,
            Err(e) => {
                out.errors.push(format!("{} : {e}", dir.display()));
                return out;
            }
        };
        let mut files: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| is_theme_file(path))
            .collect();
        files.sort();
        for path in files {
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            let theme = read_theme_file(&path)
                .map_err(|e| format!("illisible ({e})"))
                .and_then(|text| parse_theme(&text));
            match theme {
                Ok(theme) if theme.name == EXTERNAL => out.errors.push(format!(
                    "{file} : nom « {EXTERNAL} » réservé à la palette externe, fichier ignoré"
                )),
                Ok(theme) if out.get(&theme.name).is_some() => out.errors.push(format!(
                    "{file} : thème « {} » déjà défini, fichier ignoré",
                    theme.name
                )),
                Ok(theme) => out.themes.push(theme),
                Err(reason) => out.errors.push(format!("{file} : {reason}")),
            }
        }
        out
    }

    /// Thèmes intégrés et de fichiers (sans la palette externe, dont le nom est réservé).
    pub(crate) fn all(&self) -> &[NamedTheme] {
        &self.themes
    }

    pub fn get(&self, name: &str) -> Option<&NamedTheme> {
        let external = self.external.as_ref().filter(|t| t.name == name);
        self.themes.iter().find(|t| t.name == name).or(external)
    }

    /// Lecture de la palette externe ([`super::external_palette::read`]) : `None`, aucun fichier ; une
    /// erreur garde la dernière bonne palette et se signale.
    pub(crate) fn set_external(&mut self, read: Option<Result<NamedTheme, String>>) {
        match read {
            None => (self.external, self.external_error) = (None, None),
            Some(Ok(theme)) => (self.external, self.external_error) = (Some(theme), None),
            Some(Err(reason)) => self.external_error = Some(reason),
        }
    }

    /// Mêmes thèmes de fichiers, palette externe de `other` (deux sources suivies à part).
    fn with_external_of(mut self, other: Option<&Self>) -> Self {
        if let Some(other) = other {
            self.external.clone_from(&other.external);
            self.external_error.clone_from(&other.external_error);
        }
        self
    }

    /// Palette choisie par `terminal.theme_dark` ou `terminal.theme_light` selon `mode` ; nom
    /// inconnu : l'intégrée du mode (signalée par [`TermThemes::problems`]).
    pub fn palette(&self, mode: ThemeMode, settings: &TerminalSettings) -> Arc<TermPalette> {
        let name = match mode {
            ThemeMode::Dark => &settings.theme_dark,
            ThemeMode::Light => &settings.theme_light,
        };
        self.get(name).unwrap_or(builtin(mode)).palette.clone()
    }

    /// À signaler en toast : fichiers ignorés, puis noms de thème inconnus des réglages
    /// (« Externe » sans fichier n'en est pas un : l'intégrée la remplace sans bruit).
    pub fn problems(&self, settings: &TerminalSettings) -> Vec<String> {
        let mut out = self.errors.clone();
        // Fichier externe refusé : signalé seulement à qui a choisi « Externe ».
        if settings.theme_dark == EXTERNAL || settings.theme_light == EXTERNAL {
            out.extend(self.external_error.clone());
        }
        for (mode, key, name) in [
            (ThemeMode::Dark, "theme_dark", &settings.theme_dark),
            (ThemeMode::Light, "theme_light", &settings.theme_light),
        ] {
            if name != EXTERNAL && self.get(name).is_none() {
                out.push(format!(
                    "terminal.{key} : thème « {name} » inconnu, « {} » utilisé",
                    builtin(mode).name
                ));
            }
        }
        out
    }
}

/// Palette d'une vue : mode de l'app, réglages `settings`, thèmes connus ([`TermThemes::palette`]).
pub fn term_palette(settings: &TerminalSettings, cx: &App) -> Arc<TermPalette> {
    static FALLBACK: LazyLock<TermThemes> = LazyLock::new(TermThemes::default);
    cx.try_global::<TermThemes>()
        .unwrap_or(&FALLBACK)
        .palette(cx.theme().mode, settings)
}

/// Fichier de thème : `{ "name", "mode": "dark" | "light", "foreground", "background", "cursor",
/// "cursor_text"?, "selection_background", "selection_foreground"?, "ansi": [16 × "#rrggbb"] }`.
/// `cursor_text` vaut le fond par défaut, `selection_foreground` le premier plan. Les couleurs
/// s'écrivent `#rrggbb` (`#rgb` et `#rrggbbff` sont aussi lus) ; les autres clés sont ignorées.
/// L'erreur, en français, nomme la clé fautive.
pub fn parse_theme(json: &str) -> Result<NamedTheme, String> {
    // Certains éditeurs écrivent un BOM UTF-8, que `serde_json` refuse.
    let json = json.strip_prefix('\u{feff}').unwrap_or(json);
    let Ok(Value::Object(map)) = serde_json::from_str(json) else {
        return Err("JSON invalide ou racine qui n'est pas un objet".into());
    };
    let invalid =
        |key: &str, _: &Value| format!("« {key} » : couleur invalide, « #rrggbb » attendue");
    let hex = |v: &Value| v.as_str().and_then(contrast::parse_hex);
    let optional = |key: &str| match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => hex(v).map(Some).ok_or_else(|| invalid(key, v)),
    };
    let required = |key: &str| optional(key)?.ok_or_else(|| format!("« {key} » manquante"));
    let name = match map.get("name").and_then(Value::as_str).map(str::trim) {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => return Err("« name » : nom non vide attendu".into()),
    };
    let mode = match map.get("mode").and_then(Value::as_str) {
        Some("dark") => ThemeMode::Dark,
        Some("light") => ThemeMode::Light,
        _ => return Err("« mode » : « dark » ou « light » attendu".into()),
    };
    let Some(list) = map
        .get("ansi")
        .and_then(Value::as_array)
        .filter(|list| list.len() == 16)
    else {
        return Err("« ansi » : tableau de 16 couleurs attendu".into());
    };
    let mut ansi = [[0; 3]; 16];
    for (i, (slot, v)) in ansi.iter_mut().zip(list).enumerate() {
        *slot = hex(v).ok_or_else(|| invalid(&format!("ansi[{i}]"), v))?;
    }
    let fg = required("foreground")?;
    let bg = required("background")?;
    let palette = TermPalette {
        ansi,
        fg,
        bg,
        cursor: required("cursor")?,
        cursor_text: optional("cursor_text")?.unwrap_or(bg),
        selection_bg: required("selection_background")?,
        selection_fg: optional("selection_foreground")?.unwrap_or(fg),
    };
    Ok(NamedTheme {
        name,
        mode,
        palette: Arc::new(palette),
    })
}

/// Fichier de thème de `palette` au format de [`parse_theme`], toutes clés écrites (`cursor_text` et
/// `selection_foreground` comprises) : `parse_theme(&to_json(t)) == t`.
pub fn to_json(theme: &NamedTheme) -> String {
    let hex = |[r, g, b]: Rgb| format!("#{r:02x}{g:02x}{b:02x}");
    let p = &theme.palette;
    let mode = match theme.mode {
        ThemeMode::Light => "light",
        ThemeMode::Dark => "dark",
    };
    let file = serde_json::json!({
        "name": theme.name,
        "mode": mode,
        "foreground": hex(p.fg),
        "background": hex(p.bg),
        "cursor": hex(p.cursor),
        "cursor_text": hex(p.cursor_text),
        "selection_background": hex(p.selection_bg),
        "selection_foreground": hex(p.selection_fg),
        "ansi": p.ansi.map(hex),
    });
    serde_json::to_string_pretty(&file).unwrap_or_default()
}

/// Plafond d'un fichier de thème lu (un thème tient en quelques Ko ; 256 Kio laissent de la marge
/// aux commentaires) : la lecture se fait sur le thread UI, parfois sur un fichier d'un tiers.
const MAX_THEME_FILE: u64 = 256 * 1024;

/// Lit un fichier de thème (`terminal-themes/`, palette externe) : fichier ordinaire seulement,
/// lien suivi (jamais une FIFO ni un périphérique, qui bloqueraient ou ne finiraient pas), au plus
/// [`MAX_THEME_FILE`] octets. Fichier absent : `NotFound`. L'erreur ne cite jamais le contenu.
pub(crate) fn read_theme_file(path: &Path) -> std::io::Result<String> {
    use std::io::{Error, Read as _};
    let regular = |meta: std::fs::Metadata| {
        if !meta.is_file() {
            return Err(Error::other("pas un fichier ordinaire"));
        }
        if meta.len() > MAX_THEME_FILE {
            return Err(too_big());
        }
        Ok(())
    };
    // Avant l'ouverture : ouvrir une FIFO sans écrivain bloquerait.
    regular(std::fs::metadata(path)?)?;
    let file = std::fs::File::open(path)?;
    // ponytail: lien remplacé entre les deux appels par une FIFO : l'ouverture bloquerait ; il
    // faudrait `O_NONBLOCK` (dépendance `libc`) si ce cas se présente.
    regular(file.metadata()?)?;
    let mut text = String::new();
    // Fichier qui grandit pendant la lecture : jamais plus du plafond en mémoire.
    file.take(MAX_THEME_FILE + 1).read_to_string(&mut text)?;
    if text.len() as u64 > MAX_THEME_FILE {
        return Err(too_big());
    }
    Ok(text)
}

fn too_big() -> std::io::Error {
    std::io::Error::other(format!(
        "fichier trop gros, {} Kio au plus",
        MAX_THEME_FILE / 1024
    ))
}

/// Texte du toast : au plus [`TOAST_LINES`] problèmes de [`TOAST_LINE_CHARS`] caractères chacun.
const TOAST_LINES: usize = 10;
const TOAST_LINE_CHARS: usize = 200;

fn toast_text(problems: &[String]) -> String {
    let mut lines: Vec<String> = problems
        .iter()
        .take(TOAST_LINES)
        .map(|p| match p.char_indices().nth(TOAST_LINE_CHARS) {
            Some((cut, _)) => format!("{}…", &p[..cut]),
            None => p.clone(),
        })
        .collect();
    if problems.len() > TOAST_LINES {
        lines.push(format!("… et {} autres", problems.len() - TOAST_LINES));
    }
    lines.join("\n")
}

fn is_theme_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
}

/// Délai laissé aux enregistrements en rafale (éditeur qui écrit puis renomme) avant de relire.
const DEBOUNCE: Duration = Duration::from_millis(100);

/// Charge les thèmes de `dir` (global [`TermThemes`]) et les relit à chaque changement. Le dossier
/// est surveillé, pas les fichiers (un éditeur remplace un fichier par renommage), et créé s'il
/// manque. Surveillance impossible : thèmes lus au lancement seulement, erreur au journal.
pub fn watch_themes(dir: PathBuf, cx: &mut App) {
    let (tx, rx) = async_channel::bounded(1);
    let watcher = start_watching(&dir, tx)
        .inspect_err(|e| tracing::error!("surveillance de {} : {e}", dir.display()))
        .ok();
    reload_on(dir, rx, watcher, cx);
}

fn start_watching(dir: &Path, tx: Sender<()>) -> notify::Result<notify::RecommendedWatcher> {
    std::fs::create_dir_all(dir)?;
    let mut watcher = notify::recommended_watcher(move |event| forward(event, &tx))?;
    watcher.watch(dir, notify::RecursiveMode::NonRecursive)?;
    Ok(watcher)
}

/// Rappel du watcher (thread du système) : signale un événement qui touche un fichier de thème.
pub(crate) fn forward(event: notify::Result<notify::Event>, tx: &Sender<()>) {
    match event {
        Ok(event) if concerns(&event) => {
            let _ = tx.try_send(());
        }
        Ok(_) => {}
        Err(e) => tracing::error!("surveillance des thèmes du terminal : {e}"),
    }
}

/// Création, modification, suppression ou renommage d'un `*.json` ; un rescan (événements perdus)
/// ou un événement sans chemin comptent aussi. Lire un fichier (`Access`) ne compte pas.
fn concerns(event: &notify::Event) -> bool {
    use notify::EventKind::{Any, Create, Modify, Remove};
    let kind = matches!(event.kind, Any | Create(_) | Modify(_) | Remove(_));
    let path = event.paths.is_empty() || event.paths.iter().any(|p| is_theme_file(p));
    event.need_rescan() || (kind && path)
}

/// Pose les thèmes de `dir`, puis les relit après chaque signal de `rx` (anti-rebond de
/// [`DEBOUNCE`], sur le thread UI). Les vues observent le global : elles repeignent quand il change.
/// `watcher` vit autant que la boucle.
pub(crate) fn reload_on(
    dir: PathBuf,
    rx: Receiver<()>,
    watcher: Option<notify::RecommendedWatcher>,
    cx: &mut App,
) {
    let themes = TermThemes::load(&dir).with_external_of(cx.try_global());
    cx.set_global(themes);
    cx.spawn(async move |cx| {
        let _watcher = watcher;
        while rx.recv().await.is_ok() {
            cx.background_executor().timer(DEBOUNCE).await;
            // Rafale : une seule relecture pour tous les événements arrivés pendant l'attente.
            while rx.try_recv().is_ok() {}
            cx.update(|cx| {
                // Rien de changé (métadonnées touchées) : ni repeinture ni toast.
                if reload_now(&dir, cx) {
                    report(cx);
                }
            });
        }
    })
    .detach();
}

/// Relit `dir` tout de suite (l'import vient d'y écrire : le thème doit être connu avant que les
/// vues le cherchent, pas après l'anti-rebond du watcher). Vrai : les thèmes ont changé (global
/// reposé, les vues repeignent).
pub(crate) fn reload_now(dir: &Path, cx: &mut App) -> bool {
    let themes = TermThemes::load(dir).with_external_of(cx.try_global());
    let changed = cx.try_global::<TermThemes>() != Some(&themes);
    if changed {
        cx.set_global(themes);
    }
    changed
}

/// Problèmes actuels ([`TermThemes::problems`]) selon les réglages de l'app.
pub(crate) fn problems(cx: &App) -> Vec<String> {
    let settings = cx
        .try_global::<AppSettings>()
        .map(|s| s.settings.terminal().0)
        .unwrap_or_default();
    cx.try_global::<TermThemes>()
        .map(|t| t.problems(&settings))
        .unwrap_or_default()
}

/// Identifie le toast des thèmes : un nouveau remplace l'ancien.
struct ThemesToast;

/// Toast des problèmes de thèmes (fichiers ignorés, noms inconnus), sans fermeture automatique ;
/// aucun problème : celui d'une lecture précédente est retiré. Au lancement et à chaque relecture.
pub fn report(cx: &mut App) {
    let problems = problems(cx);
    if problems.is_empty() {
        for window in cx.windows() {
            // Sans `Root`, retirer un toast panique.
            if has_root(window, cx) {
                let _ = window.update(cx, |_, window, cx| {
                    window.remove_notification::<ThemesToast>(cx)
                });
            }
        }
        return;
    }
    let s = if problems.len() == 1 { "" } else { "s" };
    show_toast(
        Notification::warning(toast_text(&problems))
            .title(format!(
                "Thèmes du terminal : {} problème{s}",
                problems.len()
            ))
            .autohide(false)
            .id::<ThemesToast>(),
        cx,
    );
}

/// Fichier de thème valide, sombre, de premier plan `fg` (tests).
#[cfg(test)]
pub(crate) fn test_theme_file(name: &str, fg: &str) -> String {
    json!({
        "name": name,
        "mode": "dark",
        "foreground": fg,
        "background": "#000000",
        "cursor": "#ffffff",
        "selection_background": "#333333",
        "ansi": vec!["#010101"; 16],
    })
    .to_string()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorOpts {
    pub bold_is_bright: bool,
    /// Rapport WCAG minimal du texte sur son fond ; `<= 1` : aucune correction.
    pub min_contrast: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnderlineKind {
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellStyle {
    pub fg: Rgb,
    pub bg: Rgb,
    pub bold: bool,
    pub italic: bool,
    pub underline: Option<UnderlineKind>,
    /// Couleur du soulignement (SGR 58) ; `None` : celle du texte.
    pub underline_color: Option<Rgb>,
    pub strike: bool,
}

/// Couleur nommée du premier plan par défaut, du fond, et premier plan atténué (numéros alacritty).
const FG: u16 = 256;
const BG: u16 = 257;
const CURSOR: u16 = 258;
const DIM_BLACK: u16 = 259;
const DIM_WHITE: u16 = 266;
const BRIGHT_FG: u16 = 267;
const DIM_FG: u16 = 268;

/// Style d'une cellule : couleurs empaquetées (`fg`, `bg`, soulignement SGR 58) et bits de
/// `nyris_protocol::term::flags` résolus contre la palette et les surcharges OSC 4/10/11/12 du
/// programme (clés = numéros alacritty, qui priment).
pub fn resolve(
    fg: u32,
    bg: u32,
    underline: Option<u32>,
    flags: u32,
    p: &TermPalette,
    overrides: &HashMap<u16, Rgb>,
    opts: ColorOpts,
) -> CellStyle {
    let has = |bit: u32| flags & bit != 0;
    let mut fg_color = color(fg).unwrap_or(Color::Named(FG));
    // Gras en couleurs vives : ANSI 0–7 → 8–15 (nommées comme indexées, comme alacritty).
    if opts.bold_is_bright && has(flags::BOLD) && !has(flags::DIM) {
        fg_color = match fg_color {
            Color::Named(n) if n < 8 => Color::Named(n + 8),
            Color::Indexed(i) if i < 8 => Color::Indexed(i + 8),
            other => other,
        };
    }
    let mut fg_rgb = rgb(fg_color, p, overrides, p.fg);
    // Gras + atténué avec le gras en vif : une couleur de palette garde sa teinte normale (ni vive
    // ni atténuée), comme alacritty ; le premier plan par défaut (sans version vive) et le RVB
    // restent atténués.
    let bold_cancels_dim = opts.bold_is_bright
        && has(flags::BOLD)
        && !matches!(fg_color, Color::Rgb(_) | Color::Named(FG));
    if has(flags::DIM) && !bold_cancels_dim {
        fg_rgb = dim(fg_rgb);
    }
    let mut bg_rgb = rgb(color(bg).unwrap_or(Color::Named(BG)), p, overrides, p.bg);
    if has(flags::INVERSE) {
        std::mem::swap(&mut fg_rgb, &mut bg_rgb);
    }
    let hidden = has(flags::HIDDEN);
    if hidden {
        // Jamais de correction de contraste ici : elle rendrait le texte caché lisible.
        fg_rgb = bg_rgb;
    } else {
        fg_rgb = ensure_contrast(fg_rgb, bg_rgb, opts.min_contrast);
    }
    // Du plus précis au plus général : un style de soulignement l'emporte sur le simple.
    let underline_kind = [
        (flags::UNDERCURL, UnderlineKind::Curly),
        (flags::DOUBLE_UNDERLINE, UnderlineKind::Double),
        (flags::DOTTED_UNDERLINE, UnderlineKind::Dotted),
        (flags::DASHED_UNDERLINE, UnderlineKind::Dashed),
        (flags::UNDERLINE, UnderlineKind::Single),
    ]
    .into_iter()
    .find_map(|(bit, kind)| has(bit).then_some(kind));
    CellStyle {
        fg: fg_rgb,
        bg: bg_rgb,
        bold: has(flags::BOLD),
        italic: has(flags::ITALIC),
        underline: underline_kind,
        underline_color: underline
            .filter(|_| !hidden)
            .and_then(color)
            .map(|c| rgb(c, p, overrides, p.fg)),
        strike: has(flags::STRIKEOUT),
    }
}

/// Couleur empaquetée d'une cellule ; `None` si son type est inconnu (octet de poids fort > 2) ou si
/// c'est une nommée hors palette (au-delà de 268, ou sur plus de 16 bits) : `unpack_color` en tirerait
/// une couleur d'index voisin (`0x0300_0001` → rouge). L'appelant prend alors la couleur par défaut
/// du plan (nommée 256 ou 257, surcharges OSC 10/11 comprises ; « celle du texte » pour le
/// soulignement), jamais un accès hors bornes (report 14).
fn color(packed: u32) -> Option<Color> {
    match (packed >> 24, unpack_color(packed)) {
        (1 | 2, c) => Some(c),
        (0, Color::Named(n)) if packed <= u32::from(DIM_FG) => Some(Color::Named(n)),
        _ => None,
    }
}

/// Couleur dépaquetée → RVB. `default` sert aux couleurs nommées hors palette.
fn rgb(color: Color, p: &TermPalette, overrides: &HashMap<u16, Rgb>, default: Rgb) -> Rgb {
    let index = match color {
        Color::Rgb(rgb) => return rgb,
        Color::Indexed(i) => u16::from(i),
        Color::Named(n) => n,
    };
    if let Some(&rgb) = overrides.get(&index) {
        return rgb;
    }
    match index {
        0..=15 => p.ansi[usize::from(index)],
        16..=231 => {
            let i = index - 16;
            let level = |v: u16| if v == 0 { 0 } else { (55 + v * 40) as u8 };
            [level(i / 36), level(i / 6 % 6), level(i % 6)]
        }
        232..=255 => [(8 + (index - 232) * 10) as u8; 3],
        FG => p.fg,
        BG => p.bg,
        CURSOR => p.cursor,
        DIM_BLACK..=DIM_WHITE => dim(rgb(Color::Named(index - DIM_BLACK), p, overrides, default)),
        // La palette n'a pas de premier plan vif distinct : alacritty retombe aussi sur le premier plan.
        BRIGHT_FG => rgb(Color::Named(FG), p, overrides, default),
        DIM_FG => dim(rgb(Color::Named(FG), p, overrides, default)),
        _ => default,
    }
}

/// Deux tiers de l'intensité, canal par canal (comme les couleurs atténuées d'alacritty).
fn dim(rgb: Rgb) -> Rgb {
    rgb.map(|c| ((u16::from(c) * 2 + 1) / 3) as u8)
}

/// Contraste minimal automatique : 3 sur un fond sombre (luminance relative < 0,5), 4,5 sur un fond
/// clair (comme Orca).
pub fn min_contrast_auto(bg: Rgb) -> f32 {
    if contrast::luminance(bg) < 0.5 {
        3.0
    } else {
        4.5
    }
}

/// Éclaircit ou assombrit `fg` (mélange vers le blanc ou le noir) juste assez pour atteindre le rapport
/// `min` sur `bg`. Sens tenté d'abord : celui qui éloigne `fg` de `bg` ; s'il ne suffit pas, l'autre ;
/// si aucun ne suffit, l'extrême le plus contrasté. `min <= 1` (ou déjà atteint) : `fg` inchangé.
pub fn ensure_contrast(fg: Rgb, bg: Rgb, min: f32) -> Rgb {
    if min <= 1.0 || contrast::ratio(fg, bg) >= min {
        return fg;
    }
    const WHITE: Rgb = [0xff; 3];
    const BLACK: Rgb = [0; 3];
    let lighter_first = contrast::luminance(fg) >= contrast::luminance(bg);
    let order = if lighter_first {
        [WHITE, BLACK]
    } else {
        [BLACK, WHITE]
    };
    for target in order {
        if contrast::ratio(target, bg) < min {
            continue;
        }
        // Plus petite part de `target` qui atteint le rapport (recherche dichotomique sur 0–255).
        let (mut lo, mut hi) = (0u8, 255u8);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if contrast::ratio(contrast::blend((target, mid), fg), bg) >= min {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        return contrast::blend((target, lo), fg);
    }
    if contrast::ratio(WHITE, bg) >= contrast::ratio(BLACK, bg) {
        WHITE
    } else {
        BLACK
    }
}

/// Curseur affiché : la forme et le clignotement posés par le programme (DECSCUSR, `set` : bit
/// `cursor_style_set` du démon) l'emportent, sinon ceux des réglages. Formes du démon : 0 bloc,
/// 1 souligné, 2 barre, 3 bloc creux, 4 caché (les deux derniers ne viennent pas de DECSCUSR : bloc).
pub fn effective_cursor(
    style: CursorStyle,
    blink: bool,
    shape: u32,
    blinking: bool,
    set: bool,
) -> (CursorStyle, bool) {
    if !set {
        return (style, blink);
    }
    let style = match shape {
        1 => CursorStyle::Underline,
        2 => CursorStyle::Bar,
        _ => CursorStyle::Block,
    };
    (style, blinking)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMED_FG: u32 = 256;
    const NAMED_BG: u32 = 257;

    fn opts() -> ColorOpts {
        ColorOpts {
            bold_is_bright: true,
            min_contrast: 1.0,
        }
    }

    fn style(fg: u32, bg: u32, flags: u32) -> CellStyle {
        resolve(fg, bg, None, flags, &ONE_DARK, &HashMap::new(), opts())
    }

    fn indexed(i: u8) -> u32 {
        0x0100_0000 | u32::from(i)
    }

    fn hex(s: &str) -> Rgb {
        contrast::parse_hex(s).unwrap()
    }

    #[test]
    fn palettes_match_orca() {
        assert_eq!(ONE_DARK.bg, hex("#282c34"));
        assert_eq!(ONE_DARK.ansi[1], hex("#e06c75"));
        assert_eq!(ONE_DARK.ansi[15], hex("#ffffff"));
        assert_eq!(TANGO_LIGHT.bg, hex("#ffffff"));
        assert_eq!(TANGO_LIGHT.fg, hex("#2e3434"));
        assert_eq!(TANGO_LIGHT.ansi[3], hex("#8e7700"));
        let themes = TermThemes::default();
        let defaults = TerminalSettings::default();
        assert_eq!(*themes.palette(ThemeMode::Dark, &defaults), ONE_DARK);
        assert_eq!(*themes.palette(ThemeMode::Light, &defaults), TANGO_LIGHT);
        // Les réglages par défaut nomment les intégrées : rien à signaler.
        assert!(themes.problems(&defaults).is_empty());
    }

    /// Fichier `essai.json` de `test_theme_file`, avec `edit` appliqué à son JSON.
    fn edited(edit: impl FnOnce(&mut serde_json::Map<String, Value>)) -> String {
        let Ok(Value::Object(mut map)) = serde_json::from_str(&test_theme_file("Essai", "#112233"))
        else {
            unreachable!()
        };
        edit(&mut map);
        Value::Object(map).to_string()
    }

    #[test]
    fn theme_file_parses() {
        // Nom rogné, BOM d'éditeur accepté.
        let file = format!("\u{feff}{}", test_theme_file(" Essai ", "#112233"));
        let theme = parse_theme(&file).unwrap();
        assert_eq!(
            (theme.name.as_str(), theme.mode),
            ("Essai", ThemeMode::Dark)
        );
        let p = *theme.palette;
        assert_eq!(p.fg, [0x11, 0x22, 0x33]);
        assert_eq!(p.bg, [0; 3]);
        assert_eq!(p.cursor, [0xff; 3]);
        assert_eq!(p.selection_bg, [0x33; 3]);
        assert_eq!(p.ansi, [[1; 3]; 16]);
        // Facultatives : texte sous le curseur = fond, texte sélectionné = premier plan.
        assert_eq!((p.cursor_text, p.selection_fg), (p.bg, p.fg));
        let theme = parse_theme(&edited(|m| {
            m.insert("cursor_text".into(), "#abcdef".into());
            m.insert("selection_foreground".into(), "#fedcba".into());
            m.insert("mode".into(), "light".into());
            m.insert("inconnue".into(), 42.into());
        }))
        .unwrap();
        assert_eq!(theme.mode, ThemeMode::Light);
        assert_eq!(
            (theme.palette.cursor_text, theme.palette.selection_fg),
            ([0xab, 0xcd, 0xef], [0xfe, 0xdc, 0xba])
        );
    }

    #[test]
    fn theme_json_round_trip() {
        let mut distinct = TermPalette {
            ansi: [[0; 3]; 16],
            fg: [0xf0, 0xe1, 0xd2],
            bg: [0x01, 0x02, 0x03],
            cursor: [0xc0, 0xff, 0xee],
            cursor_text: [0x0a, 0x0b, 0x0c],
            selection_bg: [0x44, 0x55, 0x66],
            selection_fg: [0x77, 0x88, 0x99],
        };
        for (i, c) in distinct.ansi.iter_mut().enumerate() {
            *c = [i as u8, 0x80 + i as u8, 0xff - i as u8];
        }
        let themes = [
            builtin(ThemeMode::Dark).clone(),
            builtin(ThemeMode::Light).clone(),
            NamedTheme {
                name: "Distincte « é »".into(),
                mode: ThemeMode::Light,
                palette: Arc::new(distinct),
            },
        ];
        for theme in themes {
            let json = to_json(&theme);
            assert_eq!(parse_theme(&json).as_ref(), Ok(&theme), "{json}");
        }
    }

    #[test]
    fn theme_file_rejects_bad_color() {
        let err =
            |edit: fn(&mut serde_json::Map<String, Value>)| parse_theme(&edited(edit)).unwrap_err();
        // La clé est nommée, la valeur fautive (contenu du fichier) jamais citée.
        let bad_ansi = err(|m| m["ansi"][3] = "#zz0000".into());
        assert!(
            bad_ansi.contains("ansi[3]") && !bad_ansi.contains("#zz0000"),
            "{bad_ansi}"
        );
        let bad_fg = err(|m| m["foreground"] = "rouge".into());
        assert!(
            bad_fg.contains("foreground") && !bad_fg.contains("rouge"),
            "{bad_fg}"
        );
        assert!(err(|m| drop(m.insert("cursor_text".into(), 12.into()))).contains("cursor_text"));
        assert!(err(|m| drop(m.remove("cursor"))).contains("cursor"));
        assert!(err(|m| drop(m["ansi"].as_array_mut().unwrap().pop())).contains("ansi"));
        assert!(err(|m| m["mode"] = "auto".into()).contains("mode"));
        assert!(err(|m| m["name"] = " ".into()).contains("name"));
        assert!(parse_theme("[]").is_err());
        assert!(parse_theme("{").is_err());
    }

    fn settings(dark: &str, light: &str) -> TerminalSettings {
        TerminalSettings {
            theme_dark: dark.into(),
            theme_light: light.into(),
            ..Default::default()
        }
    }

    #[test]
    fn setting_selects_named_theme() {
        let dir = tempfile::tempdir().unwrap();
        let write = |file: &str, text: &str| std::fs::write(dir.path().join(file), text).unwrap();
        write("essai.json", &test_theme_file("Essai", "#112233"));
        write("autre.JSON", &test_theme_file("Autre", "#445566"));
        write("cassé.json", &test_theme_file("Cassé", "rouge"));
        write("doublon.json", &test_theme_file("One Dark", "#778899"));
        write("notes.txt", "pas un thème");
        let themes = TermThemes::load(dir.path());

        let chosen = settings("Essai", "Autre");
        assert_eq!(
            themes.palette(ThemeMode::Dark, &chosen).fg,
            [0x11, 0x22, 0x33]
        );
        // Un thème sombre peut servir en mode clair : le nom l'emporte.
        assert_eq!(
            themes.palette(ThemeMode::Light, &chosen).fg,
            [0x44, 0x55, 0x66]
        );
        // Défauts : les intégrées, toujours le même `Arc` (pas de repeinture inutile).
        let defaults = TerminalSettings::default();
        let dark = themes.palette(ThemeMode::Dark, &defaults);
        assert!(Arc::ptr_eq(&dark, &builtin(ThemeMode::Dark).palette));
        assert_eq!(*dark, ONE_DARK, "un fichier ne remplace pas une intégrée");
        // Fichiers ignorés : nommés avec leur raison.
        let problems = themes.problems(&defaults);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].starts_with("cassé.json : ") && problems[0].contains("foreground"));
        assert!(problems[1].starts_with("doublon.json : ") && problems[1].contains("One Dark"));
        assert_eq!(themes.problems(&chosen), problems);
    }

    #[test]
    fn unknown_theme_falls_back() {
        let themes =
            TermThemes::load(&std::path::Path::new("/nonexistent").join("terminal-themes"));
        assert_eq!(themes, TermThemes::default());
        let absent = settings("Absent", "Absent aussi");
        let dark = themes.palette(ThemeMode::Dark, &absent);
        assert!(Arc::ptr_eq(&dark, &builtin(ThemeMode::Dark).palette));
        assert_eq!(*themes.palette(ThemeMode::Light, &absent), TANGO_LIGHT);
        assert_eq!(
            themes.problems(&absent),
            [
                "terminal.theme_dark : thème « Absent » inconnu, « One Dark » utilisé",
                "terminal.theme_light : thème « Absent aussi » inconnu, « Tango Light » utilisé",
            ]
        );
    }

    /// Lecture gardée : fichier trop gros, dossier ou FIFO refusés sans bloquer ni citer le contenu ;
    /// les autres thèmes du dossier se chargent.
    #[test]
    fn theme_file_read_is_guarded() {
        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("gros.json");
        let filler = "x".repeat(MAX_THEME_FILE as usize);
        std::fs::write(&big, format!("{{\"name\": \"{filler}\"}}")).unwrap();
        let err = read_theme_file(&big).unwrap_err().to_string();
        assert!(err.contains("trop gros") && !err.contains("xxx"), "{err}");
        let at_limit = dir.path().join("juste.json");
        std::fs::write(&at_limit, "x".repeat(MAX_THEME_FILE as usize)).unwrap();
        assert_eq!(
            read_theme_file(&at_limit).unwrap().len(),
            MAX_THEME_FILE as usize
        );
        std::fs::remove_file(&at_limit).unwrap();

        let folder = dir.path().join("dossier.json");
        std::fs::create_dir(&folder).unwrap();
        let err = read_theme_file(&folder).unwrap_err().to_string();
        assert!(err.contains("pas un fichier ordinaire"), "{err}");
        assert_eq!(
            read_theme_file(&dir.path().join("absent.json"))
                .unwrap_err()
                .kind(),
            ErrorKind::NotFound
        );
        #[cfg(unix)]
        {
            let fifo = dir.path().join("fifo.json");
            let made = std::process::Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .unwrap();
            assert!(made.success());
            // Ouvrir une FIFO sans écrivain bloquerait : refusée avant l'ouverture.
            let err = read_theme_file(&fifo).unwrap_err().to_string();
            assert!(err.contains("pas un fichier ordinaire"), "{err}");
        }

        std::fs::write(dir.path().join("ok.json"), test_theme_file("Ok", "#c0d0e0")).unwrap();
        let themes = TermThemes::load(dir.path());
        assert!(themes.get("Ok").is_some());
        let errors = themes.problems(&settings("One Dark", "Tango Light"));
        assert_eq!(errors.len(), if cfg!(unix) { 3 } else { 2 }, "{errors:?}");
        assert!(errors.iter().all(|e| !e.contains("xxx")), "{errors:?}");
    }

    /// Toast plafonné : dix lignes de 200 caractères au plus, puis le compte du reste.
    #[test]
    fn toast_text_is_capped() {
        let problems: Vec<String> = (0..25)
            .map(|i| format!("{i} {}", "é".repeat(500)))
            .collect();
        let text = toast_text(&problems);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), TOAST_LINES + 1, "{text}");
        assert!(
            lines
                .iter()
                .all(|l| l.chars().count() <= TOAST_LINE_CHARS + 1)
        );
        assert!(lines[0].ends_with('…'));
        assert_eq!(lines[TOAST_LINES], "… et 15 autres");
        assert_eq!(toast_text(&["court".into()]), "court");
    }

    /// Relire `terminal-themes/` garde la palette « Externe » (même `Arc`, pas de repeinture) ; un
    /// fichier qui prend ce nom est refusé.
    #[test]
    fn dir_reload_keeps_external() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("externe.json"),
            test_theme_file(EXTERNAL, "#c0d0e0"),
        )
        .unwrap();
        let mut old = TermThemes::default();
        old.set_external(Some(Ok(NamedTheme {
            name: EXTERNAL.into(),
            mode: ThemeMode::Light,
            palette: Arc::new(TANGO_LIGHT),
        })));
        let themes = TermThemes::load(dir.path()).with_external_of(Some(&old));
        let kept = |t: &TermThemes| t.get(EXTERNAL).unwrap().palette.clone();
        assert!(Arc::ptr_eq(&kept(&themes), &kept(&old)));
        assert_eq!(
            themes.problems(&settings(EXTERNAL, EXTERNAL)),
            ["externe.json : nom « Externe » réservé à la palette externe, fichier ignoré"]
        );
    }

    /// Relire le dossier lit ses fichiers (`Access`) : jamais de relecture en boucle ; un autre fichier
    /// ne compte pas ; des événements perdus, si.
    #[test]
    fn concerns_only_theme_files() {
        use notify::EventKind::{Access, Modify};
        use notify::event::{AccessKind, AccessMode, ModifyKind};
        let event = |kind, path: &str| notify::Event::new(kind).add_path(path.into());
        let read = Access(AccessKind::Close(AccessMode::Read));
        assert!(!concerns(&event(read, "/t/essai.json")));
        assert!(!concerns(&event(Modify(ModifyKind::Any), "/t/notes.txt")));
        assert!(concerns(&event(Modify(ModifyKind::Any), "/t/essai.json")));
        let rescan =
            notify::Event::new(Access(AccessKind::Any)).set_flag(notify::event::Flag::Rescan);
        assert!(concerns(&rescan));
    }

    #[test]
    fn indexed_cube_and_grays() {
        let fg = |i| style(indexed(i), NAMED_BG, 0).fg;
        assert_eq!(fg(16), hex("#000000"));
        assert_eq!(fg(196), hex("#ff0000"));
        assert_eq!(fg(231), hex("#ffffff"));
        assert_eq!(fg(232), hex("#080808"));
        assert_eq!(fg(255), hex("#eeeeee"));
        // 0–15 indexées = ANSI de la palette ; RVB direct gardé.
        assert_eq!(fg(1), ONE_DARK.ansi[1]);
        assert_eq!(style(0x0212_3456, NAMED_BG, 0).fg, [0x12, 0x34, 0x56]);
        // Nommée inconnue (non bornée par `unpack_color`) : premier plan / fond par défaut.
        let odd = style(0xffff, 0xffff, 0);
        assert_eq!((odd.fg, odd.bg), (ONE_DARK.fg, ONE_DARK.bg));
    }

    /// Type de couleur inconnu (octet de poids fort > 2) ou nommée hors palette : la nommée par défaut
    /// du plan (256 premier plan, 257 fond), avec ses surcharges OSC 10/11 et le gras/atténué du
    /// défaut ; soulignement : « celle du texte ». Jamais une couleur d'index voisin (report 14).
    #[test]
    fn unknown_color_kind_falls_back() {
        const UNKNOWN: u32 = 0x0300_0001;
        let unknown = style(UNKNOWN, UNKNOWN, flags::BOLD);
        assert_eq!((unknown.fg, unknown.bg), (ONE_DARK.fg, ONE_DARK.bg));
        for odd in [0xffff, 269, 0x0001_0001] {
            let s = style(odd, odd, 0);
            assert_eq!((s.fg, s.bg), (ONE_DARK.fg, ONE_DARK.bg), "{odd:#x}");
        }
        // Texte rouge sur fond inconnu : rouge sur le fond par défaut.
        let red = style(1, UNKNOWN, 0);
        assert_eq!((red.fg, red.bg), (ONE_DARK.ansi[1], ONE_DARK.bg));
        // Surcharges OSC 10/11 : appliquées comme au défaut.
        let osc = HashMap::from([(256, [1, 2, 3]), (257, [4, 5, 6])]);
        let s = resolve(UNKNOWN, UNKNOWN, None, 0, &ONE_DARK, &osc, opts());
        assert_eq!((s.fg, s.bg), ([1, 2, 3], [4, 5, 6]));
        // Gras + atténué : comme le premier plan par défaut.
        let bold_dim = flags::BOLD | flags::DIM;
        assert_eq!(
            style(UNKNOWN, NAMED_BG, bold_dim).fg,
            style(NAMED_FG, NAMED_BG, bold_dim).fg
        );
        // Soulignement inconnu : celui du texte.
        let underline = resolve(
            1,
            NAMED_BG,
            Some(0xff00_0002),
            flags::UNDERLINE,
            &ONE_DARK,
            &HashMap::new(),
            opts(),
        );
        assert_eq!(underline.underline_color, None);
    }

    #[test]
    fn bold_bright_inverse_hidden() {
        let bold = style(1, NAMED_BG, flags::BOLD);
        assert_eq!(bold.fg, ONE_DARK.ansi[9]);
        assert!(bold.bold);
        assert_eq!(
            style(indexed(7), NAMED_BG, flags::BOLD).fg,
            ONE_DARK.ansi[15]
        );
        let not_bright = resolve(
            7,
            NAMED_BG,
            None,
            flags::BOLD,
            &ONE_DARK,
            &HashMap::new(),
            ColorOpts {
                bold_is_bright: false,
                ..opts()
            },
        );
        assert_eq!(not_bright.fg, ONE_DARK.ansi[7]);
        // 8–15 et le premier plan par défaut ne changent pas.
        assert_eq!(style(NAMED_FG, NAMED_BG, flags::BOLD).fg, ONE_DARK.fg);

        let inverse = style(NAMED_FG, NAMED_BG, flags::INVERSE);
        assert_eq!((inverse.fg, inverse.bg), (ONE_DARK.bg, ONE_DARK.fg));

        // Caché : texte de la couleur du fond, même avec un contraste minimal exigé.
        let hidden = resolve(
            2,
            4,
            Some(1),
            flags::HIDDEN | flags::UNDERLINE,
            &ONE_DARK,
            &HashMap::new(),
            ColorOpts {
                min_contrast: 4.5,
                ..opts()
            },
        );
        assert_eq!(hidden.fg, ONE_DARK.ansi[4]);
        assert_eq!(hidden.bg, ONE_DARK.ansi[4]);
        assert_eq!(hidden.underline_color, None);

        let decorated = resolve(
            NAMED_FG,
            NAMED_BG,
            Some(0x0200_ff00),
            flags::ITALIC | flags::STRIKEOUT | flags::UNDERLINE | flags::UNDERCURL,
            &ONE_DARK,
            &HashMap::new(),
            opts(),
        );
        assert!(decorated.italic && decorated.strike);
        assert_eq!(decorated.underline, Some(UnderlineKind::Curly));
        assert_eq!(decorated.underline_color, Some([0, 0xff, 0]));
        assert_eq!(
            style(NAMED_FG, NAMED_BG, flags::UNDERLINE).underline,
            Some(UnderlineKind::Single)
        );
        assert_eq!(style(NAMED_FG, NAMED_BG, 0).underline, None);
    }

    #[test]
    fn dim_named_and_rgb() {
        // 260 = rouge atténué, 268 = premier plan atténué, 267 = premier plan vif.
        assert_eq!(style(260, NAMED_BG, 0).fg, [0x95, 0x48, 0x4e]);
        assert_eq!(style(268, NAMED_BG, 0).fg, [0x72, 0x77, 0x7f]);
        assert_eq!(style(267, NAMED_BG, 0).fg, ONE_DARK.fg);
        assert_eq!(style(0x0296_9696, NAMED_BG, flags::DIM).fg, [0x64; 3]);
        // DIM seul sur une nommée : les deux tiers de la couleur.
        assert_eq!(style(1, NAMED_BG, flags::DIM).fg, [0x95, 0x48, 0x4e]);
        // Gras + atténué, gras en vif : la couleur normale (ni vive ni atténuée), comme alacritty ;
        // le premier plan par défaut et le RVB restent atténués.
        let bold_dim = flags::DIM | flags::BOLD;
        assert_eq!(style(1, NAMED_BG, bold_dim).fg, ONE_DARK.ansi[1]);
        assert_eq!(style(indexed(1), NAMED_BG, bold_dim).fg, ONE_DARK.ansi[1]);
        assert_eq!(style(NAMED_FG, NAMED_BG, bold_dim).fg, [0x72, 0x77, 0x7f]);
        assert_eq!(style(0x0296_9696, NAMED_BG, bold_dim).fg, [0x64; 3]);
        // Gras en vif coupé : gras + atténué atténue.
        let plain = resolve(
            1,
            NAMED_BG,
            None,
            bold_dim,
            &ONE_DARK,
            &HashMap::new(),
            ColorOpts {
                bold_is_bright: false,
                ..opts()
            },
        );
        assert_eq!(plain.fg, [0x95, 0x48, 0x4e]);
    }

    #[test]
    fn overrides_win() {
        let overrides = HashMap::from([(1, [1, 2, 3]), (200, [4, 5, 6]), (257, [7, 8, 9])]);
        let s = |fg| resolve(fg, NAMED_BG, None, 0, &ONE_DARK, &overrides, opts());
        assert_eq!(s(1).fg, [1, 2, 3]);
        assert_eq!(s(indexed(1)).fg, [1, 2, 3]);
        assert_eq!(s(indexed(200)).fg, [4, 5, 6]);
        assert_eq!(s(NAMED_FG).bg, [7, 8, 9]);
    }

    #[test]
    fn ensure_contrast_reaches_minimum() {
        let (fg, bg) = (hex("#3a3f4b"), hex("#282c34"));
        let fixed = ensure_contrast(fg, bg, 3.0);
        assert!(contrast::ratio(fixed, bg) >= 3.0, "{fixed:?}");
        // Juste assez : à peine au-dessus du seuil, pas du blanc.
        assert!(contrast::ratio(fixed, bg) < 3.2, "{fixed:?}");
        assert_eq!(ensure_contrast(fg, bg, 1.0), fg);
        // Fond clair : texte assombri.
        let white = hex("#ffffff");
        let dark = ensure_contrast(hex("#dddddd"), white, 4.5);
        assert!(contrast::ratio(dark, white) >= 4.5);
        assert!(contrast::luminance(dark) < contrast::luminance(hex("#dddddd")));
        // Inatteignable (21 sur un gris moyen) : l'extrême le plus contrasté.
        assert_eq!(
            ensure_contrast(hex("#777777"), hex("#777777"), 21.0),
            [0; 3]
        );
        // Résolu avec un minimum : corrigé.
        let s = resolve(
            0x023a_3f4b,
            NAMED_BG,
            None,
            0,
            &ONE_DARK,
            &HashMap::new(),
            ColorOpts {
                min_contrast: 3.0,
                ..opts()
            },
        );
        assert_eq!(s.fg, fixed);
    }

    #[test]
    fn min_contrast_auto_by_luminance() {
        assert_eq!(min_contrast_auto(ONE_DARK.bg), 3.0);
        assert_eq!(min_contrast_auto(TANGO_LIGHT.bg), 4.5);
        assert_eq!(min_contrast_auto(hex("#ff0000")), 3.0);
        assert_eq!(min_contrast_auto(hex("#ffff00")), 4.5);
    }

    #[test]
    fn program_cursor_overrides_settings() {
        use CursorStyle::*;
        // Rien posé par le programme : les réglages.
        assert_eq!(
            effective_cursor(Block, true, 0, false, false),
            (Block, true)
        );
        assert_eq!(effective_cursor(Bar, false, 0, false, false), (Bar, false));
        // Posé par le programme : bloc fixe (Neovim, mode normal) gardé fixe, barre fixe, souligné
        // clignotant.
        assert_eq!(
            effective_cursor(Block, true, 0, false, true),
            (Block, false)
        );
        assert_eq!(effective_cursor(Block, true, 2, false, true), (Bar, false));
        assert_eq!(
            effective_cursor(Block, false, 1, true, true),
            (Underline, true)
        );
    }
}
