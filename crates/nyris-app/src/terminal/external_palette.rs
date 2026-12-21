//! Palette « Externe » : couleurs tenues hors de Nyris (`theme.toml` de l'utilisateur, ou thème
//! courant d'Omarchy), suivies en direct. Choisie par `terminal.theme_dark` / `theme_light` =
//! « Externe » ; sans fichier, l'intégrée du mode.
//!
//! Repris d'Orca (commit aa011193) : clés et synonymes de `parseExternalPaletteToml`
//! (`src/shared/terminal-themes/external-palette-toml.ts`), mode déduit du fond
//! (`inferTerminalThemeMode`, `src/shared/terminal-themes/terminal-custom-themes.ts:168-176`),
//! palette utilisable (`hasUsableTerminalThemeColors`, même fichier, l. 178-181),
//! sources, dossiers surveillés et anti-rebond (`src/main/theme/external-palette-watcher.ts`) ;
//! exemple Omarchy des tests repris de `src/shared/terminal-themes/external-palette-toml.test.ts`.
//! Copyright (c) 2026 Lovecast Inc., licence MIT (voir `THIRD_PARTY_NOTICES.md` et
//! `LICENSES/Orca-MIT.txt`). Plus souple qu'Orca, qui refuse toute ligne autre que
//! `clé = "chaîne"` : Nyris lit du TOML complet et ignore sections et clés inconnues de tout type.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_channel::{Receiver, Sender};
use gpui::App;
use gpui_kit::component::ThemeMode;
use notify::Watcher as _;
use nyris_ui::contrast;

use super::theme::{NamedTheme, TermThemes, builtin, problems, read_theme_file, report};

/// Nom du thème dans `terminal.theme_dark` / `theme_light`.
pub const NAME: &str = "Externe";

/// Relecture 150 ms après le dernier changement (`DEFAULT_DEBOUNCE_MS` d'Orca,
/// `external-palette-watcher.ts:17`).
const DEBOUNCE: Duration = Duration::from_millis(150);

/// Emplacement de chaque couleur, puis ses clés par priorité : la première présente l'emporte
/// (`PALETTE_KEY_MAP` d'Orca, `external-palette-toml.ts:18-41`). `colorN` : thèmes Omarchy plus
/// anciens.
#[derive(Clone, Copy)]
enum Slot {
    Bg,
    Fg,
    SelectionBg,
    SelectionFg,
    Cursor,
    CursorText,
    Ansi(usize),
}

const KEYS: [(Slot, &[&str]); 22] = [
    (Slot::Bg, &["background"]),
    (Slot::Fg, &["foreground"]),
    (Slot::SelectionBg, &["selection_background", "selection"]),
    (Slot::SelectionFg, &["selection_foreground"]),
    (Slot::Cursor, &["cursor", "accent", "bright_foreground"]),
    (Slot::CursorText, &["cursor_accent"]),
    (
        Slot::Ansi(0),
        &["black", "color0", "darker_background", "dark_background"],
    ),
    (Slot::Ansi(1), &["red", "color1"]),
    (Slot::Ansi(2), &["green", "color2"]),
    (Slot::Ansi(3), &["yellow", "color3"]),
    (Slot::Ansi(4), &["blue", "color4", "accent"]),
    (Slot::Ansi(5), &["magenta", "color5"]),
    (Slot::Ansi(6), &["cyan", "color6"]),
    (Slot::Ansi(7), &["white", "color7", "light_foreground"]),
    (
        Slot::Ansi(8),
        &[
            "bright_black",
            "color8",
            "muted",
            "dark_foreground",
            "lighter_background",
        ],
    ),
    (Slot::Ansi(9), &["bright_red", "color9"]),
    (Slot::Ansi(10), &["bright_green", "color10"]),
    (Slot::Ansi(11), &["bright_yellow", "color11"]),
    (Slot::Ansi(12), &["bright_blue", "color12"]),
    (Slot::Ansi(13), &["bright_magenta", "color13"]),
    (Slot::Ansi(14), &["bright_cyan", "color14"]),
    (
        Slot::Ansi(15),
        &["bright_white", "color15", "bright_foreground"],
    ),
];

