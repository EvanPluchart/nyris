//! Organisation de la barre (J3d) : groupes créés, renommés, imbriqués, supprimés ; projets rangés
//! dans un groupe ou sortis. Entrées des menus de la barre et commandes « Projets » qui les font.

use std::sync::Arc;

use gpui::{
    Action, App, AppContext as _, Context, Div, Entity, IntoElement, Render, Subscription, Window,
    div, prelude::*,
};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::v_flex;
use nyris_protocol::v1;
use nyris_runtime::client::Connection;

use super::details;
use super::external;
use super::filters;
use super::folder;
use super::form::{self, Form, FormView};
use super::icon;
use super::lineage;
use super::menu::{self, confirm, request, terminals_closed};
use super::picker::{PickItem, open_picker};
use super::project_conn;
use super::sleep;
use super::statuses;
use super::text_order::compare_text;
use crate::commands as cmd;
use crate::menus::show_toast;
use crate::shell::Shell;

/// Entrée d'organisation d'un menu de la barre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    NewGroup,
    RenameGroup,
    RemoveGroup,
    MoveToGroup,
    NewGroupFromProject,
    RemoveFromGroup,
    RescanFolder,
    Status,
    Details,
    SetParent,
    RemoveParent,
    /// `shown` : le projet montre ses worktrees externes.
    ToggleExternal {
        shown: bool,
    },
    Sleep,
    Icon,
}

impl Item {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Item::NewGroup => "Nouveau groupe…",
            Item::RenameGroup => "Renommer le groupe…",
            Item::RemoveGroup => "Supprimer le groupe…",
            Item::MoveToGroup => "Déplacer vers le groupe…",
            Item::NewGroupFromProject => "Nouveau groupe depuis le projet…",
            Item::RemoveFromGroup => "Sortir du groupe",
            Item::RescanFolder => "Réanalyser le dossier",
            Item::Status => "Statut…",
            Item::Details => "Détails…",
            Item::SetParent => "Définir le parent…",
            Item::RemoveParent => "Retirer du parent",
            Item::ToggleExternal { shown: true } => "Masquer les worktrees externes",
            Item::ToggleExternal { shown: false } => "Afficher les worktrees externes",
            Item::Sleep => "Mettre en veille…",
            Item::Icon => "Icône et couleur…",
        }
    }

    /// La commande « Projets » qui fait la même chose, envoyée depuis la liste focalisée.
    pub(crate) fn command(self) -> Box<dyn Action> {
        match self {
            Item::NewGroup => Box::new(cmd::NewGroup),
            Item::RenameGroup => Box::new(cmd::RenameGroup),
            Item::RemoveGroup => Box::new(cmd::RemoveGroup),
            Item::MoveToGroup => Box::new(cmd::MoveToGroup),
            Item::NewGroupFromProject => Box::new(cmd::NewGroupFromProject),
            Item::RemoveFromGroup => Box::new(cmd::RemoveFromGroup),
            Item::RescanFolder => Box::new(cmd::RescanFolder),
            Item::Status => Box::new(cmd::SetWorkspaceStatus),
            Item::Details => Box::new(cmd::EditWorkspaceDetails),
            Item::SetParent => Box::new(cmd::SetWorkspaceParent),
            Item::RemoveParent => Box::new(cmd::RemoveWorkspaceParent),
            Item::ToggleExternal { .. } => Box::new(cmd::ToggleExternalWorktrees),
            Item::Sleep => Box::new(cmd::SleepWorkspace),
            Item::Icon => Box::new(cmd::ChangeProjectIcon),
        }
    }
}

/// Menu d'un en-tête de groupe : « Nouveau groupe… » y crée un sous-groupe ; « Réanalyser le
/// dossier » pour un groupe adossé à un dossier, parcours ou import d'Orca (C10).
pub(crate) fn group_items(group: &v1::ProjectGroup, _snap: &v1::ProjectSnapshot) -> Vec<Item> {
    use Item::*;
    let rescan = (!group.path.is_empty()).then_some(RescanFolder);
    [NewGroup, RenameGroup, MoveToGroup]
        .into_iter()
        .chain(rescan)
        .chain([RemoveGroup])
        .collect()
}

