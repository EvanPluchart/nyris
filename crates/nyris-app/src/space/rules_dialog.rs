//! « Nettoyage automatique » (spec J5 §5.18) : les règles qui proposent des espaces à supprimer. Lues
//! dans `CleanupPlan.policy`, envoyées par `CleanupPolicySet` ; seuls les champs montrés changent (les
//! règles des automatisations et de l'orchestration gardent leur valeur). Rien n'est supprimé sans la
//! confirmation du dialogue de nettoyage.

use gpui::{App, Context, Entity, IntoElement, Render, Window, div, prelude::*};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputState, NumberInput};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_ui::zoom::scaled;

use super::upkeep_conn;
use crate::sidebar::call;
use crate::sidebar::form::{self, Form, FormView, Refusal, Spec};
use crate::source_control::toast;
use gpui_kit::component::notification::Notification;

/// Bornes d'un délai en jours (celles du démon).
const DAYS: std::ops::RangeInclusive<u32> = 1..=3650;

/// Délai saisi : un entier de 1 à 3 650 ; sinon `None` (rien n'est envoyé).
pub(crate) fn days(text: &str) -> Option<u32> {
    text.trim().parse().ok().filter(|d| DAYS.contains(d))
}

/// Règles d'un démon qui n'en a pas encore rangé : les siennes par défaut (espaces de bot oui, le reste
/// non, fichiers ignorés gardés).
pub(crate) fn default_policy() -> v1::CleanupPolicy {
    let rule = |after_days| {
        Some(v1::CleanupTimeRule {
            enabled: false,
            after_days,
        })
    };
    v1::CleanupPolicy {
        bot_workspaces: true,
        merged: false,
        unchanged: rule(1),
        inactive: rule(30),
        inactive_action: "delete".into(),
        keep_when: "any-local-files".into(),
        ..Default::default()
    }
}

pub(crate) struct RulesView {
    was: v1::CleanupPolicy,
    bots: bool,
    merged: bool,
    unchanged: bool,
    inactive: bool,
    /// « delete » ou « sleep ».
    action: String,
    keep_ignored: bool,
    unchanged_days: Entity<InputState>,
    inactive_days: Entity<InputState>,
    form: Form,
}

impl RulesView {
    pub(crate) fn new(was: v1::CleanupPolicy, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let days_of = |r: &Option<v1::CleanupTimeRule>, fallback: u32| {
            r.as_ref().map_or(fallback, |r| r.after_days)
        };
        let mut input = |n: u32, cx: &mut Context<Self>| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(n.to_string())
                    .min(f64::from(*DAYS.start()))
                    .max(f64::from(*DAYS.end()))
                    .step(1.)
            })
        };
        let unchanged_days = input(days_of(&was.unchanged, 1), cx);
        let inactive_days = input(days_of(&was.inactive, 30), cx);
        Self {
            bots: was.bot_workspaces,
            merged: was.merged,
            unchanged: was.unchanged.as_ref().is_some_and(|r| r.enabled),
            inactive: was.inactive.as_ref().is_some_and(|r| r.enabled),
            action: match was.inactive_action.as_str() {
                "sleep" => "sleep".into(),
                _ => "delete".into(),
            },
            keep_ignored: was.keep_when != "uncommitted",
            unchanged_days,
            inactive_days,
            was,
            form: Form::default(),
        }
    }

    /// Règles à envoyer ; un délai hors bornes : l'erreur à montrer.
    pub(crate) fn policy(&self, cx: &App) -> Result<v1::CleanupPolicy, String> {
        let read = |input: &Entity<InputState>, what: &str| {
            days(&input.read(cx).value()).ok_or(format!("{what} : un nombre de jours de 1 à 3 650"))
        };
        let unchanged = read(&self.unchanged_days, "Inchangé depuis")?;
        let inactive = read(&self.inactive_days, "Inactif depuis")?;
        Ok(v1::CleanupPolicy {
            bot_workspaces: self.bots,
            merged: self.merged,
            unchanged: Some(v1::CleanupTimeRule {
                enabled: self.unchanged,
                after_days: unchanged,
            }),
            inactive: Some(v1::CleanupTimeRule {
                enabled: self.inactive,
                after_days: inactive,
            }),
            inactive_action: self.action.clone(),
            keep_when: if self.keep_ignored {
                "any-local-files"
            } else {
                "uncommitted"
            }
            .into(),
            ..self.was.clone()
        })
    }

    fn switch(
        &self,
        id: &'static str,
        label: &'static str,
        on: bool,
        field: fn(&mut Self) -> &mut bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div().debug_selector(move || id.into()).child(
            Switch::new(id)
                .checked(on)
                .label(label)
                .on_click(cx.listener(move |v, on: &bool, _, cx| {
                    *field(v) = *on;
                    cx.notify();
                })),
        )
    }
}

