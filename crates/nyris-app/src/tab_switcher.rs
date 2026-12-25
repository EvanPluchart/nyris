//! Ctrl-Tab : la surcouche des onglets récents (spec J4 §5.10, voie A). Comportement repris d'Orca
//! (MIT, commit aa011193), `recent-switcher/` et `recent-tab-switching.ts` ; code écrit pour Nyris.
//!
//! Ctrl tenu, Tab ouvre la surcouche sur l'onglet d'avant, Tab encore avance ; Ctrl relâché (ou
//! Entrée) active la sélection, Échap ou le focus perdu annule. Sans Ctrl tenu (palette, menu), la
//! commande active directement l'onglet d'avant.

use gpui::{
    App, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent,
    ModifiersChangedEvent, ParentElement as _, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, actions, div, prelude::*,
};
use gpui_kit::component::{ActiveTheme as _, ThemeStyled as _, h_flex, v_flex};
use nyris_runtime::tabs::{Doc, Tab};
use serde_json::Value;

use crate::menus::AppSettings;
use crate::settings::Settings;
use crate::shell::Shell;
use crate::space_doc::Scope;
use crate::tab_area::TabArea;

// Hors de la palette : Ctrl-Maj-Tab et les touches de la surcouche ouverte.
actions!(
    tab_switcher,
    [
        RecentTabBack,
        SwitcherNext,
        SwitcherPrev,
        SwitcherConfirm,
        SwitcherCancel
    ]
);

/// Largeur de la surcouche. Ces tailles valent à 100 % : peintes au zoom de l'interface
/// (`nyris_ui::zoom::scaled`).
pub(crate) const SWITCHER_WIDTH: f32 = 420.;
/// Distance du haut de la fenêtre.
pub(crate) const SWITCHER_TOP: f32 = 72.;
/// Hauteur au plus ; au-delà, la liste défile.
pub(crate) const SWITCHER_MAX_HEIGHT: f32 = 400.;
/// Marge intérieure.
pub(crate) const SWITCHER_PADDING: f32 = 4.;
/// Hauteur d'une ligne.
pub(crate) const SWITCHER_ROW_HEIGHT: f32 = 32.;
/// Diamètre de la pastille non lu.
pub(crate) const SWITCHER_DOT: f32 = 6.;

/// Ordre de Ctrl-Tab (`tabs.ctrl_tab_order`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CtrlTabOrder {
    /// Du plus récemment utilisé au plus ancien (défaut).
    Mru,
    /// L'ordre de la barre, à partir de l'actif.
    Sequential,
}

impl CtrlTabOrder {
    /// `"sequential"` : `Sequential` ; tout le reste, absent compris : `Mru`.
    pub(crate) fn from_settings(settings: &Settings) -> Self {
        let order = settings
            .root_value("tabs")
            .and_then(|t| t.get("ctrl_tab_order"))
            .and_then(Value::as_str);
        match order {
            Some("sequential") => Self::Sequential,
            _ => Self::Mru,
        }
    }
}

/// Onglets de `doc` gardés par `keep`, dans l'ordre de Ctrl-Tab, `current` d'abord (le montré de la
/// fenêtre qui ouvre la surcouche). `Mru` : puis `mru` du plus récent au plus ancien (les absents
/// sautés), puis les onglets jamais vus, dans l'ordre de la barre. `Sequential` : l'ordre de la
/// barre à partir de `current`. Fenêtre complète : tous les onglets de l'espace (spec §5.11) ;
/// fenêtre d'onglets : les siens (décision 21).
pub(crate) fn switch_order(
    doc: &Doc,
    order: CtrlTabOrder,
    current: Option<&str>,
    keep: impl Fn(&Tab) -> bool,
) -> Vec<String> {
    let bar: Vec<&str> = doc
        .tabs
        .iter()
        .filter(|t| keep(t))
        .map(|t| t.id.as_str())
        .collect();
    let active = current.filter(|a| bar.contains(a));
    let ids: Vec<&str> = match order {
        CtrlTabOrder::Sequential => {
            let at = active
                .and_then(|a| bar.iter().position(|t| *t == a))
                .unwrap_or(0);
            [&bar[at..], &bar[..at]].concat()
        }
        CtrlTabOrder::Mru => {
            let mut ids: Vec<&str> = active.into_iter().collect();
            let recent = doc.mru.iter().rev().map(String::as_str);
            for id in recent.chain(bar.iter().copied()) {
                if bar.contains(&id) && !ids.contains(&id) {
                    ids.push(id);
                }
            }
            ids
        }
    };
    ids.into_iter().map(str::to_owned).collect()
}

