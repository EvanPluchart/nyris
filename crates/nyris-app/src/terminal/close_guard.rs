//! Confirmation avant de fermer un panneau où tourne un programme : le démon est sondé
//! (`TerminalProbe`, 4 s au plus), et tout ce qui n'est pas « au repos » demande confirmation.
//!
//! D'après Orca (MIT, commit `aa011193`) : délai `RUNNING_CLOSE_PROBE_TIMEOUT_MS` de
//! `terminal/tab-lifecycle/terminal-close-ptys.ts` (un silence ne vaut pas permission de tuer) ; dialogue
//! et case « Ne plus demander » de `terminal-pane/layout/close/RunningTerminalCloseDialogSurface.tsx`.
//! Valeurs et comportement seulement, code écrit pour Nyris.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, AppContext as _, Context, FutureExt as _, IntoElement, Render, Task, Window, div,
    prelude::*,
};
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::notification::Notification;
use nyris_protocol::v1::ProbeState;
use nyris_runtime::client::{ClientError, Connection};

use crate::gpui_tokio::Tokio;
use crate::menus::{AppSettings, save_settings, show_toast};
use crate::sidebar::trust::enter_runs;

/// Attente de la sonde, puis confirmation demandée (Orca `RUNNING_CLOSE_PROBE_TIMEOUT_MS`).
pub(crate) const PROBE_TIMEOUT: Duration = Duration::from_secs(4);

/// La fermeture d'un terminal vivant demande-t-elle une sonde (`terminal.confirm_close_running`) ?
pub(crate) fn enabled(cx: &App) -> bool {
    cx.try_global::<AppSettings>()
        .is_none_or(|s| s.settings.terminal().0.confirm_close_running)
}

/// État du terminal `id` selon le démon ; `Unknown` si la sonde échoue, n'est pas prise en charge, ou
/// ne répond pas en [`PROBE_TIMEOUT`] (minuterie de GPUI : `advance_clock` la fait passer en test).
pub(crate) fn probe(conn: Arc<Connection>, id: String, cx: &App) -> Task<ProbeState> {
    #[cfg(test)]
    let ask = tests::fake_probe(cx).unwrap_or_else(|| ask_daemon(conn, id, cx));
    #[cfg(not(test))]
    let ask = ask_daemon(conn, id, cx);
    let timed = ask.with_timeout(PROBE_TIMEOUT, cx.background_executor());
    cx.background_spawn(async move {
        timed.await.unwrap_or_else(|_| {
            tracing::debug!("sonde sans réponse en {PROBE_TIMEOUT:?}");
            ProbeState::Unknown
        })
    })
}

fn ask_daemon(conn: Arc<Connection>, id: String, cx: &App) -> Task<ProbeState> {
    let asked = Tokio::spawn(cx, async move { conn.terminal_probe(&id).await });
    cx.background_spawn(async move {
        match asked.await {
            Ok(result) => state_of(result),
            Err(e) => {
                tracing::debug!("sonde : {e}");
                ProbeState::Unknown
            }
        }
    })
}

/// Réponse du démon : terminal déjà oublié (`not_found`), rien à arrêter, fermé sans demander ; toute
/// autre erreur (dont un démon sans la capacité) : inconnu, on demande.
fn state_of(result: Result<ProbeState, ClientError>) -> ProbeState {
    match result {
        Ok(state) => state,
        Err(ClientError::Daemon(e)) if e.code == "not_found" => ProbeState::Idle,
        Err(e) => {
            tracing::debug!("sonde : {e}");
            ProbeState::Unknown
        }
    }
}

/// Titre du dialogue. `other` : le panneau sondé n'est plus l'actif, il est nommé par son titre (vide :
/// « un autre panneau »).
pub(crate) fn heading(other: Option<&str>) -> String {
    match other {
        None => "Un programme tourne dans ce terminal.".into(),
        Some("") => "Un programme tourne dans un autre panneau.".into(),
        Some(title) => format!("Un programme tourne dans « {title} »."),
    }
}

/// Dialogue `heading` (voir [`heading`]), « Le fermer l'arrêtera. » ; « Fermer quand même » (ou Entrée) appelle `close`, après avoir
/// écrit `confirm_close_running: false` si « Ne plus demander » est cochée ; « Annuler » (ou Échap)
/// ferme le dialogue seul. Les actions de gpui-kit n'atteignent pas nos vues : `close` tient ce qu'il
/// lui faut (un `WeakEntity`).
pub(crate) fn confirm(
    heading: String,
    window: &mut Window,
    cx: &mut App,
    close: impl Fn(&mut Window, &mut App) + 'static,
) {
    confirm_with(
        heading,
        "Le fermer l'arrêtera.".into(),
        true,
        window,
        cx,
        close,
    );
}

