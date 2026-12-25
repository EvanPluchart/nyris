//! Worktrees externes (J3d) : worktrees que git liste sans que Nyris ni Orca les aient créés,
//! masqués par le projet (`external_visibility` `hide`). Une ligne « N worktrees masqués » en fin de
//! section du projet (regroupé par projet seulement), dépliable ; par worktree, « Afficher » (ajouté
//! aux `shown_external_paths` de l'emplacement) ou « Garder masqué » (clé `keptHidden` de
//! `ui.sidebar` : hors du compte, toujours dans « Afficher les worktrees masqués… »).

use gpui::{App, Context, Entity, Window};
use gpui_kit::component::notification::Notification;
use nyris_protocol::v1;

use super::menu::{self, request};
use super::model::{self, ProjectsModel};
use super::picker::{PickItem, open_picker};
use super::plan::{Row, label};
use super::project_conn;
use super::state::{SidebarDoc, SidebarState};
use super::text_order::compare_text;
use crate::menus::show_toast;
use crate::shell::Shell;

/// Clé de la ligne « N worktrees masqués » du projet, aussi rangée dans `expanded`.
pub(crate) fn key(project_id: &str) -> String {
    format!("external:{project_id}")
}

/// Worktree externe masqué et encore là (un disparu n'est ni compté ni proposé).
fn hidden_external(w: &v1::Workspace) -> bool {
    w.visibility() == v1::WorkspaceVisibility::HiddenExternal && w.gone_at.is_none()
}

/// Nom d'un worktree : sa branche, sinon son dossier (nom affiché d'abord).
pub(crate) fn name(w: &v1::Workspace) -> String {
    if w.branch.is_empty() {
        label(w)
    } else {
        w.branch.clone()
    }
}

/// Ligne « N worktrees masqués » du projet (rien sans worktree masqué hors `kept_hidden`), puis,
/// ouverte, un worktree par ligne, un niveau plus bas.
pub(crate) fn rows(
    snap: &v1::ProjectSnapshot,
    project_id: &str,
    state: &SidebarState,
    depth: usize,
) -> Vec<Row> {
    let mut list: Vec<&v1::Workspace> = snap
        .workspaces
        .iter()
        .filter(|w| w.project_id == project_id && hidden_external(w))
        .filter(|w| !state.kept_hidden.contains(&w.path))
        .collect();
    if list.is_empty() {
        return Vec::new();
    }
    list.sort_by(|a, b| compare_text(&name(a), &name(b)).then_with(|| a.id.cmp(&b.id)));
    let open = state.expanded.contains(&key(project_id));
    let line = Row::HiddenWorktrees {
        project_id: project_id.into(),
        count: list.len(),
        open,
        depth,
    };
    let spaces = list.iter().map(|w| Row::HiddenWorktree {
        id: w.id.clone(),
        depth: depth + 1,
    });
    std::iter::once(line)
        .chain(spaces.filter(|_| open))
        .collect()
}

/// `ProjectUpdate` qui montre le worktree `path` : les chemins montrés de l'emplacement local,
/// plus lui (sans doublon).
pub(crate) fn show(project: &v1::Project, path: &str) -> v1::ProjectUpdate {
    let checkout = project
        .checkouts
        .iter()
        .find(|c| c.host_id == "local")
        .or(project.checkouts.first());
    let mut items = checkout.map_or_else(Vec::new, |c| c.shown_external_paths.clone());
    if !items.iter().any(|p| p == path) {
        items.push(path.to_owned());
    }
    v1::ProjectUpdate {
        project_id: project.id.clone(),
        shown_external_paths: Some(v1::StringList { items }),
        ..Default::default()
    }
}

/// Ajoute `path` à `keptHidden` ; déjà là : rien.
pub(crate) fn keep_hidden(doc: &mut SidebarDoc, path: &str) {
    let mut kept = doc.resolve().kept_hidden;
    if kept.insert(path.to_owned()) {
        doc.set("keptHidden", Some(kept));
    }
}

/// Tous les worktrees externes masqués, gardés masqués compris : « <projet> › <branche ou
/// dossier> », chemin en détail ; `id` : l'espace.
pub(crate) fn all_hidden(snap: &v1::ProjectSnapshot) -> Vec<PickItem> {
    let mut items: Vec<PickItem> = snap
        .workspaces
        .iter()
        .filter(|w| hidden_external(w))
        .filter_map(|w| {
            let project = snap.projects.iter().find(|p| p.id == w.project_id)?;
            Some(PickItem {
                id: w.id.clone(),
                label: format!("{} › {}", project.name, name(w)),
                detail: w.path.clone(),
                checked: false,
                color: None,
            })
        })
        .collect();
    items.sort_by(|a, b| compare_text(&a.label, &b.label).then_with(|| a.id.cmp(&b.id)));
    items
}

/// L'espace masqué `id` et son projet, lus à l'instant.
fn space(model: &Entity<ProjectsModel>, id: &str, cx: &App) -> Option<(v1::Project, String)> {
    let snap = model.read(cx).snapshot()?;
    let ws = snap.workspaces.iter().find(|w| w.id == id)?;
    let project = snap.projects.iter().find(|p| p.id == ws.project_id)?;
    Some((project.clone(), ws.path.clone()))
}