/// La surcouche ouverte : onglets dans l'ordre de Ctrl-Tab, la sélection, son focus, et le focus à
/// rendre à l'annulation.
pub(crate) struct TabSwitcher {
    tabs: Vec<String>,
    selected: usize,
    focus: FocusHandle,
    restore: Option<FocusHandle>,
    /// Zone dont les onglets sont listés.
    area: Entity<TabArea>,
    scroll: ScrollHandle,
    /// Focus sorti de la surcouche, ou fenêtre désactivée (⌘Tab, Ctrl tenu : son relâchement
    /// n'arrivera pas) : annulée. Jetés avec elle.
    _out: [Subscription; 2],
}

/// Ctrl-Tab (`forward`) ou Ctrl-Maj-Tab, depuis la coquille. Sans barre (flottant, arbre nu), la
/// touche remonte jusqu'au programme ; moins de deux onglets : rien.
pub(crate) fn recent_tab(
    shell: &mut Shell,
    forward: bool,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    let area = if shell.floating.read(cx).contains_focus(window, cx) {
        shell.floating_ws(cx)
    } else {
        // État vide : Ctrl-Tab n'y fait rien.
        let Some(area) = shell.workspace.clone() else {
            return;
        };
        area
    };
    if !area.read(cx).show_bar(cx) {
        cx.propagate();
        return;
    }
    let order = cx
        .try_global::<AppSettings>()
        .map_or(CtrlTabOrder::Mru, |s| {
            CtrlTabOrder::from_settings(&s.settings)
        });
    let tabs = {
        let area = area.read(cx);
        let space = area.doc.read(cx);
        let current = space.shown(&area.scope).map(|t| t.id.as_str());
        let keep = |t: &Tab| match &area.scope {
            Scope::Full => true,
            scope => space.scope_of(&t.id) == *scope,
        };
        space
            .doc
            .as_ref()
            .map(|d| switch_order(d, order, current, keep))
            .unwrap_or_default()
    };
    let n = tabs.len();
    if n < 2 {
        return;
    }
    let selected = if forward { 1 } else { n - 1 };
    // Ctrl non tenu : palette, menu ; l'onglet visé, tout de suite.
    if !window.modifiers().control {
        let tab = tabs[selected].clone();
        go(&area, tab, window, cx);
        return;
    }
    let focus = cx.focus_handle();
    let restore = window.focused(cx);
    let out = cx.on_focus_out(&focus, window, |shell, _, window, cx| {
        close(shell, false, window, cx)
    });
    let away = cx.observe_window_activation(window, |shell, window, cx| {
        if !window.is_window_active() {
            close(shell, false, window, cx);
        }
    });
    let scroll = ScrollHandle::new();
    scroll.scroll_to_item(selected);
    shell.switcher = Some(TabSwitcher {
        tabs,
        selected,
        focus: focus.clone(),
        restore,
        area,
        scroll,
        _out: [out, away],
    });
    window.focus(&focus, cx);
    cx.notify();
}

/// Sélection suivante ou précédente, en boucle.
fn step(shell: &mut Shell, forward: bool, cx: &mut Context<Shell>) {
    let Some(s) = &mut shell.switcher else {
        return;
    };
    let n = s.tabs.len();
    s.selected = (s.selected + if forward { 1 } else { n - 1 }) % n;
    s.scroll.scroll_to_item(s.selected);
    cx.notify();
}

/// Surcouche fermée. `commit` : la sélection activée, focus à son panneau actif ; sinon le focus
/// rendu, rien d'écrit.
pub(crate) fn close(shell: &mut Shell, commit: bool, window: &mut Window, cx: &mut Context<Shell>) {
    // Retirée d'abord : le focus qui la quitte ne l'annule pas une seconde fois.
    let Some(s) = shell.switcher.take() else {
        return;
    };
    cx.notify();
    if commit {
        let tab = s.tabs[s.selected].clone();
        go(&s.area, tab, window, cx);
        // Onglet sans panneau focalisable : la racine plutôt qu'un focus hors de l'arbre.
        if s.focus.is_focused(window) {
            window.focus(&shell.focus_handle, cx);
        }
    } else if s.focus.is_focused(window) {
        // Focus parti ailleurs (clic) : il y reste.
        window.focus(s.restore.as_ref().unwrap_or(&shell.focus_handle), cx);
    }
}

