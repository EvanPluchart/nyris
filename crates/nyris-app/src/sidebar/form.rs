//! Dialogue à formulaire de la barre (cloner, réglages du projet, revoir le setup) : « Annuler », un
//! bouton qui envoie la requête, l'attente, et le refus du démon sous les champs, ou en toast si le
//! dialogue a été fermé entre-temps.

use std::future::Future;

use gpui::{App, Context, Entity, IntoElement, Render, SharedString, Window, div, prelude::*, px};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogFooter, DialogId};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _};
use nyris_protocol::v1;
use nyris_runtime::client::ClientError;

use super::trust::enter_presses_the_button;
use super::{call, error_text};
use crate::menus::show_toast;

/// Ce que le dialogue montre autour des champs.
pub(crate) struct Spec {
    /// Préfixe des boutons : `<id>-cancel`, `<id>-submit`.
    pub id: &'static str,
    pub title: SharedString,
    pub submit: &'static str,
}

/// État commun aux formulaires.
#[derive(Default)]
pub(crate) struct Form {
    busy: bool,
    /// Dialogue fermé, la requête peut-être encore en route.
    closed: bool,
    /// Ce dialogue : un autre peut être posé dessus quand la réponse arrive.
    dialog: Option<DialogId>,
    pub error: Option<String>,
}

impl Form {
    /// Requête en route, ou dialogue fermé : rien à envoyer.
    pub(crate) fn blocked(&self) -> bool {
        self.busy || self.closed
    }

    /// Ferme le dialogue sans rien envoyer (rien n'a changé).
    pub(crate) fn close(&mut self, window: &mut Window, cx: &mut App) {
        self.closed = true;
        if let Some(id) = self.dialog {
            window.close_dialog_by_id(id, cx);
        }
    }

    /// Refus, en rouge.
    pub(crate) fn error_el(&self, id: &'static str, cx: &App) -> Option<impl IntoElement + use<>> {
        let error = self.error.clone()?;
        Some(
            div()
                .debug_selector(move || format!("{id}-error"))
                .text_sm()
                .text_color(cx.theme().danger)
                .child(error),
        )
    }
}

pub(crate) trait FormView: Render {
    fn form(&mut self) -> &mut Form;
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>);
    /// Refusé pour un changement fait ailleurs, et dit : `was` est le nouveau point de départ, d'où
    /// le prochain envoi l'écrase.
    fn told(&mut self, _was: v1::ProjectSettings) {}
}

/// Pourquoi rien n'est envoyé ou enregistré.
pub(crate) struct Refusal {
    pub text: String,
    /// Des réglages ont changé ailleurs : ceux de départ, ces changements compris, et ce que fera un
    /// nouvel envoi (dit dans le dialogue seulement).
    pub elsewhere: Option<(Box<v1::ProjectSettings>, String)>,
}

impl From<ClientError> for Refusal {
    fn from(e: ClientError) -> Self {
        let text = error_text(&e);
        Self {
            text,
            elsewhere: None,
        }
    }
}

pub(crate) fn show<V: FormView>(spec: Spec, view: Entity<V>, window: &mut Window, cx: &mut App) {
    let shown = view.clone();
    let id = window.open_dialog(cx, move |dialog, _, cx| {
        let busy = shown.update(cx, |v, _| v.form().busy);
        let (submit, cancelled, closed) = (shown.clone(), shown.clone(), shown.clone());
        let id = spec.id;
        dialog
            .title(spec.title.clone())
            .keyboard(true)
            .w(px(520.))
            .child(shown.clone())
            // Entrée presse le bouton focalisé ; un formulaire qu'elle envoie d'un champ s'abonne à
            // `InputEvent::PressEnter`.
            .on_ok(enter_presses_the_button)
            .on_close(move |_, _, cx| closed.update(cx, |v, _| v.form().closed = true))
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new(SharedString::from(format!("{id}-cancel")))
                            .label("Annuler")
                            .debug_selector(move || format!("{id}-cancel"))
                            .on_click(move |_, window, cx| {
                                // `close_dialog` n'appelle pas `on_close`.
                                cancelled.update(cx, |v, _| v.form().closed = true);
                                window.close_dialog(cx)
                            }),
                    )
                    .child(
                        Button::new(SharedString::from(format!("{id}-submit")))
                            .label(spec.submit)
                            .primary()
                            .loading(busy)
                            .debug_selector(move || format!("{id}-submit"))
                            .on_click(move |_, window, cx| {
                                submit.update(cx, |v, cx| v.submit(window, cx))
                            }),
                    ),
            )
    });
    view.update(cx, |v, _| v.form().dialog = Some(id));
}

/// Envoie `request` ; faite : dialogue fermé et `done`, même fermé avant la réponse. Refusée :
/// l'erreur dans le dialogue, ou un toast titré `refused` s'il est fermé.
pub(crate) fn send<V: FormView, T: Send + 'static>(
    view: &mut V,
    refused: &'static str,
    request: impl Future<Output = Result<T, Refusal>> + Send + 'static,
    done: impl FnOnce(T, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let form = view.form();
    form.busy = true;
    form.error = None;
    cx.notify();
    let sent = call(cx, async move { Ok(request.await) });
    cx.spawn_in(window, async move |this, cx| {
        let sent = sent.await.unwrap_or_else(|e| Err(e.into()));
        cx.update(|window, cx| {
            let open = this.update(cx, |v, cx| {
                cx.notify();
                let form = v.form();
                form.busy = false;
                let open = form.dialog.filter(|_| !form.closed);
                form.closed |= sent.is_ok();
                if let Err(refusal) = &sent {
                    let mut text = refusal.text.clone();
                    if let Some((_, again)) = &refusal.elsewhere {
                        text.push_str(again);
                    }
                    form.error = Some(text);
                    if let Some((was, _)) = &refusal.elsewhere {
                        v.told((**was).clone());
                    }
                }
                open
            });
            let open = open.ok().flatten();
            match (sent, open) {
                (Ok(answer), open) => {
                    if let Some(id) = open {
                        window.close_dialog_by_id(id, cx);
                    }
                    done(answer, window, cx);
                }
                (Err(refusal), None) => {
                    show_toast(Notification::error(refusal.text).title(refused), cx)
                }
                (Err(_), Some(_)) => {}
            }
        })
        .ok();
    })
    .detach();
}
