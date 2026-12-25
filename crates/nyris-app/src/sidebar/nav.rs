//! Clavier de la barre (contexte `Sidebar`) : déplacer la sélection, la garder quand le plan change,
//! replier ou aller au parent (tâche 4).
//!
//! Règles reprises d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. ») :
//! `src/renderer/src/components/sidebar/worktree-list/navigation/use-keyboard.ts`.

use gpui::actions;

use super::plan::{Plan, Row};

actions!(
    sidebar,
    [
        SelectPrev,
        SelectNext,
        SelectFirst,
        SelectLast,
        SelectPageUp,
        SelectPageDown,
        Confirm,
        CollapseOrParent,
        ExpandOrChild,
        ToggleCollapse,
        OpenMenu,
        DeleteSelected,
        MoveUp,
        MoveDown,
    ]
);

/// Lignes sautées par PgPréc / PgSuiv.
pub const PAGE: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Prev,
    Next,
    First,
    Last,
    PageUp,
    PageDown,
}

/// Ligne choisie après `m` depuis `current` ; sans sélection (ou ligne disparue) : la première, la
/// dernière pour Fin. Bornée aux extrémités.
pub fn step(plan: &Plan, current: Option<&str>, m: Move) -> Option<String> {
    let last = plan.rows.len().checked_sub(1)?;
    let at = current.and_then(|key| index(plan, key));
    let to = match (at, m) {
        (_, Move::First) => 0,
        (_, Move::Last) => last,
        (None, _) => 0,
        (Some(i), Move::Prev) => i.saturating_sub(1),
        (Some(i), Move::Next) => (i + 1).min(last),
        (Some(i), Move::PageUp) => i.saturating_sub(PAGE),
        (Some(i), Move::PageDown) => (i + PAGE).min(last),
    };
    Some(plan.rows[to].key())
}

/// Sélection `key` après un nouveau plan : elle-même si elle reste ; sinon la première ligne qui la
/// suivait dans `old` et reste dans `new` ; sinon la dernière de `new`.
pub fn reselect(old: &Plan, new: &Plan, key: &str) -> Option<String> {
    if index(new, key).is_some() {
        return Some(key.to_owned());
    }
    let after = index(old, key).map_or(&[][..], |i| &old.rows[i + 1..]);
    after
        .iter()
        .map(Row::key)
        .find(|k| index(new, k).is_some())
        .or_else(|| new.rows.last().map(Row::key))
}

/// Ce que ← ou → fait de la ligne sélectionnée.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Side {
    Collapse(String),
    Expand(String),
    Select(String),
    Nothing,
}

/// ← : un en-tête ou une carte (`card` : `lineage::folded`) déplié se replie ; toute autre ligne
/// sélectionne son parent. `Collapse` et `Expand` portent la clé de la ligne.
pub fn left(plan: &Plan, key: &str, card: Option<bool>) -> Side {
    let Some(i) = index(plan, key) else {
        return Side::Nothing;
    };
    match folded(&plan.rows[i]).or(card) {
        Some(false) => Side::Collapse(key.to_owned()),
        _ => plan
            .parent(i)
            .map_or(Side::Nothing, |p| Side::Select(plan.rows[p].key())),
    }
}

/// → : un en-tête ou une carte replié se déplie ; déplié, son premier enfant est sélectionné.
pub fn right(plan: &Plan, key: &str, card: Option<bool>) -> Side {
    let Some(i) = index(plan, key) else {
        return Side::Nothing;
    };
    match folded(&plan.rows[i]).or(card) {
        Some(true) => Side::Expand(key.to_owned()),
        Some(false) if plan.parent(i + 1) == Some(i) => Side::Select(plan.rows[i + 1].key()),
        _ => Side::Nothing,
    }
}

/// En-tête repliable, ou ligne « N worktrees masqués » : `Some(replié)` ; autre ligne : `None`.
pub fn folded(row: &Row) -> Option<bool> {
    match row {
        Row::Header { collapsed, .. } | Row::HiddenProjects { collapsed, .. } => Some(*collapsed),
        Row::HiddenWorktrees { open, .. } => Some(!open),
        _ => None,
    }
}

pub fn index(plan: &Plan, key: &str) -> Option<usize> {
    plan.rows.iter().position(|r| r.key() == key)
}

#[cfg(test)]
mod tests {
    use nyris_protocol::v1;

