//! Menu du terminal, ouvert par un clic droit (Orca, `context-menu/TerminalContextMenu.tsx`,
//! entrées et libellés seulement) : il s'ajoute aux actions d'un lien dans le menu de
//! `hyperlink.rs`, pour un seul menu sur un lien. Les commandes rapides y ont leur section (Orca,
//! `quick-commands/TerminalQuickCommandsSubmenu.tsx`, en section plutôt qu'en sous-menu : le menu
//! est une colonne de boutons) ; seules, elles forment le menu de `OpenQuickCommands`.

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement as _,
    Styled, Window, div, px,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme, Disableable as _, Sizable as _, v_flex};

use super::hyperlink::LinkMenu;
use super::quick_commands::{QuickCommand, Review, input_bytes, menu_commands};
use super::view::TerminalView;
use crate::commands::{
    ClearPaneTitle, EqualizePanes, MovePaneToNewTab, RenamePane, SplitDown, SplitRight,
    ToggleZoomPane,
};
use crate::settings_window::open_settings_file;

/// Entrées : sélecteur de test, libellé, action. Le menu se ferme et rend le focus à la vue avant
/// l'action, qui appelle la vue directement (les actions `nyris::` exigent son focus).
type Item = (
    &'static str,
    &'static str,
    fn(&mut TerminalView, &mut Window, &mut Context<TerminalView>),
);

const ITEMS: [Item; 12] = [
    ("menu-copy", "Copier", |v, _, cx| v.copy(cx)),
    ("menu-paste", "Coller", |v, _, cx| v.paste(cx)),
    ("menu-select-all", "Tout sélectionner", |v, _, cx| {
        v.select_all(cx)
    }),
    // Action différée, depuis la vue qui a repris le focus : l'espace de travail lit le panneau
    // actif, encore en cours de mise à jour pendant ce clic.
    ("menu-split-right", "Scinder à droite", |_, w, cx| {
        w.dispatch_action(Box::new(SplitRight), cx)
    }),
    ("menu-split-down", "Scinder vers le bas", |_, w, cx| {
        w.dispatch_action(Box::new(SplitDown), cx)
    }),
    // Montrée à partir de deux panneaux, dans une zone à onglets (pas le flottant).
    (
        "menu-move-to-tab",
        "Déplacer vers un nouvel onglet",
        |_, w, cx| w.dispatch_action(Box::new(MovePaneToNewTab), cx),
    ),
    // À partir de deux panneaux ; agrandi, l'entrée devient « Revenir ». Zoom : zone à onglets.
    ("menu-zoom", "Agrandir le panneau", |_, w, cx| {
        w.dispatch_action(Box::new(ToggleZoomPane), cx)
    }),
    ("menu-equalize", "Égaliser les panneaux", |_, w, cx| {
        w.dispatch_action(Box::new(EqualizePanes), cx)
    }),
    // Différées aussi : l'espace de travail vise le panneau actif.
    ("menu-rename", "Renommer le panneau…", |_, w, cx| {
        w.dispatch_action(Box::new(RenamePane), cx)
    }),
    // Montrée seulement si le panneau a un titre choisi (Orca).
    (
        "menu-clear-title",
        "Effacer le titre du panneau",
        |_, w, cx| w.dispatch_action(Box::new(ClearPaneTitle), cx),
    ),
    ("menu-clear", "Effacer", |v, _, cx| v.clear(false, cx)),
    ("menu-reset", "Réinitialiser", |v, _, cx| v.clear(true, cx)),
];

impl TerminalView {
    /// Actions du terminal ; `after_link` : sous celles d'un lien, séparées par un trait.
    pub(super) fn context_items(
        &self,
        after_link: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let has_selection = self
            .selection
            .as_ref()
            .and_then(|s| s.span(&self.model))
            .is_some();
        let border = cx.theme().border;
        let titled = self.pane_title.is_some();
        let movable = self.multi_pane && self.tabbed;
        let (multi, zoomed) = (self.multi_pane, self.zoomed);
        let items = ITEMS.into_iter().filter(move |(id, ..)| match *id {
            "menu-clear-title" => titled,
            "menu-move-to-tab" | "menu-zoom" => movable,
            "menu-equalize" => multi,
            _ => true,
        });
        let items = items.map(|(id, label, action)| {
            let label = match id {
                "menu-zoom" if zoomed => "Revenir",
                _ => label,
            };
            Button::new(id)
                .debug_selector(move || id.into())
                .label(label)
                .accessibility_label(label)
                .ghost()
                .xsmall()
                .disabled(id == "menu-copy" && !has_selection)
                .on_click(cx.listener(move |v, _, window, cx| {
                    v.close_link_menu(window, cx);
                    action(v, window, cx);
                }))
        });
        let list = v_flex().gap_1().min_w(px(180.)).children(items);
        if after_link {
            list.border_t_1().border_color(border).pt_1()
        } else {
            list
        }
    }