impl FormView for RulesView {
    fn form(&mut self) -> &mut Form {
        &mut self.form
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.blocked() {
            return;
        }
        let policy = match self.policy(cx) {
            Ok(p) => p,
            Err(text) => {
                self.form.error = Some(text);
                return cx.notify();
            }
        };
        let Some(conn) = upkeep_conn(cx) else {
            return;
        };
        let save = async move { conn.cleanup_policy_set(policy).await.map_err(Refusal::from) };
        form::send(
            self,
            "Règles non enregistrées",
            save,
            |_, _, _| {},
            window,
            cx,
        );
    }
}

impl Render for RulesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let hint = |text: &'static str, cx: &App| {
            div()
                .pl(scaled(36., cx))
                .text_xs()
                .text_color(muted)
                .child(text)
        };
        let action = |value: &'static str, label: &'static str, cx: &mut Context<Self>| {
            let on = self.action == value;
            let id = match value {
                "sleep" => "rules-action-sleep",
                _ => "rules-action-delete",
            };
            Button::new(id)
                .label(label)
                .small()
                .ghost()
                .selected(on)
                .toggled(on)
                .debug_selector(move || id.into())
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.action = value.into();
                    cx.notify();
                }))
        };
        let days_row =
            |id: &'static str, input: &Entity<InputState>, label: &'static str, cx: &App| {
                h_flex()
                    .pl(scaled(36., cx))
                    .gap(scaled(8., cx))
                    .text_sm()
                    .child(
                        div()
                            .w(scaled(120., cx))
                            .debug_selector(move || id.into())
                            .child(NumberInput::new(input).small().accessibility_label(label)),
                    )
                    .child("jours")
            };
        v_flex()
            .id("rules-body")
            .gap(scaled(8., cx))
            .child(self.switch(
                "rules-bots",
                "Espaces de bot",
                self.bots,
                |v| &mut v.bots,
                cx,
            ))
            .child(hint("Sans effet avant les bots", cx))
            .child(self.switch(
                "rules-merged",
                "PR fusionnée",
                self.merged,
                |v| &mut v.merged,
                cx,
            ))
            .child(self.switch(
                "rules-unchanged",
                "Inchangé depuis N jours",
                self.unchanged,
                |v| &mut v.unchanged,
                cx,
            ))
            .child(days_row(
                "rules-unchanged-days",
                &self.unchanged_days,
                "Inchangé depuis, en jours",
                cx,
            ))
            .child(self.switch(
                "rules-inactive",
                "Inactif depuis N jours",
                self.inactive,
                |v| &mut v.inactive,
                cx,
            ))
            .child(days_row(
                "rules-inactive-days",
                &self.inactive_days,
                "Inactif depuis, en jours",
                cx,
            ))
            .child(
                h_flex()
                    .pl(scaled(36., cx))
                    .gap(scaled(4., cx))
                    .child(action("delete", "Supprimer", cx))
                    .child(action("sleep", "Mettre en veille", cx)),
            )
            .child(self.switch(
                "rules-keep-ignored",
                "Garder les espaces qui ont des fichiers ignorés",
                self.keep_ignored,
                |v| &mut v.keep_ignored,
                cx,
            ))
            .children(self.form.error_el("rules", cx))
            .child(
                div()
                    .debug_selector(|| "rules-promise".into())
                    .pt(scaled(4., cx))
                    .text_xs()
                    .text_color(muted)
                    .child("Rien n'est supprimé sans votre confirmation"),
            )
    }
}

/// Le dialogue sur `policy`.
pub(crate) fn open_rules(policy: v1::CleanupPolicy, window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| RulesView::new(policy, window, cx));
    #[cfg(test)]
    OPEN.with(|o| *o.borrow_mut() = Some(view.clone()));
    let spec = Spec {
        id: "rules",
        title: "Nettoyage automatique".into(),
        submit: "Enregistrer",
    };
    form::show(spec, view, window, cx);
}

