//! `settings.json` : réglages de l'utilisateur. Un fichier illisible n'est jamais écrasé et les
//! clés inconnues (écrites par une autre version) survivent à la sauvegarde.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use gpui::{App, Global};
use gpui_kit::component::notification::Notification;
use nyris_ui::ThemeChoice;
use serde::Deserialize;
use serde_json::{Map, Value};

/// Chemin de `settings.json` (`Paths::settings_path`), même quand le fichier est invalide (alors
/// que `AppSettings.path` vaut `None`) : relu par les commandes rapides, ouvert pour les modifier.
pub struct SettingsPath(pub PathBuf);

impl Global for SettingsPath {}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings {
    pub theme: ThemeChoice,
    /// Clés non reconnues, réécrites telles quelles.
    rest: Map<String, Value>,
}

/// Forme du curseur par défaut (un programme peut la changer, voir `terminal::theme::effective_cursor`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorStyle {
    Block,
    Bar,
    Underline,
}

/// Réglages du terminal, clé `"terminal"` de `settings.json`. Ses sous-clés inconnues (dont
/// `shell_integration`, `scrollback` et `allow_osc52`, lues par le démon) sont ignorées ici et
/// conservées. `scrollback` et `allow_osc52` valent pour les terminaux créés ensuite, ou pour tous
/// après un redémarrage du démon.
#[derive(Debug, Clone, PartialEq)]
pub struct TerminalSettings {
    /// `None` : SF Mono si présente, sinon JetBrains Mono.
    pub font_family: Option<String>,
    /// 6 à 72.
    pub font_size: f32,
    /// Multiple de la hauteur naturelle, 0,8 à 2.
    pub line_height: f32,
    pub cursor_style: CursorStyle,
    pub cursor_blink: bool,
    pub option_as_alt: bool,
    /// `None` (absent ou `null`) : automatique selon le fond ; sinon 1 (coupé) à 21.
    pub minimum_contrast: Option<f32>,
    pub bold_is_bright: bool,
    /// Marge intérieure (horizontale, verticale) en pixels, écrite `[8, 6]`.
    pub padding: (f32, f32),
    /// Relâcher une sélection la copie aussi au presse-papiers (sous Linux, la sélection primaire
    /// est toujours écrite).
    pub copy_on_select: bool,
    /// Clic droit : colle au lieu d'ouvrir le menu (vrai par défaut sous Windows seulement).
    pub right_click_paste: bool,
    /// Fermer un panneau où tourne un programme demande confirmation.
    pub confirm_close_running: bool,
    /// Survoler un autre panneau lui donne le focus.
    pub focus_follows_mouse: bool,
    /// Thème du terminal en mode sombre et en mode clair : nom d'une palette intégrée ou d'un fichier
    /// de `terminal-themes/` (voir `terminal::theme::TermThemes`).
    pub theme_dark: String,
    pub theme_light: String,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        Self {
            font_family: None,
            font_size: 14.0,
            line_height: 1.0,
            cursor_style: CursorStyle::Block,
            cursor_blink: true,
            option_as_alt: false,
            minimum_contrast: None,
            bold_is_bright: true,
            padding: (8.0, 6.0),
            // Défauts d'Orca (`default-global-settings.ts`, l. 115–117 et 139).
            copy_on_select: false,
            right_click_paste: cfg!(target_os = "windows"),
            // Inverse de `skipCloseTerminalWithRunningProcessConfirm` (faux), l. 234.
            confirm_close_running: true,
            // Défaut d'Orca, l. 131.
            focus_follows_mouse: false,
            theme_dark: "One Dark".into(),
            theme_light: "Tango Light".into(),
        }
    }
}

