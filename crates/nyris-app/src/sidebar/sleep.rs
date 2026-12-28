//! Veille (J3d) : « Mettre en veille… » ferme, après confirmation, les terminaux d'un espace qui
//! n'est pas affiché. L'espace reste dans la barre (point « en veille ») ; affiché plus tard, il se
//! réveille comme tout espace sans terminal vivant : un shell neuf (comme Orca). Côté app seulement :
//! le démon n'a rien de neuf.

use std::collections::HashSet;
use std::io;
use std::time::Duration;

use gpui::{App, Context, Entity, Window};
use gpui_kit::component::notification::Notification;
use nyris_protocol::v1;
use nyris_runtime::client::ClientError;

use super::menu::{self, confirm, terminals_closed};
use super::model::ProjectsModel;
use super::plan::label;
use super::{call, error_text, project_conn};
use crate::menus::show_toast;
use crate::shell::Shell;

/// Attente d'un kill : le démon n'en borne pas la requête (seul le retrait d'un espace le fait).
const KILL_WAIT: Duration = Duration::from_secs(10);

/// L'espace `ws` peut-il être mis en veille, `shown` étant les espaces affichés par une fenêtre
/// quelconque (`Link::shown_spaces`) ? Le refus est le texte du toast.
pub(crate) fn can_sleep(ws: &v1::Workspace, shown: &HashSet<String>) -> Result<(), &'static str> {
    if ws.live_terminals == 0 {
        return Err("Aucun terminal ouvert dans cet espace");
    }
    if shown.contains(&ws.id) {
        return Err("L'espace affiché ne se met pas en veille");
    }
    Ok(())
}

/// `can_sleep` sur l'espace `id` lu à l'instant ; refusé : le toast. Espace parti : refusé sans
/// toast.
fn allowed(model: &Entity<ProjectsModel>, id: &str, cx: &mut App) -> bool {
    let shown = crate::daemon_link::Link::global(cx)
        .map(|link| link.read(cx).shown_spaces())
        .unwrap_or_default();
    let m = model.read(cx);
    let Some(ws) = m
        .snapshot()
        .and_then(|s| s.workspaces.iter().find(|w| w.id == id))
    else {
        return false;
    };
    match can_sleep(ws, &shown) {
        Ok(()) => true,
        Err(text) => {
            struct Refused;
            show_toast(Notification::warning(text).id::<Refused>(), cx);
            false
        }
    }
}

/// « Mettre l'espace en veille… » : l'espace visé ; refusé (`can_sleep`), un toast ; sinon, après
/// confirmation (et `can_sleep` revu), ses terminaux relus au démon et tués ensemble, sortis
/// compris (aucun panneau mort ne revient) ; un refus n'arrête pas les autres, un seul toast le dit.
pub(crate) fn sleep(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let Some(ws) = menu::space(shell, window, cx) else {
        return super::org::no_space(cx);
    };
    let model = shell.projects.clone();
    if !allowed(&model, &ws.id, cx) {
        return;
    }
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let title = format!("Mettre {} en veille ?", label(&ws));
    // Agents vivants de l'espace (J6c) : listés avant de confirmer.
    let agents = crate::agent_badge::AgentStates::global(cx)
        .and_then(|m| live_agents_line(&crate::attention::space_states(m.read(cx), &ws.id)));
    let description = match (terminals_closed(ws.live_terminals), agents) {
        (Some(t), Some(a)) => Some(format!("{t}\n{a}")),
        (t, a) => t.or(a),
    };
    confirm(
        window,
        cx,
        title,
        description,
        "Mettre en veille",
        move |cx| {
            // Affiché ou vidé entre l'ouverture du dialogue et la confirmation : rien de tué.
            if !allowed(&model, &ws.id, cx) {
                return;
            }
            let (conn, id) = (conn.clone(), ws.id.clone());
            let killed = call(cx, async move {
                let list = conn.terminal_list().await?;
                let ids = list.into_iter().filter(|t| t.workspace_id == id);
                let ids = ids.map(|t| t.terminal_id).collect();
                Ok(kill_all(ids, move |t| {
                    let conn = conn.clone();
                    async move {
                        let kill = tokio::time::timeout(KILL_WAIT, conn.terminal_kill(&t)).await;
                        killed(kill.unwrap_or_else(|_| {
                            let text = "le terminal ne répond pas";
                            Err(io::Error::new(io::ErrorKind::TimedOut, text).into())
                        }))
                    }
                })
                .await)
            });
            cx.spawn(async move |cx| {
                let e = match killed.await {
                    Ok(None) => return,
                    Ok(Some(e)) | Err(e) => e,
                };
                struct NotSlept;
                let toast = Notification::error(error_text(&e))
                    .title("Espace non mis en veille")
                    .id::<NotSlept>();
                cx.update(|cx| show_toast(toast, cx))
            })
            .detach();
        },
    );
}

