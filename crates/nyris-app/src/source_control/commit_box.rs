//! Message du commit et « Valider » : champ multiligne (contexte `Input` de gpui-base, dans un
//! conteneur `CommitMessage`, frère de la liste : Espace et Entrée y tapent du texte), règle discrète
//! à 72 colonnes sur la première ligne, ⌘↩ / Ctrl-Entrée pour valider (`PressEnter { secondary }`,
//! déjà lié par le kit), « Modifier le dernier commit », « Valider ▾ ».

use gpui::{App, Context, Window, div, prelude::*, px};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::Textarea;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_ui::zoom::scaled;

use super::ScPanel;

/// Colonnes de la règle.
const RULER: f32 = 72.;
/// Retrait du texte dans le champ du kit, à 100 % (la règle s'y aligne).
// ponytail: valeur du kit relevée à l'œil ; à lire du kit s'il l'expose un jour.
const INPUT_PAD: f32 = 8.;

pub(crate) fn placeholder() -> &'static str {
    if cfg!(target_os = "macos") {
        "Message du commit (⌘↩ pour valider)"
    } else {
        "Message du commit (Ctrl-Entrée pour valider)"
    }
}

/// Largeur de 72 colonnes de la police du thème (qui suit déjà le zoom).
fn ruler_x(window: &Window, cx: &App) -> gpui::Pixels {
    let theme = cx.theme();
    let font = window
        .text_system()
        .resolve_font(&gpui::font(theme.font_family.clone()));
    let col = window
        .text_system()
        .ch_width(font, theme.font_size)
        .unwrap_or(px(7.));
    col * RULER
}

