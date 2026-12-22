//! Aperçu et application d'un import (action `ImportTerminalConfig`) : sources trouvées (lues hors
//! du thread UI), puis une ligne par réglage qui changerait, « actuel → importé », avec sa case ; le
//! thème importé avec ses 16 couleurs ; les clés non reprises. « Appliquer » écrit le thème dans
//! `terminal-themes/<nom>.json` (jamais par-dessus un fichier existant) puis les réglages cochés
//! par `save_settings` ; « Annuler » n'écrit rien.
//!
//! D'après Orca (commit aa011193) : seules les valeurs qui changent sont proposées
//! (`src/main/terminal-config-import/settings-changes.ts`), découverte puis aperçu ou fichier
//! choisi sans filtre d'extension (`preview.ts`, `choose-config-file.ts`). Copyright (c) 2026
//! Lovecast Inc., licence MIT (voir `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`).

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, PathPromptOptions, Render, SharedString,
    Window, div, prelude::*, px,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, ThemeMode, WindowExt as _, h_flex, v_flex,
};
use serde_json::Value;

use super::{Env, Imported, ghostty, kitty, warp};
use crate::menus::{AppSettings, save_settings, show_toast};
use crate::settings::{CursorStyle, Loaded, Settings, TerminalSettings, write_atomic};
use crate::sidebar::trust::{enter_runs, first_focus};
use crate::terminal::external_palette::NAME as EXTERNAL;
use crate::terminal::theme::{self, NamedTheme, TermPalette, TermThemes, to_json};

/// Une source lue : son format (« Ghostty »), son nom pour la liste (« Warp : Dracula »), le
/// fichier, la lecture.
pub struct Found {
    pub name: &'static str,
    pub label: String,
    pub path: PathBuf,
    pub read: Result<Imported, String>,
}

/// Sources trouvées aux emplacements habituels, et les fichiers de thème Warp non repris.
#[derive(Default)]
pub struct Discovered {
    pub found: Vec<Found>,
    pub skipped: Vec<String>,
}

/// Lit Ghostty, Kitty et les thèmes Warp aux emplacements habituels (fichiers absents : source
/// omise). Lecture disque, analyse Warp jusqu'à une seconde : hors du thread UI.
pub fn discover(home: &Path, env: Env, current: &TerminalSettings) -> Discovered {
    let mut out = Discovered::default();
    let files: Vec<PathBuf> = ghostty::config_paths(home, env)
        .into_iter()
        .filter(|p| p.is_file())
        .collect();
    if let Some(first) = files.first() {
        out.found.push(Found {
            name: ghostty::NAME,
            label: ghostty::NAME.into(),
            path: first.clone(),
            read: ghostty::load(&files, &ghostty::theme_dirs(home, env), current),
        });
    }
    if let Some(path) = kitty::config_paths(home, env)
        .into_iter()
        .find(|p| p.is_file())
    {
        out.found.push(Found {
            name: kitty::NAME,
            label: kitty::NAME.into(),
            read: kitty::load(&path, current),
            path,
        });
    }
    let scan = warp::scan(
        &warp::theme_dirs(home, env),
        Instant::now() + warp::SCAN_BUDGET,
    );
    for (path, imported) in scan.themes {
        out.found.push(Found {
            name: warp::NAME,
            label: warp_label(&imported),
            path,
            read: Ok(imported),
        });
    }
    out.skipped = scan.skipped;
    out
}

fn warp_label(imported: &Imported) -> String {
    let name = imported.theme.as_ref().map_or("?", |t| t.name.as_str());
    format!("Warp : {name}")
}

/// Format d'un fichier choisi, deviné par son nom : `.yaml` / `.yml` → Warp, `.conf` (ou un nom
/// qui contient « kitty ») → Kitty, sinon Ghostty (`config`, `config.ghostty`, sans extension).
#[derive(Debug, PartialEq)]
pub enum Kind {
    Ghostty,
    Kitty,
    Warp,
}

pub fn kind_of(path: &Path) -> Kind {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_deref() {
        Some("yaml" | "yml") => Kind::Warp,
        Some("conf") => Kind::Kitty,
        _ if name.contains("kitty") => Kind::Kitty,
        _ => Kind::Ghostty,
    }
}

/// Lit un fichier choisi selon [`kind_of`] (Ghostty : ses dossiers de thèmes habituels aussi,
/// s'il y a un dossier personnel).
pub fn read_picked(
    path: &Path,
    home: Option<&Path>,
    env: Env,
    current: &TerminalSettings,
) -> Found {
    let (name, label, read) = match kind_of(path) {
        Kind::Ghostty => {
            let dirs = home
                .map(|h| ghostty::theme_dirs(h, env))
                .unwrap_or_default();
            let read = ghostty::load(&[path.to_owned()], &dirs, current);
            (ghostty::NAME, ghostty::NAME.to_owned(), read)
        }
        Kind::Kitty => (
            kitty::NAME,
            kitty::NAME.to_owned(),
            kitty::load(path, current),
        ),
        Kind::Warp => {
            let read = warp::load(path);
            let label = read.as_ref().map_or_else(|_| warp::NAME.into(), warp_label);
            (warp::NAME, label, read)
        }
    };
    Found {
        name,
        label,
        path: path.to_owned(),
        read,
    }
}

/// Thème importé à écrire : sa palette (échantillon) et, s'il n'est pas déjà connu à l'identique,
/// le fichier à créer et son contenu.
#[derive(Debug, Clone, PartialEq)]
pub struct NewTheme {
    pub palette: Arc<TermPalette>,
    pub file: Option<(PathBuf, String)>,
}

/// Une ligne de l'aperçu : la sous-clé de `terminal`, sa valeur, le texte « actuel → importé ».
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub key: String,
    pub value: Value,
    pub text: String,
    /// Ligne du thème (`theme_dark` / `theme_light`).
    pub theme: Option<NewTheme>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    /// « Ghostty (/chemin/de/config) ».
    pub source: String,
    /// Format lu (« Ghostty », « Kitty », « Warp »).
    pub format: &'static str,
    pub rows: Vec<Row>,
    pub ignored: Vec<String>,
    /// La source apportait au moins un réglage ou un thème reconnu.
    pub recognised: bool,
    /// Réglages effectifs de `settings.json` montrés en « actuel » : « Appliquer » refuse s'ils ont
    /// changé depuis.
    pub current: TerminalSettings,
}

