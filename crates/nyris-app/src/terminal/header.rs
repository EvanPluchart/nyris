//! En-tête du panneau (titre, champ de renommage), bandeau d'agent, sonnerie visuelle et focus qui
//! suit la souris.
//!
//! Bandeau d'agent (J6b, spec §5.7) : au-dessus de la grille quand le démon en pose un sur le terminal
//! (`TerminalInfo.banner`, relu par `AgentStates` à chaque `AgentChanged`) : son texte, « Réessayer »
//! (reprise échouée), « Lancer quand même » (setup en échec) et « Fermer » ; une ligne atténuée
//! « Agent en attente… » tant qu'une commande d'agent attend (`pending_launch`). Les boutons passent
//! par la zone (`TerminalEvent::Banner`), qui tient la connexion.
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
    MouseDownEvent, MouseMoveEvent, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div,
    prelude::FluentBuilder as _,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Copy, Escape, Input, InputEvent, InputState, Paste, SelectAll};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use nyris_protocol::v1;

use super::model::sanitize_title;
use super::view::{TerminalEvent, TerminalView};
use crate::agent_badge::AgentStates;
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

/// Bouton du bandeau d'agent : la requête qu'il envoie au démon pour le terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BannerAction {
    /// « Réessayer » (reprise échouée) : `AgentResume`.
    Retry,
    /// « Lancer quand même » (setup en échec, saisie en cours) : `AgentLaunchNow`.
    LaunchNow,
    /// « Fermer » : `AgentBannerDismiss`, pour tous les clients.
    Dismiss,
}

/// Bandeau d'agent du terminal et lancement en attente, copiés d'`AgentStates` (rendu seulement s'ils
/// changent).
#[derive(Default)]
pub struct AgentBar {
    banner: Option<v1::AgentBanner>,
    pending: bool,
}

impl AgentBar {
    /// Abonnement de la vue aux états des agents ; aucun sans le modèle de l'app (tests de la vue).
    pub(super) fn watch(cx: &mut Context<TerminalView>) -> Option<Subscription> {
        let states = AgentStates::global(cx)?;
        Some(cx.observe(&states, |v, _, cx| v.agent_changed(cx)))
    }
}