impl Settings {
    /// Valeur d'une clé racine non reconnue (`quick_commands`…), telle que lue. Clés `tabs` lues
    /// ainsi : `park_after_s`, délai avant qu'un onglet caché soit stationné (secondes, défaut 30,
    /// 0 = jamais, plafonné à un jour, `parking::Policy`) ; `ctrl_tab_order`, ordre de Ctrl-Tab
    /// (`"mru"` par défaut, du plus récent au plus ancien, ou `"sequential"`, l'ordre de la barre,
    /// `tab_switcher::CtrlTabOrder`).
    pub fn root_value(&self, key: &str) -> Option<&Value> {
        self.rest.get(key)
    }

    /// Écrit la clé `key` de la racine (hors `theme`) ; les autres restent.
    pub fn set_root_value(&mut self, key: &str, value: Value) {
        self.rest.insert(key.into(), value);
    }

    /// Dernière permission choisie au lancement de l'agent `agent` (`agents.<id>.lastPermission`,
    /// J6b), telle qu'écrite ; absente ou pas une chaîne : `None`.
    pub fn last_permission(&self, agent: &str) -> Option<&str> {
        self.agent_value(Some(agent), "lastPermission")?.as_str()
    }

    /// Écrit `agents.<id>.lastPermission` ; les autres clés d'`agents` (lues par le démon) restent.
    pub fn set_last_permission(&mut self, agent: &str, value: &str) {
        self.set_agent_value(Some(agent), "lastPermission", Some(Value::from(value)));
    }

    /// `agents.<key>` (`agent` absent) ou `agents.<agent>.<key>`, tel qu'écrit.
    pub fn agent_value(&self, agent: Option<&str>, key: &str) -> Option<&Value> {
        let agents = self.rest.get("agents")?;
        match agent {
            Some(id) => agents.get(id)?.get(key),
            None => agents.get(key),
        }
    }

    /// Écrit (`Some`) ou retire (`None`) `agents.<key>` ou `agents.<agent>.<key>` ; les autres clés
    /// d'`agents` (lues par le démon) restent, et un `agents.<agent>` vidé par le retrait part avec.
    /// `agents` ou `agents.<agent>` qui n'est pas un objet (fichier écrit à la main) : rien n'est écrit.
    pub fn set_agent_value(&mut self, agent: Option<&str>, key: &str, value: Option<Value>) {
        if value.is_none() && self.agent_value(agent, key).is_none() {
            return;
        }
        let Value::Object(agents) = self
            .rest
            .entry("agents")
            .or_insert_with(|| Value::Object(Map::new()))
        else {
            return;
        };
        let Some(id) = agent else {
            match value {
                Some(v) => agents.insert(key.into(), v),
                None => agents.shift_remove(key),
            };
            return;
        };
        let Value::Object(per) = agents
            .entry(id)
            .or_insert_with(|| Value::Object(Map::new()))
        else {
            return;
        };
        match value {
            Some(v) => {
                per.insert(key.into(), v);
            }
            None => {
                // `remove` déplacerait la dernière clé à la place de celle retirée (`preserve_order`).
                per.shift_remove(key);
                if per.is_empty() {
                    agents.shift_remove(id);
                }
            }
        }
    }

