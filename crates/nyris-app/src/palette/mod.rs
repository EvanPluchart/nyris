//! Palette de commandes : recherche approximative dans le registre des commandes, raccourcis
//! affichés, action lancée sur la vue qui avait le focus à l'ouverture.

pub(crate) mod fuzzy;

use gpui::{
    Action, App, AppContext as _, Context, Entity, FocusHandle, IntoElement, Render, Window, div,
    prelude::*, px,
};
use gpui_kit::component::command::{Command, CommandItem, CommandState};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex};

use crate::commands::{CommandInfo, commands};
use crate::keymap::shortcut_text;
use fuzzy::rank;

/// Ouvre la palette sur la vue qui a le focus. À appeler depuis la vue principale : sans focus,
/// il n'y a pas de vue où lancer l'action, et rien ne s'ouvre.
pub fn open_palette(window: &mut Window, cx: &mut App) {
    // Capturé avant l'ouverture : le dialogue prend le focus, et sa pile de contextes
    // (`Root > Dialog > Command > Input`) ne contient ni la vue principale ni ses raccourcis.
    let Some(app_focus) = window.focused(cx) else {
        return;
    };
    let view = cx.new(|cx| Palette {
        state: cx.new(|cx| CommandState::new(window, cx)),
        commands: palette_commands(cx),
        query: String::new(),
        app_focus,
    });
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .keyboard(true)
            .close_button(false)
            .w(px(560.))
            .child(view.clone())
    });
}

/// Commandes de la palette : le registre, moins celles qu'un démon sans leur capacité ne sait pas
/// faire (agents sans `agent.v1`).
pub(crate) fn palette_commands(cx: &App) -> Vec<CommandInfo> {
    commands()
        .into_iter()
        .filter(|c| crate::agents::shown_in_palette(c, cx))
        .collect()
}

struct Palette {
    state: Entity<CommandState>,
    commands: Vec<CommandInfo>,
    query: String,
    app_focus: FocusHandle,
}

impl Render for Palette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ranked = rank(&self.query, &self.commands);
        // Même ordre que les lignes affichées : la ligne `ix.row` confirmée est celle-ci.
        let actions: Vec<Box<dyn Action>> = ranked.iter().map(|c| c.action.boxed_clone()).collect();
        let items = ranked.into_iter().map(|c| {
            let (label, category) = (c.label, c.category);
            let action = c.action.boxed_clone();
            let focus = self.app_focus.clone();
            // Sans `.action()` : la palette la lancerait depuis son propre focus, hors de la vue
            // principale. `.label()` nomme la ligne pour les lecteurs d'écran.
            CommandItem::new().label(label).child(move |window, cx| {
                let keys = shortcut_text(action.as_ref(), &focus, window, cx);
                let muted = cx.theme().muted_foreground;
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_3()
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .child(div().text_xs().text_color(muted).child(category))
                    .when_some(keys, |row, keys| {
                        row.child(div().text_xs().text_color(muted).child(keys))
                    })
            })
        });
        let this = cx.weak_entity();
        let app_focus = self.app_focus.clone();
        Command::new(&self.state)
            .filterable(false)
            .placeholder("Taper une commande…")
            .aria_label("Rechercher une commande")
            .bordered(false)
            .items(items)
            .on_query(move |query, _, cx| {
                this.update(cx, |palette, cx| {
                    palette.query = query.to_owned();
                    cx.notify();
                })
                .ok();
            })
            .on_confirm(move |ix, window, cx| {
                let Some(action) = actions.get(ix.row) else {
                    return;
                };
                window.close_dialog(cx);
                app_focus.dispatch_action(action.as_ref(), window, cx);
            })
    }
}

#[cfg(test)]
mod tests {
    use gpui::{
        Context, Entity, IntoElement, Keystroke, Render, TestAppContext, VisualTestContext, div,
    };
    use gpui_kit::component::Root;

    use super::*;
    use crate::commands::{OpenPalette, OpenSettings, ThemeDark};
    use crate::keymap::{app_key, install_defaults, load_keymap};
    use crate::menus::AppSettings;
    use crate::settings::Settings;

    /// Vue principale minimale : contexte `Workspace`, focus, compteur d'`OpenSettings`
    /// (la vraie coquille démarre le démon).
    struct Workspace {
        focus: FocusHandle,
        settings_opened: usize,
    }