/// L'onglet validé : dans la portée de `area`, activé là ; sinon sa fenêtre au premier plan.
fn go(area: &Entity<TabArea>, tab: String, window: &mut Window, cx: &mut App) {
    let (mine, space) = {
        let area = area.read(cx);
        (
            area.doc.read(cx).scope_of(&tab) == area.scope,
            area.space(cx),
        )
    };
    if mine || !crate::windows::reveal(&space, Some(&tab), cx) {
        area.update(cx, |a, cx| a.activate(tab, window, cx));
    }
}

/// « 1 panneau », « 3 panneaux ».
fn panes_text(n: usize) -> String {
    if n == 1 {
        "1 panneau".into()
    } else {
        format!("{n} panneaux")
    }
}

/// La surcouche, par-dessus la zone principale et le flottant ; `None` fermée.
pub(crate) fn overlay(shell: &Shell, cx: &mut Context<Shell>) -> Option<impl IntoElement> {
    let s = shell.switcher.as_ref()?;
    // Titre, panneaux, non lu de chaque ligne (un onglet fermé entre-temps : vide).
    let (info, selected): (Vec<(String, usize, bool)>, String) = {
        let space = s.area.read(cx).doc.read(cx);
        let titles = space.tab_titles();
        let doc = space.doc.as_ref();
        let info: Vec<_> = s
            .tabs
            .iter()
            .map(|id| {
                let at = doc.and_then(|d| d.tabs.iter().position(|t| t.id == *id));
                let tab = at.and_then(|at| doc?.tabs.get(at));
                let title = at.and_then(|at| titles.get(at)).cloned();
                (
                    title.unwrap_or_default(),
                    tab.map_or(0, |t| t.tree.leaf_ids().len()),
                    tab.is_some_and(|t| t.unread),
                )
            })
            .collect();
        // Le libellé de la liste suit la sélection : le lecteur d'écran l'annonce à chaque Tab.
        let selected = info[s.selected].0.clone();
        (info, selected)
    };
    // Tailles à 100 %, peintes au zoom de l'interface.
    let [row_height, dot_size, width, max_height, padding, top] = [
        SWITCHER_ROW_HEIGHT,
        SWITCHER_DOT,
        SWITCHER_WIDTH,
        SWITCHER_MAX_HEIGHT,
        SWITCHER_PADDING,
        SWITCHER_TOP,
    ]
    .map(|v| nyris_ui::zoom::scaled(v, cx));
    let theme = cx.theme();
    let (active_bg, active_border, muted, dot) = (
        theme.list_active,
        theme.list_active_border,
        theme.muted_foreground,
        theme.primary,
    );
    let rows: Vec<_> = info
        .into_iter()
        .enumerate()
        .map(|(ix, (title, panes, unread))| {
            let selected = ix == s.selected;
            let mut label = title.clone();
            if unread {
                label.push_str(", non lu");
            }
            label.push_str(&format!(", {}", panes_text(panes)));
            h_flex()
                .id(ix)
                // Clic sur une ligne : comme Ctrl relâché sur elle.
                .on_click(cx.listener(move |shell, _, window, cx| {
                    if let Some(s) = &mut shell.switcher {
                        s.selected = ix;
                    }
                    close(shell, true, window, cx);
                }))
                .role(Role::ListBoxOption)
                .aria_label(label)
                .aria_selected(selected)
                .when(selected, |row| row.aria_active_descendant())
                .debug_selector(move || format!("tab-switcher-row-{ix}"))
                .flex_shrink_0()
                .h(row_height)
                .px_2()
                .gap_2()
                .rounded_md()
                .border_1()
                .border_color(gpui::transparent_black())
                .when(selected, |row| {
                    row.bg(active_bg).border_color(active_border)
                })
                .child(div().flex_1().min_w_0().truncate().child(title))
                .when(unread, |row| {
                    row.child(div().flex_shrink_0().size(dot_size).rounded_full().bg(dot))
                })
                .child(
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(muted)
                        .child(panes_text(panes)),
                )
        })
        .collect();
    let list = v_flex()
        .id("tab-switcher")
        .debug_selector(|| "tab-switcher".into())
        .key_context("TabSwitcher")
        .track_focus(&s.focus)
        .role(Role::ListBox)
        .aria_label(SharedString::from(format!("Onglets récents : {selected}")))
        .occlude()
        .w(width)
        .max_h(max_height)
        .overflow_y_scroll()
        .track_scroll(&s.scroll)
        .popover_style(cx)
        .p(padding)
        .on_action(cx.listener(|s, _: &SwitcherNext, _, cx| step(s, true, cx)))
        .on_action(cx.listener(|s, _: &SwitcherPrev, _, cx| step(s, false, cx)))
        .on_action(cx.listener(|s, _: &SwitcherConfirm, w, cx| close(s, true, w, cx)))
        .on_action(cx.listener(|s, _: &SwitcherCancel, w, cx| close(s, false, w, cx)))
        // Ctrl relâché : la sélection est prise.
        .on_modifiers_changed(cx.listener(|s, e: &ModifiersChangedEvent, w, cx| {
            if !e.modifiers.control {
                close(s, true, w, cx);
            }
        }))
        // Ctrl tenu, Échap et Entrée arrivent en Ctrl-Échap et Ctrl-Entrée, que `escape` et `enter`
        // ne lient pas (ces liaisons de la spec ne servent guère : Ctrl relâché, la surcouche est
        // déjà fermée).
        .on_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
            let commit = match e.keystroke.key.as_str() {
                "escape" => false,
                "enter" => true,
                _ => return,
            };
            cx.stop_propagation();
            close(s, commit, w, cx);
        }))
        .children(rows);
    Some(
        div()
            .absolute()
            .top(top)
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(list),
    )
}