/// Aperçu de `imported` face aux réglages `settings` : une ligne par sous-clé dont la valeur
/// effective changerait (comme `settingsChanges` d'Orca : `14` et `14.0`, ou une valeur hors bornes
/// déjà ramenée, ne changent rien). Le thème reçoit un nom libre ([`unique_name`]) parmi `known` et
/// les fichiers `files` (noms sans `.json`) de `themes_dir`, et vise la clé de son mode.
pub fn preview(
    source: String,
    format: &'static str,
    imported: Imported,
    settings: &Settings,
    known: &[NamedTheme],
    themes_dir: &Path,
    files: &[String],
) -> Preview {
    let current = settings.terminal().0;
    let recognised = !imported.settings.is_empty() || imported.theme.is_some();
    let row = |key: &str, value: Value| {
        let mut after = settings.clone();
        after.set_terminal_value(key, value.clone());
        let after = after.terminal().0;
        (after != current).then(|| Row {
            text: format!(
                "{} : {} → {}",
                label(key),
                shown(key, &current),
                shown(key, &after)
            ),
            key: key.to_owned(),
            value,
            theme: None,
        })
    };
    let mut rows: Vec<Row> = imported
        .settings
        .into_iter()
        .filter_map(|(key, value)| row(&key, value))
        .collect();
    if let Some(theme) = imported.theme {
        let (name, reused) = unique_name(&theme, format, known, files);
        let key = match theme.mode {
            ThemeMode::Dark => "theme_dark",
            ThemeMode::Light => "theme_light",
        };
        let file = (!reused).then(|| {
            let named = NamedTheme {
                name: name.clone(),
                ..theme.clone()
            };
            (themes_dir.join(format!("{name}.json")), to_json(&named))
        });
        // Nom déjà choisi mais thème inconnu (fichier supprimé) : la ligne reste, pour le fichier.
        let row = row(key, Value::from(name.as_str())).or_else(|| {
            file.is_some().then(|| Row {
                text: format!("{} : {name}", label(key)),
                key: key.to_owned(),
                value: Value::from(name.as_str()),
                theme: None,
            })
        });
        if let Some(mut row) = row {
            if let Some((path, _)) = &file {
                let file_name = path.file_name().unwrap_or_default().to_string_lossy();
                row.text
                    .push_str(&format!(" (terminal-themes/{file_name})"));
            }
            row.theme = Some(NewTheme {
                palette: theme.palette.clone(),
                file,
            });
            rows.push(row);
        }
    }
    Preview {
        source,
        format,
        rows,
        ignored: imported.ignored,
        recognised,
        current,
    }
}

/// Texte de l'aperçu sans ligne : rien de reconnu (format mal deviné, fichier qui n'en est pas
/// un), ou rien à changer. `None` : il y a des lignes.
pub fn empty_message(preview: &Preview) -> Option<String> {
    if !preview.rows.is_empty() {
        return None;
    }
    Some(if preview.recognised {
        "Rien à changer : ces réglages sont déjà ceux de Nyris.".into()
    } else {
        format!(
            "Aucun réglage reconnu dans ce fichier (lu comme configuration {}).",
            preview.format
        )
    })
}

/// `settings.json` tel qu'il est sur le disque maintenant (il a pu être modifié à la main depuis le
/// lancement : `AppSettings` n'est pas relu). Absent : les défauts ; invalide : erreur.
fn read_settings(path: &Path) -> Result<Settings, String> {
    match crate::settings::load(path) {
        Loaded::Ok(settings) => Ok(settings),
        Loaded::Missing => Ok(Settings::default()),
        Loaded::Invalid(reason) => Err(format!(
            "{} est invalide ({reason}) : corrige-le avant d'importer.",
            path.display()
        )),
    }
}

/// Nom du thème importé : le sien s'il est libre, sinon « Nom (Source) », puis « Nom (Source) 2 »,
/// « … 3 » (« Nom 2 » quand le nom est déjà celui de la source, « Ghostty »). Pris : un thème connu
/// (intégré, fichier), « Externe », ou un fichier de `terminal-themes/` (même invalide), sans
/// égard à la casse (macOS et Windows ne la distinguent pas). Vrai en second : un thème connu a
/// déjà ce mode et ces couleurs (du même nom de préférence), il est repris sans fichier.
pub fn unique_name(
    theme: &NamedTheme,
    source: &str,
    known: &[NamedTheme],
    files: &[String],
) -> (String, bool) {
    // Réimport (« Ghostty 2 » écrit la première fois) : le thème déjà connu aux mêmes couleurs.
    let same = |t: &&NamedTheme| t.mode == theme.mode && t.palette == theme.palette;
    if let Some(t) = known
        .iter()
        .filter(same)
        .find(|t| t.name == theme.name)
        .or_else(|| known.iter().find(same))
    {
        return (t.name.clone(), true);
    }
    let taken = |name: &str| {
        let lower = name.to_lowercase();
        lower == EXTERNAL.to_lowercase()
            || known.iter().any(|t| t.name.to_lowercase() == lower)
            || files.iter().any(|f| f.to_lowercase() == lower)
    };
    let base = &theme.name;
    if !taken(base) {
        return (base.clone(), false);
    }
    let base = if base.eq_ignore_ascii_case(source) {
        base.clone()
    } else {
        let tagged = format!("{base} ({source})");
        if !taken(&tagged) {
            return (tagged, false);
        }
        tagged
    };
    let name = (2..)
        .map(|n| format!("{base} {n}"))
        .find(|name| !taken(name))
        .unwrap_or_default();
    (name, false)
}

/// Noms (sans `.json`) des fichiers de `dir` : pris, même invalides.
pub fn theme_files(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        })
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect()
}