/// « Agents vivants : Claude — Corriger le login, Codex » (titre de la session s'il y en a un) ;
/// `None` sans agent.
pub(crate) fn live_agents_line(states: &[&v1::AgentState]) -> Option<String> {
    let names: Vec<String> = states
        .iter()
        .filter(|s| crate::attention::model::is_agent(s))
        .map(|s| {
            let name = nyris_runtime::agents::find(&s.agent).map_or(s.agent.as_str(), |d| d.name);
            if s.title.is_empty() {
                name.to_owned()
            } else {
                format!("{name} — {}", s.title)
            }
        })
        .collect();
    (!names.is_empty()).then(|| format!("Agents vivants : {}", names.join(", ")))
}

/// `kill` sur chaque terminal, tous en même temps (sur Tokio) : un pty-host bloqué ne retarde pas
/// les autres. Attend la fin de tous (chacun borné par `KILL_WAIT` à l'appel) ; rend le premier
/// refus, une tâche en panique ou annulée comprise (son terminal vit peut-être encore).
async fn kill_all<E, F>(ids: Vec<String>, kill: impl Fn(String) -> F) -> Option<E>
where
    F: Future<Output = Result<(), E>> + Send + 'static,
    E: From<io::Error> + Send + 'static,
{
    let mut kills: tokio::task::JoinSet<_> = ids.into_iter().map(kill).collect();
    let mut refused = None;
    while let Some(done) = kills.join_next().await {
        match done {
            Ok(Ok(())) => {}
            Ok(Err(e)) => _ = refused.get_or_insert(e),
            Err(_) => {
                // Le texte de tokio (« task panicked ») est en anglais.
                let text = "arrêt du terminal interrompu";
                _ = refused.get_or_insert(io::Error::other(text).into());
            }
        }
    }
    refused
}