/// [`confirm`] avec son texte (`description`) ; `dont_ask_box` : un programme tourne, la case « Ne
/// plus demander » et le bouton « Fermer quand même » (sinon : pas de case, « Fermer »). Le focus
/// part sur ce bouton : Entrée confirme, Échap annule, quelle que soit la case (on a demandé à
/// fermer ; le dialogue garde d'un clic égaré).
pub(crate) fn confirm_with(
    heading: String,
    description: String,
    dont_ask_box: bool,
    window: &mut Window,
    cx: &mut App,
    close: impl Fn(&mut Window, &mut App) + 'static,
) {
    #[cfg(test)]
    {
        tests::ASKED.with(|a| *a.borrow_mut() = Some(heading.clone()));
        tests::DESCRIBED.with(|a| *a.borrow_mut() = Some(description.clone()));
    }
    let dont_ask = cx.new(|_| DontAsk(false));
    let close = {
        let dont_ask = dont_ask.clone();
        Rc::new(move |window: &mut Window, cx: &mut App| {
            // Fermé d'abord : le focus revient au panneau, puis suit le panneau actif.
            window.close_dialog(cx);
            if dont_ask.read(cx).0 {
                stop_asking(cx);
            }
            close(window, cx);
        })
    };
    let cancel = cx.focus_handle();
    let confirm = cx.focus_handle();
    let initial = std::cell::Cell::new(true);
    let label = if dont_ask_box {
        "Fermer quand même"
    } else {
        "Fermer"
    };
    window.open_alert_dialog(cx, move |alert, window, cx| {
        // Focus posé à l'ouverture : gpui-kit le garde au lieu de prendre le premier contrôle.
        if initial.replace(false) {
            window.focus(&confirm, cx);
        }
        let (button, enter) = (close.clone(), close.clone());
        alert
            .title(heading.clone())
            .description(description.clone())
            .keyboard(true)
            .when(dont_ask_box, |alert| alert.child(dont_ask.clone()))
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("close-running-cancel")
                            .label("Annuler")
                            .track_focus(&cancel)
                            .debug_selector(|| "close-running-cancel".into())
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("close-running-confirm")
                            .label(label)
                            .danger()
                            .track_focus(&confirm)
                            .debug_selector(|| "close-running-confirm".into())
                            .on_click(move |_, window, cx| button(window, cx)),
                    ),
            )
            .on_ok(enter_runs(&cancel, move |window, cx| enter(window, cx)))
    });
}

/// `terminal.confirm_close_running` à faux, en mémoire et dans `settings.json` (s'il était valide au
/// lancement).
fn stop_asking(cx: &mut App) {
    if !cx.has_global::<AppSettings>() {
        return;
    }
    let state = cx.global_mut::<AppSettings>();
    state.settings.set_terminal_confirm_close_running(false);
    let failed = state.path.clone().and_then(|path| {
        save_settings(&path, |s| s.set_terminal_confirm_close_running(false)).err()
    });
    if let Some(message) = failed {
        tracing::error!("{message}");
        show_toast(
            Notification::error(message).title("Réglage non enregistré"),
            cx,
        );
    }
}

/// Case « Ne plus demander » du dialogue.
struct DontAsk(bool);

impl Render for DontAsk {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .debug_selector(|| "close-running-dont-ask".into())
            .child(
                Checkbox::new("close-running-dont-ask")
                    .label("Ne plus demander")
                    .checked(self.0)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.0 = *checked;
                        cx.notify();
                    })),
            )
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    thread_local! {
        /// Réponse imposée à la sonde : `Some(None)` ne répond jamais, `Some(Some(état))` répond
        /// aussitôt ; `None` : vraie sonde.
        pub(crate) static FAKE: RefCell<Option<Option<ProbeState>>> = const { RefCell::new(None) };
        /// Sondes lancées.
        pub(crate) static PROBES: Cell<usize> = const { Cell::new(0) };
        /// Titre du dernier dialogue ouvert.
        pub(crate) static ASKED: RefCell<Option<String>> = const { RefCell::new(None) };
        /// Texte du dernier dialogue ouvert.
        pub(crate) static DESCRIBED: RefCell<Option<String>> = const { RefCell::new(None) };
    }

    /// Terminal déjà oublié du démon (`not_found`) : rien à arrêter, fermé sans demander ; toute
    /// autre erreur reste inconnue (on demande).
    #[test]
    fn not_found_closes_without_asking() {
        use nyris_protocol::v1;
        use nyris_runtime::client::ClientError;
        let daemon = |code: &str| {
            Err(ClientError::Daemon(v1::Error {
                code: code.into(),
                message: String::new(),
            }))
        };
        assert_eq!(state_of(daemon("not_found")), ProbeState::Idle);
        assert_eq!(state_of(daemon("unknown_method")), ProbeState::Unknown);
        assert_eq!(state_of(Ok(ProbeState::Busy)), ProbeState::Busy);
    }

    /// Panneau sondé qui n'est plus l'actif : nommé par son titre (sinon « un autre panneau ») ;
    /// toujours l'actif : texte d'origine.
    #[test]
    fn heading_names_background_pane() {
        assert_eq!(heading(None), "Un programme tourne dans ce terminal.");
        assert_eq!(
            heading(Some("build")),
            "Un programme tourne dans « build »."
        );
        assert_eq!(
            heading(Some("")),
            "Un programme tourne dans un autre panneau."
        );
    }

    pub(super) fn fake_probe(cx: &App) -> Option<Task<ProbeState>> {
        PROBES.with(|n| n.set(n.get() + 1));
        Some(match FAKE.with(|f| *f.borrow())? {
            Some(state) => Task::ready(state),
            None => cx.background_spawn(std::future::pending()),
        })
    }
}