fn label(key: &str) -> &'static str {
    match key {
        "font_family" => "Police",
        "font_size" => "Taille de police",
        "cursor_style" => "Forme du curseur",
        "cursor_blink" => "Curseur clignotant",
        "option_as_alt" => "Option comme Alt",
        "focus_follows_mouse" => "Focus au survol",
        "padding" => "Marge intérieure",
        "theme_dark" => "Thème sombre",
        "theme_light" => "Thème clair",
        _ => "Réglage",
    }
}

/// Valeur effective de `key`, en clair.
fn shown(key: &str, t: &TerminalSettings) -> String {
    let yes_no = |b: bool| if b { "oui" } else { "non" }.to_owned();
    match key {
        "font_family" => t.font_family.clone().unwrap_or_else(|| "par défaut".into()),
        // Virgule décimale française : « 13,5 ».
        "font_size" => t.font_size.to_string().replace('.', ","),
        "cursor_style" => match t.cursor_style {
            CursorStyle::Block => "bloc",
            CursorStyle::Bar => "barre",
            CursorStyle::Underline => "souligné",
        }
        .into(),
        "cursor_blink" => yes_no(t.cursor_blink),
        "option_as_alt" => yes_no(t.option_as_alt),
        "focus_follows_mouse" => yes_no(t.focus_follows_mouse),
        "padding" => format!("{} × {} px", t.padding.0, t.padding.1).replace('.', ","),
        "theme_dark" => t.theme_dark.clone(),
        "theme_light" => t.theme_light.clone(),
        _ => String::new(),
    }
}

/// Lignes cochées de `rows`.
fn chosen<'a>(rows: &'a [Row], checked: &[bool]) -> impl Iterator<Item = &'a Row> + Clone {
    rows.iter()
        .zip(checked)
        .filter_map(|(row, on)| on.then_some(row))
}

/// Écrit les sous-clés de `rows` dans `settings`.
fn edit<'a>(settings: &mut Settings, rows: impl Iterator<Item = &'a Row>) {
    for row in rows {
        settings.set_terminal_value(&row.key, row.value.clone());
    }
}

/// Écrit le fichier du thème coché (refusé s'il existe désormais : jamais écrasé), puis les
/// réglages cochés par `save_settings` (relu juste avant, clés inconnues gardées, écriture
/// atomique). Réglages non écrits : le fichier du thème est retiré. Le thème non écrit : rien
/// d'autre ne l'est.
pub fn apply(preview: &Preview, checked: &[bool], settings_path: &Path) -> Result<(), String> {
    let rows = &preview.rows;
    // Écrire contre ce que l'aperçu a montré : réglages du terminal changés depuis (à la main), refus.
    // ponytail: le fichier relu ici puis par `save_settings` ; une écriture entre les deux passe.
    if read_settings(settings_path)?.terminal().0 != preview.current {
        return Err(format!(
            "{} a changé depuis l'aperçu : rien n'a été écrit, relance l'import.",
            settings_path.display()
        ));
    }
    let mut written = None;
    for row in chosen(rows, checked) {
        if let Some(NewTheme {
            file: Some((path, json)),
            ..
        }) = &row.theme
        {
            // ponytail: fichier créé entre ce contrôle et le `rename` : écrasé ; il faudrait un
            // lien exclusif (`hard_link` puis retrait du temporaire) si deux imports se croisent.
            if std::fs::symlink_metadata(path).is_ok() {
                return Err(format!(
                    "{} existe déjà : rien n'a été écrit, relance l'import.",
                    path.display()
                ));
            }
            write_atomic(path, json.as_bytes())
                .map_err(|e| format!("écriture de {} : {e}", path.display()))?;
            written = Some(path);
        }
    }
    let saved = save_settings(settings_path, |s| edit(s, chosen(rows, checked)));
    if saved.is_err()
        && let Some(path) = written
    {
        let _ = std::fs::remove_file(path);
    }
    saved
}

/// Rafraîchissement des vues après « Appliquer ».
pub(crate) type OnApplied = Rc<dyn Fn(&mut Window, &mut App)>;

/// Ce que l'import garde d'un dialogue à l'autre : où écrire, et quoi rafraîchir après.
#[derive(Clone)]
pub(crate) struct Target {
    pub themes_dir: PathBuf,
    pub settings_path: PathBuf,
    /// Appelé après une application réussie, une fois les réglages en mémoire et les thèmes à jour :
    /// les vues reprennent leurs réglages.
    pub on_applied: OnApplied,
}

/// Action `ImportTerminalConfig` : sources lues hors du thread UI, puis leur dialogue. Réglages
/// invalides au lancement (non enregistrables) : refusé avec un toast.
pub(crate) fn open(
    themes_dir: PathBuf,
    on_applied: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(settings_path) = cx.try_global::<AppSettings>().and_then(|s| s.path.clone()) else {
        show_toast(
            Notification::error("settings.json est invalide : corrige-le avant d'importer.")
                .title("Import impossible"),
            cx,
        );
        return;
    };
    let target = Target {
        themes_dir,
        settings_path,
        on_applied: Rc::new(on_applied),
    };
    let path = target.settings_path.clone();
    // Sans dossier personnel, les chemins habituels seraient relatifs au dossier courant.
    let found = cx.background_spawn(async move {
        let current = read_settings(&path).unwrap_or_default().terminal().0;
        std::env::home_dir()
            .map(|home| discover(&home, &|k| std::env::var_os(k), &current))
            .unwrap_or_default()
    });
    window
        .spawn(cx, async move |cx| {
            let found = found.await;
            cx.update(|window, cx| open_sources(found, target, window, cx))
                .ok();
        })
        .detach();
}

/// Dialogue des sources : une ligne par source lue (ou sa raison d'échec), « Choisir un fichier… ».
fn open_sources(found: Discovered, target: Target, window: &mut Window, cx: &mut App) {
    let view = cx.new(|_| Sources {
        found: Rc::new(found),
        target,
    });
    window.open_dialog(cx, move |dialog, _, _| {
        let pick = view.clone();
        dialog
            .title("Importer la configuration d'un terminal")
            .keyboard(true)
            .w(px(520.))
            .child(view.clone())
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("import-pick")
                            .label("Choisir un fichier…")
                            .debug_selector(|| "import-pick".into())
                            .on_click(move |_, window, cx| {
                                let target = pick.read(cx).target.clone();
                                window.close_dialog(cx);
                                pick_file(target, window, cx);
                            }),
                    )
                    .child(
                        Button::new("import-sources-cancel")
                            .label("Annuler")
                            .debug_selector(|| "import-sources-cancel".into())
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
            )
    });
}

