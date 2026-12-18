//! Barre de menus et réglages en mémoire.

use std::path::PathBuf;

use gpui::{App, Global, Menu, MenuItem};
use nyris_ui::ThemeChoice;

use crate::commands::{CloseWindow, Quit, ThemeDark, ThemeLight, ThemeSystem};
use crate::settings::{self, Settings};

/// Réglages en mémoire. `path` vaut `None` quand le fichier était invalide : on ne l'écrase pas.
pub struct AppSettings {
    pub settings: Settings,
    pub path: Option<PathBuf>,
}

impl Global for AppSettings {}

/// Actions globales, puis menus (qui lisent les raccourcis déjà liés par `keymap::install_defaults`).
pub fn init(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    // Différé : l'action arrive pendant la mise à jour de la fenêtre (frappe, palette), qui ne
    // peut pas être reprise avant la fin de celle-ci.
    cx.on_action(|_: &CloseWindow, cx| {
        cx.defer(|cx| {
            if let Some(window) = cx.active_window() {
                window
                    .update(cx, |_, window, _| window.remove_window())
                    .ok();
            }
        })
    });
    cx.on_action(|_: &ThemeSystem, cx| choose_theme(ThemeChoice::System, cx));
    cx.on_action(|_: &ThemeLight, cx| choose_theme(ThemeChoice::Light, cx));
    cx.on_action(|_: &ThemeDark, cx| choose_theme(ThemeChoice::Dark, cx));

    set_menus(cx);
}

/// (Re)pose la barre de menus. macOS y fige le raccourci affiché, et actif, de chaque entrée au
/// moment de la pose : à refaire après tout changement du keymap (rechargement de `keybindings.json`).
pub(crate) fn set_menus(cx: &mut App) {
    let choice = cx.global::<AppSettings>().settings.theme;
    cx.set_menus([
        Menu::new("Nyris").items([MenuItem::action("Quitter", Quit)]),
        Menu::new("Fichier").items([MenuItem::action("Fermer la fenêtre", CloseWindow)]),
        Menu::new("Affichage").items([MenuItem::submenu(Menu::new("Thème").items([
            MenuItem::action("Système", ThemeSystem).checked(choice == ThemeChoice::System),
            MenuItem::action("Clair", ThemeLight).checked(choice == ThemeChoice::Light),
            MenuItem::action("Sombre", ThemeDark).checked(choice == ThemeChoice::Dark),
        ]))]),
    ]);
}

fn choose_theme(choice: ThemeChoice, cx: &mut App) {
    nyris_ui::set_theme_choice(choice, None, cx);
    let state = cx.global_mut::<AppSettings>();
    state.settings.theme = choice;
    if let Some(path) = &state.path
        && let Err(e) = settings::save(&state.settings, path)
    {
        tracing::error!("enregistrement de {} : {e}", path.display());
    }
    set_menus(cx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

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
