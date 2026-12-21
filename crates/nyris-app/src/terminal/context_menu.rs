//! Menu du terminal, ouvert par un clic droit (Orca, `context-menu/TerminalContextMenu.tsx`,
//! entrées et libellés seulement) : il s'ajoute aux actions d'un lien dans le menu de
//! `hyperlink.rs`, pour un seul menu sur un lien.

use gpui::{Context, InteractiveElement, IntoElement, ParentElement, Styled, Window, px};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme, Disableable as _, Sizable as _, v_flex};

use super::view::TerminalView;
use crate::commands::{ClearPaneTitle, RenamePane, SplitDown, SplitRight};

/// Entrées : sélecteur de test, libellé, action. Le menu se ferme et rend le focus à la vue avant
/// l'action, qui appelle la vue directement (les actions `nyris::` exigent son focus).
type Item = (
    &'static str,
    &'static str,
    fn(&mut TerminalView, &mut Window, &mut Context<TerminalView>),
);

const ITEMS: [Item; 9] = [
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
        let items = ITEMS
            .into_iter()
            .filter(move |(id, ..)| titled || *id != "menu-clear-title");
        let items = items.map(|(id, label, action)| {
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
}