struct Sources {
    found: Rc<Discovered>,
    target: Target,
}

impl Render for Sources {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let found = self.found.clone();
        let mut list = v_flex()
            .id("import-sources")
            .max_h(px(320.))
            .overflow_y_scroll()
            .gap_1();
        if found.found.is_empty() {
            list = list.child(
                div()
                    .text_sm()
                    .text_color(muted)
                    .child("Aucune configuration de Ghostty, Kitty ou Warp trouvée."),
            );
        }
        for (i, source) in found.found.iter().enumerate() {
            let path = source.path.display().to_string();
            let row = match &source.read {
                Ok(_) => {
                    let found = found.clone();
                    let target = self.target.clone();
                    Button::new(("import-source", i))
                        .ghost()
                        .w_full()
                        .label(format!("{} — {path}", source.label))
                        .on_click(move |_, window, cx| {
                            let Found {
                                name,
                                label,
                                path,
                                read,
                            } = &found.found[i];
                            let Ok(imported) = read else { return };
                            window.close_dialog(cx);
                            let source = format!("{label} ({})", path.display());
                            let (imported, target) = (imported.clone(), target.clone());
                            show_preview(source, name, imported, target, window, cx);
                        })
                        .into_any_element()
                }
                Err(e) => div()
                    .text_sm()
                    .text_color(muted)
                    .child(format!("{} — {path} : {e}", source.label))
                    .into_any_element(),
            };
            list = list.child(row);
        }
        for skipped in &found.skipped {
            list = list.child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(format!("Warp, non repris : {skipped}")),
            );
        }
        list
    }
}

/// « Choisir un fichier… » : fichier choisi, lu hors du thread UI, puis son aperçu.
fn pick_file(target: Target, window: &mut Window, cx: &mut App) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("Importer".into()),
    });
    window
        .spawn(cx, async move |cx| {
            let path = match picked.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(e)) => {
                    cx.update(|_, cx| failed(e.to_string(), cx)).ok();
                    None
                }
                _ => None,
            };
            let Some(path) = path else { return };
            let settings_path = target.settings_path.clone();
            let found = cx
                .background_spawn(async move {
                    let current = read_settings(&settings_path)
                        .unwrap_or_default()
                        .terminal()
                        .0;
                    let home = std::env::home_dir();
                    read_picked(&path, home.as_deref(), &|k| std::env::var_os(k), &current)
                })
                .await;
            cx.update(|window, cx| match found.read {
                Ok(imported) => {
                    let source = format!("{} ({})", found.label, found.path.display());
                    show_preview(source, found.name, imported, target, window, cx);
                }
                Err(e) => failed(format!("{} : {e}", found.path.display()), cx),
            })
            .ok();
        })
        .detach();
}

fn failed(message: String, cx: &mut App) {
    show_toast(Notification::error(message).title("Import impossible"), cx);
}

/// Aperçu de `imported` (fichiers de thème listés hors du thread UI), puis son dialogue.
pub(crate) fn show_preview(
    source: String,
    format: &'static str,
    imported: Imported,
    target: Target,
    window: &mut Window,
    cx: &mut App,
) {
    let known = cx
        .try_global::<TermThemes>()
        .cloned()
        .unwrap_or_default()
        .all()
        .to_vec();
    let dir = target.themes_dir.clone();
    let settings_path = target.settings_path.clone();
    let built = cx.background_spawn(async move {
        let settings = read_settings(&settings_path)?;
        let files = theme_files(&dir);
        Ok(preview(
            source, format, imported, &settings, &known, &dir, &files,
        ))
    });
    window
        .spawn(cx, async move |cx| {
            let built: Result<Preview, String> = built.await;
            cx.update(|window, cx| match built {
                Ok(preview) => open_preview(preview, target, window, cx),
                Err(message) => failed(message, cx),
            })
            .ok();
        })
        .detach();
}

/// Dialogue de l'aperçu : rien n'est écrit avant « Appliquer », focalisé à l'ouverture (Entrée, sauf
/// sur « Annuler » focalisé) ; « Annuler » ou Échap ferment sans écrire.
pub(crate) fn open_preview(preview: Preview, target: Target, window: &mut Window, cx: &mut App) {
    #[cfg(test)]
    tests::OPENED.with(|o| *o.borrow_mut() = Some(preview.clone()));
    let checked = vec![true; preview.rows.len()];
    let view = cx.new(|_| PreviewView {
        preview,
        checked,
        target,
    });
    let (cancel, apply) = (cx.focus_handle(), cx.focus_handle());
    let focus = first_focus(&apply);
    window.open_dialog(cx, move |dialog, window, cx| {
        focus(window, cx);
        let (apply_view, enter_view) = (view.clone(), view.clone());
        let any = view.read(cx).checked.iter().any(|c| *c);
        let title = format!("Importer depuis {}", view.read(cx).preview.source);
        dialog
            .title(title)
            .keyboard(true)
            .w(px(600.))
            .child(view.clone())
            .on_ok(enter_runs(&cancel, move |window, cx| {
                confirm(&enter_view, window, cx)
            }))
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("import-cancel")
                            .label("Annuler")
                            .track_focus(&cancel)
                            .debug_selector(|| "import-cancel".into())
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("import-apply")
                            .label("Appliquer")
                            .primary()
                            .disabled(!any)
                            .track_focus(&apply)
                            .debug_selector(|| "import-apply".into())
                            .on_click(move |_, window, cx| confirm(&apply_view, window, cx)),
                    ),
            )
    });
}

struct PreviewView {
    preview: Preview,
    checked: Vec<bool>,
    target: Target,
}