    impl Render for Workspace {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .key_context("Workspace")
                .track_focus(&self.focus)
                .on_action(cx.listener(|_, _: &OpenPalette, window, cx| open_palette(window, cx)))
                .on_action(cx.listener(|this, _: &OpenSettings, _, _| this.settings_opened += 1))
        }
    }

    fn setup<'a>(
        cx: &'a mut TestAppContext,
        user_keymap: Option<&str>,
    ) -> (Entity<Workspace>, &'a mut VisualTestContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keybindings.json");
        if let Some(text) = user_keymap {
            std::fs::write(&path, text).unwrap();
        }
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_global(AppSettings {
                settings: Settings::default(),
                path: None,
            });
            install_defaults(cx);
            assert!(load_keymap(&path, cx).is_empty());
        });
        let mut workspace = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| {
                let focus = cx.focus_handle();
                window.focus(&focus, cx);
                Workspace {
                    focus,
                    settings_opened: 0,
                }
            });
            workspace = Some(view.clone());
            Root::new(view, window, cx)
        });
        frame(cx);
        (workspace.unwrap(), cx)
    }

    fn frame(cx: &mut VisualTestContext) {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    #[gpui::test]
    fn palette_dispatches_to_app_view(cx: &mut TestAppContext) {
        let (workspace, cx) = setup(cx, None);
        cx.simulate_keystrokes(&app_key("k"));
        frame(cx);
        cx.simulate_input("reglages");
        frame(cx);
        cx.simulate_keystrokes("enter");
        frame(cx);
        cx.update(|_, cx| assert_eq!(workspace.read(cx).settings_opened, 1));
    }

    /// Échap (requête vide) ferme la palette et rend le focus à la vue principale.
    #[gpui::test]
    fn escape_restores_focus(cx: &mut TestAppContext) {
        let (workspace, cx) = setup(cx, None);
        cx.simulate_keystrokes(&app_key("k"));
        frame(cx);
        let focus = cx.update(|_, cx| workspace.read(cx).focus.clone());
        cx.update(|window, _| assert!(!focus.is_focused(window), "palette non ouverte"));
        cx.simulate_keystrokes("escape");
        frame(cx);
        cx.update(|window, _| assert!(focus.is_focused(window)));
    }

    /// Flèches puis Entrée : requête vide, la 2e ligne du registre est « Ouvrir les réglages ».
    #[gpui::test]
    fn arrows_then_enter_run_the_selected_row(cx: &mut TestAppContext) {
        let (workspace, cx) = setup(cx, None);
        cx.simulate_keystrokes(&app_key("k"));
        frame(cx);
        cx.simulate_keystrokes("down down up enter");
        frame(cx);
        cx.update(|_, cx| assert_eq!(workspace.read(cx).settings_opened, 1));
    }

    /// Une action globale qui reprend la fenêtre (fermer) marche aussi depuis la palette.
    #[gpui::test]
    fn palette_closes_window(cx: &mut TestAppContext) {
        let (_, cx) = setup(cx, None);
        cx.cx.update(crate::menus::init);
        cx.update(|window, _| window.activate_window());
        cx.simulate_keystrokes(&app_key("k"));
        frame(cx);
        cx.simulate_input("fermer la fenetre");
        frame(cx);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(cx.cx.update(|cx| cx.windows().len()), 0);
    }

    /// Installation neuve : la ligne « Ouvrir la palette » montre ⌘K (Ctrl+Maj+K hors macOS), pas l'autre
    /// défaut `secondary-shift-p` : le dernier lié a la priorité.
    #[gpui::test]
    fn palette_row_shows_cmd_k_on_a_fresh_install(cx: &mut TestAppContext) {
        let (workspace, cx) = setup(cx, None);
        cx.update(|window, cx| {
            let focus = workspace.read(cx).focus.clone();
            let os = cx.platform_info().os;
            let expected = Keystroke::parse_with_os(&app_key("k"), os)
                .unwrap()
                .display(os)
                .to_string();
            assert_eq!(
                shortcut_text(&OpenPalette, &focus, window, cx),
                Some(expected)
            );
        });
    }

    #[gpui::test]
    fn palette_shows_context_binding(cx: &mut TestAppContext) {
        let (workspace, cx) = setup(
            cx,
            Some(
                r#"[{"context":"Workspace","bindings":{"cmd-j":"nyris::OpenSettings","cmd-g cmd-t":"nyris::ThemeDark"}}]"#,
            ),
        );
        cx.simulate_keystrokes(&app_key("k"));
        frame(cx);
        cx.update(|window, cx| {
            let focus = workspace.read(cx).focus.clone();
            let os = cx.platform_info().os;
            let expected = Keystroke::parse("cmd-j").unwrap().display(os).to_string();
            assert_eq!(
                shortcut_text(&OpenSettings, &focus, window, cx),
                Some(expected)
            );
            // Un chord s'affiche frappe par frappe.
            let chord =
                ["cmd-g", "cmd-t"].map(|k| Keystroke::parse(k).unwrap().display(os).to_string());
            assert_eq!(
                shortcut_text(&ThemeDark, &focus, window, cx),
                Some(chord.join(" "))
            );
            // Depuis le focus de la palette, le contexte `Workspace` n'est pas sur la pile.
            let palette_focus = window.focused(cx).unwrap();
            assert_ne!(
                shortcut_text(&OpenSettings, &palette_focus, window, cx).as_deref(),
                shortcut_text(&OpenSettings, &focus, window, cx).as_deref()
            );
        });
    }
}
