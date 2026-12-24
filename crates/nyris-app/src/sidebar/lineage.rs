//! Lignée des espaces (J3d) : un enfant se pose sous son parent, dans la même section
//! seulement ; puce « N enfants » qui replie ; « Définir le parent… ».
//!
//! Règles reprises d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. ») :
//! `src/shared/worktree/lineage/resolved-worktree-lineage.ts` (lien valide : instances égales ;
//! un espace pris dans une boucle reste racine), retrait de 18 px par niveau de
//! `src/renderer/src/components/sidebar/worktree-list/rows/indentation.ts` (`SIDEBAR_TREE_INDENT`).

use std::collections::{BTreeSet, HashMap, HashSet};

use nyris_protocol::v1;

use super::picker::PickItem;
use super::plan::{Plan, Row, label};
use super::text_order::compare_text;

/// Retrait d'un niveau de lignée, en px.
pub(crate) const INDENT: f32 = 18.;

/// Parent désigné, si le lien tient : même projet (non vide), instances non vides et égales.
fn edge<'a>(ws: &v1::Workspace, snap: &'a v1::ProjectSnapshot) -> Option<&'a v1::Workspace> {
    if ws.parent_id.is_empty() || ws.parent_instance_id.is_empty() || ws.project_id.is_empty() {
        return None;
    }
    snap.workspaces.iter().find(|p| {
        p.id == ws.parent_id
            && p.id != ws.id
            && p.project_id == ws.project_id
            && p.instance_id == ws.parent_instance_id
    })
}

/// Parent valide de `ws` : le lien tient et `ws` n'est pas dans une boucle (remontée bornée au
/// nombre d'espaces). Pris dans une boucle, il reste racine ; un espace qui y mène, non (Orca).
pub(crate) fn valid_parent<'a>(
    ws: &v1::Workspace,
    snap: &'a v1::ProjectSnapshot,
) -> Option<&'a v1::Workspace> {
    let parent = edge(ws, snap)?;
    let mut seen = HashSet::from([parent.id.as_str()]);
    let mut cur = parent;
    for _ in 0..snap.workspaces.len() {
        let Some(up) = edge(cur, snap) else {
            return Some(parent);
        };
        if up.id == ws.id {
            return None;
        }
        if !seen.insert(&up.id) {
            // Boucle plus haut, sans `ws`.
            return Some(parent);
        }
        cur = up;
    }
    Some(parent)
}

/// Espaces dont `ws` est le parent valide.
pub(crate) fn children(ws: &v1::Workspace, snap: &v1::ProjectSnapshot) -> usize {
    snap.workspaces
        .iter()
        .filter(|c| c.parent_id == ws.id)
        .filter(|c| valid_parent(c, snap).is_some_and(|p| p.id == ws.id))
        .count()
}

/// Clé de repli des enfants de l'espace `id` (`collapsed` de `ui.sidebar`).
pub(crate) fn fold_key(id: &str) -> String {
    format!("children:{id}")
}

