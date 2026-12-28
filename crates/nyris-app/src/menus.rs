//! Barre de menus, actions globales (valables dans toutes les fenêtres), réglages en mémoire.
//!
//! D'après Orca (MIT, commit `aa011193`), ordre et règles seulement, code écrit pour Nyris :
//! `src/main/menu/app-menu-window.ts` (« Fenêtre » : Réduire, Zoom, puis « Tout ramener au premier
//! plan » en dernier ; ⌘M sous macOS seulement, Ctrl-M reste au terminal) et
//! `src/main/menu/register-app-menu.ts` (« Afficher la barre d'état » cochée et « Plein écran » dans
//! l'affichage).

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{AnyWindowHandle, App, Global, Menu, MenuItem, Window};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{Root, WindowExt as _};
use nyris_ui::ThemeChoice;

use crate::commands::{
    BringAllToFront, CloseTab, CloseWindow, GitCommit, GitFetch, GitPull, GitPush, MinimizeWindow,
    MoveSpaceToNewWindow, MoveTabToNewWindow, NewTerminal, NewWindow, OpenAgentSettings,
    OpenDiskSpace, OpenGitGraph, OpenJumpPalette, OpenKeybindings, OpenKeybindingsFile,
    OpenSettings, Quit, RedetectAgents, ReturnTabToMainWindow, ShowSourceControl, ThemeDark,
    ThemeLight, ThemeSystem, ToggleFullScreen, TogglePortsPanel, ToggleRightSidebar,
    ToggleStatusBar, ZoomIn, ZoomOut, ZoomReset, ZoomWindow,
};
use crate::settings::{self, Loaded, Settings};
use crate::settings_window::{Section, open_agents_redetecting, open_keymap_file, open_settings};
use crate::windows::FocusWindow;

/// Réglages en mémoire. `path` vaut `None` quand le fichier était invalide : on ne l'écrase pas.
pub struct AppSettings {
    pub settings: Settings,
    pub path: Option<PathBuf>,
}

impl Global for AppSettings {}

