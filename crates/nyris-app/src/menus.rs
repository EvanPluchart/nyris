//! Barre de menus, actions globales (valables dans toutes les fenêtres), réglages en mémoire.
//!
//! D'après Orca (MIT, commit `aa011193`), ordre et règles seulement, code écrit pour Nyris :
//! `src/main/menu/app-menu-window.ts` (« Fenêtre » : Réduire, Zoom, puis « Tout ramener au premier
//! plan » en dernier ; ⌘M sous macOS seulement, Ctrl-M reste au terminal) et
//! `src/main/menu/register-app-menu.ts` (« Afficher la barre d'état » cochée et « Plein écran » dans
//! l'affichage).

use std::path::{Path, PathBuf};

use gpui::{AnyWindowHandle, App, Global, Menu, MenuItem, Window};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{Root, WindowExt as _};
use nyris_ui::ThemeChoice;

use crate::commands::{
    BringAllToFront, CloseTab, CloseWindow, MinimizeWindow, NewTerminal, OpenJumpPalette,
    OpenKeybindings, OpenKeybindingsFile, OpenSettings, Quit, ThemeDark, ThemeLight, ThemeSystem,
    ToggleFullScreen, ToggleStatusBar, ZoomIn, ZoomOut, ZoomReset, ZoomWindow,
};
use crate::settings::{self, Loaded, Settings};
use crate::settings_window::{Section, open_keymap_file, open_settings};

/// Réglages en mémoire. `path` vaut `None` quand le fichier était invalide : on ne l'écrase pas.
pub struct AppSettings {
    pub settings: Settings,
    pub path: Option<PathBuf>,
}

impl Global for AppSettings {}

/// La fenêtre principale : la fermer quitte l'app ; les toasts s'y replient.
pub struct MainWindow(pub AnyWindowHandle);

impl Global for MainWindow {}

/// Actions globales, puis menus (qui lisent les raccourcis déjà liés par `keymap::install_defaults`).
pub fn init(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| {
        // Avant `quit` : les fenêtres gardent leur enregistrement, seule la dernière écriture part.
        if let Some(link) = crate::daemon_link::Link::global(cx) {
            link.update(cx, |l, _| l.begin_quit());
        }
        cx.quit();
    });
    cx.on_action(|_: &CloseWindow, cx| on_active_window(cx, |w| w.remove_window()));
    // ⌘W sans onglet visé (aucun, barre masquée, fenêtre sans onglets : réglages) : la fenêtre,
    // comme en J3 (`shell::tab_actions` laisse remonter l'action).
    cx.on_action(|_: &CloseTab, cx| on_active_window(cx, |w| w.remove_window()));
    cx.on_action(|_: &MinimizeWindow, cx| on_active_window(cx, |w| w.minimize_window()));
    cx.on_action(|_: &ZoomWindow, cx| on_active_window(cx, |w| w.zoom_window()));
    cx.on_action(|_: &ToggleFullScreen, cx| on_active_window(cx, |w| w.toggle_fullscreen()));
    cx.on_action(|_: &BringAllToFront, cx| {
        cx.defer(|cx| {
            cx.activate(true);
            for window in front_order(cx) {
                window
                    .update(cx, |_, window, _| window.activate_window())
                    .ok();
            }
        })
    });
    cx.on_action(|_: &OpenSettings, cx| open_settings(Section::Appearance, cx));
    cx.on_action(|_: &OpenKeybindings, cx| open_settings(Section::Keybindings, cx));
    cx.on_action(|_: &OpenKeybindingsFile, cx| open_keymap_file(cx));
    cx.on_action(|_: &ThemeSystem, cx| choose_theme(ThemeChoice::System, cx));
    cx.on_action(|_: &ThemeLight, cx| choose_theme(ThemeChoice::Light, cx));
    cx.on_action(|_: &ThemeDark, cx| choose_theme(ThemeChoice::Dark, cx));
    cx.on_action(|_: &ZoomIn, cx| zoom_ui(Some(1), cx));
    cx.on_action(|_: &ZoomOut, cx| zoom_ui(Some(-1), cx));
    cx.on_action(|_: &ZoomReset, cx| zoom_ui(None, cx));
    // Barre d'état montrée ou masquée, enregistrée, dans toutes les fenêtres.
    cx.on_action(|_: &ToggleStatusBar, cx| {
        let mut prefs = crate::status_bar::prefs(cx);
        prefs.visible = !prefs.visible;
        crate::status_bar::set_prefs(prefs, cx);
    });

    set_menus(cx);
}