/// « Appliquer » : écrit, puis réglages en mémoire, thèmes relus aussitôt (le nouveau est connu
/// avant que les vues le cherchent), vues rafraîchies, toast des thèmes recalculé.
fn confirm(view: &Entity<PreviewView>, window: &mut Window, cx: &mut App) {
    let PreviewView {
        preview,
        checked,
        target,
    } = view.read(cx);
    if !checked.iter().any(|c| *c) {
        return;
    }
    let (preview, checked, target) = (preview.clone(), checked.clone(), target.clone());
    let rows = &preview.rows;
    window.close_dialog(cx);
    if let Err(message) = apply(&preview, &checked, &target.settings_path) {
        tracing::error!("{message}");
        show_toast(
            Notification::error(message).title("Import non appliqué"),
            cx,
        );
        return;
    }
    if cx.has_global::<AppSettings>() {
        edit(
            &mut cx.global_mut::<AppSettings>().settings,
            chosen(rows, &checked),
        );
    }
    theme::reload_now(&target.themes_dir, cx);
    (target.on_applied)(window, cx);
    theme::report(cx);
    let n = checked.iter().filter(|c| **c).count();
    let s = if n == 1 { "" } else { "s" };
    show_toast(
        Notification::success(format!("{n} réglage{s} importé{s}.")).title("Import appliqué"),
        cx,
    );
}

impl Render for PreviewView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let border = cx.theme().border;
        let mut body = v_flex().gap_2();
        if let Some(message) = empty_message(&self.preview) {
            body = body.child(div().text_sm().text_color(muted).child(message));
        }
        for (i, row) in self.preview.rows.iter().enumerate() {
            let key = row.key.clone();
            let mut line = v_flex().gap_1().child(
                div()
                    .debug_selector(move || format!("import-row-{key}"))
                    .child(
                        Checkbox::new(("import-row", i))
                            .label(row.text.clone())
                            .checked(self.checked[i])
                            .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                this.checked[i] = *checked;
                                cx.notify();
                            })),
                    ),
            );
            if let Some(theme) = &row.theme {
                // Échantillon : les 16 couleurs sur le fond du thème.
                let p = &theme.palette;
                let swatch = h_flex()
                    .ml(px(24.))
                    .p_1()
                    .gap(px(2.))
                    .rounded_sm()
                    .border_1()
                    .border_color(border)
                    .bg(color(p.bg))
                    .children(
                        p.ansi
                            .iter()
                            .map(|c| div().size(px(14.)).rounded_sm().bg(color(*c))),
                    );
                line = line.child(swatch);
            }
            body = body.child(line);
        }
        if !self.preview.ignored.is_empty() {
            body = body
                .child(
                    div()
                        .pt_2()
                        .text_sm()
                        .text_color(muted)
                        .child(SharedString::from(format!(
                            "Non repris ({})",
                            self.preview.ignored.len()
                        ))),
                )
                .child(
                    v_flex()
                        .id("import-ignored")
                        .max_h(px(140.))
                        .overflow_y_scroll()
                        .text_xs()
                        .text_color(muted)
                        .children(self.preview.ignored.iter().map(|l| div().child(l.clone()))),
                );
        }
        body
    }
}