/// Issue d'un kill : un terminal déjà parti (`not_found`, oublié entre la liste et le kill) est ce
/// que la veille voulait.
fn killed(r: Result<(), ClientError>) -> Result<(), ClientError> {
    match r {
        Err(ClientError::Daemon(e)) if e.code == "not_found" => Ok(()),
        r => r,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar::org::{Item, workspace_items};
    use crate::sidebar::plan::fixture;

    fn space(snap: &v1::ProjectSnapshot, id: &str) -> v1::Workspace {
        snap.workspaces.iter().find(|w| w.id == id).unwrap().clone()
    }

    fn shown(ids: &[&str]) -> HashSet<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    /// `a` ne finit qu'une fois `b` tué : en série, jamais ; en même temps, tout de suite. Le refus de
    /// `b` est rendu.
    #[tokio::test]
    async fn kills_run_concurrently() {
        let b_done = std::sync::Arc::new(tokio::sync::Notify::new());
        let kill = move |id: String| {
            let b_done = b_done.clone();
            async move {
                if id == "a" {
                    b_done.notified().await;
                    Ok(())
                } else {
                    b_done.notify_one();
                    Err(io::Error::other(id))
                }
            }
        };
        let ids = vec!["a".to_string(), "b".to_string()];
        let all = tokio::time::timeout(std::time::Duration::from_secs(10), kill_all(ids, kill));
        let refused = all.await.expect("un kill bloqué retarde les autres");
        assert_eq!(refused.map(|e| e.to_string()), Some("b".into()));
    }

    /// Une tâche de kill qui panique : son terminal vit peut-être encore, c'est un refus (T12 M4).
    #[tokio::test]
    async fn panicked_kill_is_a_refusal() {
        let kill = |id: String| async move {
            if id == "p" {
                panic!("kill en panique");
            }
            Ok::<(), io::Error>(())
        };
        let refused = kill_all(vec!["a".into(), "p".into()], kill).await;
        let text = refused.expect("panique tue").to_string();
        assert_eq!(text, "arrêt du terminal interrompu");
    }

    /// Terminal parti entre la liste et le kill (`not_found`) : la veille voulait ça, pas d'erreur
    /// (sinon « Dossier introuvable »). Un autre refus reste un refus.
    #[test]
    fn confirm_lists_live_agents() {
        let claude = v1::AgentState {
            agent: "claude".into(),
            status: v1::AgentStatus::Working as i32,
            title: "Corriger le login".into(),
            ..Default::default()
        };
        let codex = v1::AgentState {
            agent: "codex".into(),
            status: v1::AgentStatus::Idle as i32,
            ..Default::default()
        };
        let notice = v1::AgentState {
            notice: "x".into(),
            ..Default::default()
        };
        assert_eq!(
            live_agents_line(&[&claude]).as_deref(),
            Some("Agents vivants : Claude — Corriger le login")
        );
        assert_eq!(
            live_agents_line(&[&claude, &codex, &notice]).as_deref(),
            Some("Agents vivants : Claude — Corriger le login, Codex")
        );
        assert_eq!(live_agents_line(&[&notice]), None);
    }

    #[test]
    fn terminal_gone_counts_as_killed() {
        let daemon = |code: &str| {
            Err(nyris_runtime::client::ClientError::Daemon(v1::Error {
                code: code.into(),
                message: String::new(),
            }))
        };
        assert!(killed(daemon("not_found")).is_ok());
        assert!(killed(daemon("busy")).is_err());
    }

    #[test]
    fn shown_space_refused() {
        let snap = fixture();
        let w2 = space(&snap, "w2");
        assert_eq!(
            can_sleep(&w2, &shown(&["w2"])),
            Err("L'espace affiché ne se met pas en veille")
        );
        assert_eq!(can_sleep(&w2, &shown(&["feat-a"])), Ok(()));
    }

    #[test]
    fn no_terminal_refused() {
        let snap = fixture();
        let zeta = space(&snap, "Zeta");
        let text = Err("Aucun terminal ouvert dans cet espace");
        assert_eq!(can_sleep(&zeta, &shown(&["w2"])), text);
        // Sans terminal et affiché : c'est l'absence de terminal qui est dite.
        assert_eq!(can_sleep(&zeta, &shown(&["Zeta"])), text);
    }

    /// `feat-a` (1 terminal) quand `w2` est affiché : oui ; `w2` (affiché) et `Zeta` (0) : non.
    #[test]
    fn menu_offers_sleep_only_when_allowed() {
        let snap = fixture();
        let offers = |id: &str| {
            workspace_items(&space(&snap, id), &snap, &shown(&["w2"])).contains(&Item::Sleep)
        };
        assert!(offers("feat-a"));
        assert!(!offers("w2"));
        assert!(!offers("Zeta"));
        assert_eq!(Item::Sleep.label(), "Mettre en veille…");
    }

    /// C2 : deux fenêtres montrent `feat-a` et `w2` : ni l'un ni l'autre ne se met en veille, quelle
    /// que soit la fenêtre qui le demande (l'ensemble est celui de l'app).
    #[test]
    fn sleep_refused_for_space_shown_by_any_window() {
        let snap = fixture();
        let both = shown(&["feat-a", "w2"]);
        for id in ["feat-a", "w2"] {
            assert_eq!(
                can_sleep(&space(&snap, id), &both),
                Err("L'espace affiché ne se met pas en veille")
            );
            assert!(!workspace_items(&space(&snap, id), &snap, &both).contains(&Item::Sleep));
        }
    }
}

#[cfg(all(test, unix))]
mod daemon_tests {
    use gpui::{Entity, TestAppContext};

    use super::*;
    use crate::commands::SleepWorkspace;
    use crate::sidebar::root_workspace;
    use crate::sidebar::view::daemon_tests::with_repo;
    use crate::test_support::{Harness, git_repo, wait};
    use nyris_runtime::layout;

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

    /// Terminaux du démon dans l'espace `ws`.
    fn in_space(h: &mut Harness, ws: &str) -> Vec<v1::TerminalInfo> {
        h.list()
            .into_iter()
            .filter(|t| t.workspace_id == ws)
            .collect()
    }

    /// L'espace mis en veille, affiché ensuite : il se réveille comme Orca, un seul shell neuf,
    /// vivant, et aucun des anciens.
    #[gpui::test]
    fn slept_space_wakes_with_one_fresh_shell(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, _, root)) = with_repo(cx, dir.path()) else {
            return;
        };
        // Premier affichage : le terminal du lancement.
        show(&mut h, &shell, &root);
        wait(&mut h, "terminal du lancement", |h| h.panes().len() == 1);
        wait(&mut h, "disposition écrite", |h| h.settled());
        let old = h.panes()[0].clone();
        show(&mut h, &shell, "");
        wait(&mut h, "terminal compté", |h| {
            live(h, &shell, &root) == Some(1)
        });

        sleep_space(&mut h, &shell, &root);
        wait(&mut h, "compte relu à 0", |h| {
            live(h, &shell, &root) == Some(0)
        });
        show(&mut h, &shell, &root);
        wait(&mut h, "un shell neuf", |h| {
            h.panes().len() == 1 && h.panes()[0] != old
        });
        wait(&mut h, "disposition écrite", |h| h.settled());
        let pane = h.panes()[0].clone();
        let list = in_space(&mut h, &root);
        assert_eq!(list.len(), 1, "{list:#?}");
        assert_eq!(list[0].terminal_id, pane);
        assert!(!list[0].exited, "{list:#?}");
    }

    /// Garde de J2 (§2, « jamais d'écran vide ») : un espace dont les panneaux enregistrés ont
    /// tous perdu leur terminal, sans veille, s'affiche avec un terminal.
    #[gpui::test]
    fn lost_space_terminals_relaunch(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let Some((mut h, shell, _, root)) = with_repo(cx, dir.path()) else {
            return;
        };
        let (conn, name) = (h.conn.clone(), layout::workspace_layout(&root));
        let tree = layout::to_json(&layout::add_pane(None, "terminal-perdu"));
        h.block(async move { conn.layout_set_in(&name, &tree, None).await })
            .unwrap();
        show(&mut h, &shell, &root);
        wait(&mut h, "un terminal", |h| {
            h.panes().len() == 1 && h.panes()[0] != "terminal-perdu"
        });
        let pane = h.panes()[0].clone();
        assert!(
            in_space(&mut h, &root)
                .iter()
                .any(|t| t.terminal_id == pane)
        );
    }
}