    /// Réglages du terminal. Une valeur invalide garde le défaut et ajoute un avertissement (en
    /// français, nommant la clé) ; le reste du fichier reste valide. Les nombres hors bornes sont
    /// ramenés dans leurs bornes, avec un avertissement (`bounded`, pour toute clé bornée).
    pub fn terminal(&self) -> (TerminalSettings, Vec<String>) {
        let mut out = TerminalSettings::default();
        let mut warnings = Vec::new();
        let table = match self.rest.get("terminal") {
            None => return (out, warnings),
            Some(Value::Object(table)) => table,
            Some(_) => {
                warnings.push("terminal : objet attendu, réglages par défaut".into());
                return (out, warnings);
            }
        };
        let mut read = |key: &str, apply: &mut dyn FnMut(&Value) -> bool| {
            if let Some(value) = table.get(key)
                && !apply(value)
            {
                warnings.push(format!(
                    "terminal.{key} : valeur invalide ({value}), défaut gardé"
                ));
            }
        };
        let number = |v: &Value| v.as_f64().map(|n| n as f32);
        // Nombre ramené à `lo..=hi` ; hors bornes, l'utilisateur l'apprend.
        let mut clamped = Vec::new();
        let mut bounded = |key: &str, v: &Value, lo: f32, hi: f32| -> Option<f32> {
            let n = number(v)?;
            let used = n.clamp(lo, hi);
            if used != n {
                clamped.push(format!(
                    "terminal.{key} = {v} hors bornes ({lo}–{hi}) : {used} utilisé"
                ));
            }
            Some(used)
        };
        read("font_family", &mut |v| match v {
            Value::Null => true,
            Value::String(s) if !s.trim().is_empty() => {
                out.font_family = Some(s.trim().to_owned());
                true
            }
            _ => false,
        });
        read("font_size", &mut |v| {
            bounded("font_size", v, 6.0, 72.0)
                .map(|n| out.font_size = n)
                .is_some()
        });
        read("line_height", &mut |v| {
            bounded("line_height", v, 0.8, 2.0)
                .map(|n| out.line_height = n)
                .is_some()
        });
        read("cursor_style", &mut |v| {
            CursorStyle::deserialize(v)
                .map(|s| out.cursor_style = s)
                .is_ok()
        });
        read("cursor_blink", &mut |v| {
            v.as_bool().map(|b| out.cursor_blink = b).is_some()
        });
        read("option_as_alt", &mut |v| {
            v.as_bool().map(|b| out.option_as_alt = b).is_some()
        });
        read("bold_is_bright", &mut |v| {
            v.as_bool().map(|b| out.bold_is_bright = b).is_some()
        });
        read("copy_on_select", &mut |v| {
            v.as_bool().map(|b| out.copy_on_select = b).is_some()
        });
        read("right_click_paste", &mut |v| {
            v.as_bool().map(|b| out.right_click_paste = b).is_some()
        });
        read("confirm_close_running", &mut |v| {
            v.as_bool().map(|b| out.confirm_close_running = b).is_some()
        });
        read("focus_follows_mouse", &mut |v| {
            v.as_bool().map(|b| out.focus_follows_mouse = b).is_some()
        });
        for (key, slot) in [
            ("theme_dark", &mut out.theme_dark),
            ("theme_light", &mut out.theme_light),
        ] {
            read(key, &mut |v| match v.as_str().map(str::trim) {
                Some(name) if !name.is_empty() => {
                    *slot = name.to_owned();
                    true
                }
                _ => false,
            });
        }
        read("minimum_contrast", &mut |v| match v {
            Value::Null => true,
            _ => bounded("minimum_contrast", v, 1.0, 21.0)
                .map(|n| out.minimum_contrast = Some(n))
                .is_some(),
        });
        read("padding", &mut |v| match v.as_array().map(Vec::as_slice) {
            Some([x, y]) => match (number(x), number(y)) {
                (Some(x), Some(y)) if x >= 0.0 && y >= 0.0 => {
                    out.padding = (x, y);
                    true
                }
                _ => false,
            },
            _ => false,
        });
        warnings.extend(clamped);
        (out, warnings)
    }

    /// Sous-clés de `terminal`, à modifier. Les autres restent ; une valeur `terminal` qui n'est pas un
    /// objet (déjà invalide) est remplacée.
    fn terminal_table(&mut self) -> &mut Map<String, Value> {
        let terminal = self
            .rest
            .entry("terminal")
            .or_insert_with(|| Value::Object(Map::new()));
        if !terminal.is_object() {
            *terminal = Value::Object(Map::new());
        }
        let Value::Object(table) = terminal else {
            unreachable!("objet posé juste au-dessus");
        };
        table
    }