fn color([r, g, b]: theme::Rgb) -> gpui::Rgba {
    gpui::rgb(u32::from_be_bytes([0, r, g, b]))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::ffi::OsString;

    use gpui::{EmptyView, Modifiers, TestAppContext, VisualTestContext};
    use gpui_kit::component::Root;
    use nyris_ui::ThemeChoice;

    use super::*;
    use crate::settings::{self, Loaded};
    use crate::terminal::theme::{ONE_DARK, builtin, parse_theme, term_palette};

    thread_local! {
        /// Dernier aperçu ouvert.
        pub(super) static OPENED: std::cell::RefCell<Option<Preview>> =
            const { std::cell::RefCell::new(None) };
    }

    fn theme(name: &str, mode: ThemeMode, fg: theme::Rgb) -> NamedTheme {
        NamedTheme {
            name: name.into(),
            mode,
            palette: Arc::new(TermPalette { fg, ..ONE_DARK }),
        }
    }

    fn imported(theme: Option<NamedTheme>) -> Imported {
        Imported {
            settings: vec![
                ("font_size".into(), Value::from(13)),
                ("cursor_style".into(), Value::from("bar")),
                // Déjà la valeur actuelle : pas de ligne.
                ("cursor_blink".into(), Value::from(true)),
            ],
            theme,
            ignored: vec!["keybind = ctrl+a".into()],
        }
    }

    fn load(path: &Path) -> Settings {
        match settings::load(path) {
            Loaded::Ok(s) => s,
            Loaded::Missing => Settings::default(),
            Loaded::Invalid(e) => panic!("{e}"),
        }
    }

    /// Nom pris (intégré, « Externe », fichier même invalide, casse ignorée) : « Nom (Source) »
    /// puis « … 2 » ; « Nom 2 » quand le nom est celui de la source ; thème identique repris.
    #[test]
    fn imported_theme_name_never_clashes() {
        let dark = ThemeMode::Dark;
        let mut known = theme::TermThemes::default().all().to_vec();
        known.push(theme("Dracula", dark, [1, 2, 3]));
        let files = vec![
            "dracula".to_owned(),
            "GHOSTTY".to_owned(),
            "nord".to_owned(),
        ];
        let name = |t: &NamedTheme, source: &str| unique_name(t, source, &known, &files);
        let free = theme("Solarized", dark, [9, 9, 9]);
        assert_eq!(name(&free, "Warp"), ("Solarized".into(), false));
        // Le même thème déjà connu : repris, sans fichier.
        assert_eq!(
            name(&theme("Dracula", dark, [1, 2, 3]), "Warp"),
            ("Dracula".into(), true)
        );
        assert_eq!(
            name(&theme("Dracula", dark, [4, 5, 6]), "Warp"),
            ("Dracula (Warp)".into(), false)
        );
        assert_eq!(
            name(&theme("one dark", dark, [4, 5, 6]), "Warp"),
            ("one dark (Warp)".into(), false)
        );
        // Intégré identique : repris tel quel.
        assert_eq!(name(builtin(dark), "Warp"), ("One Dark".into(), true));
        assert_eq!(
            name(&theme(EXTERNAL, dark, [4, 5, 6]), "Kitty"),
            (format!("{EXTERNAL} (Kitty)"), false)
        );
        // Fichier `nord.json` (invalide, absent du registre) : pris quand même.
        assert_eq!(
            name(&theme("Nord", dark, [4, 5, 6]), "Warp"),
            ("Nord (Warp)".into(), false)
        );
        assert_eq!(
            name(&theme("Ghostty", dark, [4, 5, 6]), "Ghostty"),
            ("Ghostty 2".into(), false)
        );
        let mut files = files.clone();
        files.push("Nord (Warp)".into());
        files.push("nord (warp) 2".into());
        assert_eq!(
            unique_name(&theme("Nord", dark, [4, 5, 6]), "Warp", &known, &files),
            ("Nord (Warp) 3".into(), false)
        );
        // Réimport : « Ghostty » était pris, le premier import a écrit « Ghostty 2 » ; les mêmes
        // couleurs reprennent « Ghostty 2 » au lieu d'écrire « Ghostty 3 ».
        known.push(theme("Ghostty", dark, [8, 8, 8]));
        known.push(theme("Ghostty 2", dark, [4, 5, 6]));
        assert_eq!(
            unique_name(&theme("Ghostty", dark, [4, 5, 6]), "Ghostty", &known, &[]),
            ("Ghostty 2".into(), true)
        );
    }

    /// Format d'un fichier choisi, d'après son nom.
    #[test]
    fn picked_file_kind() {
        assert_eq!(kind_of(Path::new("/x/ghostty/config")), Kind::Ghostty);
        assert_eq!(kind_of(Path::new("/x/config.ghostty")), Kind::Ghostty);
        assert_eq!(kind_of(Path::new("/x/kitty.conf")), Kind::Kitty);
        assert_eq!(kind_of(Path::new("/x/kitty/theme.conf")), Kind::Kitty);
        assert_eq!(kind_of(Path::new("/x/kitty-perso")), Kind::Kitty);
        assert_eq!(kind_of(Path::new("/x/Dracula.YAML")), Kind::Warp);
        assert_eq!(kind_of(Path::new("/x/nord.yml")), Kind::Warp);
    }

    /// Les trois sources aux emplacements habituels (environnement injecté), dans l'ordre.
    #[test]
    fn discover_reads_each_source() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let base = dir.path().to_owned();
        let env = |k: &str| match k {
            "XDG_CONFIG_HOME" | "XDG_DATA_HOME" | "LOCALAPPDATA" | "APPDATA" => {
                Some(OsString::from(base.join(k)))
            }
            _ => None,
        };
        let current = TerminalSettings::default();
        assert!(discover(&home, &env, &current).found.is_empty());
        let write = |path: PathBuf, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            ghostty::config_paths(&home, &env)[0].clone(),
            "font-size = 15\n",
        );
        write(
            kitty::config_paths(&home, &env)[0].clone(),
            "font_size 16\n",
        );
        write(
            warp::theme_dirs(&home, &env)[0].join("nuit.yaml"),
            "background: '#101010'\nforeground: '#e0e0e0'\naccent: '#e0a458'\n",
        );
        let found = discover(&home, &env, &current);
        let labels: Vec<&str> = found.found.iter().map(|f| f.label.as_str()).collect();
        assert_eq!(labels, ["Ghostty", "Kitty", "Warp : nuit"]);
        let size = |i: usize| found.found[i].read.as_ref().unwrap().settings.clone();
        assert_eq!(size(0), [("font_size".to_owned(), Value::from(15))]);
        assert_eq!(size(1), [("font_size".to_owned(), Value::from(16))]);
    }

    /// Aperçu : seules les valeurs qui changent ; le thème vise la clé de son mode, avec son fichier.
    #[test]
    fn preview_lists_changes_only() {
        let dir = tempfile::tempdir().unwrap();
        let known = TermThemes::default().all().to_vec();
        let settings = Settings::default();
        let light = theme("Plage", ThemeMode::Light, [1, 1, 1]);
        let p = preview(
            "Warp (/x/plage.yaml)".into(),
            "Warp",
            imported(Some(light.clone())),
            &settings,
            &known,
            dir.path(),
            &[],
        );
        let keys: Vec<&str> = p.rows.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(keys, ["font_size", "cursor_style", "theme_light"]);
        assert_eq!(p.rows[0].text, "Taille de police : 14 → 13");
        assert_eq!(p.rows[1].text, "Forme du curseur : bloc → barre");
        let half = TerminalSettings {
            font_size: 13.5,
            padding: (8.5, 6.0),
            ..Default::default()
        };
        assert_eq!(shown("font_size", &half), "13,5");
        assert_eq!(shown("padding", &half), "8,5 × 6 px");
        assert_eq!(
            p.rows[2].text,
            "Thème clair : Tango Light → Plage (terminal-themes/Plage.json)"
        );
        let theme_row = p.rows[2].theme.as_ref().unwrap();
        let (path, json) = theme_row.file.as_ref().unwrap();
        assert_eq!(path, &dir.path().join("Plage.json"));
        assert_eq!(parse_theme(json).unwrap(), light);
        assert_eq!(p.ignored, ["keybind = ctrl+a"]);
    }

    /// Fenêtre à `Root`, réglages de `file`, thèmes de `themes` (vide) ; `themes` lu au départ.
    fn window<'a>(
        cx: &'a mut TestAppContext,
        file: &Path,
        themes: &Path,
    ) -> &'a mut VisualTestContext {
        cx.executor().allow_parking();
        let settings = load(file);
        cx.update(|cx| {
            nyris_ui::init(cx, ThemeChoice::Dark, &themes.join("app-themes"));
            cx.set_global(AppSettings {
                settings,
                path: Some(file.to_owned()),
            });
            theme::reload_now(themes, cx);
        });
        let (_, cx) = cx.add_window_view(|window, cx| Root::new(cx.new(|_| EmptyView), window, cx));
        cx
    }

    fn target(file: &Path, themes: &Path, applied: Rc<Cell<usize>>) -> Target {
        Target {
            themes_dir: themes.to_owned(),
            settings_path: file.to_owned(),
            on_applied: Rc::new(move |_, _| applied.set(applied.get() + 1)),
        }
    }

    fn dialog(cx: &mut VisualTestContext) -> bool {
        cx.run_until_parked();
        cx.update(|window, cx| window.has_active_dialog(cx))
    }

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        let bounds = cx.debug_bounds(selector).expect(selector);
        cx.simulate_click(bounds.center(), Modifiers::default());
        cx.run_until_parked();
    }

    fn listing(dir: &Path) -> Vec<String> {
        let mut names = theme_files(dir);
        names.sort();
        names
    }

    /// Aperçu ouvert puis fermé par « Annuler », puis par Échap : `settings.json` et le dossier des
    /// thèmes intacts, rien d'appliqué.
    #[gpui::test]
    fn import_preview_does_not_write(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let themes = dir.path().join("terminal-themes");
        std::fs::create_dir_all(&themes).unwrap();
        std::fs::write(
            themes.join("Autre.json"),
            theme::test_theme_file("Autre", "#abcdef"),
        )
        .unwrap();
        let original = r#"{"terminal":{"font_size":15,"x":1}}"#;
        std::fs::write(&file, original).unwrap();
        let cx = window(cx, &file, &themes);
        let applied = Rc::new(Cell::new(0));
        let known = cx.update(|_, cx| cx.global::<TermThemes>().all().to_vec());
        let p = preview(
            "Ghostty (/x/config)".into(),
            "Ghostty",
            imported(Some(theme("Ghostty", ThemeMode::Dark, [7, 7, 7]))),
            &load(&file),
            &known,
            &themes,
            &theme_files(&themes),
        );
        assert_eq!(p.rows.len(), 3, "{:?}", p.rows);
        for close in [true, false] {
            let t = target(&file, &themes, applied.clone());
            cx.update(|window, cx| open_preview(p.clone(), t, window, cx));
            assert!(dialog(cx));
            assert!(cx.debug_bounds("import-row-theme_dark").is_some());
            assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
            if close {
                click(cx, "import-cancel");
            } else {
                cx.simulate_keystrokes("escape");
            }
            assert!(!dialog(cx));
            assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
            assert_eq!(listing(&themes), ["Autre"]);
            assert_eq!(applied.get(), 0);
        }
    }

    /// Entrée à l'ouverture applique ; sur « Annuler » focalisé, rien n'est écrit.
    #[gpui::test]
    fn enter_applies_unless_on_cancel(cx: &mut TestAppContext) {
        use crate::sidebar::new_workspace::tests::press;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let themes = dir.path().join("terminal-themes");
        std::fs::write(&file, "{}").unwrap();
        let cx = window(cx, &file, &themes);
        let applied = Rc::new(Cell::new(0));
        let p = preview(
            "Kitty (/x/kitty.conf)".into(),
            kitty::NAME,
            imported(None),
            &load(&file),
            &[],
            &themes,
            &[],
        );
        for cancel in [true, false] {
            let t = target(&file, &themes, applied.clone());
            cx.update(|window, cx| open_preview(p.clone(), t, window, cx));
            assert!(dialog(cx));
            if cancel {
                press(cx, "shift-tab");
            }
            press(cx, "enter");
            assert!(!dialog(cx));
            assert_eq!(applied.get(), usize::from(!cancel));
            let untouched = std::fs::read_to_string(&file).unwrap() == "{}";
            assert_eq!(untouched, cancel);
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(1));
            cx.run_until_parked();
        }
    }

    /// « Appliquer » : clés inconnues (racine et `terminal`) gardées, ligne décochée non écrite,
    /// thème écrit dans son fichier et choisi, connu aussitôt (sans attendre le watcher), vues
    /// rafraîchies une fois.
    #[gpui::test]
    fn import_apply_keeps_unknown_keys(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let themes = dir.path().join("terminal-themes");
        std::fs::write(
            &file,
            r#"{"theme":"dark","editeur":{"taille":3},"terminal":{"scrollback":9000,"font_size":15}}"#,
        )
        .unwrap();
        let cx = window(cx, &file, &themes);
        let applied = Rc::new(Cell::new(0));
        let imported_theme = theme("Ghostty", ThemeMode::Dark, [7, 7, 7]);
        let known = cx.update(|_, cx| cx.global::<TermThemes>().all().to_vec());
        let p = preview(
            "Ghostty (/x/config)".into(),
            "Ghostty",
            imported(Some(imported_theme.clone())),
            &load(&file),
            &known,
            &themes,
            &theme_files(&themes),
        );
        let t = target(&file, &themes, applied.clone());
        cx.update(|window, cx| open_preview(p, t, window, cx));
        assert!(dialog(cx));
        // Décoche la forme du curseur (la case, au début de la ligne).
        let row = cx.debug_bounds("import-row-cursor_style").unwrap();
        cx.simulate_click(
            gpui::point(row.origin.x + px(8.), row.center().y),
            Modifiers::default(),
        );
        cx.run_until_parked();
        click(cx, "import-apply");
        assert!(!dialog(cx));

        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(saved["editeur"]["taille"], 3, "{saved}");
        assert_eq!(saved["theme"], "dark", "{saved}");
        assert_eq!(saved["terminal"]["scrollback"], 9000, "{saved}");
        assert_eq!(saved["terminal"]["font_size"], 13, "{saved}");
        assert_eq!(saved["terminal"]["theme_dark"], "Ghostty", "{saved}");
        assert!(saved["terminal"].get("cursor_style").is_none(), "{saved}");
        let written = std::fs::read_to_string(themes.join("Ghostty.json")).unwrap();
        assert_eq!(parse_theme(&written).unwrap(), imported_theme);
        assert_eq!(applied.get(), 1);
        cx.update(|_, cx| {
            let settings = cx.global::<AppSettings>().settings.terminal().0;
            assert_eq!(settings.theme_dark, "Ghostty");
            assert_eq!(settings.font_size, 13.0);
            assert_eq!(settings.cursor_style, CursorStyle::Block);
            // Connu sans avancer l'horloge : la vue prend la nouvelle palette.
            assert_eq!(term_palette(&settings, cx), imported_theme.palette);
            assert!(theme::problems(cx).is_empty(), "{:?}", theme::problems(cx));
        });
    }

    /// Écriture du thème impossible (le dossier est un fichier) : `settings.json` intact ; réglages
    /// non enregistrables (fichier devenu invalide) : le fichier du thème est retiré.
    #[test]
    fn failed_write_leaves_files_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let original = r#"{"terminal":{"font_size":15}}"#;
        std::fs::write(&file, original).unwrap();
        let blocked = dir.path().join("pas-un-dossier");
        std::fs::write(&blocked, "").unwrap();
        let known = TermThemes::default().all().to_vec();
        let new = Some(theme("Neuf", ThemeMode::Dark, [7, 7, 7]));
        let p = preview(
            "Kitty (/x/kitty.conf)".into(),
            "Kitty",
            imported(new.clone()),
            &load(&file),
            &known,
            &blocked,
            &[],
        );
        let all = vec![true; p.rows.len()];
        assert!(apply(&p, &all, &file).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), original);

        let themes = dir.path().join("terminal-themes");
        let p = preview(
            "Kitty (/x/kitty.conf)".into(),
            "Kitty",
            imported(new),
            &load(&file),
            &known,
            &themes,
            &[],
        );
        std::fs::write(&file, "{ invalide").unwrap();
        assert!(apply(&p, &all, &file).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ invalide");
        assert!(listing(&themes).is_empty(), "{:?}", listing(&themes));

        // Fichier apparu entre l'aperçu et « Appliquer » : jamais écrasé.
        std::fs::write(&file, original).unwrap();
        std::fs::create_dir_all(&themes).unwrap();
        std::fs::write(themes.join("Neuf.json"), "à moi").unwrap();
        assert!(apply(&p, &all, &file).is_err());
        assert_eq!(
            std::fs::read_to_string(themes.join("Neuf.json")).unwrap(),
            "à moi"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
    }

    /// L'« actuel » vient de `settings.json` relu, pas des réglages lus au lancement : une valeur
    /// écrite à la main depuis est montrée, et remplacée seulement par « Appliquer ».
    #[gpui::test]
    fn preview_shows_settings_edited_since_launch(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let themes = dir.path().join("terminal-themes");
        std::fs::write(&file, r#"{"terminal":{"font_size":15}}"#).unwrap();
        let cx = window(cx, &file, &themes);
        std::fs::write(&file, r#"{"terminal":{"font_size":18},"x":1}"#).unwrap();
        let t = target(&file, &themes, Rc::new(Cell::new(0)));
        cx.update(|window, cx| {
            let source = "Kitty (/x/kitty.conf)".to_owned();
            show_preview(source, kitty::NAME, imported(None), t, window, cx)
        });
        assert!(dialog(cx));
        let shown = OPENED.with(|o| o.borrow().clone()).expect("aperçu ouvert");
        assert_eq!(shown.rows[0].text, "Taille de police : 18 → 13");
        click(cx, "import-apply");
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(saved["terminal"]["font_size"], 13, "{saved}");
        assert_eq!(saved["x"], 1, "{saved}");
    }

    /// `settings.json` invalide au moment de l'aperçu : pas de dialogue, rien d'écrit.
    #[gpui::test]
    fn preview_refused_when_settings_became_invalid(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let themes = dir.path().join("terminal-themes");
        std::fs::write(&file, "{}").unwrap();
        let cx = window(cx, &file, &themes);
        std::fs::write(&file, "{ invalide").unwrap();
        let t = target(&file, &themes, Rc::new(Cell::new(0)));
        cx.update(|window, cx| {
            let source = "Kitty (/x/kitty.conf)".to_owned();
            show_preview(source, kitty::NAME, imported(None), t, window, cx)
        });
        assert!(!dialog(cx));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ invalide");
    }

    /// Réglages du terminal modifiés entre l'aperçu et « Appliquer » : refus, ni réglage ni thème
    /// écrits ; une clé hors de `terminal` changée ne gêne pas.
    #[test]
    fn apply_refuses_settings_changed_since_preview() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let themes = dir.path().join("terminal-themes");
        std::fs::write(&file, r#"{"terminal":{"font_size":15}}"#).unwrap();
        let known = TermThemes::default().all().to_vec();
        let p = preview(
            "Kitty (/x/kitty.conf)".into(),
            kitty::NAME,
            imported(Some(theme("Neuf", ThemeMode::Dark, [7, 7, 7]))),
            &load(&file),
            &known,
            &themes,
            &[],
        );
        let all = vec![true; p.rows.len()];
        let edited = r#"{"terminal":{"font_size":20}}"#;
        std::fs::write(&file, edited).unwrap();
        let err = apply(&p, &all, &file).unwrap_err();
        assert!(err.contains("a changé"), "{err}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), edited);
        assert!(listing(&themes).is_empty(), "{:?}", listing(&themes));

        std::fs::write(&file, r#"{"terminal":{"font_size":15},"editeur":2}"#).unwrap();
        apply(&p, &all, &file).unwrap();
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(saved["terminal"]["font_size"], 13, "{saved}");
        assert_eq!(saved["editeur"], 2, "{saved}");
    }

    /// Aperçu sans ligne : rien de reconnu (format mal deviné, autre fichier) ou rien à changer,
    /// deux textes distincts ; avec des lignes, aucun.
    #[test]
    fn empty_preview_says_why() {
        let settings = Settings::default();
        let dir = Path::new("/x");
        let show = |imported: Imported| {
            let p = preview(
                "Kitty (/x/a.conf)".into(),
                kitty::NAME,
                imported,
                &settings,
                &[],
                dir,
                &[],
            );
            empty_message(&p)
        };
        let nothing = Imported {
            ignored: vec!["font-size = 13".into()],
            ..Default::default()
        };
        assert_eq!(
            show(nothing).as_deref(),
            Some("Aucun réglage reconnu dans ce fichier (lu comme configuration Kitty).")
        );
        let same = Imported {
            settings: vec![("font_size".into(), Value::from(14))],
            ..Default::default()
        };
        assert_eq!(
            show(same).as_deref(),
            Some("Rien à changer : ces réglages sont déjà ceux de Nyris.")
        );
        assert_eq!(show(imported(None)), None);
    }
}