#[cfg(test)]
mod tests {
    use nyris_runtime::tabs::parse_doc;

    use super::*;

    fn doc(bar: &[&str], active: &str, mru: &[&str]) -> Doc {
        let tabs: Vec<String> = bar
            .iter()
            .map(|id| format!(r#"{{"id":"{id}","tree":{{"terminal":"{id}","active":true}}}}"#))
            .collect();
        let json = format!(
            r#"{{"v":2,"tabs":[{}],"active":"{active}","mru":{}}}"#,
            tabs.join(","),
            serde_json::to_string(mru).unwrap()
        );
        parse_doc(&json).unwrap().unwrap()
    }

    #[test]
    fn switch_order_mru() {
        let d = doc(&["A", "B", "C", "D"], "C", &["A", "D", "C"]);
        assert_eq!(
            switch_order(&d, CtrlTabOrder::Mru, d.active.as_deref(), |_| true),
            ["C", "D", "A", "B"]
        );
    }

    #[test]
    fn switch_order_sequential() {
        let d = doc(&["B", "D", "A", "C"], "A", &["C", "B"]);
        assert_eq!(
            switch_order(&d, CtrlTabOrder::Sequential, d.active.as_deref(), |_| true),
            ["A", "C", "B", "D"]
        );
    }

    #[test]
    fn switch_order_handles_stale_mru() {
        let d = doc(&["A", "B", "C"], "B", &[]);
        assert_eq!(
            switch_order(&d, CtrlTabOrder::Mru, d.active.as_deref(), |_| true),
            ["B", "A", "C"]
        );
        let d = doc(&["A", "B", "C"], "C", &["X", "B"]);
        assert_eq!(
            switch_order(&d, CtrlTabOrder::Mru, d.active.as_deref(), |_| true),
            ["C", "B", "A"]
        );
        let d = doc(&["A"], "A", &["A"]);
        assert_eq!(
            switch_order(&d, CtrlTabOrder::Mru, d.active.as_deref(), |_| true),
            ["A"]
        );
        assert_eq!(
            switch_order(&d, CtrlTabOrder::Sequential, d.active.as_deref(), |_| true),
            ["A"]
        );
    }

    #[test]
    fn switch_order_puts_current_first() {
        let d = doc(&["A", "B", "C"], "A", &["A", "B", "C"]);
        assert_eq!(
            switch_order(&d, CtrlTabOrder::Mru, Some("B"), |_| true),
            ["B", "C", "A"]
        );
    }

    #[test]
    fn switch_order_in_tab_window_lists_its_tabs() {
        let d = doc(&["A", "B", "C", "D"], "A", &["A", "B", "C", "D"]);
        let keep = |t: &Tab| t.id == "B" || t.id == "D";
        assert_eq!(
            switch_order(&d, CtrlTabOrder::Mru, Some("B"), keep),
            ["B", "D"]
        );
    }

    #[test]
    fn order_from_settings() {
        let mut settings = Settings::default();
        assert_eq!(CtrlTabOrder::from_settings(&settings), CtrlTabOrder::Mru);
        let set = |s: &mut Settings, v: &str| {
            s.set_root_value("tabs", serde_json::from_str(v).unwrap());
            CtrlTabOrder::from_settings(s)
        };
        assert_eq!(
            set(&mut settings, r#"{"ctrl_tab_order":"sequential"}"#),
            CtrlTabOrder::Sequential
        );
        assert_eq!(
            set(&mut settings, r#"{"ctrl_tab_order":"mru"}"#),
            CtrlTabOrder::Mru
        );
        assert_eq!(
            set(&mut settings, r#"{"ctrl_tab_order":3}"#),
            CtrlTabOrder::Mru
        );
    }
}