    /// Menu des commandes rapides seul, en haut du panneau (`OpenQuickCommands`, palette).
    pub fn open_quick_commands(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (quick, review) = menu_commands(&self.workspace_id, cx);
        let menu = LinkMenu {
            uri: None,
            context: false,
            quick: Some(quick),
            review,
            row: None,
        };
        self.open_link_menu(menu, window, cx);
    }

    /// Envoi brut par la file d'entrée (sans mode collage), puis focus au terminal ; refusé en mode
    /// sélection, comme un collage. Commande d'invite : rien n'est tapé, la zone ouvre un onglet
    /// d'agent (`TerminalEvent::LaunchAgent`).
    pub fn run_quick_command(
        &mut self,
        cmd: &QuickCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(launch) = cmd.agent_launch() {
            cx.emit(super::view::TerminalEvent::LaunchAgent(launch));
            return;
        }
        if self.refused_in_mark_mode("Commande rapide ignorée (mode sélection)", cx) {
            return;
        }
        self.send(input_bytes(cmd), cx);
        self.focus_handle().clone().focus(window, cx);
    }

    /// Section des commandes rapides (libellés assainis à la lecture) ; liste vide : une entrée
    /// ouvre `settings.json` (menu de la palette ; le clic droit n'a alors pas de section).
    /// `review` : une entrée ouvre l'invite des commandes du dépôt non approuvées. `after` : sous
    /// d'autres entrées, séparée par un trait.
    pub(super) fn quick_items(
        &self,
        list: &[QuickCommand],
        review: Option<Review>,
        after: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let items = list.iter().enumerate().map(|(ix, cmd)| {
            let cmd = cmd.clone();
            Button::new(("menu-quick", ix))
                .debug_selector(move || format!("menu-quick-{ix}"))
                .label(cmd.label.clone())
                .accessibility_label(cmd.label.clone())
                .ghost()
                .xsmall()
                .on_click(cx.listener(move |v, _, window, cx| {
                    v.close_link_menu(window, cx);
                    v.run_quick_command(&cmd, window, cx);
                }))
        });
        let review = review.map(|r| {
            let label = format!("Commandes de {} non approuvées — revoir", r.file);
            Button::new("menu-quick-review")
                .debug_selector(|| "menu-quick-review".into())
                .label(label.clone())
                .accessibility_label(label)
                .ghost()
                .xsmall()
                .on_click(cx.listener(move |v, _, window, cx| {
                    v.close_link_menu(window, cx);
                    crate::sidebar::trust::review_commands(r.clone(), window, cx);
                }))
        });
        let empty = (list.is_empty() && review.is_none()).then(|| {
            let label = "Aucune commande rapide — modifier les réglages";
            Button::new("menu-quick-empty")
                .debug_selector(|| "menu-quick-empty".into())
                .label(label)
                .accessibility_label(label)
                .ghost()
                .xsmall()
                // Différée (`open_settings_file`) : hors de la mise à jour de la vue.
                .on_click(cx.listener(|v, _, window, cx| {
                    v.close_link_menu(window, cx);
                    open_settings_file(cx);
                }))
        });
        let list = v_flex()
            .id("menu-quick-list")
            .gap_1()
            .min_w(px(180.))
            .max_h(px(320.))
            .overflow_y_scroll()
            .child(
                div()
                    .px_2()
                    .text_xs()
                    .text_color(muted)
                    .child("Commandes rapides"),
            )
            .children(items)
            .children(review)
            .children(empty);
        if after {
            list.border_t_1().border_color(border).pt_1()
        } else {
            list
        }
    }
}
