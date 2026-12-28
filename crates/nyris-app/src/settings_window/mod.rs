//! Fenêtre Réglages : sections « Apparence », « Raccourcis » et « Agents », navigation à gauche. Une
//! seule fenêtre à la fois ; ⌘, la ramène au premier plan.

mod agents;
mod appearance;
mod keybindings;

use gpui::{
    AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, FocusHandle, Global,
    IntoElement, Render, Role, SharedString, Subscription, TitlebarOptions, WeakEntity, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Selectable as _, TitleBar, h_flex, v_flex};

use crate::keymap::KeymapPath;
use crate::keymap::edit::ensure_file;
use crate::menus::{AppSettings, show_toast};
use crate::settings::SettingsPath;
use agents::AgentsPage;
use keybindings::KeybindingsEditor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Appearance,
    Keybindings,
    Agents,
}

/// La fenêtre ouverte, ou en cours d'ouverture (`open_window` rend la main avant de la créer :
/// deux ⌘, rapprochés en ouvriraient deux).
#[derive(Default)]
struct SettingsWindow {
    opening: bool,
    open: Option<(AnyWindowHandle, WeakEntity<SettingsView>)>,
}

impl Global for SettingsWindow {}

/// Ouvre la fenêtre Réglages sur `section`, ou la ramène au premier plan si elle l'est déjà.
pub fn open_settings(section: Section, cx: &mut App) {
    open(section, false, cx);
}

/// « Agents : redétecter » : la section « Agents », détection forcée (le résultat s'y lit).
pub fn open_agents_redetecting(cx: &mut App) {
    open(Section::Agents, true, cx);
}

fn open(section: Section, redetect: bool, cx: &mut App) {
    // Différé : appelé par une action, pendant la mise à jour d'une fenêtre (peut-être Réglages).
    cx.defer(move |cx| {
        let state = cx.default_global::<SettingsWindow>();
        if state.opening {
            return;
        }
        if let Some((window, view)) = state.open.clone()
            && let Some(view) = view.upgrade()
            && window
                .update(cx, |_, window, cx| {
                    view.update(cx, |view, cx| view.show(section, redetect, window, cx));
                    window.activate_window();
                })
                .is_ok()
        {
            return;
        }
        cx.default_global::<SettingsWindow>().opening = true;
        let opened = gpui_kit::open_window(window_options(cx), cx, move |window, cx| {
            nyris_ui::follow_system_appearance(window, cx);
            let view = cx.new(|cx| SettingsView::new(section, redetect, window, cx));
            cx.set_global(SettingsWindow {
                opening: false,
                open: Some((window.window_handle(), view.downgrade())),
            });
            view
        });
        cx.spawn(async move |cx| {
            if let Err(e) = opened.await {
                tracing::error!("ouverture des réglages : {e:#}");
                cx.update(|cx| cx.default_global::<SettingsWindow>().opening = false);
            }
        })
        .detach();
    });
}

fn window_options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(1000.), px(660.)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(560.), px(400.))),
        titlebar: Some(TitlebarOptions {
            title: Some("Réglages".into()),
            ..TitleBar::title_bar_options()
        }),
        ..TitleBar::window_options()
    }
}

/// `OpenKeybindingsFile` : crée `[]` si le fichier manque, puis l'ouvre dans l'éditeur du système.
pub fn open_keymap_file(cx: &mut App) {
    let Some(path) = cx.try_global::<KeymapPath>().map(|p| p.0.clone()) else {
        return;
    };
    open_file(&path, b"[]\n", "keybindings.json introuvable", cx);
}

/// `settings.json` dans l'éditeur du système, créé avec `{}` s'il manque (entrée « modifier les
/// réglages » des commandes rapides). Chemin de `SettingsPath` : `AppSettings.path` vaut `None`
/// justement quand le fichier est invalide, et c'est alors qu'il faut l'ouvrir. Différé : appelé
/// depuis un clic, pendant la mise à jour d'une vue.
pub fn open_settings_file(cx: &mut App) {
    cx.defer(|cx| {
        let Some(path) = cx.try_global::<SettingsPath>().map(|p| p.0.clone()) else {
            return;
        };
        open_file(&path, b"{}\n", "settings.json introuvable", cx);
    });
}

fn open_file(path: &std::path::Path, initial: &[u8], failed: &'static str, cx: &mut App) {
    match ensure_file(path, initial) {
        Ok(()) => cx.open_with_system(path),
        Err(e) => {
            tracing::error!("création de {} : {e}", path.display());
            show_toast(
                Notification::error(format!("{} : {e}", path.display())).title(failed),
                cx,
            );
        }
    }
}

pub struct SettingsView {
    section: Section,
    focus_handle: FocusHandle,
    keybindings: Entity<KeybindingsEditor>,
    agents: Entity<AgentsPage>,
    _settings: Subscription,
    /// Connexion faite ou perdue : « Agents » quitté si le démon ne sait plus les agents.
    _link: Option<Subscription>,
}

