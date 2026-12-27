//! Menus contextuels de la barre (tâche 8) : ce qu'un espace ou un projet offre, et les neuf
//! commandes « Projets » qui le font.
//!
//! Masquer un projet, avec « Annuler » dans le toast, et le remontrer : règles reprises d'Orca (MIT,
//! « Copyright (c) 2026 Lovecast Inc. »),
//! `src/renderer/src/components/sidebar/hidden-projects/set-project-hidden.ts`. Entrées « Fenêtres »
//! du menu d'un espace : d'après `WorktreeWindowMenuItems.tsx` (Orca, même licence).

use std::future::Future;
use std::path::Path;
use std::sync::Arc;

use gpui::{Action, App, ClipboardItem, Context, Window, prelude::*};
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::notification::Notification;
use nyris_protocol::v1;
use nyris_runtime::client::ClientError;

use super::pending::deletion;
use super::plan::label;
use super::trust::enter_presses_the_button;
use super::{call, error_text, project_conn, root_workspace};
use crate::commands as cmd;
use crate::menus::show_toast;
use crate::shell::Shell;

/// Libellé de « Afficher dans le Finder » selon l'OS.
pub const REVEAL: &str = if cfg!(target_os = "macos") {
    "Afficher dans le Finder"
} else if cfg!(target_os = "windows") {
    "Afficher dans l'Explorateur"
} else {
    "Ouvrir le dossier"
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuItem {
    Rename,
    Pin,
    Unpin,
    MarkRead,
    MarkUnread,
    CopyPath,
    CopyBranch,
    Reveal,
    HideProject,
    RemoveProject,
    Forget,
    /// Bouton d'une ligne en attente (J3c), envoyé par la barre et non par une commande.
    Pending(super::pending::Button),
    RunSetup,
    /// Espace créé depuis la PR d'un fork, crochets coupés (J5d T11 tour 1).
    EnableHooks,
    DeleteWorkspace,
    ProjectSettings,
    /// Organisation (J3d).
    Org(super::org::Item),
    /// « Afficher » et « Garder masqué » d'un worktree externe masqué (J3d), faits par la barre
    /// et non par une commande.
    ShowWorktree,
    KeepHidden,
    /// Fenêtres (J4c) : l'espace dans une nouvelle fenêtre, ou la fenêtre qui le montre déjà.
    MoveToNewWindow,
    ShowWindow,
}

impl MenuItem {
    pub fn label(self) -> &'static str {
        match self {
            MenuItem::Rename => "Renommer…",
            MenuItem::Pin => "Épingler",
            MenuItem::Unpin => "Désépingler",
            MenuItem::MarkRead => "Marquer comme lu",
            MenuItem::MarkUnread => "Marquer comme non lu",
            MenuItem::CopyPath => "Copier le chemin",
            MenuItem::CopyBranch => "Copier la branche",
            MenuItem::Reveal => REVEAL,
            MenuItem::HideProject => "Masquer le projet",
            MenuItem::RemoveProject => "Retirer le projet…",
            MenuItem::Forget => "Oublier…",
            MenuItem::Pending(button) => button.label(),
            MenuItem::RunSetup => "Relancer le setup",
            MenuItem::EnableHooks => "Activer les hooks git de cet espace…",
            MenuItem::DeleteWorkspace => "Supprimer l'espace…",
            MenuItem::ProjectSettings => "Réglages du projet…",
            MenuItem::Org(item) => item.label(),
            MenuItem::ShowWorktree => "Afficher",
            MenuItem::KeepHidden => "Garder masqué",
            MenuItem::MoveToNewWindow => "Ouvrir dans une nouvelle fenêtre",
            MenuItem::ShowWindow => "Afficher la fenêtre",
        }
    }

    /// La commande « Projets » qui fait la même chose (épingler et désépingler, lu et non lu :
    /// la bascule, l'entrée suivant l'état).
    pub fn command(self) -> Box<dyn Action> {
        match self {
            MenuItem::Rename => Box::new(cmd::RenameWorkspace),
            MenuItem::Pin | MenuItem::Unpin => Box::new(cmd::TogglePinWorkspace),
            MenuItem::MarkRead | MenuItem::MarkUnread => Box::new(cmd::ToggleWorkspaceUnread),
            MenuItem::CopyPath => Box::new(cmd::CopyWorkspacePath),
            MenuItem::CopyBranch => Box::new(cmd::CopyWorkspaceBranch),
            MenuItem::Reveal => Box::new(cmd::RevealWorkspace),
            MenuItem::HideProject => Box::new(cmd::HideProject),
            MenuItem::RemoveProject => Box::new(cmd::RemoveProject),
            MenuItem::Forget => Box::new(cmd::ForgetWorkspace),
            MenuItem::Pending(_) => Box::new(gpui::NoAction),
            MenuItem::RunSetup => Box::new(cmd::RunSetup),
            MenuItem::EnableHooks => Box::new(cmd::EnableWorkspaceHooks),
            MenuItem::DeleteWorkspace => Box::new(cmd::DeleteWorkspace),
            MenuItem::ProjectSettings => Box::new(cmd::ProjectSettings),
            MenuItem::Org(item) => item.command(),
            MenuItem::MoveToNewWindow => Box::new(cmd::MoveSpaceToNewWindow),
            MenuItem::ShowWorktree | MenuItem::KeepHidden | MenuItem::ShowWindow => {
                Box::new(gpui::NoAction)
            }
        }
    }
}