/// `f` sur la fenêtre active. Différé : l'action arrive pendant la mise à jour de la fenêtre
/// (frappe, palette), qui ne peut pas être reprise avant la fin de celle-ci.
fn on_active_window(cx: &mut App, f: impl FnOnce(&mut Window) + 'static) {
    cx.defer(move |cx| {
        if let Some(window) = cx.active_window() {
            window.update(cx, |_, window, _| f(window)).ok();
        }
    })
}

/// Fenêtres à `Root` dans l'ordre où les ramener devant : l'active en dernier, pour qu'elle le
/// reste.
fn front_order(cx: &mut App) -> Vec<AnyWindowHandle> {
    let active = cx.active_window();
    let mut windows: Vec<AnyWindowHandle> = cx
        .windows()
        .into_iter()
        .filter(|w| Some(*w) != active)
        .chain(active)
        .collect();
    windows.retain(|w| has_root(*w, cx));
    windows
}

/// (Re)pose la barre de menus. macOS y fige le raccourci affiché, et actif, de chaque entrée au
/// moment de la pose : à refaire après tout changement du keymap (rechargement de `keybindings.json`).
pub(crate) fn set_menus(cx: &mut App) {
    let choice = cx.global::<AppSettings>().settings.theme;
    let bar = crate::status_bar::prefs(cx).visible;
    cx.set_menus([
        Menu::new("Nyris").items([
            MenuItem::action("Réglages…", OpenSettings),
            MenuItem::action("Raccourcis clavier…", OpenKeybindings),
            MenuItem::separator(),
            MenuItem::action("Quitter", Quit),
        ]),
        // J4c insère « Nouvelle fenêtre » après « Nouvel onglet ».
        Menu::new("Fichier").items([
            MenuItem::action("Nouvel onglet", NewTerminal),
            MenuItem::action("Fermer l'onglet", CloseTab),
            MenuItem::action("Fermer la fenêtre", CloseWindow),
        ]),
        Menu::new("Affichage").items([
            MenuItem::action("Zoom avant", ZoomIn),
            MenuItem::action("Zoom arrière", ZoomOut),
            MenuItem::action("Taille réelle", ZoomReset),
            MenuItem::separator(),
            MenuItem::action("Plein écran", ToggleFullScreen),
            MenuItem::action("Afficher la barre d'état", ToggleStatusBar).checked(bar),
            MenuItem::action("Palette de saut", OpenJumpPalette),
            MenuItem::separator(),
            MenuItem::submenu(Menu::new("Thème").items([
                MenuItem::action("Système", ThemeSystem).checked(choice == ThemeChoice::System),
                MenuItem::action("Clair", ThemeLight).checked(choice == ThemeChoice::Light),
                MenuItem::action("Sombre", ThemeDark).checked(choice == ThemeChoice::Dark),
            ])),
        ]),
        // J4c insère ses entrées et la liste des fenêtres entre le séparateur et « Tout ramener au
        // premier plan ».
        Menu::new("Fenêtre").items([
            MenuItem::action("Réduire", MinimizeWindow),
            MenuItem::action("Zoom", ZoomWindow),
            MenuItem::separator(),
            MenuItem::action("Tout ramener au premier plan", BringAllToFront),
        ]),
    ]);
}

/// `window` a-t-elle une `Root` ? Sans elle, un toast y panique.
pub(crate) fn has_root(window: AnyWindowHandle, cx: &mut App) -> bool {
    window
        .update(cx, |root, _, _| root.downcast::<Root>().is_ok())
        .unwrap_or(false)
}

