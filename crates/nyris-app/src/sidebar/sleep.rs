//! Veille (J3d) : « Mettre en veille… » ferme, après confirmation, les terminaux vivants d'un espace
//! qui n'est pas affiché. L'espace reste dans la barre (point « en veille ») ; affiché plus tard, il
//! montre son état vide (disposition `ws:<id>` accordée à une liste sans terminal) et ⌘T y ouvre un
//! terminal. Côté app seulement : le démon n'a rien de neuf.

use gpui::{Context, Window};
use gpui_kit::component::notification::Notification;
use nyris_protocol::v1;

use super::menu::{self, confirm, request, terminals_closed};
use super::plan::label;
use super::{call, error_text, project_conn};
use crate::menus::show_toast;
use crate::shell::Shell;

/// L'espace `ws` peut-il être mis en veille, `shown` étant l'espace affiché ? Le refus est le texte
/// du toast.
pub(crate) fn can_sleep(ws: &v1::Workspace, shown: &str) -> Result<(), &'static str> {
    if ws.live_terminals == 0 {
        return Err("Aucun terminal ouvert dans cet espace");
    }
    // Seul test de « affiché » : une fenêtre aujourd'hui. Avec plusieurs fenêtres (J4c, C2), il
    // devient « affiché dans une fenêtre quelconque ».
    if ws.id == shown {
        return Err("L'espace affiché ne se met pas en veille");
    }
    Ok(())
}