/// Palette d'un fichier `key = "#rrggbb"` (`theme.toml` générique ou `colors.toml` d'Omarchy).
/// `background`, `foreground` et au moins une couleur ANSI sont exigés ; le reste vient de
/// l'intégrée du mode. `mode` (`dark` | `light`) est lu, sinon déduit du fond ; `name` et les clés
/// inconnues sont ignorés (le thème s'appelle toujours [`NAME`]). Refusés comme chez Orca : gabarit
/// non rendu (`{{ … }}`), couleur reconnue qui n'est pas `#rrggbb`. L'erreur, en français, nomme la
/// clé fautive. Thème nommé, comme [`super::theme::parse_theme`] : le registre garde le mode.
pub fn parse_external(toml: &str) -> Result<NamedTheme, String> {
    if toml.contains("{{") || toml.contains("}}") {
        return Err("gabarit non rendu ({{ … }})".into());
    }
    let toml = toml.strip_prefix('\u{feff}').unwrap_or(toml);
    let table: toml::Table = toml.parse().map_err(|e: toml::de::Error| {
        // Ligne seulement : le message de `toml` cite un extrait du fichier.
        let at = e.span().map_or(0, |span| span.start);
        let line = toml
            .get(..at)
            .map_or(0, |before| before.matches('\n').count())
            + 1;
        format!("TOML invalide (ligne {line})")
    })?;
    let recognized = |key: &str| KEYS.iter().any(|(_, aliases)| aliases.contains(&key));
    let mut colors: HashMap<String, [u8; 3]> = HashMap::new();
    let mut mode = None;
    for (key, value) in &table {
        let key = key.to_ascii_lowercase();
        if key == "mode" {
            mode = match value.as_str().map(str::to_ascii_lowercase).as_deref() {
                Some("dark") => Some(ThemeMode::Dark),
                Some("light") => Some(ThemeMode::Light),
                _ => return Err("« mode » : « dark » ou « light » attendu".into()),
            };
        } else if recognized(&key) {
            let rgb = value
                .as_str()
                .filter(|s| s.len() == 7)
                .and_then(contrast::parse_hex)
                .ok_or_else(|| format!("« {key} » : couleur invalide, « #rrggbb » attendue"))?;
            if colors.insert(key.clone(), rgb).is_some() {
                return Err(format!("« {key} » : clé en double"));
            }
        }
    }
    let pick = |aliases: &[&str]| aliases.iter().find_map(|a| colors.get(*a).copied());
    let (Some(bg), Some(fg)) = (pick(&["background"]), pick(&["foreground"])) else {
        return Err("« background » et « foreground » attendues".into());
    };
    let mode = mode.unwrap_or_else(|| infer_mode(bg));
    let mut p = *builtin(mode).palette;
    // Sans `cursor_accent` ni `selection_foreground` : le fond et le texte du fichier, comme les
    // fichiers de `terminal-themes/`.
    (p.cursor_text, p.selection_fg) = (bg, fg);
    let mut ansi = 0;
    for (slot, aliases) in KEYS {
        let Some(rgb) = pick(aliases) else { continue };
        match slot {
            Slot::Bg => p.bg = rgb,
            Slot::Fg => p.fg = rgb,
            Slot::SelectionBg => p.selection_bg = rgb,
            Slot::SelectionFg => p.selection_fg = rgb,
            Slot::Cursor => p.cursor = rgb,
            Slot::CursorText => p.cursor_text = rgb,
            Slot::Ansi(i) => {
                p.ansi[i] = rgb;
                ansi += 1;
            }
        }
    }
    if ansi == 0 {
        return Err("aucune couleur ANSI (black…bright_white, color0…color15)".into());
    }
    Ok(NamedTheme {
        name: NAME.into(),
        mode,
        palette: Arc::new(p),
    })
}

/// Clair si la luminance (sRVB non linéarisé) du fond atteint 0,55 (`inferTerminalThemeMode`).
pub(crate) fn infer_mode([r, g, b]: [u8; 3]) -> ThemeMode {
    let l = (0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)) / 255.0;
    if l >= 0.55 {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    }
}

/// Fichiers lus, par priorité, et dossiers surveillés avec leur plancher.
pub(crate) struct Sources {
    pub files: Vec<PathBuf>,
    /// (dossier voulu, plancher) : s'il manque, son plus proche parent existant sous le plancher.
    pub dirs: Vec<(PathBuf, PathBuf)>,
}