/// Même chemin : `canonicalize` de chacun (sinon son texte), séparateur final retiré, casse
/// ignorée sous macOS et Windows.
fn same_path(a: &str, b: &str) -> bool {
    fn norm(p: &str) -> String {
        let p = std::fs::canonicalize(p).map_or_else(|_| p.to_owned(), |c| c.display().to_string());
        let trimmed = p.trim_end_matches(['/', '\\']);
        // Fait de séparateurs : le premier (ASCII) ; vide (donnée du démon) : vide.
        let p = if trimmed.is_empty() {
            p.get(..1).unwrap_or("")
        } else {
            trimmed
        };
        if cfg!(any(target_os = "macos", target_os = "windows")) {
            p.to_lowercase()
        } else {
            p.to_owned()
        }
    }
    norm(a) == norm(b)
}

/// L'espace est la racine de son projet : au chemin d'un de ses emplacements. Un worktree lié
/// ajouté par son chemin est la racine de son projet (`kind == "worktree"`), son `main` non.
pub fn is_project_root(ws: &v1::Workspace, snapshot: &v1::ProjectSnapshot) -> bool {
    snapshot
        .projects
        .iter()
        .find(|p| !ws.project_id.is_empty() && p.id == ws.project_id)
        .is_some_and(|p| p.checkouts.iter().any(|c| same_path(&c.path, &ws.path)))
}

