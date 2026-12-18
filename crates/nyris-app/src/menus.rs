//! Actions de l'app, raccourcis par défaut et barre de menus.

use std::path::PathBuf;

use gpui::{App, Global, KeyBinding, Menu, MenuItem, actions};
use nyris_ui::ThemeChoice;

use crate::settings::{self, Settings};

// J1b les reprendra dans son registre de commandes.
actions!(
    nyris,
    [
        Quit,
        CloseWindow,
        RetryDaemon,
        ThemeSystem,
        ThemeLight,
        ThemeDark
    ]
);

/// Réglages en mémoire. `path` vaut `None` quand le fichier était invalide : on ne l'écrase pas.
pub struct AppSettings {
    pub settings: Settings,
    pub path: Option<PathBuf>,
}

impl Global for AppSettings {}

/// Actions globales, raccourcis par défaut, puis menus (qui lisent les raccourcis liés).
pub fn init(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &CloseWindow, cx| {
        if let Some(window) = cx.active_window() {
            window
                .update(cx, |_, window, _| window.remove_window())
                .ok();
        }
    });
    cx.on_action(|_: &ThemeSystem, cx| choose_theme(ThemeChoice::System, cx));
    cx.on_action(|_: &ThemeLight, cx| choose_theme(ThemeChoice::Light, cx));
    cx.on_action(|_: &ThemeDark, cx| choose_theme(ThemeChoice::Dark, cx));

    // `KeyBinding::new` ne comprend pas `secondary-` : une chaîne littérale par OS.
    let quit = if cfg!(target_os = "macos") {
        "cmd-q"
    } else if cfg!(target_os = "windows") {
        "alt-f4"
    } else {
        "ctrl-q"
    };
    let close = if cfg!(target_os = "macos") {
        "cmd-w"
    } else {
        "ctrl-w"
    };
    cx.bind_keys([
        KeyBinding::new(quit, Quit, None),
        KeyBinding::new(close, CloseWindow, None),
    ]);
    set_menus(cx);
}

fn set_menus(cx: &mut App) {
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