    use super::*;
    use crate::sidebar::plan::{PlanInput, fixture, plan};
    use crate::sidebar::state::{SidebarDoc, SidebarState, SortBy};

    /// Plan du golden de référence (`group-by-project`), avec `snap` et `state` retouchés.
    fn plan_of(snap: &v1::ProjectSnapshot, state: &SidebarState) -> Plan {
        plan(&PlanInput {
            snapshot: snap,
            state,
            active: "w2",
            main_terminals: 1,
        })
    }

    fn reference() -> Plan {
        let p = plan_of(&fixture(), &SidebarDoc::default().resolve());
        assert_eq!(p.dump(), crate::sidebar::plan::golden("group-by-project"));
        p
    }

    #[test]
    fn step_moves_and_clamps() {
        let p = reference();
        let s = |cur: Option<&str>, m| step(&p, cur, m);
        assert_eq!(s(None, Move::Next).as_deref(), Some("out"));
        assert_eq!(s(Some("out"), Move::Prev).as_deref(), Some("out"));
        assert_eq!(s(Some("out"), Move::Next).as_deref(), Some("pinned"));
        assert_eq!(s(Some("out"), Move::Last).as_deref(), Some("hidden:p-old"));
        assert_eq!(
            s(Some("hidden:p-old"), Move::Next).as_deref(),
            Some("hidden:p-old")
        );
        assert_eq!(s(Some("out"), Move::PageDown), Some(p.rows[10].key()));
        assert_eq!(s(Some("out"), Move::PageDown).as_deref(), Some("ws:api-y"));
        assert_eq!(s(Some("ws:api-y"), Move::PageUp).as_deref(), Some("out"));
        assert_eq!(s(Some("hidden"), Move::First).as_deref(), Some("out"));
        assert_eq!(s(None, Move::Last).as_deref(), Some("hidden:p-old"));
        assert_eq!(s(Some("ws:disparu"), Move::Next).as_deref(), Some("out"));
        let mut empty = p.clone();
        empty.rows.clear();
        assert_eq!(step(&empty, None, Move::Next), None);
    }

    #[test]
    fn left_right_tree() {
        let p = reference();
        assert_eq!(
            left(&p, "ws:lab", None),
            Side::Select("project:p-lab".into())
        );
        assert_eq!(
            left(&p, "project:p-lab", None),
            Side::Collapse("project:p-lab".into())
        );
        assert_eq!(left(&p, "out", None), Side::Nothing);
        assert_eq!(
            left(&p, "hidden:p-old", None),
            Side::Select("hidden".into())
        );
        assert_eq!(
            right(&p, "group:g-work", None),
            Side::Select("group:g-nested".into())
        );
        assert_eq!(
            right(&p, "project:p-empty", None),
            Side::Nothing,
            "sans enfant"
        );
        assert_eq!(right(&p, "ws:lab", None), Side::Nothing);
        let mut state = SidebarDoc::default().resolve();
        state.collapsed = ["project:p-api".to_owned()].into();
        let folded = plan_of(&fixture(), &state);
        assert_eq!(
            right(&folded, "project:p-api", None),
            Side::Expand("project:p-api".into())
        );
        assert_eq!(
            left(&folded, "project:p-api", None),
            Side::Nothing,
            "replié, à la racine"
        );
    }

    #[test]
    fn selection_survives_replan() {
        let old = reference();
        let mut snap = fixture();
        snap.workspaces.retain(|w| w.id != "w10");
        let state = SidebarDoc::default().resolve();
        let without = plan_of(&snap, &state);
        assert_eq!(
            reselect(&old, &without, "ws:w10").as_deref(),
            Some("ws:gone")
        );
        let mut by_name = state.clone();
        by_name.sort_by = SortBy::Name;
        let reordered = plan_of(&fixture(), &by_name);
        assert_ne!(reordered.rows, old.rows, "ordre changé");
        assert_eq!(
            reselect(&old, &reordered, "ws:w10").as_deref(),
            Some("ws:w10")
        );
        // Rien ne la suivait qui reste : la dernière.
        let mut state = state;
        state.collapsed = ["hidden".to_owned()].into();
        let folded = plan_of(&fixture(), &state);
        assert_eq!(
            reselect(&old, &folded, "hidden:p-old").as_deref(),
            Some("hidden")
        );
    }
}