/// « Afficher » le worktree masqué `id` (bouton, Entrée, menu ou sélecteur).
pub(crate) fn show_space(model: &Entity<ProjectsModel>, id: &str, cx: &mut App) {
    let Some((project, path)) = space(model, id, cx) else {
        return;
    };
    let Some(conn) = model.read(cx).conn() else {
        return crate::terminal::view::offline_hint(cx);
    };
    if !model::supported(&conn) {
        return model::unavailable(cx);
    }
    let update = show(&project, &path);
    request(cx, async move { conn.project_update(update).await }, |_| {});
}

/// « Garder masqué » le worktree `id` : son chemin dans `keptHidden`.
pub(crate) fn keep_space(model: &Entity<ProjectsModel>, id: &str, cx: &mut App) {
    let Some((_, path)) = space(model, id, cx) else {
        return;
    };
    model.update(cx, |m, cx| m.update_doc(cx, |d| keep_hidden(d, &path)));
}

/// « Afficher les worktrees masqués… » : sélecteur filtrable sur `all_hidden`, ouvert depuis la
/// liste de la barre (ouverte), qui reprend le focus ; le choix est montré.
pub(crate) fn show_hidden(shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(snap) = shell.projects.read(cx).snapshot() else {
        return;
    };
    let items = all_hidden(snap);
    if items.is_empty() {
        struct NoneHidden;
        let text = "Aucun worktree externe masqué";
        return show_toast(Notification::info(text).id::<NoneHidden>(), cx);
    }
    shell.sidebar_open = true;
    cx.notify();
    let list = shell.sidebar.read(cx).focus_handle().clone();
    window.focus(&list, cx);
    let model = shell.projects.clone();
    open_picker(window, cx, "Worktrees masqués", items, move |id, _, cx| {
        show_space(&model, id, cx)
    });
}

/// « Afficher ou masquer les worktrees externes du projet » : `external_visibility` du projet visé,
/// `show` ↔ `hide`.
pub(crate) fn toggle(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(p) = menu::project(shell, window, cx) else {
        return super::org::no_project(cx);
    };
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let to = if p.external_visibility == "show" {
        "hide"
    } else {
        "show"
    };
    let update = v1::ProjectUpdate {
        project_id: p.id,
        external_visibility: Some(to.into()),
        ..Default::default()
    };
    request(cx, async move { conn.project_update(update).await }, |_| {});
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar::plan::fixture;

    #[test]
    fn show_appends_path() {
        let mut p = v1::Project {
            id: "p".into(),
            checkouts: vec![v1::Checkout {
                host_id: "local".into(),
                shown_external_paths: vec!["/r/a".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        let update = show(&p, "/r/b");
        assert_eq!(update.project_id, "p");
        assert_eq!(update.shown_external_paths.unwrap().items, ["/r/a", "/r/b"]);
        assert_eq!(update.external_visibility, None);
        assert_eq!(
            show(&p, "/r/a").shown_external_paths.unwrap().items,
            ["/r/a"]
        );
        p.checkouts.clear();
        assert_eq!(
            show(&p, "/r/b").shown_external_paths.unwrap().items,
            ["/r/b"]
        );
    }

    #[test]
    fn keep_hidden_is_idempotent() {
        let mut doc = SidebarDoc::default();
        keep_hidden(&mut doc, "/r/x");
        let once = doc.clone();
        keep_hidden(&mut doc, "/r/x");
        assert_eq!(doc, once);
        assert_eq!(doc.raw["keptHidden"], serde_json::json!(["/r/x"]));
        keep_hidden(&mut doc, "/r/a");
        assert_eq!(doc.resolve().kept_hidden.len(), 2);
    }

    /// Le worktree gardé masqué reste au sélecteur ; ni les montrés ni les brouillons n'y sont.
    #[test]
    fn all_hidden_includes_kept() {
        let snap = fixture();
        let items = all_hidden(&snap);
        assert_eq!(items.len(), 1, "{items:?}");
        assert_eq!(items[0].id, "ext-hidden");
        assert_eq!(items[0].label, "orca › ext-hidden");
        assert_eq!(items[0].detail, "/r/ext-hidden");
        // `keptHidden` est un état de vue : `all_hidden` ne le lit pas.
        let mut state = SidebarDoc::default().resolve();
        state.kept_hidden = ["/r/ext-hidden".to_owned()].into();
        assert!(rows(&snap, "p-orca", &state, 2).is_empty());
        assert_eq!(all_hidden(&snap), items);
    }

    /// Un worktree disparu (`gone_at`) n'est ni compté ni proposé.
    #[test]
    fn gone_worktree_neither_counted_nor_offered() {
        let mut snap = fixture();
        let state = SidebarDoc::default().resolve();
        assert_eq!(rows(&snap, "p-orca", &state, 2).len(), 1);
        let ext = snap.workspaces.iter_mut().find(|w| w.id == "ext-hidden");
        ext.unwrap().gone_at = Some(1);
        assert!(rows(&snap, "p-orca", &state, 2).is_empty());
        assert!(all_hidden(&snap).is_empty());
    }
}