/// « Règles… » : les règles relues au démon (plan en mémoire, sans git), puis le dialogue.
pub(crate) fn open_from_daemon(window: &mut Window, cx: &mut App) {
    let Some(conn) = upkeep_conn(cx) else {
        return;
    };
    let task = call(cx, async move { conn.cleanup_preview(false).await });
    window
        .spawn(cx, async move |cx| {
            let got = task.await;
            cx.update(|window, cx| match got {
                Ok(plan) => open_rules(plan.policy.unwrap_or_else(default_policy), window, cx),
                Err(e) => {
                    let text = crate::sidebar::error_text(&e);
                    toast(Notification::warning(text.clone()), &text, cx)
                }
            })
            .ok();
        })
        .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_1_to_3650() {
        assert_eq!(days("1"), Some(1));
        assert_eq!(days(" 3650 "), Some(3650));
        for bad in ["0", "3651", "-1", "", "1.5", "abc"] {
            assert_eq!(days(bad), None, "{bad}");
        }
    }

    #[test]
    fn bots_on_by_default() {
        let p = default_policy();
        assert!(p.bot_workspaces);
        assert!(!p.merged);
        assert_eq!(p.keep_when, "any-local-files");
        assert!(!p.unchanged.unwrap().enabled && !p.inactive.unwrap().enabled);
    }

    use gpui::{Modifiers, TestAppContext};
    use nyris_protocol::v1::request::Method;

    use crate::daemon_link::tests::{Fake, until};
    use crate::windows::tests::{first, frame, launched};

    /// Ouvert sur des règles reçues, « PR fusionnée » basculé, un délai changé : `CleanupPolicySet`
    /// porte ces deux changements et garde le reste (automatisations, orchestration). Un délai hors
    /// bornes n'envoie rien et le dit.
    #[gpui::test]
    fn round_trip_policy(cx: &mut TestAppContext) {
        let fake = Fake::with(cx, &super::super::tests::CAPS, &[], Vec::new());
        let link = launched(cx, &fake);
        let win = first(cx, &link);
        let was = v1::CleanupPolicy {
            automation_runs: true,
            orchestration_workers: true,
            inactive_action: "sleep".into(),
            ..default_policy()
        };
        let mut vcx = frame(cx, win.1);
        let sent = was.clone();
        vcx.update(|window, cx| open_rules(sent, window, cx));
        let mut vcx = frame(cx, win.1);
        let b = vcx.debug_bounds("rules-merged").unwrap();
        vcx.simulate_click(b.center(), Modifiers::none());
        // Délai hors bornes : rien ne part.
        let set_days = |vcx: &mut gpui::VisualTestContext, text: &'static str| {
            let input = OPEN.with(|o| o.borrow().clone()).unwrap();
            vcx.update(|window, cx| {
                input.update(cx, |v, cx| {
                    v.inactive_days
                        .update(cx, |i, cx| i.set_value(text, window, cx))
                })
            });
        };
        set_days(&mut vcx, "0");
        let mut vcx = frame(cx, win.1);
        let b = vcx.debug_bounds("rules-submit").unwrap();
        vcx.simulate_click(b.center(), Modifiers::none());
        let mut vcx = frame(cx, win.1);
        assert!(vcx.debug_bounds("rules-error").is_some());
        assert_eq!(fake.asked("CleanupPolicySet"), 0);
        set_days(&mut vcx, "45");
        let mut vcx = frame(cx, win.1);
        let b = vcx.debug_bounds("rules-submit").unwrap();
        vcx.simulate_click(b.center(), Modifiers::none());
        until(cx, "règles envoyées", |_| {
            fake.asked("CleanupPolicySet") > 0
        });
        let got = fake.sent(|m| match m {
            Method::CleanupPolicySet(p) => p.policy.clone(),
            _ => None,
        });
        let expected = v1::CleanupPolicy {
            merged: true,
            inactive: Some(v1::CleanupTimeRule {
                enabled: false,
                after_days: 45,
            }),
            ..was
        };
        assert_eq!(got, [expected]);
    }
}

#[cfg(test)]
thread_local! {
    /// Dernier dialogue de règles ouvert.
    static OPEN: std::cell::RefCell<Option<Entity<RulesView>>> = const { std::cell::RefCell::new(None) };
}