impl ScPanel {
    pub(crate) fn render_commit_box(
        &self,
        status: &v1::GitStatus,
        busy: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let committing = self.model(cx).is_some_and(|m| m.read(cx).committing);
        let empty = self.message.read(cx).value().trim().is_empty();
        let blocked = empty || committing || busy;
        let theme = cx.theme();
        let (border, line_height) = (theme.border, window.line_height());
        let pad = scaled(INPUT_PAD, cx);
        let ruler = div()
            .absolute()
            .top(pad)
            .left(pad + ruler_x(window, cx))
            .w(px(1.))
            .h(line_height)
            .bg(border);
        let this = cx.entity().downgrade();
        let menu = Button::new("scm-commit-more")
            .icon(IconName::ChevronDown)
            .accessibility_label("Valider et…")
            .small()
            .disabled(blocked)
            .debug_selector(|| "scm-commit-more".into())
            .dropdown_menu(move |menu, _, _| {
                let item = |label: &'static str, then: v1::GitThen| {
                    let this = this.clone();
                    PopupMenuItem::new(label).on_click(move |_, window, cx| {
                        this.update(cx, |p, cx| p.commit(then, window, cx)).ok();
                    })
                };
                menu.item(item("Valider et pousser", v1::GitThen::Push))
                    .item(item("Valider et synchroniser", v1::GitThen::Sync))
            });
        v_flex()
            .flex_none()
            .px(scaled(8., cx))
            .py(scaled(6., cx))
            .gap(scaled(6., cx))
            .child(
                div()
                    .id("scm-message")
                    .debug_selector(|| "scm-message".into())
                    .key_context("CommitMessage")
                    .relative()
                    .child(Textarea::new(&self.message).aria_label("Message du commit"))
                    .child(ruler),
            )
            .child(
                div().debug_selector(|| "scm-amend".into()).child(
                    Checkbox::new("scm-amend")
                        .label("Modifier le dernier commit")
                        .checked(self.amend)
                        .disabled(status.unborn)
                        .on_click(cx.listener(|p, checked: &bool, window, cx| {
                            p.set_amend(*checked, window, cx)
                        })),
                ),
            )
            .when(self.amend && status.head_pushed, |el| {
                el.child(super::note(
                    "scm-amend-pushed",
                    "Déjà poussé : il faudra forcer",
                    cx,
                ))
            })
            .child(
                h_flex()
                    .gap(scaled(2., cx))
                    .child(
                        // Sans `.primary()` : l'ambre reste au focus (Atelier).
                        Button::new("scm-commit")
                            .label("Valider")
                            .small()
                            .flex_1()
                            .disabled(blocked)
                            .loading(committing)
                            .debug_selector(|| "scm-commit".into())
                            .on_click(cx.listener(|p, _, window, cx| {
                                p.commit(v1::GitThen::None, window, cx)
                            })),
                    )
                    .child(menu),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use nyris_protocol::v1::request::Method;

    use super::super::tests::{entry, git_fake, opened, painted, select, set_status};
    use crate::daemon_link::tests::{Fake, until};
    use crate::windows::tests::frame;

    fn commits(fake: &Fake) -> Vec<(String, bool)> {
        fake.sent(|m| match m {
            Method::GitCommit(c) => Some((c.message.clone(), c.amend)),
            _ => None,
        })
    }

    fn focus_message(vcx: &mut gpui::VisualTestContext, o: &super::super::tests::Opened) {
        let message = o.panel.read_with(vcx, |p, _| p.message.clone());
        vcx.update(|window, cx| message.update(cx, |s, cx| s.focus(window, cx)));
        vcx.run_until_parked();
    }

    fn message(vcx: &mut gpui::VisualTestContext, o: &super::super::tests::Opened) -> String {
        let message = o.panel.read_with(vcx, |p, _| p.message.clone());
        message.read_with(vcx, |s, _| s.value().to_string())
    }

    /// ⌘↩ / Ctrl-Entrée dans le champ : `GitCommit` avec le message, sans `amend`.
    #[gpui::test]
    fn secondary_enter_commits(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        set_status(&fake, vec![entry("a.rs", "M", ".")]);
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        focus_message(&mut vcx, &o);
        vcx.simulate_input("Corrige x");
        let keys = if cfg!(target_os = "macos") {
            "cmd-enter"
        } else {
            "ctrl-enter"
        };
        vcx.simulate_keystrokes(keys);
        until(cx, "validé", |_| commits(&fake).len() == 1);
        assert_eq!(commits(&fake)[0], ("Corrige x".to_owned(), false));
    }

    /// « a b » puis Entrée tapés dans le message, une ligne choisie dans la liste : du texte et un
    /// saut de ligne, jamais un `GitStage`.
    #[gpui::test]
    fn typing_in_message_never_stages(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        set_status(&fake, vec![entry("a.rs", ".", "M")]);
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        select(&mut vcx, &o, "changed:a.rs");
        focus_message(&mut vcx, &o);
        vcx.simulate_keystrokes("a space b enter");
        let mut vcx = frame(cx, o.win.1);
        assert_eq!(message(&mut vcx, &o), "a b\n");
        crate::daemon_link::tests::barrier(cx, &fake.conn);
        assert_eq!(fake.asked("GitStage"), 0);
        assert_eq!(fake.asked("GitCommit"), 0);
    }

    /// « Modifier le dernier commit » : le message du dernier commit ; décoché, celui d'avant.
    #[gpui::test]
    fn amend_reloads_message(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        let mut status = set_status(&fake, vec![entry("a.rs", "M", ".")]);
        status.head_message = "Ancien message".into();
        fake.statuses.lock().unwrap().insert("lab".into(), status);
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        focus_message(&mut vcx, &o);
        vcx.simulate_input("brouillon");
        let panel = o.panel.clone();
        vcx.update(|window, cx| panel.update(cx, |p, cx| p.set_amend(true, window, cx)));
        assert_eq!(message(&mut vcx, &o), "Ancien message");
        vcx.update(|window, cx| panel.update(cx, |p, cx| p.set_amend(false, window, cx)));
        assert_eq!(message(&mut vcx, &o), "brouillon");
    }

    /// Commit déjà poussé : « Modifier » cochée, la note « il faudra forcer ».
    #[gpui::test]
    fn pushed_amend_warns(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        let mut status = set_status(&fake, vec![entry("a.rs", "M", ".")]);
        status.head_message = "Ancien".into();
        status.head_pushed = true;
        fake.statuses.lock().unwrap().insert("lab".into(), status);
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        assert!(vcx.debug_bounds("scm-amend-pushed").is_none());
        let panel = o.panel.clone();
        vcx.update(|window, cx| panel.update(cx, |p, cx| p.set_amend(true, window, cx)));
        let mut vcx = frame(cx, o.win.1);
        assert!(vcx.debug_bounds("scm-amend-pushed").is_some());
    }
}
