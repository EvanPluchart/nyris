//! En-tête du panneau (titre, champ de renommage), sonnerie visuelle et focus qui suit la souris.
//!
//! L'en-tête (22 px) ne se montre que si l'arbre a au moins deux panneaux, ou le temps d'un
//! renommage : titre choisi, sinon celui du programme (OSC), sinon le nom du dossier courant. Le
//! champ vit sous la racine `Terminal` de la vue : ses touches ne vont jamais au shell (`key_down`
//! n'agit que si la vue elle-même a le focus). Valeurs d'Orca (MIT) : règles du renommage
//! (`titles/use-pane-title-rename-actions.ts`, `use-terminal-pane-title-state.ts`), flash du bord
//! (`input/focus/focused-pane-rim-flash.ts`), conditions du focus au survol
//! (`pane-focus/focus-follows-mouse.ts`).

use std::borrow::Cow;
use std::path::Path;
use std::time::{Duration, Instant};

use gpui::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div,
    prelude::FluentBuilder as _,
};
use gpui_kit::component::input::{Copy, Escape, Input, InputEvent, InputState, Paste, SelectAll};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};

use super::model::sanitize_title;
use super::view::{TerminalEvent, TerminalView};
use crate::commands::{TerminalCopy, TerminalPaste, TerminalSelectAll};
use crate::tab_drag::{DraggedPane, Preview, press_pane};

/// Hauteur de l'en-tête à 100 % (peint au zoom de l'interface).
pub const HEADER_HEIGHT: f32 = 22.;
/// Durée du flash du bord (Orca, `FOCUSED_PANE_FLASH_MS`).
pub const BELL_FLASH: Duration = Duration::from_millis(1500);
/// Une sonnerie au plus par période.
pub const BELL_EVERY: Duration = Duration::from_secs(1);

/// Renommage en cours.
pub(super) struct Rename {
    input: Entity<InputState>,
    /// Texte qui, validé tel quel, ne pose aucun titre (Orca) : vide s'il y a déjà un titre choisi,
    /// sinon le titre affiché proposé dans le champ.
    unchanged: String,
    _input: Subscription,
}

/// Sonnerie visuelle : dernière acceptée, et fin du flash en cours.
#[derive(Default)]
pub(super) struct Bell {
    last: Option<Instant>,
    flash: Option<Task<()>>,
}

impl TerminalView {
    /// Titre de l'en-tête : choisi, sinon celui du programme, sinon le nom du dossier courant.
    pub fn header_title(&self) -> String {
        // Affichage seulement : le dossier du démon reste tel quel (il sert à lancer les shells).
        let folder = || {
            let cwd = self.cwd.as_deref()?;
            let name = Path::new(cwd)
                .file_name()
                .map_or(Cow::Borrowed(cwd), |n| n.to_string_lossy());
            Some(sanitize_title(&name)).filter(|n| !n.is_empty())
        };
        self.pane_title
            .clone()
            .or_else(|| self.model.title.clone().filter(|t| !t.is_empty()))
            .or_else(folder)
            .unwrap_or_else(|| "Terminal".into())
    }