/// Fenêtre d'un toast : l'active, sinon la principale, sinon la première, parmi celles qui ont
/// une `Root`. `None` si aucune.
pub fn toast_window(cx: &mut App) -> Option<AnyWindowHandle> {
    let main = cx.try_global::<MainWindow>().map(|main| main.0);
    cx.active_window()
        .into_iter()
        .chain(main)
        .chain(cx.windows())
        .find(|window| has_root(*window, cx))
}

/// Affiche `note` dans [`toast_window`]. Différé : l'appelant est souvent une action, pendant la
/// mise à jour de cette fenêtre même, où le toast se perdrait sans bruit.
pub fn show_toast(note: Notification, cx: &mut App) {
    cx.defer(move |cx| {
        if let Some(window) = toast_window(cx) {
            window
                .update(cx, |_, window, cx| window.push_notification(note, cx))
                .ok();
        }
    });
}

pub(crate) fn choose_theme(choice: ThemeChoice, cx: &mut App) {
    nyris_ui::set_theme_choice(choice, None, cx);
    let state = cx.global_mut::<AppSettings>();
    state.settings.theme = choice;
    let failed = state
        .path
        .clone()
        .and_then(|path| save_settings(&path, |s| s.theme = choice).err());
    set_menus(cx);
    if let Some(message) = failed {
        tracing::error!("{message}");
        show_toast(
            Notification::error(message).title("Thème non enregistré"),
            cx,
        );
    }
}

/// Zoom de l'interface d'un pas (`None` : 100 %), toutes les fenêtres, enregistré dans `ui.zoom`
/// (retiré à 100 %). Rien d'écrit si la valeur ne change pas.
fn zoom_ui(delta: Option<i32>, cx: &mut App) {
    let current = nyris_ui::zoom::ui_zoom(cx);
    let zoom = nyris_ui::zoom::step(current, delta);
    if zoom == current {
        return;
    }
    nyris_ui::zoom::set_ui_zoom(zoom, cx);
    cx.refresh_windows();
    let saved = (zoom != 1.0).then_some(zoom);
    let state = cx.global_mut::<AppSettings>();
    state.settings.set_ui_zoom(saved);
    let failed = state
        .path
        .clone()
        .and_then(|path| save_settings(&path, |s| s.set_ui_zoom(saved)).err());
    if let Some(message) = failed {
        tracing::error!("{message}");
        show_toast(
            Notification::error(message).title("Zoom non enregistré"),
            cx,
        );
    }
}

