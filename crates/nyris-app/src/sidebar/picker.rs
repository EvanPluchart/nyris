//! Sélecteur filtrable de la barre (J3d) : un dialogue de la forme de la palette, une ligne par
//! choix. Entrée choisit, Échap ferme et rend le focus là où il était (la liste de la barre quand
//! il vient de son menu).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, Render, Window, div, prelude::*, px,
};
use gpui_kit::component::command::{Command, CommandItem, CommandState};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex};

use super::text_order::fold;
use super::view::hex;

/// Un choix : `id` rendu à `on_pick`, `label` montré et filtré, `detail` en gris, `checked` coché,
/// `color` (`#rrggbb`) : une pastille devant le libellé.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PickItem {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub checked: bool,
    pub color: Option<String>,
}

/// Indices des choix dont le libellé contient `query`, casse et accents ignorés, dans leur ordre.
pub(crate) fn filter(items: &[PickItem], query: &str) -> Vec<usize> {
    let text = |s: &str| fold(s).into_iter().collect::<String>();
    let query = text(query);
    (0..items.len())
        .filter(|&i| text(&items[i].label).contains(&query))
        .collect()
}

/// Ouvre le sélecteur `title` sur `items` ; Entrée lance `on_pick` avec l'`id` choisi, après la
/// fermeture du dialogue.
pub(crate) fn open_picker(
    window: &mut Window,
    cx: &mut App,
    title: &'static str,
    items: Vec<PickItem>,
    on_pick: impl Fn(&str, &mut Window, &mut App) + 'static,
) {
    let view = cx.new(|cx| Picker {
        state: cx.new(|cx| CommandState::new(window, cx)),
        items,
        query: String::new(),
        on_pick: Rc::new(on_pick),
    });
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(title)
            .keyboard(true)
            .close_button(false)
            .w(px(480.))
            .child(view.clone())
    });
}

type OnPick = dyn Fn(&str, &mut Window, &mut App);

struct Picker {
    state: Entity<CommandState>,
    items: Vec<PickItem>,
    query: String,
    on_pick: Rc<OnPick>,
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = filter(&self.items, &self.query);
        // Même ordre que les lignes affichées : la ligne `ix.row` confirmée est celle-ci.
        let ids: Vec<String> = shown.iter().map(|&i| self.items[i].id.clone()).collect();
        let muted = cx.theme().muted_foreground;
        let rows = shown.iter().map(|&i| {
            let item = self.items[i].clone();
            CommandItem::new()
                .label(item.label.clone())
                .checked(item.checked)
                .child(move |_, _| {
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_3()
                        .children(
                            item.color
                                .as_deref()
                                .map(|c| div().text_xs().text_color(hex(c)).child("●")),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(item.label.clone()),
                        )
                        .child(div().text_xs().text_color(muted).child(item.detail.clone()))
                })
        });
        let this = cx.weak_entity();
        let on_pick = self.on_pick.clone();
        let command = Command::new(&self.state)
            .filterable(false)
            .placeholder("Filtrer…")
            .aria_label("Filtrer les choix")
            .bordered(false)
            .items(rows)
            .empty(move |_, _, _| {
                div()
                    .p_2()
                    .text_sm()
                    .text_color(muted)
                    .child("Aucun choix ne correspond au filtre")
            })
            .on_query(move |query, _, cx| {
                this.update(cx, |picker, cx| {
                    picker.query = query.to_owned();
                    cx.notify();
                })
                .ok();
            })
            .on_confirm(move |ix, window, cx| {
                let Some(id) = ids.get(ix.row) else {
                    return;
                };
                window.close_dialog(cx);
                on_pick(id, window, cx);
            });
        div()
            .debug_selector(|| "sidebar-picker".into())
            .child(command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(labels: &[&str]) -> Vec<PickItem> {
        labels
            .iter()
            .map(|l| PickItem {
                id: l.to_string(),
                label: l.to_string(),
                detail: String::new(),
                checked: false,
                color: None,
            })
            .collect()
    }

    #[test]
    fn filter_ignores_case_and_accents() {
        let list = items(&["Racine", "Éclair", "Work › Nested"]);
        assert_eq!(filter(&list, "eclair"), [1]);
        assert_eq!(filter(&list, "ÉCLAIR"), [1]);
        assert_eq!(filter(&list, "nested"), [2]);
    }

    #[test]
    fn filter_keeps_order() {
        let list = items(&["Work", "Racine", "Work › Nested", "Folders"]);
        assert_eq!(filter(&list, ""), [0, 1, 2, 3]);
        assert_eq!(filter(&list, "o"), [0, 2, 3]);
        assert_eq!(filter(&list, "zzz"), Vec::<usize>::new());
    }
}