/// Actions globales, puis menus (qui lisent les raccourcis déjà liés par `keymap::install_defaults`).
pub fn init(cx: &mut App) {
    // `begin_quit` avant `quit` : les fenêtres gardent leur enregistrement, seule la dernière
    // écriture part.
    cx.on_action(|_: &Quit, cx| crate::windows::quit(cx));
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
    cx.on_action(|a: &FocusWindow, cx| {
        let id = a.id.clone();
        cx.defer(move |cx| crate::windows::focus_window(&id, cx))
    });
    cx.on_action(|_: &OpenSettings, cx| open_settings(Section::Appearance, cx));
    cx.on_action(|_: &OpenKeybindings, cx| open_settings(Section::Keybindings, cx));
    cx.on_action(|_: &OpenKeybindingsFile, cx| open_keymap_file(cx));
    // Agents (J6b) : sans `agent.v1`, aucun effet (commandes aussi masquées de la palette).
    cx.on_action(|_: &OpenAgentSettings, cx| {
        if crate::agents::supported(cx) {
            open_settings(Section::Agents, cx)
        }
    });
    cx.on_action(|_: &RedetectAgents, cx| {
        if crate::agents::supported(cx) {
            open_agents_redetecting(cx)
        }
    });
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

/// Fenêtres à `Root` dans l'ordre où les ramener devant : de l'arrière vers l'avant (`window_stack`,
/// macOS et X11), sinon dans l'ordre de création ; l'active en dernier, pour qu'elle le reste.
fn front_order(cx: &mut App) -> Vec<AnyWindowHandle> {
    let active = cx.active_window();
    let stack = cx.window_stack().map(|mut front| {
        front.reverse();
        front
    });
    let mut windows: Vec<AnyWindowHandle> = stack
        .unwrap_or_else(|| cx.windows())
        .into_iter()
        .filter(|w| Some(*w) != active)
        .chain(active)
        .collect();
    windows.retain(|w| has_root(*w, cx));
    windows
}

/// (Re)pose la barre de menus. macOS y fige le raccourci affiché, et actif, de chaque entrée au
/// moment de la pose : à refaire après tout changement du keymap (rechargement de `keybindings.json`),
/// et de la liste des fenêtres (ouverture, fermeture, activation, titre). Différé : la liste lit la
/// liaison et les coquilles, que l'appelant met peut-être à jour.
pub(crate) fn set_menus(cx: &mut App) {
    cx.defer(build_menus);
}

/// Délai de la repose des menus après un changement de titre d'une fenêtre.
// ponytail: un titre animé (spinner OSC, invite qui titre chaque commande) ne reconstruit la barre
// qu'une fois par délai ; un menu ouvert peut encore être remplacé une fois par délai.
pub(crate) const TITLE_MENUS_DELAY: Duration = Duration::from_millis(400);

/// Repose des menus déjà prévue après un changement de titre.
#[derive(Default)]
struct TitleRepost(bool);

impl Global for TitleRepost {}

/// Titre d'une fenêtre changé (`Shell::render`) : la liste des fenêtres suit, une fois par
/// `TITLE_MENUS_DELAY` au plus, jamais pendant le rendu.
pub(crate) fn title_changed(cx: &mut App) {
    if cx.try_global::<TitleRepost>().is_some_and(|p| p.0) {
        return;
    }
    cx.set_global(TitleRepost(true));
    cx.spawn(async move |cx| {
        cx.background_executor().timer(TITLE_MENUS_DELAY).await;
        cx.update(|cx| {
            cx.set_global(TitleRepost(false));
            build_menus(cx);
        });
    })
    .detach();
}

/// Les fenêtres du registre, dans l'ordre du document (stable, quel que soit l'empilement) : leur
/// titre (`Shell::title`, « Nyris » avant le premier rendu), l'active cochée.
fn window_items(cx: &App) -> Vec<MenuItem> {
    let Some(link) = crate::daemon_link::Link::global(cx) else {
        return Vec::new();
    };
    let active = cx.active_window();
    link.read(cx)
        .shells()
        .into_iter()
        .map(|(id, handle, shell)| {
            let title = shell.read(cx).window_title.clone();
            let title = if title.is_empty() {
                "Nyris".to_owned()
            } else {
                title
            };
            MenuItem::action(title, FocusWindow { id }).checked(active == Some(handle))
        })
        .collect()
}

fn build_menus(cx: &mut App) {
    // Sans réglages (tests sans menus), rien à poser.
    let Some(state) = cx.try_global::<AppSettings>() else {
        return;
    };
    let choice = state.settings.theme;
    let bar = crate::status_bar::prefs(cx).visible;
    // « Fenêtre » garde son nom : gpui macOS ne branche sa liste native (`setWindowsMenu`) que sur un
    // menu nommé exactement « Window » ; le renommer mettrait un libellé anglais et doublerait notre
    // liste par la sienne. Nyris liste donc ses fenêtres lui-même.
    let mut window_menu = vec![
        MenuItem::action("Réduire", MinimizeWindow),
        MenuItem::action("Zoom", ZoomWindow),
        MenuItem::separator(),
        MenuItem::action(
            "Déplacer l'espace vers une nouvelle fenêtre",
            MoveSpaceToNewWindow,
        ),
        MenuItem::action(
            "Déplacer l'onglet vers une nouvelle fenêtre",
            MoveTabToNewWindow,
        ),
        MenuItem::action("Revenir à la fenêtre principale", ReturnTabToMainWindow),
        MenuItem::separator(),
    ];
    let windows = window_items(cx);
    if !windows.is_empty() {
        window_menu.extend(windows);
        window_menu.push(MenuItem::separator());
    }
    window_menu.push(MenuItem::action(
        "Tout ramener au premier plan",
        BringAllToFront,
    ));
    let mut menus = vec![
        Menu::new("Nyris").items([
            MenuItem::action("Réglages…", OpenSettings),
            MenuItem::action("Raccourcis clavier…", OpenKeybindings),
            MenuItem::separator(),
            MenuItem::action("Quitter", Quit),
        ]),
        Menu::new("Fichier").items([
            MenuItem::action("Nouvel onglet", NewTerminal),
            MenuItem::action("Nouvelle fenêtre", NewWindow),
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
            MenuItem::action("Barre de droite", ToggleRightSidebar),
            MenuItem::action("Modifications", ShowSourceControl),
            MenuItem::action("Revue", crate::commands::ShowReview),
            MenuItem::action("Ports", TogglePortsPanel),
            MenuItem::action("Graphe", OpenGitGraph),
            MenuItem::action("Espace disque", OpenDiskSpace),
            MenuItem::action("Palette de saut", OpenJumpPalette),
            MenuItem::separator(),
            MenuItem::submenu(Menu::new("Thème").items([
                MenuItem::action("Système", ThemeSystem).checked(choice == ThemeChoice::System),
                MenuItem::action("Clair", ThemeLight).checked(choice == ThemeChoice::Light),
                MenuItem::action("Sombre", ThemeDark).checked(choice == ThemeChoice::Dark),
            ])),
        ]),
    ];
    // « Git » (J5a), macOS seulement : ailleurs, la palette et les raccourcis.
    if cfg!(target_os = "macos") {
        menus.push(Menu::new("Git").items([
            MenuItem::action("Récupérer", GitFetch),
            MenuItem::action("Tirer", GitPull),
            MenuItem::action("Pousser", GitPush),
            MenuItem::action("Valider", GitCommit),
            MenuItem::action(
                "Ouvrir les modifications de l'espace",
                crate::diff::OpenWorkspaceChanges,
            ),
            MenuItem::action(
                "Ouvrir les modifications en onglets",
                crate::diff::OpenChangesInTabs,
            ),
            MenuItem::action("Créer la PR", crate::commands::CreateReview),
            MenuItem::separator(),
            MenuItem::action(
                "Annuler la dernière opération git",
                crate::source_control::UndoFromMenu,
            ),
        ]));
    }
    menus.push(Menu::new("Fenêtre").items(window_menu));
    cx.set_menus(menus);
}

/// `window` a-t-elle une `Root` ? Sans elle, un toast y panique.
pub(crate) fn has_root(window: AnyWindowHandle, cx: &mut App) -> bool {
    window
        .update(cx, |root, _, _| root.downcast::<Root>().is_ok())
        .unwrap_or(false)
}

/// Fenêtre d'un toast : l'active, sinon la première fenêtre complète du registre, sinon la
/// première, parmi celles qui ont une `Root`. `None` si aucune.
pub fn toast_window(cx: &mut App) -> Option<AnyWindowHandle> {
    let full = crate::daemon_link::Link::global(cx).and_then(|link| link.read(cx).first_full());
    cx.active_window()
        .into_iter()
        .chain(full)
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

    /// Sans `Root` un toast panique : ni l'active, ni la première ne comptent si elles n'en ont
    /// pas ; aucune fenêtre ne convient, pas de toast.
    #[gpui::test]
    fn toast_window_skips_windows_without_root(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let plain = cx.add_window(|_, _| EmptyView);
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

    /// Une fenêtre du registre (faux démon, `windows::launch`), à `Root`, au premier plan et
    /// dessinée (son titre posé), les menus reposés.
    fn one_window(
        cx: &mut TestAppContext,
    ) -> (
        crate::daemon_link::tests::Fake,
        gpui::Entity<crate::daemon_link::Link>,
        crate::windows::tests::Win,
    ) {
        use crate::windows::tests::{first, launched, spaces_fake};
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        cx.update(crate::windows::install);
        let a = first(cx, &link);
        drawn(cx, &a);
        (fake, link, a)
    }

    /// `win` au premier plan et dessinée, menus reposés (titre compris).
    fn drawn(cx: &mut TestAppContext, win: &crate::windows::tests::Win) {
        win.1
            .update(cx, |_, window, _| window.activate_window())
            .unwrap();
        crate::windows::tests::frame(cx, win.1);
        cx.executor().advance_clock(TITLE_MENUS_DELAY);
        cx.run_until_parked();
    }

    /// Titre de la fenêtre (`Shell::title`) tel que posé.
    fn title(cx: &mut TestAppContext, win: &crate::windows::tests::Win) -> String {
        win.2.read_with(cx, |s, _| s.window_title.clone())
    }

    /// Entrées de fenêtre du menu « Fenêtre » : entre son second séparateur et le dernier.
    fn window_entries(cx: &mut TestAppContext) -> Vec<String> {
        let (_, items) = menu_tree(cx)
            .into_iter()
            .find(|(name, _)| name == "Fenêtre")
            .expect("menu « Fenêtre »");
        if items.len() <= 8 {
            return Vec::new();
        }
        items[7..items.len() - 2].to_vec()
    }

    /// Spec J4 §5.10 : Nyris, Fichier, Affichage, Fenêtre ; « Afficher la barre d'état » cochée,
    /// décochée après `ToggleStatusBar` ; « Fenêtre » liste la fenêtre ouverte, cochée (décision 25).
    /// « Git » (macOS seulement) : les deux entrées de J5b après « Valider », puis « Créer la PR » (J5d) ;
    /// « Affichage » : « Revue » (J5d) après « Modifications ».
    #[gpui::test]
    fn menu_tree_matches_spec(cx: &mut TestAppContext) {
        let (_fake, _link, a) = one_window(cx);
        let window = format!("✓ {}", title(cx, &a));
        assert_ne!(window, "✓ ");
        let expected = |bar: &str| {
            let owned = |items: &[&str]| items.iter().map(|i| i.to_string()).collect::<Vec<_>>();
            let mut menus = vec![
                (
                    "Nyris".to_owned(),
                    owned(&["Réglages…", "Raccourcis clavier…", "—", "Quitter"]),
                ),
                (
                    "Fichier".to_owned(),
                    owned(&[
                        "Nouvel onglet",
                        "Nouvelle fenêtre",
                        "Fermer l'onglet",
                        "Fermer la fenêtre",
                    ]),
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
                        "Barre de droite",
                        "Modifications",
                        "Revue",
                        "Ports",
                        "Graphe",
                        "Espace disque",
                        "Palette de saut",
                        "—",
                        "Thème ›",
                    ]),
                ),
            ];
            // Menu « Git » : macOS seulement (ailleurs, la palette et les raccourcis).
            if cfg!(target_os = "macos") {
                menus.push((
                    "Git".to_owned(),
                    owned(&[
                        "Récupérer",
                        "Tirer",
                        "Pousser",
                        "Valider",
                        "Ouvrir les modifications de l'espace",
                        "Ouvrir les modifications en onglets",
                        "Créer la PR",
                        "—",
                        "Annuler la dernière opération git",
                    ]),
                ));
            }
            menus.push((
                "Fenêtre".to_owned(),
                owned(&[
                    "Réduire",
                    "Zoom",
                    "—",
                    "Déplacer l'espace vers une nouvelle fenêtre",
                    "Déplacer l'onglet vers une nouvelle fenêtre",
                    "Revenir à la fenêtre principale",
                    "—",
                    &window,
                    "—",
                    "Tout ramener au premier plan",
                ]),
            ));
            menus
        };
        assert_eq!(menu_tree(cx), expected("✓ Afficher la barre d'état"));
        cx.update(|cx| cx.dispatch_action(&ToggleStatusBar));
        cx.run_until_parked();
        assert_eq!(menu_tree(cx), expected("Afficher la barre d'état"));
    }

    /// « Annuler la dernière opération git » du menu Git : une action sans liaison, donc sans
    /// équivalent clavier ; sinon macOS ferait de ⌘Z, non traité ailleurs (terminal), une annulation
    /// git hors du panneau.
    #[gpui::test]
    fn git_menu_undo_has_no_key_equivalent(cx: &mut TestAppContext) {
        use gpui::OwnedMenuItem;
        if !cfg!(target_os = "macos") {
            return;
        }
        let (_fake, _link, _a) = one_window(cx);
        let menus = cx.update(|cx| cx.get_menus()).expect("barre de menus");
        let git = menus.iter().find(|m| m.name == "Git").expect("menu Git");
        let Some(OwnedMenuItem::Action { name, action, .. }) = git.items.last() else {
            panic!("dernière entrée");
        };
        assert_eq!(name, "Annuler la dernière opération git");
        let bound = cx.update(|cx| {
            cx.key_bindings()
                .borrow()
                .bindings_for_action(action.as_ref())
                .count()
        });
        assert_eq!(bound, 0, "{}", action.name());
    }

    /// Sans fenêtre au registre, ni liste ni séparateur en double.
    #[gpui::test]
    fn window_menu_without_windows(cx: &mut TestAppContext) {
        let _dir = init_menus(cx);
        let (_, items) = menu_tree(cx).pop().unwrap();
        assert_eq!(
            items,
            [
                "Réduire",
                "Zoom",
                "—",
                "Déplacer l'espace vers une nouvelle fenêtre",
                "Déplacer l'onglet vers une nouvelle fenêtre",
                "Revenir à la fenêtre principale",
                "—",
                "Tout ramener au premier plan",
            ]
        );
    }

    /// Deux fenêtres : deux entrées, dans l'ordre du registre, avec leurs titres, l'active cochée ;
    /// la seconde fermée : une entrée.
    #[gpui::test]
    fn window_list_follows_windows(cx: &mut TestAppContext) {
        let (_fake, link, a) = one_window(cx);
        let b = crate::windows::tests::new_win(cx, &link);
        drawn(cx, &b);
        let (ta, tb) = (title(cx, &a), title(cx, &b));
        // B s'ouvre à l'état vide.
        assert_eq!(tb, "Nyris");
        assert_eq!(window_entries(cx), [ta.clone(), format!("✓ {tb}")]);
        drawn(cx, &a);
        assert_eq!(window_entries(cx), [format!("✓ {ta}"), tb]);
        b.1.update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
        let entries = window_entries(cx);
        assert_eq!(entries.len(), 1, "{entries:?}");
        assert!(entries[0].ends_with(&ta), "{entries:?}");
    }

    /// Titre changé (autre espace) : l'entrée garde l'ancien jusqu'à `TITLE_MENUS_DELAY`, puis le
    /// nouveau ; jamais une pose par rendu.
    #[gpui::test]
    fn title_change_reposts_menus_after_delay(cx: &mut TestAppContext) {
        let (_fake, _link, a) = one_window(cx);
        let before = title(cx, &a);
        let target = if before.contains("lab") { "api" } else { "lab" };
        crate::windows::tests::show(cx, &a, target);
        crate::windows::tests::frame(cx, a.1);
        cx.run_until_parked();
        let after = title(cx, &a);
        assert_ne!(after, before);
        assert_eq!(window_entries(cx), [format!("✓ {before}")]);
        cx.executor().advance_clock(TITLE_MENUS_DELAY);
        cx.run_until_parked();
        assert_eq!(window_entries(cx), [format!("✓ {after}")]);
    }

    /// L'entrée de la fenêtre inactive (`FocusWindow { id }`) la ramène au premier plan.
    #[gpui::test]
    fn focus_window_activates(cx: &mut TestAppContext) {
        let (_fake, link, a) = one_window(cx);
        let b = crate::windows::tests::new_win(cx, &link);
        drawn(cx, &b);
        assert_eq!(cx.update(|cx| cx.active_window()), Some(b.1));
        let before = crate::windows::ACTIVATED.with(|n| n.get());
        cx.update(|cx| cx.dispatch_action(&FocusWindow { id: a.0.clone() }));
        cx.run_until_parked();
        assert_eq!(crate::windows::ACTIVATED.with(|n| n.get()), before + 1);
        assert_eq!(cx.update(|cx| cx.active_window()), Some(a.1));
    }

    /// `FocusWindow` vit hors de `nyris::` : ni commande (« Fenêtres » reste à 16), ni raccourci ;
    /// `every_command_has_label_and_category` (C1) le garde vert.
    #[test]
    fn focus_window_outside_nyris_namespace() {
        use gpui::Action as _;
        let action = FocusWindow { id: "w-1".into() };
        assert_eq!(action.name(), "windows::FocusWindow");
        assert!(
            !crate::commands::commands()
                .iter()
                .any(|c| c.action.name() == action.name())
        );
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