/// Entrées du menu d'un espace, dans l'ordre. Jamais « Oublier » sur une racine : le démon le
/// refuse (`invalid_argument`), on y retire le projet. « Relancer le setup » : là où un setup s'est
/// déjà fini. « Supprimer l'espace » : un worktree encore là, qui n'est pas en train de partir.
pub fn workspace_items(ws: &v1::Workspace, snapshot: &v1::ProjectSnapshot) -> Vec<MenuItem> {
    use MenuItem::*;
    let root = is_project_root(ws, snapshot);
    let gone = ws.gone_at.is_some();
    [
        Some(Rename),
        Some(if ws.pinned { Unpin } else { Pin }),
        Some(if ws.unread { MarkRead } else { MarkUnread }),
        Some(CopyPath),
        (!ws.branch.is_empty()).then_some(CopyBranch),
        (!gone).then_some(Reveal),
        (!ws.project_id.is_empty()).then_some(HideProject),
        root.then_some(RemoveProject),
        (!root && (gone || ws.kind == "folder")).then_some(Forget),
        (!gone
            && ws.kind == "worktree"
            && matches!(ws.setup_state.as_str(), "succeeded" | "failed"))
        .then_some(RunSetup),
        (!gone && ws.review_hooks == "off").then_some(EnableHooks),
        (!root
            && !gone
            && ws.kind == "worktree"
            && deletion(snapshot, &ws.id).is_none_or(|op| op.error.is_some()))
        .then_some(DeleteWorkspace),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Entrées « Fenêtres » du menu d'un espace (après `workspace_items`) : montré par une autre
/// fenêtre, « Afficher la fenêtre » ; sinon (montré ici ou nulle part), « Ouvrir dans une nouvelle
/// fenêtre » (Orca, `WorktreeWindowMenuItems.tsx`). Disparu : rien.
pub fn window_items(ws: &v1::Workspace, here: bool, elsewhere: bool) -> Vec<MenuItem> {
    if ws.gone_at.is_some() {
        vec![]
    } else if elsewhere && !here {
        vec![MenuItem::ShowWindow]
    } else {
        vec![MenuItem::MoveToNewWindow]
    }
}

/// Entrées du menu d'un en-tête de projet.
pub fn project_items() -> Vec<MenuItem> {
    use MenuItem::*;
    vec![
        CopyPath,
        Reveal,
        HideProject,
        RemoveProject,
        ProjectSettings,
    ]
}

/// Ce qu'une commande vise.
pub(crate) enum Target {
    Space(Box<v1::Workspace>),
    Project(Box<v1::Project>),
}

/// La ligne sélectionnée si le focus est dans la barre (espace, en-tête, ligne masquée ou ligne
/// « N worktrees masqués » d'un projet), sinon l'espace affiché ; hors projet, ou ligne sans
/// cible : rien.
pub(crate) fn target(shell: &Shell, window: &Window, cx: &App) -> Option<Target> {
    let snap = shell.projects.read(cx).snapshot()?;
    let sidebar = shell.sidebar.read(cx);
    let key = if sidebar.focus_handle().contains_focused(window, cx) {
        sidebar.selected.clone()?
    } else {
        format!("ws:{}", shell.current_space(cx))
    };
    if let Some(id) = key.strip_prefix("ws:") {
        let ws = snap.workspaces.iter().find(|w| w.id == id)?;
        return Some(Target::Space(Box::new(ws.clone())));
    }
    let id = key
        .strip_prefix("project:")
        .or_else(|| key.strip_prefix("hidden:"))
        .or_else(|| key.strip_prefix("external:"))?;
    let project = snap.projects.iter().find(|p| p.id == id)?;
    Some(Target::Project(Box::new(project.clone())))
}

/// L'espace visé ; rien sur un projet.
pub(crate) fn space(shell: &Shell, window: &Window, cx: &App) -> Option<v1::Workspace> {
    match target(shell, window, cx)? {
        Target::Space(ws) => Some(*ws),
        Target::Project(_) => None,
    }
}

/// Le projet visé, ou celui de l'espace visé.
pub(crate) fn project(shell: &Shell, window: &Window, cx: &App) -> Option<v1::Project> {
    match target(shell, window, cx)? {
        Target::Project(p) => Some(*p),
        Target::Space(ws) => {
            let snap = shell.projects.read(cx).snapshot()?;
            snap.projects
                .iter()
                .find(|p| p.id == ws.project_id)
                .cloned()
        }
    }
}

/// Chemin de l'espace visé, ou de la racine du projet visé.
fn path(shell: &Shell, window: &Window, cx: &App) -> Option<String> {
    match target(shell, window, cx)? {
        Target::Space(ws) => Some(ws.path),
        Target::Project(p) => {
            let snap = shell.projects.read(cx).snapshot()?;
            root_workspace(snap, &p.id)
                .map(|w| w.path.clone())
                .or_else(|| p.checkouts.first().map(|c| c.path.clone()))
        }
    }
}

/// Terminaux vivants des espaces retenus par `keep`, comptés par le démon.
fn live_terminals(shell: &Shell, cx: &App, keep: impl Fn(&v1::Workspace) -> bool) -> u32 {
    shell.projects.read(cx).snapshot().map_or(0, |s| {
        s.workspaces
            .iter()
            .filter(|w| keep(w))
            .map(|w| w.live_terminals)
            .sum()
    })
}

pub(crate) fn terminals_closed(n: u32) -> Option<String> {
    match n {
        0 => None,
        1 => Some("1 terminal sera fermé.".into()),
        n => Some(format!("{n} terminaux seront fermés.")),
    }
}

/// Requête au démon ; faite : `done`, refusée : un toast.
pub(crate) fn request<R: Send + 'static>(
    cx: &mut App,
    req: impl Future<Output = Result<R, ClientError>> + Send + 'static,
    done: impl FnOnce(&mut App) + 'static,
) {
    let task = call(cx, req);
    cx.spawn(async move |cx| match task.await {
        Ok(_) => cx.update(done),
        Err(e) => cx.update(|cx| show_toast(Notification::error(error_text(&e)), cx)),
    })
    .detach();
}

/// `update` envoyé au démon ; un refus : un toast.
pub(crate) fn update_space(shell: &Shell, cx: &mut App, update: v1::WorkspaceUpdate) {
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    request(
        cx,
        async move { conn.workspace_update(update).await },
        |_| {},
    );
}

/// « Activer les hooks git de cet espace » (J5d T11 tour 1) : espace créé depuis la PR d'un fork, crochets
/// coupés pour tout git de Nyris qui écrit. Leurs fichiers, lus au démon, sont montrés (échappés) dans une
/// confirmation dont « Annuler » est le défaut ; « Activer » renvoie l'empreinte montrée : des crochets
/// changés entre-temps sont refusés (`hooks_changed`).
pub fn enable_hooks(shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(ws) = space(shell, window, cx).filter(|w| w.review_hooks == "off") else {
        let text = "Aucun hook git coupé dans cet espace";
        return show_toast(Notification::info(text), cx);
    };
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let ask = v1::WorkspaceHooks {
        workspace_id: ws.id.clone(),
        ..Default::default()
    };
    let listed = call(cx, {
        let conn = conn.clone();
        async move { conn.workspace_hooks(ask).await }
    });
    cx.spawn_in(window, async move |_, cx| {
        let info = match listed.await {
            Ok(info) => info,
            Err(e) => {
                let note = Notification::error(error_text(&e));
                cx.update(|_, cx| show_toast(note, cx)).ok();
                return;
            }
        };
        let files: Vec<String> = info
            .files
            .iter()
            .map(|f| format!("• {}", crate::terminal::hyperlink::display(f)))
            .collect();
        let listed = match files.is_empty() {
            true => "Aucun fichier de crochet pour l'instant.".into(),
            false => files.join("\n"),
        };
        let description = format!(
            "Ces crochets viennent de la PR d'un fork. Un crochet peut lancer n'importe quel code de \
             cet espace. L'approbation ne vaut que tant que ce code reste celui montré : un commit ou un \
             changement du dossier des crochets la retire. Ils tourneront aux commits et poussées de \
             Nyris dans cet espace :\n{listed}"
        );
        let (id, hash) = (ws.id.clone(), info.hash.clone());
        let run = move |_: &mut Window, cx: &mut App| {
            let (conn, req) = (conn.clone(), v1::WorkspaceHooks {
                workspace_id: id.clone(),
                enable: true,
                hash: hash.clone(),
            });
            request(cx, async move { conn.workspace_hooks(req).await }, |cx| {
                show_toast(Notification::success("Hooks git activés pour cet espace"), cx)
            });
        };
        let title = format!("Activer les hooks git de « {} » ?", label(&ws));
        cx.update(|window, cx| {
            crate::source_control::confirm(window, cx, title, description, "Activer", run)
        })
        .ok();
    })
    .detach();
}

/// « Renommer l'espace » (F2) : barre ouverte, liste focalisée, ligne sélectionnée, édition
/// ouverte ; ligne absente du plan : un toast.
pub fn rename(shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(ws) = space(shell, window, cx) else {
        return;
    };
    shell.sidebar_open = true;
    cx.notify();
    let shown = shell
        .sidebar
        .update(cx, |v, cx| v.start_rename(&ws, window, cx));
    if !shown {
        struct Absent;
        show_toast(
            Notification::warning("Espace absent de la barre (replié, filtré ou masqué)")
                .id::<Absent>(),
            cx,
        );
    }
}

/// Nom validé dans la barre : vide, le nom redevient automatique.
pub fn commit_rename(shell: &Shell, id: &str, name: &str, cx: &mut App) {
    update_space(
        shell,
        cx,
        v1::WorkspaceUpdate {
            workspace_id: id.into(),
            display_name: Some(name.into()),
            display_name_pinned: Some(!name.is_empty()),
            ..Default::default()
        },
    );
}

pub fn toggle_pin(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    if let Some(ws) = space(shell, window, cx) {
        let update = v1::WorkspaceUpdate {
            workspace_id: ws.id,
            pinned: Some(!ws.pinned),
            ..Default::default()
        };
        update_space(shell, cx, update);
    }
}

pub fn toggle_unread(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    if let Some(ws) = space(shell, window, cx) {
        let update = v1::WorkspaceUpdate {
            workspace_id: ws.id,
            unread: Some(!ws.unread),
            ..Default::default()
        };
        update_space(shell, cx, update);
    }
}

pub fn copy_path(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    if let Some(path) = path(shell, window, cx) {
        cx.write_to_clipboard(ClipboardItem::new_string(path));
    }
}

pub fn copy_branch(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    if let Some(ws) = space(shell, window, cx).filter(|w| !w.branch.is_empty()) {
        cx.write_to_clipboard(ClipboardItem::new_string(ws.branch));
    }
}

pub fn reveal(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    if let Some(path) = path(shell, window, cx) {
        cx.reveal_path(Path::new(&path));
    }
}

/// « Masquer le projet » : masqué chez le démon, puis un toast « Projet masqué » dont « Annuler »
/// le remontre.
pub fn hide_project(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(p) = project(shell, window, cx) else {
        return;
    };
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let (req, id) = (conn.clone(), p.id.clone());
    let model = shell.projects.clone();
    request(
        cx,
        async move { req.project_update(hidden(id, true)).await },
        move |cx| {
            // Masqué, il quitte le filtre : remontré plus tard, il ne le réduit pas en silence.
            model.update(cx, |m, cx| {
                m.update_doc(cx, |d| super::filters::forget(d, &p.id))
            });
            struct Hidden;
            let toast =
                Notification::info("Projet masqué")
                    .id::<Hidden>()
                    .action(move |_, _, cx| {
                        let (conn, id, note) =
                            (conn.clone(), p.id.clone(), cx.entity().downgrade());
                        Button::new("sidebar-hidden-undo")
                            .label("Annuler")
                            .debug_selector(|| "sidebar-hidden-undo".into())
                            .on_click(move |_, window, cx| {
                                let (conn, id) = (conn.clone(), id.clone());
                                request(
                                    cx,
                                    async move { conn.project_update(hidden(id, false)).await },
                                    |_| {},
                                );
                                note.update(cx, |n, cx| n.dismiss(window, cx)).ok();
                            })
                    });
            show_toast(toast, cx);
        },
    );
}

/// « Afficher » un projet masqué (ou Entrée sur sa ligne).
pub fn show_project(shell: &Shell, id: &str, cx: &mut App) {
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let id = id.to_owned();
    request(
        cx,
        async move { conn.project_update(hidden(id, false)).await },
        |_| {},
    );
}

fn hidden(project_id: String, hidden: bool) -> v1::ProjectUpdate {
    v1::ProjectUpdate {
        project_id,
        hidden: Some(hidden),
        ..Default::default()
    }
}

/// Dialogue de confirmation : « Annuler » (Échap), focalisé à l'ouverture, ou `ok`, qui lance
/// `run`. Entrée presse le bouton focalisé.
pub(crate) fn confirm(
    window: &mut Window,
    cx: &mut App,
    title: String,
    description: Option<String>,
    ok: &'static str,
    run: impl Fn(&mut App) + 'static,
) {
    let run = Arc::new(run);
    window.open_alert_dialog(cx, move |alert, _, _| {
        let run = run.clone();
        let alert = alert.title(title.clone()).keyboard(true);
        let alert = match &description {
            Some(d) => alert.description(d.clone()),
            None => alert,
        };
        alert
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("sidebar-confirm-cancel")
                            .label("Annuler")
                            .debug_selector(|| "sidebar-confirm-cancel".into())
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("sidebar-confirm-ok")
                            .label(ok)
                            .danger()
                            .debug_selector(|| "sidebar-confirm-ok".into())
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                run(cx);
                            }),
                    ),
            )
            .on_ok(enter_presses_the_button)
    });
}

