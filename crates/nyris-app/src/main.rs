//! `nyris-app` : fenêtre de bureau de Nyris, connectée au démon.

mod commands;
mod daemon_link;
mod daemon_state;
mod dead_key;
mod floating;
mod gpui_tokio;
mod history;
mod jump;
mod keymap;
mod menus;
mod palette;
mod parking;
mod regions;
mod settings;
mod settings_window;
mod shell;
mod sidebar;
mod space_doc;
mod status_bar;
mod tab_area;
mod tab_bar;
mod tab_drag;
mod tab_switcher;
mod tab_title;
mod terminal;
#[cfg(test)]
mod test_support;
mod view_slot;

use std::process::ExitCode;

use gpui::{App, AppContext as _, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use gpui_kit::component::TitleBar;
use nyris_runtime::Paths;
use nyris_ui::NyrisAssets;

use crate::menus::{AppSettings, MainWindow};
use crate::settings::{Loaded, Settings};
use crate::shell::Shell;

fn main() -> ExitCode {
    let paths = match Paths::resolve() {
        Ok(paths) => paths,
        Err(e) => {
            eprintln!("nyris-app : {e}");
            return ExitCode::FAILURE;
        }
    };
    // `rolling::daily` panique s'il ne peut pas créer le dossier.
    if let Err(e) = std::fs::create_dir_all(&paths.logs_dir) {
        eprintln!("nyris-app : {} : {e}", paths.logs_dir.display());
        return ExitCode::FAILURE;
    }
    // Écriture directe, sans tampon : rien n'est perdu si l'app se termine
    // sans rendre la main à `main`.
    tracing_subscriber::fmt()
        .with_writer(tracing_appender::rolling::daily(&paths.logs_dir, "app.log"))
        .with_ansi(false)
        .init();

    let settings_path = paths.settings_path();
    let keybindings_path = paths.keybindings_path();
    let app_settings = match settings::load(&settings_path) {
        Loaded::Missing => AppSettings {
            settings: Settings::default(),
            path: Some(settings_path),
        },
        Loaded::Ok(settings) => AppSettings {
            settings,
            path: Some(settings_path),
        },
        Loaded::Invalid(reason) => {
            tracing::warn!(
                "{} ignoré ({reason}) : réglages par défaut, fichier laissé intact",
                settings_path.display()
            );
            AppSettings {
                settings: Settings::default(),
                path: None,
            }
        }
    };

    gpui_platform::application()
        .with_assets(NyrisAssets)
        .run(move |cx: &mut App| {
            gpui_tokio::init(cx);
            // Thème appliqué avant la fenêtre : pas de première image dans le mauvais mode.
            nyris_ui::init(cx, app_settings.settings.theme, &paths.themes_dir());
            // Zoom de l'interface avant la fenêtre : pas de première image à 100 %.
            nyris_ui::zoom::set_ui_zoom(app_settings.settings.ui_zoom().0, cx);
            terminal::theme::watch_themes(paths.terminal_themes_dir(), cx);
            // Après `watch_themes` : la palette « Externe » s'ajoute aux thèmes déjà posés.
            terminal::external_palette::watch_external(cx);
            cx.set_global(app_settings);
            // Avant la liaison au démon, qui les observe (relevé des ressources).
            status_bar::install(cx);
            // Raccourcis avant les menus : macOS y affiche ceux déjà liés.
            keymap::install_defaults(cx);
            cx.set_global(keymap::KeymapPath(keybindings_path.clone()));
            cx.set_global(settings::SettingsPath(paths.settings_path()));
            let watching = keymap::watch_keymap(keybindings_path.clone(), cx);
            // Les erreurs du fichier (et l'avertissement de surveillance coupée) attendent la
            // fenêtre pour s'afficher en toast.
            let keymap_errors = keymap::load_keymap(&keybindings_path, cx);
            keymap::watch_layout(cx);
            // Avant les menus : une frappe morte ne doit pas faire planter `NSMenu` (macOS 27).
            #[cfg(target_os = "macos")]
            if !dead_key::install() {
                tracing::warn!("garde de la touche morte du menu non posée");
            }
            menus::init(cx);
            // Fermer la fenêtre principale quitte l'app (et ferme Réglages) ; fermer Réglages, non.
            // Le démon, détaché, continue.
            cx.on_window_closed(|cx, closed| {
                let main_closed = cx
                    .try_global::<MainWindow>()
                    .is_some_and(|main| main.0.window_id() == closed);
                if main_closed || cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            // Liaison au démon, sans fenêtre : ses documents vivent avec l'app, et sa sortie vide
            // leurs écritures retenues.
            daemon_link::Link::install(paths.clone(), cx);

            let bounds = Bounds::centered(None, size(px(1200.), px(760.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(640.), px(400.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Nyris".into()),
                    ..TitleBar::title_bar_options()
                }),
                ..TitleBar::window_options()
            };
            let window = gpui_kit::open_window(options, cx, move |window, cx| {
                nyris_ui::follow_system_appearance(window, cx);
                cx.set_global(MainWindow(window.window_handle()));
                cx.new(|cx| Shell::new(paths, window, cx))
            });
            cx.spawn(async move |cx| match window.await {
                Ok((window, _)) => cx.update(|cx| {
                    if !keymap_errors.is_empty() {
                        keymap::show_errors(&keymap_errors, window, cx);
                    }
                    if !watching {
                        keymap::show_watch_off(window, cx);
                    }
                    // Réglages hors bornes ou invalides : ramenés ou ignorés, l'utilisateur le sait.
                    let settings = cx.global::<AppSettings>().settings.clone();
                    settings::show_warnings(&settings, cx);
                    // Fichiers de thème ignorés, thème choisi inconnu.
                    terminal::theme::report(cx);
                }),
                Err(e) => {
                    tracing::error!("ouverture de la fenêtre : {e:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
    ExitCode::SUCCESS
}