/// Entrées ajoutées au menu d'un en-tête de projet ; « Sortir du groupe » s'il est rangé ;
/// montrer ou masquer ses worktrees externes, sauf pour un dossier (sans worktree) ; son icône et
/// sa couleur.
pub(crate) fn project_items(project: &v1::Project, _snap: &v1::ProjectSnapshot) -> Vec<Item> {
    use Item::*;
    let grouped = !project.group_id.is_empty();
    let external = (project.kind != "folder").then_some(ToggleExternal {
        shown: project.external_visibility == "show",
    });
    [
        Some(MoveToGroup),
        Some(NewGroupFromProject),
        grouped.then_some(RemoveFromGroup),
        external,
        Some(Icon),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Entrées ajoutées au menu d'un espace ; « Retirer du parent » s'il en a un ; « Mettre en
/// veille… » si `can_sleep` l'accepte, `shown` étant les espaces affichés par une fenêtre quelconque.
pub(crate) fn workspace_items(
    ws: &v1::Workspace,
    _snap: &v1::ProjectSnapshot,
    shown: &std::collections::HashSet<String>,
) -> Vec<Item> {
    let parented = !ws.parent_id.is_empty();
    [
        Some(Item::Status),
        Some(Item::Details),
        Some(Item::SetParent),
        parented.then_some(Item::RemoveParent),
        sleep::can_sleep(ws, shown).ok().map(|_| Item::Sleep),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Noms des groupes de la racine à `group_id`, joints par « › » (« Work › Nested »).
pub(crate) fn group_path(snap: &v1::ProjectSnapshot, group_id: &str) -> String {
    let mut names = Vec::new();
    let mut cur = group_id;
    // Borné : une boucle venue du démon ne bloque pas.
    for _ in 0..snap.groups.len() {
        let Some(g) = snap.groups.iter().find(|g| g.id == cur) else {
            break;
        };
        names.push(g.name.as_str());
        cur = &g.parent_group_id;
    }
    names.reverse();
    names.join(" › ")
}

/// Ce qu'on déplace.
#[derive(Clone, Debug)]
pub(crate) enum Moving {
    Project(String),
    Group(String),
}

/// Destinations de « Déplacer vers le groupe… » : « Racine » (`""`) d'abord, puis les groupes
/// par chemin. Un groupe ne va ni sous lui-même ni sous un descendant ; un projet, pas où il est.
pub(crate) fn move_targets(snap: &v1::ProjectSnapshot, moving: Moving) -> Vec<PickItem> {
    // `id` est `group` ou sous lui.
    let under = |id: &str, group: &str| {
        let mut cur = id;
        for _ in 0..=snap.groups.len() {
            if cur == group {
                return true;
            }
            match snap.groups.iter().find(|g| g.id == cur) {
                Some(g) if !g.parent_group_id.is_empty() => cur = &g.parent_group_id,
                _ => return false,
            }
        }
        false
    };
    let (skip, current) = match &moving {
        Moving::Project(id) => {
            let at = snap.projects.iter().find(|p| p.id == *id);
            (at.map(|p| p.group_id.clone()), None)
        }
        Moving::Group(id) => {
            let at = snap.groups.iter().find(|g| g.id == *id);
            (None, at.map(|g| g.parent_group_id.clone()))
        }
    };
    let mut groups: Vec<PickItem> = snap
        .groups
        .iter()
        .filter(|g| !matches!(&moving, Moving::Group(id) if under(&g.id, id)))
        .map(|g| PickItem {
            id: g.id.clone(),
            label: group_path(snap, &g.id),
            detail: String::new(),
            checked: false,
            color: None,
        })
        .collect();
    groups.sort_by(|a, b| compare_text(&a.label, &b.label).then_with(|| a.id.cmp(&b.id)));
    let root = PickItem {
        id: String::new(),
        label: "Racine".into(),
        detail: String::new(),
        checked: false,
        color: None,
    };
    std::iter::once(root)
        .chain(groups)
        .filter(|i| skip.as_ref() != Some(&i.id))
        .map(|i| PickItem {
            checked: current.as_ref() == Some(&i.id),
            ..i
        })
        .collect()
}

/// Groupe de la ligne sélectionnée, focus dans la barre ; sinon rien.
fn group_target(shell: &Shell, window: &Window, cx: &App) -> Option<String> {
    let sidebar = shell.sidebar.read(cx);
    if !sidebar.focus_handle().contains_focused(window, cx) {
        return None;
    }
    let id = sidebar.selected.as_deref()?.strip_prefix("group:")?;
    let snap = shell.projects.read(cx).snapshot()?;
    snap.groups
        .iter()
        .any(|g| g.id == id)
        .then(|| id.to_owned())
}

fn group(shell: &Shell, id: &str, cx: &App) -> Option<v1::ProjectGroup> {
    let snap = shell.projects.read(cx).snapshot()?;
    snap.groups.iter().find(|g| g.id == id).cloned()
}

fn no_group(cx: &mut App) {
    struct NoGroup;
    show_toast(
        Notification::warning("Sélectionnez un groupe dans la barre").id::<NoGroup>(),
        cx,
    );
}

pub(crate) fn no_project(cx: &mut App) {
    struct NoProject;
    show_toast(
        Notification::warning("Aucun projet visé").id::<NoProject>(),
        cx,
    );
}

/// Gestionnaires racine de J3d, posés par la coquille.
pub(crate) fn actions(el: Div, cx: &mut Context<Shell>) -> Div {
    el.on_action(cx.listener(|s, _: &cmd::NewGroup, w, cx| new_group(s, w, cx)))
        .on_action(cx.listener(|s, _: &cmd::RenameGroup, w, cx| rename_group(s, w, cx)))
        .on_action(cx.listener(|s, _: &cmd::RemoveGroup, w, cx| remove_group(s, w, cx)))
        .on_action(cx.listener(|s, _: &cmd::MoveToGroup, w, cx| move_to_group(s, w, cx)))
        .on_action(cx.listener(|s, _: &cmd::NewGroupFromProject, w, cx| from_project(s, w, cx)))
        .on_action(cx.listener(|s, _: &cmd::RemoveFromGroup, w, cx| leave_group(s, w, cx)))
        .on_action(cx.listener(|s, _: &cmd::AddFolder, w, cx| folder::add_folder(s, w, cx)))
        .on_action(cx.listener(|s, _: &cmd::RescanFolder, w, cx| rescan_folder(s, w, cx)))
        .on_action(cx.listener(|s, _: &cmd::SetWorkspaceStatus, w, cx| set_status(s, w, cx)))
        .on_action(cx.listener(|s, _: &cmd::EditWorkspaceDetails, w, cx| edit_details(s, w, cx)))
        .on_action(cx.listener(|s, _: &cmd::SetWorkspaceParent, w, cx| set_parent(s, w, cx)))
        .on_action(cx.listener(|s, _: &cmd::RemoveWorkspaceParent, w, cx| remove_parent(s, w, cx)))
        .on_action(
            cx.listener(|s, _: &cmd::ShowHiddenWorktrees, w, cx| external::show_hidden(s, w, cx)),
        )
        .on_action(
            cx.listener(|s, _: &cmd::ToggleExternalWorktrees, w, cx| external::toggle(s, w, cx)),
        )
        .on_action(cx.listener(|s, _: &cmd::SleepWorkspace, w, cx| sleep::sleep(s, w, cx)))
        .on_action(cx.listener(|s, _: &cmd::ChangeProjectIcon, w, cx| change_icon(s, w, cx)))
        .on_action(cx.listener(|s, _: &cmd::EditFilters, w, cx| edit_filters(s, w, cx)))
        .on_action(cx.listener(|s, _: &cmd::ClearFilters, _, cx| filters::clear(&s.projects, cx)))
}

/// « Filtrer la barre… » : la barre ouverte, le popover de filtres ouvert, focus dedans.
fn edit_filters(shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>) {
    shell.sidebar_open = true;
    cx.notify();
    shell.sidebar.update(cx, |v, cx| v.open_filters(window, cx));
}

/// « Changer l'icône du projet… » : le dialogue du projet visé, dont l'icône est cherchée dans
/// son espace racine (sinon son premier emplacement).
fn change_icon(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(project) = menu::project(shell, window, cx) else {
        return no_project(cx);
    };
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let root = shell.projects.read(cx).snapshot().and_then(|snap| {
        let root = super::root_workspace(snap, &project.id).map(|w| w.path.clone());
        root.or_else(|| project.checkouts.first().map(|c| c.path.clone()))
    });
    icon::open(conn, &project, root.map(Into::into), window, cx);
}

pub(crate) fn no_space(cx: &mut App) {
    struct NoSpace;
    show_toast(
        Notification::warning("Aucun espace visé").id::<NoSpace>(),
        cx,
    );
}

/// « Détails de l'espace… » : le dialogue de l'espace visé.
fn edit_details(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(ws) = menu::space(shell, window, cx) else {
        return no_space(cx);
    };
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    details::open(conn, &ws, window, cx);
}

/// « Changer le statut de l'espace… » : l'espace visé ; le sélecteur s'ouvre depuis la liste de
/// la barre (ouverte), qui reprend le focus à sa fermeture.
fn set_status(shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(ws) = menu::space(shell, window, cx) else {
        return no_space(cx);
    };
    if project_conn(shell, cx).is_none() {
        return;
    }
    shell.sidebar_open = true;
    cx.notify();
    let list = shell.sidebar.read(cx).focus_handle().clone();
    window.focus(&list, cx);
    let model = shell.projects.clone();
    statuses::open(&model, &ws, window, cx);
}

/// « Définir le parent de l'espace… » : sélecteur des parents possibles de l'espace visé
/// (`lineage::candidates`), ouvert depuis la liste de la barre (ouverte), qui reprend le focus.
fn set_parent(shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(ws) = menu::space(shell, window, cx) else {
        return no_space(cx);
    };
    let Some(snap) = shell.projects.read(cx).snapshot() else {
        return;
    };
    let items = lineage::candidates(&ws, snap);
    if items.iter().all(|i| i.checked) {
        struct NoParent;
        let text = no_parent_text(&ws);
        return show_toast(Notification::warning(text).id::<NoParent>(), cx);
    }
    if project_conn(shell, cx).is_none() {
        return;
    }
    let current = items.iter().find(|i| i.checked).map(|i| i.id.clone());
    shell.sidebar_open = true;
    cx.notify();
    let list = shell.sidebar.read(cx).focus_handle().clone();
    window.focus(&list, cx);
    let shell = cx.entity();
    open_picker(window, cx, "Parent de l'espace", items, move |to, _, cx| {
        if let Some(update) = parent_pick(&ws.id, current.as_deref(), to) {
            shell.update(cx, |s, cx| menu::update_space(s, cx, update));
        }
    });
}

/// Refus de « Définir le parent… » sans candidat ; un espace sans projet n'en parle pas.
fn no_parent_text(ws: &v1::Workspace) -> &'static str {
    if ws.project_id.is_empty() {
        "Aucun autre espace ne peut être son parent"
    } else {
        "Aucun autre espace de ce projet ne peut être son parent"
    }
}

/// Parent `to` choisi pour l'espace `id` dont le parent est `current` : la mise à jour, rien si
/// c'est déjà lui.
fn parent_pick(id: &str, current: Option<&str>, to: &str) -> Option<v1::WorkspaceUpdate> {
    (current != Some(to)).then(|| parent_update(id, to))
}

/// « Retirer l'espace de son parent » : l'espace visé redevient racine.
fn remove_parent(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(ws) = menu::space(shell, window, cx) else {
        return no_space(cx);
    };
    if ws.parent_id.is_empty() {
        struct NoParent;
        let text = "Cet espace n'a pas de parent";
        return show_toast(Notification::warning(text).id::<NoParent>(), cx);
    }
    menu::update_space(shell, cx, parent_update(&ws.id, ""));
}

/// Parent `parent` (`""` : aucun) de l'espace `id` ; le démon pose l'instance du parent.
fn parent_update(id: &str, parent: &str) -> v1::WorkspaceUpdate {
    v1::WorkspaceUpdate {
        workspace_id: id.into(),
        parent_id: Some(parent.into()),
        ..Default::default()
    }
}

/// « Réanalyser le dossier » : le dossier du groupe sélectionné reparcouru, ses dépôts nouveaux
/// rangés dans ce groupe.
fn rescan_folder(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(g) = group_target(shell, window, cx).and_then(|id| group(shell, &id, cx)) else {
        return no_group(cx);
    };
    if g.path.is_empty() {
        struct NoFolder;
        let text = "Ce groupe n'est adossé à aucun dossier";
        return show_toast(Notification::warning(text).id::<NoFolder>(), cx);
    }
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let req = v1::ScanFolder {
        path: g.path,
        as_group: true,
        group_id: g.id,
        ..Default::default()
    };
    folder::scan(conn, req, cx);
}

/// « Nouveau groupe… » : sous le groupe sélectionné, sinon à la racine.
fn new_group(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let parent = group_target(shell, window, cx).unwrap_or_default();
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let req = v1::GroupUpdate {
        parent_group_id: Some(parent),
        ..Default::default()
    };
    GroupName::open(
        conn,
        "Nouveau groupe",
        "Créer",
        String::new(),
        req,
        window,
        cx,
    );
}

fn rename_group(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(g) = group_target(shell, window, cx).and_then(|id| group(shell, &id, cx)) else {
        return no_group(cx);
    };
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let req = v1::GroupUpdate {
        group_id: g.id,
        ..Default::default()
    };
    GroupName::open(
        conn,
        "Renommer le groupe",
        "Renommer",
        g.name,
        req,
        window,
        cx,
    );
}

/// « Supprimer le groupe… » : après confirmation ; ses projets et sous-groupes remontent, ses
/// espaces dossier sont oubliés (et leurs terminaux fermés) par le démon.
fn remove_group(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(g) = group_target(shell, window, cx).and_then(|id| group(shell, &id, cx)) else {
        return no_group(cx);
    };
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let description = shell
        .projects
        .read(cx)
        .snapshot()
        .map(|snap| remove_description(snap, &g.id));
    let title = format!("Supprimer le groupe {} ?", g.name);
    confirm(window, cx, title, description, "Supprimer", move |cx| {
        let (conn, id) = (conn.clone(), g.id.clone());
        request(cx, async move { conn.group_remove(&id).await }, |_| {});
    });
}

/// Ce que dit la confirmation de « Supprimer le groupe… » : les espaces dossier du groupe, que le
/// démon oublie, et leurs terminaux.
fn remove_description(snap: &v1::ProjectSnapshot, group_id: &str) -> String {
    let (mut folders, mut terminals) = (0, 0);
    for w in snap.workspaces.iter().filter(|w| w.group_id == group_id) {
        folders += 1;
        terminals += w.live_terminals;
    }
    let forgotten = match folders {
        0 => None,
        1 => Some("1 espace dossier sera oublié.".to_owned()),
        n => Some(format!("{n} espaces dossier seront oubliés.")),
    };
    ["Ses projets et sous-groupes remontent d'un niveau.".to_owned()]
        .into_iter()
        .chain(forgotten)
        .chain(terminals_closed(terminals))
        .collect::<Vec<_>>()
        .join(" ")
}

/// « Déplacer vers le groupe… » : le groupe sélectionné, sinon le projet visé. Sans destination,
/// un toast le dit ; sinon le sélecteur s'ouvre depuis la liste de la barre (ouverte), qui reprend
/// le focus à sa fermeture.
fn move_to_group(shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let moving = match group_target(shell, window, cx) {
        Some(id) => Moving::Group(id),
        None => match menu::project(shell, window, cx) {
            Some(p) => Moving::Project(p.id),
            None => return no_project(cx),
        },
    };
    let Some(snap) = shell.projects.read(cx).snapshot() else {
        return;
    };
    let items = move_targets(snap, moving.clone());
    // Parent actuel d'un groupe déplacé (coché, il reste choisissable).
    let parent = match &moving {
        Moving::Group(id) => snap.groups.iter().find(|g| g.id == *id),
        Moving::Project(_) => None,
    };
    let parent = parent
        .map(|g| g.parent_group_id.clone())
        .unwrap_or_default();
    // Rien, ou seulement là où il est déjà (« Racine » cochée d'un groupe sans voisin).
    if items.iter().all(|i| i.checked) {
        struct Nowhere;
        let text = "Aucun groupe où le ranger : créez-en un avec « Nouveau groupe… »";
        return show_toast(Notification::warning(text).id::<Nowhere>(), cx);
    }
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    shell.sidebar_open = true;
    cx.notify();
    let list = shell.sidebar.read(cx).focus_handle().clone();
    window.focus(&list, cx);
    open_picker(window, cx, "Déplacer vers…", items, move |to, _, cx| {
        let (conn, to) = (conn.clone(), to.to_owned());
        match moving.clone() {
            Moving::Project(project_id) => {
                let update = v1::ProjectUpdate {
                    project_id,
                    group_id: Some(to),
                    ..Default::default()
                };
                request(cx, async move { conn.project_update(update).await }, |_| {});
            }
            Moving::Group(group_id) => {
                let Some(update) = group_move(&group_id, &parent, &to) else {
                    return;
                };
                request(cx, async move { conn.group_update(update).await }, |_| {});
            }
        }
    });
}

/// Groupe `id` dont le parent est `current` (vide : la racine) déplacé sous `to` : la mise à jour,
/// rien si c'est déjà lui.
fn group_move(id: &str, current: &str, to: &str) -> Option<v1::GroupUpdate> {
    (current != to).then(|| v1::GroupUpdate {
        group_id: id.to_owned(),
        parent_group_id: Some(to.to_owned()),
        ..Default::default()
    })
}

/// « Nouveau groupe depuis le projet… » : un groupe au nom du projet, là où il est, puis le
/// projet dedans. Second refus : le toast, et le groupe vide reste (il se supprime).
fn from_project(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(p) = menu::project(shell, window, cx) else {
        return no_project(cx);
    };
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let group = v1::GroupUpdate {
        name: Some(p.name),
        parent_group_id: Some(p.group_id),
        ..Default::default()
    };
    request(
        cx,
        async move {
            let created = conn.group_update(group).await?;
            let update = v1::ProjectUpdate {
                project_id: p.id,
                group_id: Some(created.id),
                ..Default::default()
            };
            conn.project_update(update).await
        },
        |_| {},
    );
}

/// « Sortir du groupe » : le projet passe au parent de son groupe (la racine en haut).
fn leave_group(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(p) = menu::project(shell, window, cx) else {
        return no_project(cx);
    };
    if p.group_id.is_empty() {
        struct NotGrouped;
        let text = "Ce projet n'est dans aucun groupe";
        return show_toast(Notification::warning(text).id::<NotGrouped>(), cx);
    }
    let parent = group(shell, &p.group_id, cx)
        .map(|g| g.parent_group_id)
        .unwrap_or_default();
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let update = v1::ProjectUpdate {
        project_id: p.id,
        group_id: Some(parent),
        ..Default::default()
    };
    request(cx, async move { conn.project_update(update).await }, |_| {});
}

/// Nom tapé `typed` pour `req` (groupe nommé `current` ; `None` : nouveau) : la requête, rien si
/// le nom n'a pas changé ; vide : refusé.
fn named(
    req: &v1::GroupUpdate,
    current: Option<&str>,
    typed: &str,
) -> Result<Option<v1::GroupUpdate>, &'static str> {
    let name = typed.trim();
    if name.is_empty() {
        return Err("Nom requis");
    }
    Ok((current != Some(name)).then(|| v1::GroupUpdate {
        name: Some(name.to_owned()),
        ..req.clone()
    }))
}

/// Dialogue « Nouveau groupe » / « Renommer le groupe » : un champ « Nom », vide refusé.
struct GroupName {
    conn: Arc<Connection>,
    name: Entity<InputState>,
    /// Requête envoyée, le nom en plus.
    req: v1::GroupUpdate,
    /// Nom actuel du groupe renommé ; `None` : nouveau groupe.
    current: Option<String>,
    form: Form,
    /// « Nom » prend le focus à la première image.
    focus: bool,
    _sub: Subscription,
}

impl GroupName {
    fn open(
        conn: Arc<Connection>,
        title: &'static str,
        submit: &'static str,
        name: String,
        req: v1::GroupUpdate,
        window: &mut Window,
        cx: &mut App,
    ) {
        let current = (!req.group_id.is_empty()).then(|| name.clone());
        let view = cx.new(|cx| {
            let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
            let sub = cx.subscribe_in(&input, window, |v: &mut Self, _, e, window, cx| match e {
                InputEvent::PressEnter { .. } => v.submit(window, cx),
                InputEvent::Change => {
                    v.form.error = None;
                    cx.notify();
                }
                _ => {}
            });
            Self {
                conn,
                name: input,
                req,
                current,
                form: Form::default(),
                focus: true,
                _sub: sub,
            }
        });
        let spec = form::Spec {
            id: "group-name",
            title: title.into(),
            submit,
        };
        form::show(spec, view, window, cx);
    }
}

impl FormView for GroupName {
    fn form(&mut self) -> &mut Form {
        &mut self.form
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.blocked() {
            return;
        }
        let typed = self.name.read(cx).value().to_string();
        let req = match named(&self.req, self.current.as_deref(), &typed) {
            Ok(Some(req)) => req,
            Ok(None) => return self.form.close(window, cx),
            Err(error) => {
                self.form.error = Some(error.into());
                return cx.notify();
            }
        };
        let conn = self.conn.clone();
        let sent = async move { conn.group_update(req).await.map_err(form::Refusal::from) };
        form::send(
            self,
            "Groupe non enregistré",
            sent,
            |_, _, _| {},
            window,
            cx,
        );
    }
}

impl Render for GroupName {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.focus) {
            self.name.update(cx, |i, cx| i.focus(window, cx));
        }
        let muted = cx.theme().muted_foreground;
        // Contexte à lui (C7) : les touches de la barre ne visent jamais ce champ.
        v_flex()
            .key_context("ProjectDialog")
            .gap_2()
            .child(div().text_sm().text_color(muted).child("Nom"))
            .child(Input::new(&self.name).aria_label("Nom"))
            .children(self.form.error_el("group-name", cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar::plan::fixture;

    /// Groupe renommé à son nom (espaces autour compris) : rien d'envoyé ; vide : refusé ; nouveau
    /// groupe : toujours envoyé.
    #[test]
    fn renaming_group_to_its_name_sends_nothing() {
        let rename = v1::GroupUpdate {
            group_id: "g".into(),
            ..Default::default()
        };
        assert_eq!(named(&rename, Some("Travail"), " Travail "), Ok(None));
        let sent = named(&rename, Some("Travail"), "Perso").unwrap().unwrap();
        assert_eq!(
            (sent.group_id.as_str(), sent.name.as_deref()),
            ("g", Some("Perso"))
        );
        assert_eq!(named(&rename, Some("Travail"), "  "), Err("Nom requis"));
        let new = v1::GroupUpdate::default();
        assert!(named(&new, None, "Travail").unwrap().is_some());
    }

    /// Groupe déplacé sous son parent actuel : rien d'envoyé ; ailleurs, la racine comprise : la
    /// mise à jour.
    #[test]
    fn moving_group_to_its_parent_sends_nothing() {
        assert_eq!(group_move("g", "p", "p"), None);
        assert_eq!(group_move("g", "", ""), None);
        let update = group_move("g", "p", "").unwrap();
        assert_eq!(
            (update.group_id.as_str(), update.parent_group_id.as_deref()),
            ("g", Some(""))
        );
    }

    /// Le parent actuel choisi : rien d'envoyé ; un autre : la mise à jour.
    #[test]
    fn picking_current_parent_sends_nothing() {
        assert_eq!(parent_pick("w", Some("p"), "p"), None);
        let update = parent_pick("w", Some("p"), "q").unwrap();
        assert_eq!(update.parent_id.as_deref(), Some("q"));
        assert!(parent_pick("w", None, "q").is_some());
    }

    /// Espace sans projet : le refus ne parle pas de projet.
    #[test]
    fn no_parent_text_names_project_only_when_there_is_one() {
        let snap = fixture();
        let in_project = snap.workspaces.iter().find(|w| !w.project_id.is_empty());
        assert!(no_parent_text(in_project.unwrap()).contains("de ce projet"));
        let folder = v1::Workspace::default();
        assert!(!no_parent_text(&folder).contains("projet"));
    }

    #[test]
    fn move_targets_exclude_self_and_descendants() {
        let snap = fixture();
        let ids: Vec<String> = move_targets(&snap, Moving::Group("g-work".into()))
            .into_iter()
            .map(|i| i.id)
            .collect();
        assert_eq!(ids, ["", "g-folders"], "« Racine » d'abord");
        let labels: Vec<String> = move_targets(&snap, Moving::Group("g-folders".into()))
            .into_iter()
            .map(|i| i.label)
            .collect();
        assert_eq!(labels, ["Racine", "Work", "Work › Nested"]);
        // Un projet : partout sauf où il est.
        let ids: Vec<String> = move_targets(&snap, Moving::Project("p-orca".into()))
            .into_iter()
            .map(|i| i.id)
            .collect();
        assert_eq!(ids, ["", "g-folders", "g-nested"]);
        let root = move_targets(&snap, Moving::Project("p-api".into()));
        assert!(root.iter().all(|i| !i.id.is_empty()), "{root:?}");
    }

    /// Confirmation de suppression : espaces dossier du groupe et leurs terminaux comptés, rien
    /// à zéro.
    #[test]
    fn remove_text_counts_folders_and_terminals() {
        let mut snap = fixture();
        let first = "Ses projets et sous-groupes remontent d'un niveau.";
        assert_eq!(remove_description(&snap, "g-work"), first);
        assert_eq!(
            remove_description(&snap, "g-folders"),
            format!("{first} 2 espaces dossier seront oubliés.")
        );
        let notes = snap
            .workspaces
            .iter_mut()
            .find(|w| w.id == "notes")
            .unwrap();
        notes.live_terminals = 1;
        snap.workspaces.retain(|w| w.id != "review");
        assert_eq!(
            remove_description(&snap, "g-folders"),
            format!("{first} 1 espace dossier sera oublié. 1 terminal sera fermé.")
        );
    }

    #[test]
    fn group_path_joins_with_chevron() {
        let snap = fixture();
        assert_eq!(group_path(&snap, "g-nested"), "Work › Nested");
        assert_eq!(group_path(&snap, "g-work"), "Work");
        assert_eq!(group_path(&snap, "inconnu"), "");
    }

    /// « Réanalyser le dossier » seulement sur un groupe adossé à un dossier, quelle que soit son
    /// origine (C10).
    #[test]
    fn group_items_offer_rescan_only_with_a_folder() {
        let snap = fixture();
        let mut g = snap.groups[0].clone();
        assert!(!group_items(&g, &snap).contains(&Item::RescanFolder));
        g.path = "/r/travail".into();
        g.created_from = "orca".into();
        assert_eq!(
            group_items(&g, &snap),
            [
                Item::NewGroup,
                Item::RenameGroup,
                Item::MoveToGroup,
                Item::RescanFolder,
                Item::RemoveGroup
            ]
        );
    }

    /// « Définir le parent… » toujours, « Retirer du parent » seulement avec un parent.
    #[test]
    fn workspace_items_offer_remove_parent_only_when_linked() {
        let mut snap = fixture();
        crate::sidebar::plan::link(&mut snap, &[("w10", "w2")]);
        let items = |id: &str| {
            let ws = snap.workspaces.iter().find(|w| w.id == id).unwrap();
            workspace_items(ws, &snap, &std::collections::HashSet::from(["w2".into()]))
        };
        use Item::*;
        assert_eq!(items("w2"), [Status, Details, SetParent]);
        assert_eq!(items("w10"), [Status, Details, SetParent, RemoveParent]);
    }

    #[test]
    fn project_items_offer_leave_only_when_grouped() {
        let snap = fixture();
        let items = |id: &str| {
            let p = snap.projects.iter().find(|p| p.id == id).unwrap();
            project_items(p, &snap)
        };
        let hidden = Item::ToggleExternal { shown: false };
        assert_eq!(
            items("p-orca"),
            [
                Item::MoveToGroup,
                Item::NewGroupFromProject,
                Item::RemoveFromGroup,
                hidden,
                Item::Icon
            ]
        );
        assert_eq!(
            items("p-api"),
            [
                Item::MoveToGroup,
                Item::NewGroupFromProject,
                hidden,
                Item::Icon
            ]
        );
    }
}