/// « Retirer le projet… » : après confirmation, le démon l'oublie et ferme ses terminaux ; le
/// dossier reste sur le disque.
pub fn remove_project(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    if let Some(p) = project(shell, window, cx) {
        remove(shell, p, window, cx);
    }
}

/// « Retirer le projet… » de `p`.
pub(crate) fn remove(shell: &Shell, p: v1::Project, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let n = live_terminals(shell, cx, |w| w.project_id == p.id);
    let description = ["Le dossier reste sur le disque.".to_owned()]
        .into_iter()
        .chain(terminals_closed(n))
        .collect::<Vec<_>>()
        .join(" ");
    let title = format!("Retirer {} de Nyris ?", p.name);
    confirm(window, cx, title, Some(description), "Retirer", move |cx| {
        let (conn, id) = (conn.clone(), p.id.clone());
        request(cx, async move { conn.project_remove(&id).await }, |_| {});
    });
}

/// « Oublier l'espace… » : un espace disparu ou un dossier, après confirmation ; jamais la racine
/// d'un projet (on retire le projet) ni un worktree encore là (refus local, comme le menu).
pub fn forget(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    if let Some(ws) = space(shell, window, cx) {
        forget_space(shell, ws, window, cx);
    }
}

/// « Oublier l'espace… » de `ws`.
pub(crate) fn forget_space(
    shell: &Shell,
    ws: v1::Workspace,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    let Some(snap) = shell.projects.read(cx).snapshot() else {
        return;
    };
    if is_project_root(&ws, snap) {
        struct Root;
        show_toast(
            Notification::warning("La racine d'un projet ne s'oublie pas : retirez le projet")
                .id::<Root>(),
            cx,
        );
        return;
    }
    // La règle du menu : un worktree encore là ne s'oublie pas (le démon répondrait `not_gone`).
    if !workspace_items(&ws, snap).contains(&MenuItem::Forget) {
        struct NotGone;
        show_toast(
            Notification::warning("Seul un espace disparu ou un dossier s'oublie").id::<NotGone>(),
            cx,
        );
        return;
    }
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let title = format!("Oublier {} ?", label(&ws));
    let description = terminals_closed(ws.live_terminals);
    confirm(window, cx, title, description, "Oublier", move |cx| {
        let (conn, id) = (conn.clone(), ws.id.clone());
        request(cx, async move { conn.workspace_forget(&id).await }, |_| {});
    });
}