    /// Écrit `terminal.confirm_close_running`.
    pub fn set_terminal_confirm_close_running(&mut self, on: bool) {
        self.terminal_table()
            .insert("confirm_close_running".into(), Value::Bool(on));
    }

    /// Écrit la sous-clé `key` de `terminal` (import d'un autre terminal) ; les autres restent.
    pub fn set_terminal_value(&mut self, key: &str, value: Value) {
        self.terminal_table().insert(key.into(), value);
    }

    /// Écrit `terminal.font_size` (ramenée à 6–72), ou la retire avec `None`.
    pub fn set_terminal_font_size(&mut self, size: Option<f32>) {
        let table = self.terminal_table();
        match size {
            None => {
                table.shift_remove("font_size");
            }
            Some(size) => {
                table.insert("font_size".into(), number_value(size.clamp(6.0, 72.0)));
            }
        }
    }

    /// Zoom de l'interface, clé `ui.zoom` (1,0 absent). Hors de 0,7–2 : ramené, avec un
    /// avertissement ; pas un nombre : 1,0, avec un avertissement.
    pub fn ui_zoom(&self) -> (f32, Vec<String>) {
        use nyris_ui::zoom::{MAX, MIN};
        let Some(value) = self.rest.get("ui").and_then(|ui| ui.get("zoom")) else {
            return (1.0, Vec::new());
        };
        match value.as_f64().map(|n| n as f32) {
            Some(n) if (MIN..=MAX).contains(&n) => (n, Vec::new()),
            Some(n) => {
                let used = n.clamp(MIN, MAX);
                (used, vec![format!("ui.zoom : {value} ramené à {used}")])
            }
            None => (
                1.0,
                vec![format!("ui.zoom : valeur invalide ({value}), défaut gardé")],
            ),
        }
    }

    /// Écrit `ui.zoom` au dixième, ou la retire avec `None` ; les autres sous-clés de `ui` restent.
    pub fn set_ui_zoom(&mut self, zoom: Option<f32>) {
        let ui = self
            .rest
            .entry("ui")
            .or_insert_with(|| Value::Object(Map::new()));
        if !ui.is_object() {
            *ui = Value::Object(Map::new());
        }
        let Value::Object(table) = ui else {
            unreachable!("objet posé juste au-dessus");
        };
        match zoom {
            None => {
                table.shift_remove("zoom");
            }
            Some(zoom) => {
                table.insert("zoom".into(), number_value((zoom * 10.).round() / 10.));
            }
        }
    }
}

/// Nombre écrit par le texte : 13.1_f32 s'écrirait 13.100000381469727 ; un entier s'écrit sans `.0`.
fn number_value(n: f32) -> Value {
    if n.fract() == 0.0 {
        Value::from(n as i64)
    } else {
        Value::from(n.to_string().parse::<f64>().unwrap_or(f64::from(n)))
    }
}

/// Avertissements des réglages du terminal (valeur invalide, hors bornes), du zoom, de la barre
/// d'état et des commandes rapides
/// ignorées dans un toast, à chaque lecture de `settings.json` (lancement ; rechargement s'il en
/// vient un). Un seul toast, remplacé à chaque lecture, sans fermeture automatique : il reste
/// jusqu'à ce qu'on l'ait lu.
pub(crate) fn show_warnings(settings: &Settings, cx: &mut App) {
    let (_, mut warnings) = settings.terminal();
    warnings.extend(settings.ui_zoom().1);
    warnings.extend(crate::status_bar::Prefs::read(settings).1);
    let quick = crate::terminal::quick_commands::quick_commands(settings).1;
    let ignored = quick.len();
    crate::terminal::quick_commands::warned(quick.clone(), cx);
    warnings.extend(quick);
    warnings_toast(warnings, ignored, cx);
}