impl Sources {
    /// `$XDG_CONFIG_HOME/nyris/theme.toml`, puis `$XDG_STATE_HOME/omarchy/current/theme/colors.toml`
    /// (`resolveExternalPaletteCandidates` d'Orca) ; une variable XDG vide ou relative ne compte
    /// pas (`~/.config`, `~/.local/state`). Surveillés : `nyris/`, et `omarchy/`, `current/`,
    /// `current/theme/` (un lien `current` remplacé est vu).
    fn new(home: &Path, config: Option<OsString>, state: Option<OsString>) -> Self {
        let xdg = |var: Option<OsString>, default: PathBuf| {
            var.map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or(default)
        };
        let config = xdg(config, home.join(".config"));
        let state = xdg(state, home.join(".local").join("state"));
        let omarchy = state.join("omarchy");
        let current = omarchy.join("current");
        let theme = current.join("theme");
        Self {
            files: vec![
                config.join("nyris").join("theme.toml"),
                theme.join("colors.toml"),
            ],
            dirs: vec![
                (config.join("nyris"), config),
                (omarchy, state.clone()),
                (current, state.clone()),
                (theme, state),
            ],
        }
    }

    /// Dossiers existants à surveiller : chaque voulu, ou son plus proche parent sous le plancher
    /// (un dossier créé ensuite est vu) ; jamais au-dessus du dossier XDG.
    fn watched(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = Vec::new();
        for (dir, floor) in &self.dirs {
            let found = dir
                .ancestors()
                .take_while(|d| d.starts_with(floor))
                .find(|d| d.is_dir());
            if let Some(found) = found.filter(|d| !out.iter().any(|o| o == d)) {
                out.push(found.to_owned());
            }
        }
        out
    }
}

/// Le premier fichier présent : sa palette ou la raison de son refus. `None` : aucun fichier.
/// Un fichier présent mais invalide n'est pas sauté (Orca garde alors la dernière bonne palette).
pub(crate) fn read(files: &[PathBuf]) -> Option<Result<NamedTheme, String>> {
    for path in files {
        let text = match read_theme_file(path) {
            Ok(text) => text,
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                continue;
            }
            Err(e) => return Some(Err(format!("{} : illisible ({e})", path.display()))),
        };
        return Some(parse_external(&text).map_err(|e| format!("{} : {e}", path.display())));
    }
    None
}

/// Lit la palette externe, puis la suit : dossiers de [`Sources`] surveillés, relecture
/// [`DEBOUNCE`] après le dernier changement. Surveillance impossible : lue au lancement seulement.
pub fn watch_external(cx: &mut App) {
    let home = std::env::home_dir().unwrap_or_default();
    let sources = Sources::new(
        &home,
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("XDG_STATE_HOME"),
    );
    let (tx, rx) = async_channel::bounded(1);
    follow(sources, rx, Some(tx), cx);
}

fn start_watching(dirs: &[PathBuf], tx: Sender<()>) -> Option<notify::RecommendedWatcher> {
    let mut watcher = notify::recommended_watcher(move |event| forward(event, &tx))
        .inspect_err(|e| tracing::error!("surveillance de la palette externe : {e}"))
        .ok()?;
    for dir in dirs {
        // Dossier disparu entre-temps : les autres restent suivis.
        if let Err(e) = watcher.watch(dir, notify::RecursiveMode::NonRecursive) {
            tracing::warn!("surveillance de {} : {e}", dir.display());
        }
    }
    Some(watcher)
}

/// Rappel du watcher (thread du système) : signale un événement qui touche un fichier lu
/// ([`concerns`]).
pub(crate) fn forward(event: notify::Result<notify::Event>, tx: &Sender<()>) {
    match event {
        Ok(event) if concerns(&event) => {
            let _ = tx.try_send(());
        }
        Ok(_) => {}
        Err(e) => tracing::error!("surveillance de la palette externe : {e}"),
    }
}

/// Noms qui mènent aux fichiers lus depuis un dossier surveillé (le dossier voulu, ou un parent
/// quand il manque) : `nyris/theme.toml`, `omarchy/current/theme/colors.toml`.
const PATH_NAMES: [&str; 6] = [
    "nyris",
    "theme.toml",
    "omarchy",
    "current",
    "theme",
    "colors.toml",
];