#[cfg(test)]
mod tests {
    use super::MenuItem::*;
    use super::*;
    use crate::sidebar::plan::fixture;

    fn items(id: &str) -> Vec<MenuItem> {
        let snap = fixture();
        let ws = snap.workspaces.iter().find(|w| w.id == id).unwrap();
        workspace_items(ws, &snap)
    }

    /// « Activer les hooks git de cet espace… » : seulement sur un espace de fork aux crochets coupés.
    #[test]
    fn enable_hooks_only_when_off() {
        let mut snap = fixture();
        let at = |snap: &v1::ProjectSnapshot| {
            let ws = snap.workspaces.iter().find(|w| w.id == "w2").unwrap();
            workspace_items(ws, snap)
        };
        assert!(!at(&snap).contains(&EnableHooks));
        for (state, shown) in [("off", true), ("on", false), ("", false)] {
            let w2 = snap.workspaces.iter_mut().find(|w| w.id == "w2").unwrap();
            w2.review_hooks = state.into();
            assert_eq!(at(&snap).contains(&EnableHooks), shown, "{state:?}");
        }
    }

    /// La commande sur un espace de fork : les fichiers lus au démon, échappés dans la confirmation ;
    /// « Activer » renvoie l'empreinte montrée.
    #[gpui::test]
    fn enable_hooks_confirms_the_listed_files(cx: &mut gpui::TestAppContext) {
        use nyris_protocol::v1::request::Method;
        use nyris_protocol::v1::response::Result as Reply;

        use crate::sidebar::new_workspace::tests::{
            WORKTREE, click, fake_with, round_trip, shell_on, wait_for,
        };
        let mut caps = WORKTREE.to_vec();
        caps.extend([nyris_protocol::CAP_GIT, nyris_protocol::CAP_FORGE]);
        let (conn, _dir, asked) = fake_with(cx, &caps, |m| match m {
            Method::WorkspaceHooks(h) if !h.enable => {
                Some(Reply::WorkspaceHooksInfo(v1::WorkspaceHooksInfo {
                    files: vec![".hooks/pre-commit\u{202e}".into()],
                    hash: "h1".into(),
                }))
            }
            _ => None,
        });
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        let mut snap = fixture();
        let w2 = snap.workspaces.iter_mut().find(|w| w.id == "w2").unwrap();
        w2.review_hooks = "off".into();
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| m.set_snapshot(snap, cx));
        cx.dispatch_action(crate::commands::EnableWorkspaceHooks);
        round_trip(cx, &conn, &asked);
        wait_for(cx, "confirmation", |_| {
            !crate::source_control::tests::confirms().is_empty()
        });
        let (_, description) = crate::source_control::tests::confirms().pop().unwrap();
        assert!(
            description.contains("• .hooks/pre-commit\\u{202e}"),
            "{description}"
        );
        assert!(!description.contains('\u{202e}'));
        let enabled = |asked: &crate::sidebar::new_workspace::tests::Asked| {
            asked.lock().unwrap().iter().any(|m| {
                matches!(m, Method::WorkspaceHooks(h)
                    if h.enable && h.hash == "h1" && h.workspace_id == "w2")
            })
        };
        assert!(!enabled(&asked), "rien d'activé avant « Activer »");
        click(cx, "scm-confirm-ok");
        round_trip(cx, &conn, &asked);
        assert!(enabled(&asked));
    }

    /// `orca` est au chemin de l'emplacement de son projet : « Retirer le projet… », jamais
    /// « Oublier… » (le démon refuserait).
    #[test]
    fn root_menu_offers_remove_not_forget() {
        assert_eq!(
            items("orca"),
            [
                Rename,
                Pin,
                MarkUnread,
                CopyPath,
                CopyBranch,
                Reveal,
                HideProject,
                RemoveProject
            ]
        );
        let mut snap = fixture();
        let orca = snap.workspaces.iter_mut().find(|w| w.id == "orca").unwrap();
        orca.gone_at = Some(1);
        let orca = orca.clone();
        let gone_root = workspace_items(&orca, &snap);
        assert!(gone_root.contains(&RemoveProject), "{gone_root:?}");
        assert!(
            !gone_root.contains(&Forget),
            "racine disparue : {gone_root:?}"
        );
        assert_eq!(
            project_items(),
            [
                CopyPath,
                Reveal,
                HideProject,
                RemoveProject,
                ProjectSettings
            ]
        );
    }

    #[test]
    fn gone_offers_forget() {
        let gone = items("gone");
        assert!(gone.contains(&Forget), "{gone:?}");
        assert!(!gone.contains(&Reveal), "{gone:?}");
        assert!(!gone.contains(&RemoveProject), "{gone:?}");
        assert!(gone.contains(&HideProject), "{gone:?}");
        let live = items("w10");
        assert!(!live.contains(&Forget), "ni disparu ni dossier : {live:?}");
        assert!(!live.contains(&CopyBranch), "HEAD détachée : {live:?}");
    }

    /// « Supprimer l'espace… » : un worktree encore là et qui ne part pas déjà ; « Relancer le
    /// setup » : un setup déjà fini. Toujours à la fin du menu.
    #[test]
    fn delete_and_setup_entries() {
        let mut snap = fixture();
        let at = |snap: &v1::ProjectSnapshot, id: &str| {
            let ws = snap.workspaces.iter().find(|w| w.id == id).unwrap();
            workspace_items(ws, snap)
        };
        assert_eq!(at(&snap, "w10").last(), Some(&DeleteWorkspace));
        for id in ["orca", "notes", "gone"] {
            assert!(!at(&snap, id).contains(&DeleteWorkspace), "{id}");
        }
        assert!(!at(&snap, "w10").contains(&RunSetup), "sans setup");
        let ws = snap.workspaces.iter_mut().find(|w| w.id == "w10").unwrap();
        ws.setup_state = "failed".into();
        assert!(at(&snap, "w10").ends_with(&[RunSetup, DeleteWorkspace]));
        snap.operations = vec![v1::Operation {
            kind: "delete".into(),
            workspace_id: "w10".into(),
            ..Default::default()
        }];
        assert!(!at(&snap, "w10").contains(&DeleteWorkspace), "en cours");
        snap.operations[0].error = Some(v1::Error::default());
        assert!(at(&snap, "w10").contains(&DeleteWorkspace), "échouée");
    }

    /// Espace dossier d'un groupe : ni projet à masquer ni à retirer, mais oubliable.
    #[test]
    fn folder_group_workspace_forgettable() {
        assert_eq!(
            items("notes"),
            [Rename, Pin, MarkUnread, CopyPath, Reveal, Forget]
        );
    }

    #[test]
    fn labels_follow_state() {
        let snap = fixture();
        let label = |id: &str| -> Vec<&str> {
            let ws = snap.workspaces.iter().find(|w| w.id == id).unwrap();
            workspace_items(ws, &snap)
                .into_iter()
                .map(MenuItem::label)
                .collect()
        };
        let w2 = label("w2");
        assert!(w2.contains(&"Marquer comme lu"), "non lu : {w2:?}");
        assert!(w2.contains(&"Épingler"), "{w2:?}");
        let feat = label("feat-a");
        assert!(feat.contains(&"Marquer comme non lu"), "{feat:?}");
        assert!(feat.contains(&"Désépingler"), "épinglé : {feat:?}");
        assert_eq!(feat[0], "Renommer…");
        assert!(label("orca").contains(&"Retirer le projet…"));
        assert!(label("gone").contains(&"Oublier…"));
        assert!(label("orca").contains(&REVEAL));
    }

    #[test]
    fn window_menu_items() {
        let snap = fixture();
        let ws = snap.workspaces.iter().find(|w| w.id == "orca").unwrap();
        assert_eq!(window_items(ws, true, false), [MoveToNewWindow]);
        assert_eq!(window_items(ws, false, true), [ShowWindow]);
        assert_eq!(window_items(ws, false, false), [MoveToNewWindow]);
        let gone = v1::Workspace {
            gone_at: Some(1),
            ..ws.clone()
        };
        assert_eq!(window_items(&gone, false, true), []);
        assert_eq!(window_items(&gone, true, false), []);
        assert_eq!(MoveToNewWindow.label(), "Ouvrir dans une nouvelle fenêtre");
        assert_eq!(ShowWindow.label(), "Afficher la fenêtre");
        assert_eq!(
            MoveToNewWindow.command().name(),
            "nyris::MoveSpaceToNewWindow"
        );
        assert_eq!(ShowWindow.command().name(), gpui::NoAction.name());
    }

    /// Chemin vide venu du démon : comparé sans panique.
    #[test]
    fn empty_path_compares() {
        assert!(same_path("", ""));
        assert!(!same_path("", "/r/orca"));
    }

    /// Chemins comparés après `canonicalize`, séparateur final retiré, casse ignorée sous macOS et
    /// Windows.
    #[test]
    fn root_path_comparison() {
        let mut snap = fixture();
        let checkout = &mut snap.projects[0].checkouts[0];
        assert_eq!(checkout.path, "/r/orca");
        checkout.path = "/r/orca/".into();
        let orca = snap.workspaces.iter().find(|w| w.id == "orca").unwrap();
        assert!(is_project_root(orca, &snap), "séparateur final");
        snap.projects[0].checkouts[0].path = "/R/Orca".into();
        let orca = snap.workspaces.iter().find(|w| w.id == "orca").unwrap();
        assert_eq!(
            is_project_root(orca, &snap),
            cfg!(any(target_os = "macos", target_os = "windows"))
        );
    }
}