/// « Mettre l'espace en veille… » : l'espace visé ; refusé (`can_sleep`), un toast ; sinon, après
/// confirmation, ses terminaux vivants relus au démon et tués un par un, un refus n'arrêtant pas
/// les autres.
pub(crate) fn sleep(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(ws) = menu::space(shell, window, cx) else {
        return super::org::no_space(cx);
    };
    if let Err(text) = can_sleep(&ws, shell.projects.read(cx).active()) {
        struct Refused;
        return show_toast(Notification::warning(text).id::<Refused>(), cx);
    }
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let title = format!("Mettre {} en veille ?", label(&ws));
    let description = terminals_closed(ws.live_terminals);
    confirm(
        window,
        cx,
        title,
        description,
        "Mettre en veille",
        move |cx| {
            let (conn, id) = (conn.clone(), ws.id.clone());
            let list = call(cx, {
                let conn = conn.clone();
                async move { conn.terminal_list().await }
            });
            cx.spawn(async move |cx| match list.await {
                Ok(list) => cx.update(|cx| {
                    let live = list
                        .into_iter()
                        .filter(|t| t.workspace_id == id && !t.exited);
                    for t in live {
                        let conn = conn.clone();
                        // Un refus : son toast ; les autres terminaux sont tués quand même.
                        request(
                            cx,
                            async move { conn.terminal_kill(&t.terminal_id).await },
                            |_| {},
                        );
                    }
                }),
                Err(e) => cx.update(|cx| show_toast(Notification::error(error_text(&e)), cx)),
            })
            .detach();
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar::org::{Item, workspace_items};
    use crate::sidebar::plan::fixture;

    fn space(snap: &v1::ProjectSnapshot, id: &str) -> v1::Workspace {
        snap.workspaces.iter().find(|w| w.id == id).unwrap().clone()
    }

    #[test]
    fn shown_space_refused() {
        let snap = fixture();
        let w2 = space(&snap, "w2");
        assert_eq!(
            can_sleep(&w2, "w2"),
            Err("L'espace affiché ne se met pas en veille")
        );
        assert_eq!(can_sleep(&w2, "feat-a"), Ok(()));
    }

    #[test]
    fn no_terminal_refused() {
        let snap = fixture();
        let zeta = space(&snap, "Zeta");
        let text = Err("Aucun terminal ouvert dans cet espace");
        assert_eq!(can_sleep(&zeta, "w2"), text);
        // Sans terminal et affiché : c'est l'absence de terminal qui est dite.
        assert_eq!(can_sleep(&zeta, "Zeta"), text);
    }

    /// `feat-a` (1 terminal) quand `w2` est affiché : oui ; `w2` (affiché) et `Zeta` (0) : non.
    #[test]
    fn menu_offers_sleep_only_when_allowed() {
        let snap = fixture();
        let offers =
            |id: &str| workspace_items(&space(&snap, id), &snap, "w2").contains(&Item::Sleep);
        assert!(offers("feat-a"));
        assert!(!offers("w2"));
        assert!(!offers("Zeta"));
        assert_eq!(Item::Sleep.label(), "Mettre en veille…");
    }
}

#[cfg(all(test, unix))]
mod daemon_tests {
    use gpui::{Entity, TestAppContext};

    use super::*;
    use crate::commands::{NewTerminal, SleepWorkspace};
    use crate::sidebar::root_workspace;
    use crate::sidebar::view::daemon_tests::with_repo;
    use crate::test_support::{Harness, git_repo, wait};

    /// Terminaux vivants de l'espace `id`, lus dans l'instantané de la barre.
    fn live(h: &mut Harness, shell: &Entity<Shell>, id: &str) -> Option<u32> {
        shell.read_with(h.cx, |s, cx| {
            let snap = s.projects.read(cx).snapshot()?;
            snap.workspaces
                .iter()
                .find(|w| w.id == id)
                .map(|w| w.live_terminals)
        })
    }

    fn terminal_in(h: &mut Harness, ws: &str) -> String {
        let (conn, ws) = (h.conn.clone(), ws.to_owned());
        h.block(async move {
            let create = v1::TerminalCreate {
                background: true,
                workspace_id: ws,
                ..Default::default()
            };
            conn.terminal_create(create).await.unwrap()
        })
    }

    /// Liste focalisée sur la carte `id`, « Mettre l'espace en veille… », confirmé.
    fn sleep_space(h: &mut Harness, shell: &Entity<Shell>, id: &str) {
        let sidebar = shell.read_with(h.cx, |s, _| s.sidebar.clone());
        let key = format!("ws:{id}");
        h.cx.update(|window, cx| {
            window.focus(&sidebar.read(cx).focus_handle().clone(), cx);
            sidebar.update(cx, |v, _| v.selected = Some(key));
        });
        h.cx.dispatch_action(SleepWorkspace);
        wait(h, "confirmation", |h| {
            h.cx.debug_bounds("sidebar-confirm-ok").is_some()
        });
        h.click("sidebar-confirm-ok");
    }

    fn show(h: &mut Harness, shell: &Entity<Shell>, id: &str) {
        h.cx.update(|window, cx| {
            shell.update(cx, |s, cx| s.activate_workspace(id, true, window, cx))
        });
        wait(h, "espace affiché", |h| {
            shell.read_with(h.cx, |s, cx| s.current_space(cx)) == id
        });
    }

    /// Deux terminaux dans un espace non affiché, un dans un autre : après confirmation, seuls ceux
    /// de l'espace sont tués ; son compte relu est 0.
    #[gpui::test]
    fn sleep_closes_space_terminals(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, _, root)) = with_repo(cx, dir.path()) else {
            return;
        };
        let second = tempfile::tempdir().unwrap();
        let other = git_repo(second.path());
        let conn = h.conn.clone();
        let path = other.display().to_string();
        let other = h.block(async move {
            let created = conn.project_add(&path, false).await.unwrap();
            let snap = conn.project_list().await.unwrap();
            root_workspace(&snap, &created.id).unwrap().id.clone()
        });
        let mine = [terminal_in(&mut h, &root), terminal_in(&mut h, &root)];
        let kept = terminal_in(&mut h, &other);
        wait(&mut h, "deux terminaux comptés", |h| {
            live(h, &shell, &root) == Some(2) && live(h, &shell, &other) == Some(1)
        });

        sleep_space(&mut h, &shell, &root);
        wait(&mut h, "terminaux de l'espace tués", |h| {
            let list = h.list();
            mine.iter()
                .all(|id| list.iter().all(|t| t.terminal_id != *id))
        });
        let list = h.list();
        assert!(list.iter().all(|t| t.workspace_id != root), "{list:#?}");
        assert!(list.iter().any(|t| t.terminal_id == kept), "{list:#?}");
        wait(&mut h, "compte relu à 0", |h| {
            live(h, &shell, &root) == Some(0)
        });
        assert_eq!(live(&mut h, &shell, &other), Some(1));
    }

    /// L'espace mis en veille, affiché ensuite : état vide, aucun panneau mort ; ⌘T y ouvre un
    /// panneau.
    #[gpui::test]
    fn slept_space_reopens_empty(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, _, root)) = with_repo(cx, dir.path()) else {
            return;
        };
        // Premier affichage : le terminal du lancement.
        show(&mut h, &shell, &root);
        wait(&mut h, "terminal du lancement", |h| h.panes().len() == 1);
        wait(&mut h, "disposition écrite", |h| h.settled());
        let pane = h.panes()[0].clone();
        show(&mut h, &shell, "");
        wait(&mut h, "terminal compté", |h| {
            live(h, &shell, &root) == Some(1)
        });

        sleep_space(&mut h, &shell, &root);
        wait(&mut h, "compte relu à 0", |h| {
            live(h, &shell, &root) == Some(0)
        });
        // Non affiché, la disposition garde le panneau du terminal tué.
        let stored = h.stored(&format!("ws:{root}")).map(|t| t.panes().join(","));
        assert_eq!(stored, Some(pane), "disposition après la veille");
        show(&mut h, &shell, &root);
        wait(&mut h, "espace chargé", |h| {
            !h.ws().read_with(h.cx, |ws, _| ws.is_loading())
        });
        let (empty, creating) = h
            .ws()
            .read_with(h.cx, |ws, _| (ws.is_empty(), ws.creating()));
        assert!(empty && !creating, "état vide, aucun terminal du lancement");
        assert!(h.panes().is_empty(), "aucun panneau mort");
        h.cx.dispatch_action(NewTerminal);
        wait(&mut h, "panneau de ⌘T", |h| h.panes().len() == 1);
    }
}