/// Relit `settings.json` juste avant d'écrire et n'y change que ce que fait `edit` : une clé ajoutée
/// à la main pendant que l'app tourne est gardée. Fichier devenu invalide : rien n'est écrit.
pub(crate) fn save_settings(path: &Path, edit: impl FnOnce(&mut Settings)) -> Result<(), String> {
    let mut fresh = match settings::load(path) {
        Loaded::Missing => Settings::default(),
        Loaded::Ok(fresh) => fresh,
        Loaded::Invalid(reason) => {
            return Err(format!(
                "{} est invalide ({reason}) : corrige-le, il n'a pas été modifié.",
                path.display()
            ));
        }
    };
    edit(&mut fresh);
    settings::save(&fresh, path).map_err(|e| format!("enregistrement de {} : {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext as _, EmptyView, TestAppContext};

    fn init_with(cx: &mut TestAppContext, dir: &std::path::Path, path: Option<PathBuf>) {
        cx.executor().allow_parking();
        cx.update(|cx| {
            nyris_ui::init(cx, ThemeChoice::System, &dir.join("themes"));
            cx.set_global(AppSettings {
                settings: Settings::default(),
                path,
            });
        });
        cx.run_until_parked();
    }

    /// Fichier invalide au lancement (`path: None`) : changer de thème ne l'écrase pas.
    #[gpui::test]
    fn theme_change_keeps_invalid_file(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, r#"{"theme":"#).unwrap();
        init_with(cx, dir.path(), None);
        cx.update(|cx| choose_theme(ThemeChoice::Dark, cx));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), r#"{"theme":"#);
    }

    /// Fichier rendu invalide à la main pendant que l'app tourne : on ne l'écrase pas.
    #[gpui::test]
    fn theme_change_refuses_file_made_invalid(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, r#"{"theme":"light"}"#).unwrap();
        init_with(cx, dir.path(), Some(file.clone()));
        std::fs::write(&file, r#"{"theme":"light","#).unwrap();
        cx.update(|cx| choose_theme(ThemeChoice::Dark, cx));
        cx.run_until_parked();
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            r#"{"theme":"light","#
        );
    }

    /// Une clé ajoutée à la main pendant que l'app tourne survit au changement de thème.
    #[gpui::test]
    fn theme_change_keeps_keys_edited_meanwhile(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, r#"{"theme":"light"}"#).unwrap();
        init_with(cx, dir.path(), Some(file.clone()));
        std::fs::write(&file, r#"{"theme":"light","editeur":{"taille":14}}"#).unwrap();
        cx.update(|cx| choose_theme(ThemeChoice::Dark, cx));
        let saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(saved["editeur"]["taille"], 14);
        assert_eq!(saved["theme"], "dark");
    }

    /// Sans `Root` un toast panique : ni l'active, ni la principale, ni la première ne comptent
    /// si elles n'en ont pas ; aucune fenêtre ne convient, pas de toast.
    #[gpui::test]
    fn toast_window_skips_windows_without_root(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let plain = cx.add_window(|_, _| EmptyView);
        cx.update(|cx| cx.set_global(MainWindow(plain.into())));
        assert_eq!(cx.update(toast_window), None);

        let rooted = cx.add_window(|window, cx| Root::new(cx.new(|_| EmptyView), window, cx));
        plain
            .update(cx, |_, window, _| window.activate_window())
            .unwrap();
        assert_eq!(cx.update(toast_window), Some(rooted.into()));
    }

    /// ⌘= au maximum (200 %) : rien ne change, rien n'est écrit.
    #[gpui::test]
    fn zoom_at_limit_writes_nothing(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, r#"{"ui":{"zoom":2}}"#).unwrap();
        init_with(cx, dir.path(), Some(file.clone()));
        cx.update(|cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        std::fs::write(&file, r#"{"ui":{"zoom":2},"edite":1}"#).unwrap();
        cx.update(|cx| zoom_ui(Some(1), cx));
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| nyris_ui::zoom::ui_zoom(cx)), 2.0);
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            r#"{"ui":{"zoom":2},"edite":1}"#
        );
        // Un pas en arrière écrit, lui.
        cx.update(|cx| zoom_ui(Some(-1), cx));
        let saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(saved["ui"]["zoom"], 1.9);
    }

    /// Menus posés par `init`, préférences de la barre d'état par défaut (montrée).
    fn init_menus(cx: &mut TestAppContext) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        init_with(cx, dir.path(), None);
        cx.update(|cx| {
            cx.set_global(crate::status_bar::StatusPrefs(Default::default()));
            init(cx);
        });
        dir
    }

    /// Barre de menus en texte : chaque menu, ses entrées (`—` séparateur, `✓ ` cochée, `Nom ›`
    /// sous-menu).
    fn menu_tree(cx: &mut TestAppContext) -> Vec<(String, Vec<String>)> {
        use gpui::OwnedMenuItem;
        let menus = cx.update(|cx| cx.get_menus()).expect("barre de menus");
        menus
            .into_iter()
            .map(|menu| {
                let items = menu
                    .items
                    .iter()
                    .map(|item| match item {
                        OwnedMenuItem::Separator => "—".to_owned(),
                        OwnedMenuItem::Submenu(sub) => format!("{} ›", sub.name),
                        OwnedMenuItem::SystemMenu(sys) => sys.name.to_string(),
                        OwnedMenuItem::Action { name, checked, .. } if *checked => {
                            format!("✓ {name}")
                        }
                        OwnedMenuItem::Action { name, .. } => name.clone(),
                    })
                    .collect();
                (menu.name.to_string(), items)
            })
            .collect()
    }

    /// Spec J4 §5.10 : Nyris, Fichier, Affichage, Fenêtre ; « Afficher la barre d'état » cochée,
    /// décochée après `ToggleStatusBar`.
    #[gpui::test]
    fn menu_tree_matches_spec(cx: &mut TestAppContext) {
        let _dir = init_menus(cx);
        let expected = |bar: &str| {
            let owned = |items: &[&str]| items.iter().map(|i| i.to_string()).collect::<Vec<_>>();
            vec![
                (
                    "Nyris".to_owned(),
                    owned(&["Réglages…", "Raccourcis clavier…", "—", "Quitter"]),
                ),
                (
                    "Fichier".to_owned(),
                    owned(&["Nouvel onglet", "Fermer l'onglet", "Fermer la fenêtre"]),
                ),
                (
                    "Affichage".to_owned(),
                    owned(&[
                        "Zoom avant",
                        "Zoom arrière",
                        "Taille réelle",
                        "—",
                        "Plein écran",
                        bar,
                        "Palette de saut",
                        "—",
                        "Thème ›",
                    ]),
                ),
                (
                    "Fenêtre".to_owned(),
                    owned(&["Réduire", "Zoom", "—", "Tout ramener au premier plan"]),
                ),
            ]
        };
        assert_eq!(menu_tree(cx), expected("✓ Afficher la barre d'état"));
        cx.update(|cx| cx.dispatch_action(&ToggleStatusBar));
        cx.run_until_parked();
        assert_eq!(menu_tree(cx), expected("Afficher la barre d'état"));
    }

    /// Fenêtre à `Root`, au premier plan.
    fn rooted(cx: &mut TestAppContext) -> gpui::WindowHandle<Root> {
        let window = cx.add_window(|window, cx| Root::new(cx.new(|_| EmptyView), window, cx));
        window
            .update(cx, |_, window, _| window.activate_window())
            .unwrap();
        window
    }

    /// `ToggleFullScreen` bascule la fenêtre active en plein écran, puis l'en sort.
    #[gpui::test]
    fn fullscreen_toggles(cx: &mut TestAppContext) {
        let _dir = init_menus(cx);
        let window = rooted(cx);
        let full = |cx: &mut TestAppContext| {
            window
                .update(cx, |_, window, _| window.is_fullscreen())
                .unwrap()
        };
        cx.update(|cx| cx.dispatch_action(&ToggleFullScreen));
        cx.run_until_parked();
        assert!(full(cx));
        cx.update(|cx| cx.dispatch_action(&ToggleFullScreen));
        cx.run_until_parked();
        assert!(!full(cx));
    }

    /// « Tout ramener au premier plan » : chaque fenêtre à `Root` passe devant (une sans `Root` est
    /// sautée), l'active en dernier, qui le reste ; qu'elle soit la dernière ouverte ou la première.
    #[gpui::test]
    fn bring_all_to_front_activates_active_last(cx: &mut TestAppContext) {
        let _dir = init_menus(cx);
        let first = rooted(cx);
        let second = rooted(cx);
        let _plain = cx.add_window(|_, _| EmptyView);
        second
            .update(cx, |_, window, _| window.activate_window())
            .unwrap();
        let active = |cx: &mut TestAppContext| cx.update(|cx| cx.active_window());
        assert_eq!(active(cx), Some(second.into()));
        assert_eq!(
            cx.update(front_order),
            [AnyWindowHandle::from(first), second.into()]
        );
        cx.update(|cx| cx.dispatch_action(&BringAllToFront));
        cx.run_until_parked();
        assert_eq!(active(cx), Some(second.into()));
        first
            .update(cx, |_, window, _| window.activate_window())
            .unwrap();
        assert_eq!(
            cx.update(front_order),
            [AnyWindowHandle::from(second), first.into()]
        );
        cx.update(|cx| cx.dispatch_action(&BringAllToFront));
        cx.run_until_parked();
        assert_eq!(active(cx), Some(first.into()));
    }

    #[gpui::test]
    fn theme_change_is_saved(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        init_with(cx, dir.path(), Some(file.clone()));
        cx.update(|cx| choose_theme(ThemeChoice::Dark, cx));
        let crate::settings::Loaded::Ok(saved) = settings::load(&file) else {
            panic!("réglages enregistrés attendus");
        };
        assert_eq!(saved.theme, ThemeChoice::Dark);
    }
}