/// Création, modification, suppression ou renommage sur le chemin d'un fichier lu ; un rescan ou
/// un événement sans chemin comptent aussi. Un voisin (autre fichier de `~/.config`) ne compte
/// pas, ni une lecture (`Access`, que la relecture elle-même produit sous Linux).
fn concerns(event: &notify::Event) -> bool {
    use notify::EventKind::{Any, Create, Modify, Remove};
    let kind = matches!(event.kind, Any | Create(_) | Modify(_) | Remove(_));
    let on_path = |p: &PathBuf| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| PATH_NAMES.contains(&n))
    };
    let path = event.paths.is_empty() || event.paths.iter().any(on_path);
    event.need_rescan() || (kind && path)
}

/// Pose la palette des fichiers de `sources`, puis la relit après chaque rafale de signaux de `rx`.
/// `tx` : (re)surveiller les dossiers à chaque relecture (un lien `current` remplacé laisse
/// l'ancienne surveillance sur l'ancien dossier) ; `None` (tests) : aucune surveillance.
pub(crate) fn follow(sources: Sources, rx: Receiver<()>, tx: Option<Sender<()>>, cx: &mut App) {
    let mut watcher = tx
        .as_ref()
        .and_then(|tx| start_watching(&sources.watched(), tx.clone()));
    apply(read(&sources.files), cx);
    cx.spawn(async move |cx| {
        while rx.recv().await.is_ok() {
            // Anti-rebond compté depuis le dernier signal : chacun relance l'attente.
            loop {
                tokio::select! {
                    biased;
                    more = rx.recv() => if more.is_err() { return },
                    () = cx.background_executor().timer(DEBOUNCE) => break,
                }
            }
            drop(watcher.take());
            watcher = tx
                .as_ref()
                .and_then(|tx| start_watching(&sources.watched(), tx.clone()));
            let external = read(&sources.files);
            cx.update(|cx| {
                // Toast seulement si la liste des problèmes change : sinon un toast fermé (fichier
                // de `terminal-themes/` invalide) reviendrait à chaque changement de palette.
                let before = problems(cx);
                if apply(external, cx) && problems(cx) != before {
                    report(cx);
                }
            });
        }
    })
    .detach();
}