/// Racine d'un worktree lié, sur un vrai démon.
#[cfg(all(test, unix))]
mod daemon_tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::test_support::{block, git_repo, init, sh_git};

    /// Projet ajouté par le chemin d'un worktree lié : sa racine (`kind == "worktree"`) l'est, son
    /// `main` non. `canonicalize` couvre `/var` → `/private/var` sous macOS.
    #[gpui::test]
    fn linked_worktree_root_is_root(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let linked = dir.path().join("lie");
        sh_git(
            &repo,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "lie",
                &linked.display().to_string(),
            ],
        );
        let Some((_daemon, conn)) = init(cx) else {
            return;
        };
        let path = linked.display().to_string();
        let snap = block(cx, async move {
            let created = conn.project_add(&path, false).await.unwrap();
            let snap = conn.project_list().await.unwrap();
            (created, snap)
        });
        let (created, snap) = snap;
        let mine: Vec<&v1::Workspace> = snap
            .workspaces
            .iter()
            .filter(|w| w.project_id == created.id)
            .collect();
        let root = mine
            .iter()
            .find(|w| w.kind == "worktree")
            .unwrap_or_else(|| panic!("worktree lié absent : {mine:#?}"));
        assert!(is_project_root(root, &snap), "{root:#?}");
        let main = mine
            .iter()
            .find(|w| w.kind == "main")
            .unwrap_or_else(|| panic!("main absent : {mine:#?}"));
        assert!(!is_project_root(main, &snap), "{main:#?}");
        assert_eq!(
            crate::sidebar::root_workspace(&snap, &created.id).map(|w| &w.id),
            Some(&root.id)
        );
        let items = workspace_items(root, &snap);
        assert!(items.contains(&MenuItem::RemoveProject) && !items.contains(&MenuItem::Forget));
    }
}