    /// Ouvre le champ de renommage dans l'en-tête (ou y revient), focalisé, texte sélectionné : le
    /// titre choisi, sinon le titre affiché. Le mode marque s'arrête (ses touches iraient au champ).
    pub fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marking = None;
        if self.rename.is_none() {
            let shown = self.header_title();
            let (value, unchanged) = match &self.pane_title {
                Some(title) => (title.clone(), String::new()),
                None => (shown.clone(), shown),
            };
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Titre du panneau")
                    .default_value(value)
            });
            let sub = cx.subscribe_in(&input, window, |v, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => v.finish_rename(true, true, window, cx),
                // Clic ailleurs : enregistré (Orca), le focus reste où il est allé.
                InputEvent::Blur => v.finish_rename(true, false, window, cx),
                InputEvent::Focus => cx.emit(TerminalEvent::Focused),
                _ => {}
            });
            self.rename = Some(Rename {
                input,
                unchanged,
                _input: sub,
            });
        }
        if let Some(rename) = &self.rename {
            rename.input.update(cx, |input, cx| {
                input.focus(window, cx);
                input.select_all(window, cx);
            });
        }
        cx.notify();
    }

    /// Ferme le champ ; `save` : Entrée ou clic ailleurs, `refocus` : le terminal reprend le focus
    /// (Entrée, Échap). Vide, ou inchangé (titre affiché proposé), le titre choisi est retiré (Orca).
    fn finish_rename(
        &mut self,
        save: bool,
        refocus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(rename) = self.rename.take() else {
            return;
        };
        if refocus {
            self.focus_handle().clone().focus(window, cx);
        }
        if save {
            let text = rename.input.read(cx).value();
            let text = text.trim();
            let title = (!text.is_empty() && text != rename.unchanged.trim()).then(|| text.into());
            cx.emit(TerminalEvent::Renamed(title));
        }
        cx.notify();
    }

    /// Sonnerie du programme : bord à la couleur d'accent `BELL_FLASH`, au plus une par `BELL_EVERY`.
    pub fn ring(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        if self
            .bell
            .last
            .is_some_and(|last| now.saturating_duration_since(last) < BELL_EVERY)
        {
            return;
        }
        self.bell.last = Some(now);
        self.bell.flash = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(BELL_FLASH).await;
            this.update(cx, |v, cx| {
                v.bell.flash = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Survol : la vue demande le focus si le réglage le veut, sans bouton tenu, fenêtre active.
    /// L'espace de travail vérifie qu'aucun champ de texte n'a le focus.
    pub(super) fn hover_focus(
        &mut self,
        e: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings.focus_follows_mouse
            && e.pressed_button.is_none()
            && window.is_window_active()
            && !self.focus_handle().is_focused(window)
        {
            cx.emit(TerminalEvent::Hovered);
        }
    }

    pub(super) fn header_shown(&self) -> bool {
        self.multi_pane || self.rename.is_some()
    }

    /// Texte du champ de renommage, s'il est ouvert.
    #[cfg(test)]
    pub(crate) fn rename_text(&self, cx: &gpui::App) -> Option<String> {
        Some(self.rename.as_ref()?.input.read(cx).value().to_string())
    }

    /// En-tête de 22 px (au zoom de l'interface) : au moins deux panneaux (dans la colonne), ou
    /// renommage d'un seul panneau (par-dessus). Un long titre finit par une ellipse, l'en-tête ne
    /// grandit pas.
    pub(super) fn header(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if !self.header_shown() {
            return None;
        }
        let zoom = |px_: f32| nyris_ui::zoom::scaled(px_, cx);
        let (height, field) = (zoom(HEADER_HEIGHT), zoom(HEADER_HEIGHT - 4.));
        let theme = cx.theme();
        let id = self.terminal_id.clone();
        let content = match &self.rename {
            Some(rename) => {
                let id = id.clone();
                div()
                    .debug_selector(move || format!("pane-rename-{id}"))
                    .flex_1()
                    .min_w_0()
                    .child(
                        Input::new(&rename.input)
                            .xsmall()
                            .h(field)
                            .aria_label("Titre du panneau"),
                    )
            }
            None => div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(self.header_title()),
        };
        // Poignée du glisser de panneau : à partir de deux panneaux, hors renommage (le champ garde
        // la souris). L'appui est noté à la capture : gpui fige la charge au rendu.
        let drag = self
            .drag_press
            .clone()
            .filter(|_| self.multi_pane && self.rename.is_none())
            .map(|pressed| (pressed, SharedString::from(self.header_title()), id.clone()));
        Some(
            h_flex()
                .id(format!("pane-header-{id}"))
                .debug_selector(move || format!("pane-header-{id}"))
                // Seul panneau, le temps d'un renommage : par-dessus l'écran (peint après la grille par la
                // vue), la grille ne change pas (pas de SIGWINCH au programme) ; la souris s'arrête à
                // lui (ni sélection ni rapport au programme sous le champ).
                .when(!self.multi_pane, |h| {
                    h.absolute().top_0().left_0().right_0().occlude()
                })
                .h(height)
                .flex_shrink_0()
                .px_2()
                .text_xs()
                .bg(theme.title_bar)
                .border_b_1()
                .border_color(theme.border)
                .text_color(if self.focused {
                    theme.foreground
                } else {
                    theme.muted_foreground
                })
                .on_action(
                    cx.listener(|v, _: &Escape, window, cx| {
                        v.finish_rename(false, true, window, cx)
                    }),
                )
                // Raccourcis du terminal (Ctrl+Maj+V, Maj+Inser…) : au champ, jamais au shell.
                .on_action(|_: &TerminalPaste, window, cx| {
                    window.dispatch_action(Box::new(Paste), cx)
                })
                .on_action(|_: &TerminalCopy, window, cx| {
                    window.dispatch_action(Box::new(Copy), cx)
                })
                .on_action(|_: &TerminalSelectAll, window, cx| {
                    window.dispatch_action(Box::new(SelectAll), cx)
                })
                .when_some(drag, |h, (pressed, title, leaf)| {
                    let at_press = pressed.clone();
                    h.capture_any_mouse_down(move |e: &MouseDownEvent, _, _| {
                        if e.button == MouseButton::Left {
                            press_pane(&at_press, e.position);
                        }
                    })
                    .on_drag(DraggedPane { leaf }, move |_, _, _, cx| {
                        let (title, pressed) = (title.clone(), pressed.clone());
                        cx.new(|_| Preview { title, pressed })
                    })
                })
                .child(content),
        )
    }

    /// Bord allumé par la sonnerie, par-dessus le panneau : la grille ne change pas.
    pub(super) fn bell_rim(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        self.bell.flash.as_ref()?;
        let id = self.terminal_id.clone();
        Some(
            div()
                .debug_selector(move || format!("bell-rim-{id}"))
                .absolute()
                .inset_0()
                .border_2()
                .border_color(cx.theme().primary),
        )
    }
}