/// Liste triée d'une section → (espace, niveau) : un enfant suit son parent (ordre du tri gardé
/// entre frères), un niveau plus bas ; un enfant dont le parent n'est pas dans la section reste
/// racine ; descendants omis sous un parent replié.
pub(crate) fn nest<'a>(
    sorted: Vec<&'a v1::Workspace>,
    snap: &v1::ProjectSnapshot,
    collapsed: &BTreeSet<String>,
) -> Vec<(&'a v1::Workspace, usize)> {
    let here: HashSet<&str> = sorted.iter().map(|w| w.id.as_str()).collect();
    let mut kids: HashMap<&str, Vec<&'a v1::Workspace>> = HashMap::new();
    let mut roots = Vec::new();
    for &w in &sorted {
        match valid_parent(w, snap).filter(|p| here.contains(p.id.as_str())) {
            Some(p) => kids.entry(p.id.as_str()).or_default().push(w),
            None => roots.push(w),
        }
    }
    let mut out = Vec::with_capacity(sorted.len());
    // Pile à l'envers : le premier frère sort d'abord. Forêt (boucles écartées), donc finie.
    let mut stack: Vec<(&'a v1::Workspace, usize)> =
        roots.into_iter().rev().map(|w| (w, 0)).collect();
    while let Some((w, level)) = stack.pop() {
        out.push((w, level));
        if collapsed.contains(&fold_key(&w.id)) {
            continue;
        }
        if let Some(list) = kids.get(w.id.as_str()) {
            stack.extend(list.iter().rev().map(|&c| (c, level + 1)));
        }
    }
    out
}

/// Ancêtres `Row::Workspace` de la ligne `index` (niveau de lignée).
pub(crate) fn level(plan: &Plan, index: usize) -> usize {
    let mut n = 0;
    let mut i = index;
    while let Some(p) = plan.parent(i) {
        if !matches!(plan.rows[p], Row::Workspace { .. }) {
            break;
        }
        n += 1;
        i = p;
    }
    n
}

/// Carte repliable de la ligne `index` : `Some(true)` repliée (et avec enfants), `Some(false)`
/// enfants posés dessous ; sinon `None`.
pub(crate) fn folded(
    plan: &Plan,
    index: usize,
    snap: &v1::ProjectSnapshot,
    collapsed: &BTreeSet<String>,
) -> Option<bool> {
    let Some(Row::Workspace { id, .. }) = plan.rows.get(index) else {
        return None;
    };
    let ws = snap.workspaces.iter().find(|w| w.id == *id)?;
    if collapsed.contains(&fold_key(id)) && children(ws, snap) > 0 {
        Some(true)
    } else if plan.parent(index + 1) == Some(index) {
        Some(false)
    } else {
        None
    }
}

/// `c` est `ws` ou sous lui par `parent_id` (chaîne brute, celle que le démon remonte).
fn under(c: &v1::Workspace, ws: &v1::Workspace, snap: &v1::ProjectSnapshot) -> bool {
    let mut cur = c;
    for _ in 0..=snap.workspaces.len() {
        if cur.id == ws.id {
            return true;
        }
        match snap.workspaces.iter().find(|w| w.id == cur.parent_id) {
            Some(up) => cur = up,
            None => return false,
        }
    }
    true
}

/// Parents possibles de `ws` : espaces du même projet, ni lui, ni ses descendants, ni disparus, ni
/// worktrees externes masqués (absents de la section, le lien ne se verrait pas) ; le parent
/// actuel coché.
pub(crate) fn candidates(ws: &v1::Workspace, snap: &v1::ProjectSnapshot) -> Vec<PickItem> {
    if ws.project_id.is_empty() {
        return Vec::new();
    }
    let current = valid_parent(ws, snap).map(|p| p.id.as_str());
    let mut items: Vec<PickItem> = snap
        .workspaces
        .iter()
        .filter(|c| c.project_id == ws.project_id && c.gone_at.is_none() && !under(c, ws, snap))
        .filter(|c| c.visibility() != v1::WorkspaceVisibility::HiddenExternal)
        .map(|c| PickItem {
            id: c.id.clone(),
            label: label(c),
            detail: c.branch.clone(),
            checked: current == Some(c.id.as_str()),
            color: None,
        })
        .collect();
    items.sort_by(|a, b| compare_text(&a.label, &b.label).then_with(|| a.id.cmp(&b.id)));
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar::plan::{fixture, link};

    /// Fixture liée (`plan::link`).
    fn linked(links: &[(&str, &str)]) -> v1::ProjectSnapshot {
        let mut snap = fixture();
        link(&mut snap, links);
        snap
    }

    fn ws<'a>(snap: &'a v1::ProjectSnapshot, id: &str) -> &'a v1::Workspace {
        snap.workspaces.iter().find(|w| w.id == id).unwrap()
    }

    fn parent_of(snap: &v1::ProjectSnapshot, id: &str) -> Option<String> {
        valid_parent(ws(snap, id), snap).map(|p| p.id.clone())
    }

    /// Deux `instance_id` vides : pas de lien (le « N ↳ » de J3b l'acceptait).
    #[test]
    fn valid_needs_matching_nonempty_instances() {
        let mut snap = fixture();
        let w10 = snap.workspaces.iter_mut().find(|w| w.id == "w10").unwrap();
        w10.parent_id = "w2".into();
        assert_eq!(parent_of(&snap, "w10"), None, "deux instances vides");
        let snap = linked(&[("w10", "w2")]);
        assert_eq!(parent_of(&snap, "w10").as_deref(), Some("w2"));
        assert_eq!(children(ws(&snap, "w2"), &snap), 1);
        let mut other = snap.clone();
        let w2 = other.workspaces.iter_mut().find(|w| w.id == "w2").unwrap();
        w2.instance_id = "i-recréé".into();
        assert_eq!(parent_of(&other, "w10"), None, "instance du parent changée");
        assert_eq!(children(ws(&other, "w2"), &other), 0);
    }

    #[test]
    fn other_project_parent_is_invalid() {
        let snap = linked(&[("api-y", "w2"), ("review", "notes")]);
        assert_eq!(parent_of(&snap, "api-y"), None);
        assert_eq!(parent_of(&snap, "review"), None, "dossiers : sans projet");
    }

    /// Review Focus 1 : `w10 ↔ Zeta` et lien périmé : racines, `nest` finit, niveaux 0.
    #[test]
    fn lineage_cycle_and_stale_show_roots() {
        let mut snap = linked(&[("w10", "Zeta"), ("Zeta", "w10"), ("gone", "w2")]);
        assert_eq!(parent_of(&snap, "w10"), None);
        assert_eq!(parent_of(&snap, "Zeta"), None);
        snap.workspaces
            .iter_mut()
            .find(|w| w.id == "gone")
            .unwrap()
            .parent_instance_id = "i-ancien".into();
        assert_eq!(parent_of(&snap, "gone"), None, "instance ancienne");
        let list: Vec<&v1::Workspace> = ["w2", "w10", "gone", "Zeta"]
            .iter()
            .map(|id| ws(&snap, id))
            .collect();
        let nested = nest(list, &snap, &BTreeSet::new());
        let got: Vec<(&str, usize)> = nested.iter().map(|(w, l)| (w.id.as_str(), *l)).collect();
        assert_eq!(got, [("w2", 0), ("w10", 0), ("gone", 0), ("Zeta", 0)]);
        // Un espace qui mène à la boucle garde son lien.
        let snap = linked(&[("w10", "Zeta"), ("Zeta", "w10"), ("w2", "w10")]);
        assert_eq!(parent_of(&snap, "w2").as_deref(), Some("w10"));
    }

    /// Ni lui, ni ses descendants (chaîne brute), ni disparus, ni d'un autre projet, ni worktree
    /// externe masqué ; parent coché.
    #[test]
    fn candidates_skip_self_descendants_and_gone() {
        let snap = linked(&[("w10", "w2"), ("Zeta", "w10")]);
        let ids = |id: &str| -> Vec<(String, bool)> {
            candidates(ws(&snap, id), &snap)
                .into_iter()
                .map(|i| (i.id, i.checked))
                .collect()
        };
        let s = |id: &str, c| (id.to_owned(), c);
        assert_eq!(
            ids("w2"),
            [
                s("feat-a", false),
                s("feat-b", false),
                s("orca", false),
                s("scratch", false)
            ]
        );
        assert_eq!(
            ids("Zeta"),
            [
                s("feat-a", false),
                s("feat-b", false),
                s("orca", false),
                s("scratch", false),
                s("w2", false),
                s("w10", true)
            ]
        );
        assert!(candidates(ws(&snap, "notes"), &snap).is_empty());
    }
}