/// Boutons d'un bandeau de genre `kind`, avant « Fermer » : sélecteur, libellé, libellé lu, action.
pub(crate) fn banner_buttons(
    kind: v1::BannerKind,
) -> Vec<(&'static str, &'static str, &'static str, BannerAction)> {
    let mut buttons = match kind {
        v1::BannerKind::ResumeFailed => vec![(
            "agent-banner-retry",
            "Réessayer",
            "Réessayer la reprise de l'agent",
            BannerAction::Retry,
        )],
        v1::BannerKind::SetupFailed => vec![(
            "agent-banner-launch",
            "Lancer quand même",
            "Lancer l'agent quand même",
            BannerAction::LaunchNow,
        )],
        v1::BannerKind::None
        | v1::BannerKind::NotResumed
        | v1::BannerKind::FullAccessNotReplayed => Vec::new(),
    };
    buttons.push((
        "agent-banner-close",
        "Fermer",
        "Fermer le bandeau de l'agent",
        BannerAction::Dismiss,
    ));
    buttons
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

    /// États des agents relus : bandeau et attente de ce terminal suivis, rendus s'ils changent.
    pub(super) fn agent_changed(&mut self, cx: &mut Context<Self>) {
        let Some(states) = AgentStates::global(cx) else {
            return;
        };
        let states = states.read(cx);
        let banner = states.banner(&self.terminal_id).cloned();
        let pending = states.pending_launch(&self.terminal_id);
        if self.agent_bar.banner != banner || self.agent_bar.pending != pending {
            self.agent_bar = AgentBar { banner, pending };
            cx.notify();
        }
    }

    /// Bandeau d'agent au-dessus de la grille (dans la colonne : il ne cache aucune ligne), ou la ligne
    /// atténuée « Agent en attente… » ; rien sans l'un ni l'autre. Texte du démon, montré sans caractère
    /// caché.
    pub(super) fn agent_bar(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let theme = cx.theme();
        let (muted, muted_fg, fg, border) = (
            theme.muted,
            theme.muted_foreground,
            theme.foreground,
            theme.border,
        );
        let id = self.terminal_id.clone();
        if let Some(banner) = &self.agent_bar.banner {
            let text = crate::terminal::hyperlink::display(&banner.text);
            let buttons =
                banner_buttons(banner.kind())
                    .into_iter()
                    .map(|(sel, label, read, action)| {
                        Button::new(sel)
                            .debug_selector(move || sel.into())
                            .label(label)
                            .accessibility_label(read)
                            .ghost()
                            .xsmall()
                            .flex_shrink_0()
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(TerminalEvent::Banner(action));
                            }))
                    });
            return Some(
                h_flex()
                    .id(SharedString::from(format!("agent-banner-{id}")))
                    .role(Role::Status)
                    .aria_label(text.clone())
                    .debug_selector(move || format!("agent-banner-{id}"))
                    .flex_shrink_0()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .text_sm()
                    .bg(muted)
                    .text_color(fg)
                    .border_b_1()
                    .border_color(border)
                    .child(div().flex_1().min_w_0().child(text))
                    .children(buttons)
                    .into_any_element(),
            );
        }
        self.agent_bar.pending.then(|| {
            div()
                .id(SharedString::from(format!("agent-pending-{id}")))
                .role(Role::Status)
                .aria_label("Agent en attente…")
                .debug_selector(move || format!("agent-pending-{id}"))
                .flex_shrink_0()
                .px_2()
                .py_0p5()
                .text_xs()
                .text_color(muted_fg)
                .child("Agent en attente…")
                .into_any_element()
        })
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
                .border_color(cx.theme().ring),
        )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext};
    use nyris_protocol::v1;

    use crate::agent_badge::AgentStates;
    use crate::view_slot::daemon_tests::{Fake, fake_with};

    /// Un onglet A{a}.
    const ONE: &str = r#"{"v":2,"tabs":[{"id":"A","tree":{"terminal":"a","active":true}}],
        "active":"A","mru":["A"]}"#;

    /// Bandeau `kind` (ou aucun) et attente posés sur `a`, puis une image.
    fn set(f: &mut Fake, kind: Option<v1::BannerKind>, pending: bool) {
        let states = f.cx.update(|_, cx| AgentStates::global(cx).unwrap());
        let banner = kind.map(|kind| v1::AgentBanner {
            kind: kind as i32,
            text: "Reprise échouée".into(),
        });
        states.update(f.cx, |s, cx| s.set_extra("a", banner, pending, cx));
        f.frame();
    }

    fn click(f: &mut Fake, selector: &'static str) {
        f.frame();
        let at = f.cx.debug_bounds(selector).expect(selector).center();
        f.cx.simulate_click(at, Modifiers::none());
        f.frame();
    }

    /// Bandeau et attente rendus par le `TerminalList` du démon : relus par `AgentStates` (connexion,
    /// puis `AgentChanged`) jusqu'au bandeau du panneau.
    #[gpui::test]
    fn banner_read_from_terminal_list(cx: &mut TestAppContext) {
        let caps = [
            "mux.v1",
            nyris_protocol::CAP_LAYOUT_TABS,
            nyris_protocol::CAP_AGENT,
        ];
        let mut f = fake_with(cx, ONE, &["a"], &caps);
        f.wait("panneau", |f| f.cx.debug_bounds("terminal-a").is_some());
        f.banners.lock().unwrap().insert("a".into(), (None, true));
        let states = f.cx.update(|_, cx| AgentStates::global(cx).unwrap());
        let conn = f.conn.clone();
        states.update(f.cx, |s, cx| s.connected(conn, cx));
        f.wait("en attente", |f| {
            f.cx.debug_bounds("agent-pending-a").is_some()
        });
        let banner = v1::AgentBanner {
            kind: v1::BannerKind::ResumeFailed as i32,
            text: "Reprise échouée".into(),
        };
        f.banners
            .lock()
            .unwrap()
            .insert("a".into(), (Some(banner), false));
        let changed = v1::Event {
            kind: Some(v1::event::Kind::AgentChanged(v1::AgentChanged {
                terminal_ids: vec!["a".into()],
            })),
        };
        states.update(f.cx, |s, cx| s.on_event(&changed, cx));
        f.wait("bandeau", |f| {
            f.cx.debug_bounds("agent-banner-retry").is_some()
        });
        assert!(f.cx.debug_bounds("agent-pending-a").is_none());
    }

    /// Bandeau et attente lus : une région d'état chacun, nommée par son texte ; l'onglet lu porte la
    /// raison du bandeau.
    #[gpui::test]
    fn banner_and_pending_are_read(cx: &mut TestAppContext) {
        use crate::test_support::{a11y_role, a11y_tree};
        let caps = [
            "mux.v1",
            nyris_protocol::CAP_LAYOUT_TABS,
            nyris_protocol::CAP_AGENT,
        ];
        let mut f = fake_with(cx, ONE, &["a"], &caps);
        f.wait("panneau", |f| f.cx.debug_bounds("terminal-a").is_some());
        f.cx.simulate_accessibility_activation();
        let statuses = |f: &mut Fake| -> Vec<String> {
            f.frame();
            let (nodes, _) = a11y_tree(f.cx);
            a11y_role(&nodes, "Status")
                .into_iter()
                .filter_map(|a| a["label"].as_str().map(str::to_owned))
                .collect()
        };
        set(&mut f, None, true);
        assert!(statuses(&mut f).contains(&"Agent en attente…".to_owned()));
        set(&mut f, Some(v1::BannerKind::ResumeFailed), false);
        let read = statuses(&mut f);
        assert!(read.contains(&"Reprise échouée".to_owned()), "{read:?}");
        assert!(!read.contains(&"Agent en attente…".to_owned()), "{read:?}");
        let (nodes, _) = a11y_tree(f.cx);
        let tabs: Vec<String> = a11y_role(&nodes, "Tab")
            .into_iter()
            .filter_map(|a| a["label"].as_str().map(str::to_owned))
            .collect();
        assert!(
            tabs.iter().any(|t| t.contains(", Reprise échouée")),
            "{tabs:?}"
        );
    }

    /// Requêtes du bandeau reçues par le faux démon.
    fn agent_requests(f: &Fake) -> Vec<String> {
        f.noted()
            .into_iter()
            .filter(|n| !n.starts_with("set ") && n != "create")
            .collect()
    }

    /// Clic sur `selector`, puis sa requête attendue (la `n`-ième) : l'ordre d'arrivée est sûr.
    fn press(f: &mut Fake, selector: &'static str, n: usize) {
        click(f, selector);
        f.wait(selector, |f| agent_requests(f).len() == n);
    }

    /// Les trois boutons du bandeau, chacun sa requête : « Réessayer » (reprise échouée) →
    /// `AgentResume`, « Lancer quand même » (setup en échec) → `AgentLaunchNow`, « Fermer » →
    /// `AgentBannerDismiss`. « Accès complet non rejoué » n'a que « Fermer » ; `pending_launch` : la
    /// ligne « Agent en attente… ».
    #[gpui::test]
    fn banner_buttons_send_requests(cx: &mut TestAppContext) {
        let caps = [
            "mux.v1",
            nyris_protocol::CAP_LAYOUT_TABS,
            nyris_protocol::CAP_AGENT,
        ];
        let mut f = fake_with(cx, ONE, &["a"], &caps);
        f.wait("panneau", |f| f.cx.debug_bounds("terminal-a").is_some());
        assert!(f.cx.debug_bounds("agent-banner-a").is_none());
        set(&mut f, None, true);
        assert!(f.cx.debug_bounds("agent-pending-a").is_some());
        set(&mut f, Some(v1::BannerKind::FullAccessNotReplayed), false);
        assert!(f.cx.debug_bounds("agent-pending-a").is_none());
        assert!(f.cx.debug_bounds("agent-banner-close").is_some());
        assert!(f.cx.debug_bounds("agent-banner-retry").is_none());
        assert!(f.cx.debug_bounds("agent-banner-launch").is_none());
        set(&mut f, Some(v1::BannerKind::ResumeFailed), false);
        assert!(f.cx.debug_bounds("agent-banner-launch").is_none());
        press(&mut f, "agent-banner-retry", 1);
        set(&mut f, Some(v1::BannerKind::SetupFailed), false);
        assert!(f.cx.debug_bounds("agent-banner-retry").is_none());
        press(&mut f, "agent-banner-launch", 2);
        press(&mut f, "agent-banner-close", 3);
        assert_eq!(
            agent_requests(&f),
            ["resume a", "launch-now a", "dismiss a"]
        );
    }
}