/// Toast des réglages (un seul, remplacé) ; les `ignored` derniers avertissements sont des entrées
/// ignorées (commandes rapides), les autres des valeurs corrigées.
pub(crate) fn warnings_toast(warnings: Vec<String>, ignored: usize, cx: &mut App) {
    struct SettingsToast;
    if warnings.is_empty() {
        return;
    }
    let title = toast_title(warnings.len(), ignored);
    crate::menus::show_toast(
        Notification::warning(warnings.join("\n"))
            .title(title)
            .autohide(false)
            .id::<SettingsToast>(),
        cx,
    );
}

/// « settings.json : 3 réglages corrigés ou ignorés » : `n` avertissements, dont `ignored` entrées
/// ignorées.
fn toast_title(n: usize, ignored: usize) -> String {
    let s = if n == 1 { "" } else { "s" };
    let what = if ignored == 0 {
        format!("corrigé{s}")
    } else if ignored == n {
        format!("ignoré{s}")
    } else {
        format!("corrigé{s} ou ignoré{s}")
    };
    format!("settings.json : {n} réglage{s} {what}")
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

    fn terminal_of(json: &str) -> (TerminalSettings, Vec<String>) {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), json);
        let Loaded::Ok(settings) = load(&path) else {
            panic!("réglages attendus");
        };
        settings.terminal()
    }

    #[test]
    fn terminal_settings_defaults_and_clamps() {
        let (defaults, warnings) = terminal_of("{}");
        assert!(warnings.is_empty());
        assert_eq!(defaults, TerminalSettings::default());
        assert_eq!(defaults.font_size, 14.0);
        assert_eq!(defaults.line_height, 1.0);
        assert_eq!(defaults.cursor_style, CursorStyle::Block);
        assert!(defaults.cursor_blink && defaults.bold_is_bright && !defaults.option_as_alt);
        assert_eq!(defaults.minimum_contrast, None);
        assert_eq!(defaults.padding, (8.0, 6.0));
        assert!(defaults.confirm_close_running);
        assert!(!defaults.focus_follows_mouse);

        let (t, warnings) = terminal_of(
            r#"{"terminal":{"font_size":200,"line_height":0.1,"minimum_contrast":40,
                "font_family":"Menlo","cursor_style":"bar","cursor_blink":false,
                "bold_is_bright":false,"padding":[4,2],"scrollback":9000,
                "copy_on_select":true,"right_click_paste":true,"confirm_close_running":false,
                "focus_follows_mouse":true,"theme_dark":" Dracula ","theme_light":""}}"#,
        );
        // Trois bornes, et `theme_light` vide (défaut gardé).
        assert_eq!(warnings.len(), 4, "{warnings:?}");
        assert_eq!(t.theme_dark, "Dracula");
        assert_eq!(t.theme_light, "Tango Light");
        assert_eq!(t.font_size, 72.0);
        assert_eq!(t.line_height, 0.8);
        assert_eq!(t.minimum_contrast, Some(21.0));
        assert_eq!(t.font_family.as_deref(), Some("Menlo"));
        assert_eq!(t.cursor_style, CursorStyle::Bar);
        assert!(!t.cursor_blink && !t.bold_is_bright);
        assert!(t.copy_on_select && t.right_click_paste);
        assert!(!t.confirm_close_running);
        assert!(t.focus_follows_mouse);
        assert_eq!(t.padding, (4.0, 2.0));
        let (t, _) = terminal_of(r#"{"terminal":{"font_size":1,"minimum_contrast":0}}"#);
        assert_eq!((t.font_size, t.minimum_contrast), (6.0, Some(1.0)));
        // Valeur invalide : défaut gardé, avertissement (toast).
        let (t, warnings) = terminal_of(r#"{"terminal":{"confirm_close_running":"non"}}"#);
        assert!(t.confirm_close_running);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].contains("confirm_close_running"),
            "{warnings:?}"
        );
    }

    /// Valeur hors bornes : ramenée à la borne, et l'utilisateur le saura (report 18).
    #[test]
    fn out_of_bounds_settings_warn() {
        let (t, warnings) = terminal_of(
            r#"{"terminal":{"font_size":200,"line_height":0.5,"minimum_contrast":0.5}}"#,
        );
        assert_eq!(
            (t.font_size, t.line_height, t.minimum_contrast),
            (72.0, 0.8, Some(1.0))
        );
        assert_eq!(
            warnings,
            [
                "terminal.font_size = 200 hors bornes (6–72) : 72 utilisé",
                "terminal.line_height = 0.5 hors bornes (0.8–2) : 0.8 utilisé",
                "terminal.minimum_contrast = 0.5 hors bornes (1–21) : 1 utilisé",
            ]
        );
        // Dans les bornes, bornes comprises : rien à dire.
        let (_, warnings) =
            terminal_of(r#"{"terminal":{"font_size":72,"line_height":0.8,"minimum_contrast":21}}"#);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    /// Avertissements des réglages en toast dans la fenêtre (lancement).
    #[gpui::test]
    fn clamped_settings_raise_toast(cx: &mut gpui::TestAppContext) {
        use gpui::{AppContext as _, EmptyView};
        use gpui_kit::component::{Root, WindowExt as _};
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        cx.update(|cx| nyris_ui::init(cx, nyris_ui::ThemeChoice::Dark, &dir.path().join("themes")));
        let window = cx.add_window(|window, cx| Root::new(cx.new(|_| EmptyView), window, cx));
        let toasts = |cx: &mut gpui::TestAppContext| {
            window
                .update(cx, |_, window, cx| window.notifications(cx).len())
                .unwrap()
        };
        cx.update(|cx| show_warnings(&Settings::default(), cx));
        cx.run_until_parked();
        assert_eq!(toasts(cx), 0, "rien à signaler");
        // Commande rapide ignorée : signalée aussi.
        let quick = write(dir.path(), r#"{"quick_commands":[{"label":"L"}]}"#);
        let Loaded::Ok(quick) = load(&quick) else {
            panic!("réglages attendus");
        };
        cx.update(|cx| show_warnings(&quick, cx));
        cx.run_until_parked();
        assert_eq!(toasts(cx), 1);
        let path = write(dir.path(), r#"{"terminal":{"font_size":200}}"#);
        let Loaded::Ok(settings) = load(&path) else {
            panic!("réglages attendus");
        };
        cx.update(|cx| show_warnings(&settings, cx));
        cx.run_until_parked();
        assert_eq!(toasts(cx), 1);
        // Signalés de nouveau (rechargement) : remplacé, pas empilé.
        cx.update(|cx| show_warnings(&settings, cx));
        cx.run_until_parked();
        assert_eq!(toasts(cx), 1);
    }

    #[test]
    fn toast_title_says_corrected_or_ignored() {
        assert_eq!(toast_title(1, 0), "settings.json : 1 réglage corrigé");
        assert_eq!(toast_title(1, 1), "settings.json : 1 réglage ignoré");
        assert_eq!(toast_title(3, 0), "settings.json : 3 réglages corrigés");
        assert_eq!(toast_title(2, 2), "settings.json : 2 réglages ignorés");
        assert_eq!(
            toast_title(3, 1),
            "settings.json : 3 réglages corrigés ou ignorés"
        );
    }

    #[test]
    fn invalid_terminal_key_warns_and_defaults() {
        let (t, warnings) = terminal_of(
            r#"{"theme":"dark","terminal":{"font_size":"grand","option_as_alt":true}}"#,
        );
        assert_eq!(t.font_size, 14.0);
        assert!(t.option_as_alt);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("font_size"), "{warnings:?}");
        let (t, warnings) = terminal_of(r#"{"terminal":{"padding":[-1,2],"cursor_style":"x"}}"#);
        assert_eq!(t, TerminalSettings::default());
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        let (_, warnings) = terminal_of(r#"{"terminal":5}"#);
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn ui_zoom_read_and_clamped() {
        let dir = tempfile::tempdir().unwrap();
        let read = |json: &str| {
            let Loaded::Ok(s) = load(&write(dir.path(), json)) else {
                panic!("réglages valides attendus")
            };
            s.ui_zoom()
        };
        assert_eq!(read("{}"), (1.0, Vec::<String>::new()));
        let (zoom, warnings) = read(r#"{"ui":{"zoom":5}}"#);
        assert_eq!(zoom, 2.0);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("ui.zoom"), "{warnings:?}");
        let (zoom, warnings) = read(r#"{"ui":{"zoom":0.5}}"#);
        assert_eq!(zoom, 0.7);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        let (zoom, warnings) = read(r#"{"ui":{"zoom":"x"}}"#);
        assert_eq!(zoom, 1.0);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(read(r#"{"ui":{"zoom":1.3}}"#), (1.3, Vec::<String>::new()));
    }

    #[test]
    fn ui_zoom_write_keeps_ui_subkeys() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), r#"{"ui":{"autre":1}}"#);
        let Loaded::Ok(mut settings) = load(&path) else {
            panic!("réglages valides attendus")
        };
        let saved = |settings: &Settings| {
            save(settings, &path).unwrap();
            let text = std::fs::read_to_string(&path).unwrap();
            serde_json::from_str::<Value>(&text).unwrap()["ui"].clone()
        };
        settings.set_ui_zoom(Some(1.2));
        assert_eq!(saved(&settings), serde_json::json!({"autre":1,"zoom":1.2}));
        settings.set_ui_zoom(None);
        assert_eq!(saved(&settings), serde_json::json!({"autre":1}));
    }

    #[test]
    fn font_size_save_keeps_terminal_subkeys() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(
            dir.path(),
            r#"{"terminal":{"shell_integration":false,"font_size":14}}"#,
        );
        let Loaded::Ok(mut settings) = load(&path) else {
            panic!("réglages attendus");
        };
        settings.set_terminal_font_size(Some(16.0));
        save(&settings, &path).unwrap();
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved["terminal"]["shell_integration"], false);
        assert_eq!(saved["terminal"]["font_size"], 16);

        settings.set_terminal_font_size(Some(13.1));
        assert_eq!(settings.rest["terminal"]["font_size"], 13.1);
        settings.set_terminal_font_size(None);
        assert_eq!(
            settings.rest["terminal"],
            serde_json::json!({"shell_integration": false})
        );
        assert_eq!(settings.terminal().0.font_size, 14.0);

        // Écriture générique (import) : les autres sous-clés restent.
        settings.set_terminal_value("cursor_style", Value::from("bar"));
        assert_eq!(
            settings.rest["terminal"],
            serde_json::json!({"shell_integration": false, "cursor_style": "bar"})
        );
        assert_eq!(settings.terminal().0.cursor_style, CursorStyle::Bar);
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

    /// Retirer une clé d'`agents.codex` (ou un agent vidé d'`agents`) garde l'ordre des autres.
    #[test]
    fn agent_value_removal_keeps_key_order() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(
            dir.path(),
            r#"{"agents":{"codex":{"command":"c","args":"a","lastPermission":"default","x":1},"claude":{"args":"z"},"default":"codex","setupStartup":"wait-for-setup"}}"#,
        );
        let Loaded::Ok(mut settings) = load(&path) else {
            panic!("réglages attendus");
        };
        settings.set_agent_value(Some("codex"), "command", None);
        settings.set_agent_value(Some("claude"), "args", None);
        let keys = |v: Option<&Value>| -> Vec<String> {
            v.and_then(Value::as_object)
                .map(|o| o.keys().cloned().collect())
                .unwrap_or_default()
        };
        let agents = settings.root_value("agents");
        assert_eq!(
            keys(agents.and_then(|a| a.get("codex"))),
            ["args", "lastPermission", "x"]
        );
        assert_eq!(keys(agents), ["codex", "default", "setupStartup"]);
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