impl SettingsView {
    fn new(section: Section, redetect: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let mut view = Self {
            section,
            focus_handle,
            keybindings: cx.new(|cx| KeybindingsEditor::new(window, cx)),
            agents: cx.new(AgentsPage::new),
            // Thème changé ailleurs (menu, palette) : le bouton radio suit.
            _settings: cx.observe_global::<AppSettings>(|_, cx| cx.notify()),
            _link: crate::daemon_link::Link::global(cx).map(|link| {
                // La page relit d'elle-même ; ici, seulement quitter « Agents » si le démon ne sait
                // plus les agents, et redessiner la navigation.
                cx.subscribe_in(&link, window, |view, _, e, window, cx| {
                    use crate::daemon_link::LinkEvent;
                    if matches!(e, LinkEvent::Connected { .. } | LinkEvent::Disconnected) {
                        if view.section == Section::Agents && !crate::agents::supported(cx) {
                            view.select(Section::Appearance, window, cx);
                        } else {
                            cx.notify();
                        }
                    }
                })
            }),
        };
        view.show(section, redetect, window, cx);
        view
    }

    /// Affiche `section` ; « Raccourcis » met le focus dans la recherche, « Agents » se relit.
    /// « Agents » sans démon qui sait les agents (`agent.v1`) : « Apparence ».
    fn select(&mut self, section: Section, window: &mut Window, cx: &mut Context<Self>) {
        self.show(section, false, window, cx);
    }

    /// `select`, et pour « Agents » une détection forcée si `redetect` (« Agents : redétecter ») au
    /// lieu de la relecture : une seule lecture de chaque.
    fn show(
        &mut self,
        section: Section,
        redetect: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let section = match section {
            Section::Agents if !crate::agents::supported(cx) => Section::Appearance,
            s => s,
        };
        self.section = section;
        self.agents.update(cx, |p, cx| match section {
            Section::Agents => p.show(redetect, cx),
            _ => p.hide(),
        });
        self.keybindings.update(cx, |editor, cx| {
            if section == Section::Keybindings {
                editor.focus_search(window, cx);
            } else {
                // Une capture invisible avalerait encore les frappes de la fenêtre.
                editor.cancel(cx);
            }
        });
        cx.notify();
    }

    fn nav_button(&self, section: Section, label: &'static str, cx: &Context<Self>) -> Button {
        let selected = self.section == section;
        Button::new(SharedString::from(label))
            .label(label)
            .accessibility_label(format!("Section {label}"))
            .ghost()
            .selected(selected)
            .aria_selected(selected)
            .w_full()
            .justify_start()
            .on_click(cx.listener(move |view, _, window, cx| view.select(section, window, cx)))
    }
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match self.section {
            Section::Appearance => appearance::render(cx).into_any_element(),
            Section::Keybindings => self.keybindings.clone().into_any_element(),
            Section::Agents => self.agents.clone().into_any_element(),
        };
        v_flex()
            .size_full()
            .key_context("Settings")
            .track_focus(&self.focus_handle)
            .child(TitleBar::new().child(div().text_sm().child("Réglages")))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .child(
                        v_flex()
                            .id("settings-nav")
                            .role(Role::Navigation)
                            .aria_label("Sections des réglages")
                            .w(px(180.))
                            .h_full()
                            .flex_shrink_0()
                            .p_2()
                            .gap_1()
                            .border_r_1()
                            .border_color(cx.theme().border)
                            .child(self.nav_button(Section::Appearance, "Apparence", cx))
                            .child(self.nav_button(Section::Keybindings, "Raccourcis", cx))
                            .when(crate::agents::supported(cx), |nav| {
                                nav.child(self.nav_button(Section::Agents, "Agents", cx))
                            }),
                    )
                    .child(div().flex_1().min_w_0().h_full().child(content)),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use nyris_ui::ThemeChoice;

    use super::*;
    use crate::settings::Settings;

    fn open_view(cx: &mut TestAppContext) -> Option<(AnyWindowHandle, Entity<SettingsView>)> {
        cx.update(|cx| {
            let (window, view) = cx.try_global::<SettingsWindow>()?.open.clone()?;
            Some((window, view.upgrade()?))
        })
    }

    /// Une seule fenêtre Réglages : la rouvrir la ramène sur la section demandée ; fermée, elle
    /// se rouvre.
    #[gpui::test]
    fn settings_window_is_unique(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        cx.update(|cx| {
            nyris_ui::init(cx, ThemeChoice::System, &dir.path().join("themes"));
            cx.set_global(AppSettings {
                settings: Settings::default(),
                path: None,
            });
            crate::keymap::install_defaults(cx);
            // Deux ⌘, rapprochés, avant que la fenêtre n'existe.
            open_settings(Section::Appearance, cx);
            open_settings(Section::Appearance, cx);
        });
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| cx.windows().len()), 1);

        cx.update(|cx| open_settings(Section::Keybindings, cx));
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| cx.windows().len()), 1);
        let (window, view) = open_view(cx).unwrap();
        assert_eq!(cx.update(|cx| view.read(cx).section), Section::Keybindings);

        window
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| cx.windows().len()), 0);
        cx.update(|cx| open_settings(Section::Appearance, cx));
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| cx.windows().len()), 1);
        let (_, view) = open_view(cx).unwrap();
        assert_eq!(cx.update(|cx| view.read(cx).section), Section::Appearance);

        // Aucun démon qui sait les agents (ni entrée « Agents » dans la navigation) : « Agents »
        // ramène à « Apparence ».
        cx.update(|cx| open_settings(Section::Keybindings, cx));
        cx.run_until_parked();
        cx.update(|cx| open_settings(Section::Agents, cx));
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| view.read(cx).section), Section::Appearance);
        assert!(!cx.update(|cx| crate::agents::supported(cx)));
    }
}