/// Pose `external` dans le global [`TermThemes`] ; `true` s'il a changé (repeinture).
fn apply(external: Option<Result<NamedTheme, String>>, cx: &mut App) -> bool {
    let mut themes = cx.try_global::<TermThemes>().cloned().unwrap_or_default();
    themes.set_external(external);
    let changed = cx.try_global::<TermThemes>() != Some(&themes);
    if changed {
        cx.set_global(themes);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::TerminalSettings;
    use crate::terminal::theme::{ONE_DARK, TANGO_LIGHT, TermPalette};

    fn hex(s: &str) -> [u8; 3] {
        contrast::parse_hex(s).unwrap()
    }

    /// `colors.toml` d'Omarchy (Tokyo Night, format actuel à clés nommées), repris du test d'Orca.
    const OMARCHY_COLORS_TOML: &str = r##"
# Tokyo Night sample
mode = "dark"

accent = "#7aa2f7"
selection = "#292e42"
muted = "#414868"

background = "#1a1b26"
dark_background = "#13141c"
darker_background = "#0e0e14"
lighter_background = "#24283b"

foreground = "#a9b1d6"
dark_foreground = "#565f89"
light_foreground = "#b4bee6"
bright_foreground = "#c0caf5"

red = "#f7768e"
yellow = "#e0af68"
orange = "#eb927b"
green = "#9ece6a"
cyan = "#449dab"
blue = "#7aa2f7"
magenta = "#ad8ee6"
brown = "#75493d"

bright_red = "#ff7a93"
bright_yellow = "#ff9e64"
bright_green = "#b9f27c"
bright_cyan = "#0db9d7"
bright_blue = "#7da6ff"
bright_magenta = "#bb9af7"
"##;

    #[test]
    fn external_palette_parses_omarchy_colors() {
        let theme = parse_external(OMARCHY_COLORS_TOML).unwrap();
        assert_eq!((theme.name.as_str(), theme.mode), (NAME, ThemeMode::Dark));
        let p = *theme.palette;
        let ansi = [
            "#0e0e14", "#f7768e", "#9ece6a", "#e0af68", "#7aa2f7", "#ad8ee6", "#449dab", "#b4bee6",
            "#414868", "#ff7a93", "#b9f27c", "#ff9e64", "#7da6ff", "#bb9af7", "#0db9d7", "#c0caf5",
        ];
        assert_eq!(
            p,
            TermPalette {
                ansi: ansi.map(hex),
                fg: hex("#a9b1d6"),
                bg: hex("#1a1b26"),
                cursor: hex("#7aa2f7"),
                cursor_text: hex("#1a1b26"),
                selection_bg: hex("#292e42"),
                selection_fg: hex("#a9b1d6"),
            }
        );
        // Ancien format `colorN` d'Omarchy.
        let mut old = String::from(
            "background = \"#1a1b26\"\nforeground = \"#a9b1d6\"\ncursor = \"#c0caf5\"\n",
        );
        for (i, c) in ansi.iter().enumerate() {
            old.push_str(&format!("color{i} = \"{c}\"\n"));
        }
        assert_eq!(parse_external(&old).unwrap().palette.ansi, ansi.map(hex));
    }

    #[test]
    fn external_palette_aliases() {
        let base = "background = \"#eff1f5\"\nforeground = \"#4c4f69\"\n";
        let p = |extra: &str| parse_external(&format!("{base}{extra}")).map(|t| *t.palette);
        // `selection_background` passe avant `selection`, `cursor` avant `accent`, `black` avant
        // `color0` ; `accent` sert aussi de bleu, `bright_foreground` de curseur et de blanc vif.
        let both = p(concat!(
            "selection = \"#111111\"\nselection_background = \"#222222\"\n",
            "accent = \"#333333\"\ncursor = \"#444444\"\n",
            "color0 = \"#555555\"\nblack = \"#666666\"\n",
        ))
        .unwrap();
        assert_eq!(both.selection_bg, hex("#222222"));
        assert_eq!(both.cursor, hex("#444444"));
        assert_eq!(both.ansi[0], hex("#666666"));
        assert_eq!(both.ansi[4], hex("#333333"), "accent → bleu");
        let fallback = p("selection = \"#111111\"\naccent = \"#333333\"\n").unwrap();
        assert_eq!(fallback.selection_bg, hex("#111111"));
        assert_eq!(fallback.cursor, hex("#333333"));
        let bright = p("bright_foreground = \"#777777\"\nbright_white = \"#888888\"\n").unwrap();
        assert_eq!(bright.cursor, hex("#777777"));
        assert_eq!(bright.ansi[15], hex("#888888"));
        // Clés insensibles à la casse, `name` et clés inconnues ignorés, `cursor_accent`.
        let named = p("Name = 'Latte'\nCOLOR1 = \"#AA0000\"\ncursor_accent = \"#010203\"\nx = 3\n")
            .unwrap();
        assert_eq!(named.ansi[1], [0xaa, 0, 0]);
        assert_eq!(named.cursor_text, [1, 2, 3]);
        // Fond clair sans `mode` : base claire pour les couleurs absentes ; `mode` l'emporte.
        assert_eq!(named.ansi[2], TANGO_LIGHT.ansi[2]);
        let forced = p("mode = \"dark\"\nred = \"#aa0000\"\n").unwrap();
        assert_eq!(forced.ansi[2], ONE_DARK.ansi[2]);

        for (bad, key) in [
            ("red = \"#a00\"\n", "red"),
            ("red = \"{{ red }}\"\n", "gabarit"),
            ("red = 3\n", "red"),
            ("mode = \"sepia\"\nred = \"#aa0000\"\n", "mode"),
            ("selection = \"#111111\"\n", "ANSI"),
        ] {
            let err = p(bad).unwrap_err();
            assert!(err.contains(key), "{bad:?} → {err}");
            // La valeur fautive (contenu du fichier) n'est jamais citée.
            assert!(!err.contains("#a00\"") && !err.contains("sepia"), "{err}");
        }
        // Erreur de syntaxe : la ligne, jamais un extrait du fichier.
        let err = parse_external("a = 1\nsecret = \"jamais cité").unwrap_err();
        assert!(err.contains("ligne 2") && !err.contains("secret"), "{err}");
        assert!(
            parse_external("red = \"#aa0000\"")
                .unwrap_err()
                .contains("background")
        );
        assert!(parse_external("red = ").unwrap_err().contains("TOML"));
    }

    #[test]
    fn concerns_only_palette_paths() {
        use notify::EventKind::{Access, Create, Modify};
        use notify::event::{AccessKind, CreateKind, Flag, ModifyKind};
        let event = |kind, path: &str| notify::Event::new(kind).add_path(path.into());
        let modify = Modify(ModifyKind::Any);
        assert!(!concerns(&event(modify, "/h/.config/fish")), "voisin");
        assert!(!concerns(&event(modify, "/h/.config/nyris/settings.json")));
        assert!(concerns(&event(modify, "/h/.config/nyris/theme.toml")));
        assert!(concerns(&event(
            Create(CreateKind::Folder),
            "/h/.config/nyris"
        )));
        assert!(concerns(&event(
            Create(CreateKind::Any),
            "/s/omarchy/current/theme"
        )));
        assert!(concerns(&event(modify, "/themes/tokyo/colors.toml")));
        assert!(!concerns(&event(
            Access(AccessKind::Any),
            "/s/omarchy/current/theme/colors.toml"
        )));
        assert!(concerns(&notify::Event::new(modify)), "sans chemin");
        let rescan = notify::Event::new(Access(AccessKind::Any)).set_flag(Flag::Rescan);
        assert!(concerns(&rescan));
    }

    fn settings() -> TerminalSettings {
        TerminalSettings {
            theme_dark: NAME.into(),
            theme_light: NAME.into(),
            ..Default::default()
        }
    }

    #[test]
    fn missing_external_falls_back() {
        let dir = tempfile::tempdir().unwrap();
        let files = vec![
            dir.path().join("theme.toml"),
            dir.path().join("colors.toml"),
        ];
        assert_eq!(read(&files), None);
        let mut themes = TermThemes::default();
        themes.set_external(read(&files));
        let s = settings();
        assert_eq!(*themes.palette(ThemeMode::Dark, &s), ONE_DARK);
        assert_eq!(*themes.palette(ThemeMode::Light, &s), TANGO_LIGHT);
        assert!(themes.problems(&s).is_empty(), "{:?}", themes.problems(&s));

        // Le second fichier sert si le premier manque.
        std::fs::write(&files[1], OMARCHY_COLORS_TOML).unwrap();
        themes.set_external(read(&files));
        let tokyo = themes.palette(ThemeMode::Light, &s);
        assert_eq!(tokyo.bg, hex("#1a1b26"));
        // Le premier, invalide, ne cède pas au second : la dernière bonne palette reste, signalée.
        std::fs::write(&files[0], "background = \"#zz\"").unwrap();
        themes.set_external(read(&files));
        assert_eq!(themes.palette(ThemeMode::Dark, &s), tokyo);
        let problems = themes.problems(&s);
        assert!(
            problems.len() == 1 && problems[0].contains("theme.toml"),
            "{problems:?}"
        );
        // Sans « Externe » choisie, ce fichier ne regarde pas Nyris : aucun toast.
        assert!(themes.problems(&TerminalSettings::default()).is_empty());
        // Fichiers retirés : retour à l'intégrée.
        std::fs::remove_file(&files[0]).unwrap();
        std::fs::remove_file(&files[1]).unwrap();
        themes.set_external(read(&files));
        assert_eq!(*themes.palette(ThemeMode::Dark, &s), ONE_DARK);
        assert!(themes.problems(&s).is_empty());
    }

    #[test]
    fn sources_follow_xdg() {
        let home = Path::new("/home/u");
        let s = Sources::new(home, None, Some("relatif".into()));
        assert_eq!(
            s.files,
            [
                Path::new("/home/u/.config/nyris/theme.toml"),
                Path::new("/home/u/.local/state/omarchy/current/theme/colors.toml"),
            ]
        );
        // Absolus sur les trois plateformes (sous Windows, « /xdg » n'en est pas un).
        let tmp = tempfile::tempdir().unwrap();
        let (c, st) = (tmp.path().join("c"), tmp.path().join("s"));
        let s = Sources::new(home, Some(c.clone().into()), Some(st.clone().into()));
        assert_eq!(s.files[0], c.join("nyris").join("theme.toml"));
        assert_eq!(s.dirs[1], (st.join("omarchy"), st));

        let s = Sources::new(tmp.path(), None, None);
        assert!(s.watched().is_empty(), "jamais au-dessus des dossiers XDG");
        std::fs::create_dir_all(tmp.path().join(".local/state/omarchy/current")).unwrap();
        let state = tmp.path().join(".local/state");
        assert_eq!(
            s.watched(),
            [state.join("omarchy"), state.join("omarchy/current")]
        );
    }
}
