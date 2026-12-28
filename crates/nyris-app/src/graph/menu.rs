//! Menus du graphe et exécution de leurs gestes (spec J5 §5.11) : l'espace qui exécute est relu
//! (`git_status_get`) juste avant le plan ; confirmé s'il le faut ; « Annuler » après un geste journalisé.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, ClipboardItem, Context, Entity, IntoElement, ParentElement, Render,
    Styled, WeakEntity, Window, px,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{WindowExt as _, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::ClientError;

use super::GraphView;
use super::actions::{Act, Entry, ExecCtx, GraphAction, Op, Plan, WsInfo, plan, shown};
use crate::daemon_link::Link;
use crate::shell::Shell;
use crate::source_control::{
    RefFailed, RefThen, confirm, error_text, in_window, offer, ref_kind, ref_with, remote, toast,
    toast_if_journaled,
};

/// Espaces de l'emplacement de `space`, d'après le dernier instantané (`dirty` : résumé git, s'il est lu).
pub(crate) fn exec_ctx(space: &str, cx: &App) -> ExecCtx {
    let Some(link) = Link::global(cx) else {
        return ExecCtx::default();
    };
    let projects = link.read(cx).projects.read(cx);
    let Some(snap) = projects.snapshot() else {
        return ExecCtx::default();
    };
    let info = |w: &v1::Workspace| WsInfo {
        id: w.id.clone(),
        name: crate::sidebar::plan::label(w),
        branch: (!w.branch.is_empty() && !w.detached).then(|| format!("refs/heads/{}", w.branch)),
        dirty: w.git.as_ref().is_some_and(|g| g.dirty),
        changed: Vec::new(),
    };
    let live = |w: &&v1::Workspace| w.gone_at.is_none() && !w.checkout_id.is_empty();
    let Some(here) = snap.workspaces.iter().filter(live).find(|w| w.id == space) else {
        return ExecCtx::default();
    };
    let others = (snap.workspaces.iter().filter(live))
        .filter(|w| w.id != space && w.checkout_id == here.checkout_id)
        .map(info)
        .collect();
    ExecCtx {
        here: Some(info(here)),
        others,
    }
}

/// Constructeur du menu de la ligne choisie de `view` (clic droit, Maj-F10, touche menu).
pub(crate) fn builder(
    view: WeakEntity<GraphView>,
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
    move |menu, window, cx| {
        let entries = view
            .upgrade()
            .map(|v| v.read(cx).menu_entries(cx))
            .unwrap_or_default();
        add(menu, &entries, &view, window, cx)
    }
}

fn add(
    mut menu: PopupMenu,
    entries: &[Entry],
    view: &WeakEntity<GraphView>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    for e in entries {
        menu = match e {
            Entry::Item(label, act) => {
                let (view, act) = (view.clone(), act.clone());
                menu.item(
                    PopupMenuItem::new(label.clone())
                        .on_click(move |_, window, cx| run(view.clone(), act.clone(), window, cx)),
                )
            }
            Entry::Sub(label, sub) => {
                let (view, sub) = (view.clone(), sub.clone());
                menu.submenu(label.clone(), window, cx, move |m, window, cx| {
                    add(m, &sub, &view, window, cx)
                })
            }
        };
    }
    menu
}

/// Geste `act` d'une entrée de menu de la vue `view`.
pub(crate) fn run(view: WeakEntity<GraphView>, act: Act, window: &mut Window, cx: &mut App) {
    use GraphAction as A;
    match act {
        Act::Do(a) => execute(view, a, window, cx),
        Act::NameBranch(sha) => ask(
            "Créer une branche ici".into(),
            String::new(),
            false,
            "Créer",
            move |name, _, window, cx| {
                let a = A::BranchHere {
                    sha: sha.clone(),
                    name,
                };
                execute(view.clone(), a, window, cx)
            },
            window,
            cx,
        ),
        Act::NameTag(sha) => ask(
            "Créer un tag".into(),
            String::new(),
            true,
            "Créer",
            move |name, message, window, cx| {
                let a = A::TagHere {
                    sha: sha.clone(),
                    name,
                    message,
                };
                execute(view.clone(), a, window, cx)
            },
            window,
            cx,
        ),
        Act::Rename(full) => {
            let current = super::actions::rename_initial(&full);
            ask(
                format!("Renommer la branche {}", shown(&full)),
                current,
                false,
                "Renommer",
                move |new, _, window, cx| {
                    let a = A::BranchRename {
                        full: full.clone(),
                        new,
                    };
                    execute(view.clone(), a, window, cx)
                },
                window,
                cx,
            )
        }
        Act::NewSpace(sha) => new_space(&view, sha, window, cx),
        Act::CopySha(sha) => cx.write_to_clipboard(ClipboardItem::new_string(sha)),
        Act::CopyMessage(sha) => copy_message(&view, sha, cx),
        Act::Activate(ws) => {
            if let Some(shell) = shell_of(window, cx) {
                shell.update(cx, |s, cx| s.activate_workspace(&ws, true, window, cx));
            }
        }
        Act::Diff(sha) => {
            if let Some(space) = view.upgrade().map(|v| v.read(cx).space.clone()) {
                crate::diff::open_diff(super::detail::commit_diff(&space, &sha, None), cx);
            }
        }
        // Un geste : la page la lit aussitôt (vue `review`).
        Act::OpenReview(n, title) => {
            let space = space_of(&view, cx).unwrap_or_default();
            match crate::review::forge_of(&space, cx) {
                Some((project, forge)) => {
                    crate::review::page::open_page(&space, &project, &forge, n, &title, cx)
                }
                None => {
                    let text = crate::review::panel::NO_FORGE;
                    toast(Notification::info(text), text, cx)
                }
            }
        }
    }
}

/// Coquille de la fenêtre `window`.
fn shell_of(window: &Window, cx: &App) -> Option<Entity<Shell>> {
    let handle = window.window_handle();
    let shells = Link::global(cx)?.read(cx).shells();
    shells
        .into_iter()
        .find(|(_, h, _)| *h == handle)
        .map(|(.., s)| s)
}

fn space_of(view: &WeakEntity<GraphView>, cx: &App) -> Option<String> {
    Some(view.upgrade()?.read(cx).space.clone())
}

/// « Créer un espace ici » : le dialogue de J3c sur le projet de l'espace du graphe, base = `sha`.
fn new_space(view: &WeakEntity<GraphView>, sha: String, window: &mut Window, cx: &mut App) {
    let (Some(space), Some(shell)) = (space_of(view, cx), shell_of(window, cx)) else {
        return;
    };
    shell.update(cx, |s, cx| {
        let Some(conn) = crate::sidebar::project_conn(s, cx) else {
            return;
        };
        let supported = crate::sidebar::model::worktree_supported(&conn);
        let project = (s.projects.read(cx).snapshot())
            .and_then(|snap| snap.workspaces.iter().find(|w| w.id == space))
            .map(|w| w.project_id.clone());
        crate::sidebar::new_workspace::open(s, project, None, Some(sha), supported, window, cx)
    });
}

/// « Copier le message » : le message entier du commit `sha` (`git_commit_get`) au presse-papiers.
fn copy_message(view: &WeakEntity<GraphView>, sha: String, cx: &mut App) {
    let (Some(space), Some(conn)) = (
        space_of(view, cx),
        Link::global(cx).and_then(|l| l.read(cx).connection()),
    ) else {
        return crate::terminal::view::offline_hint(cx);
    };
    let req = v1::GitCommitGet {
        workspace_id: space,
        sha,
    };
    let task = crate::sidebar::call(cx, async move { conn.git_commit_get(req).await });
    cx.spawn(async move |cx| {
        let got = task.await;
        cx.update(|cx| match got {
            Ok(d) => cx.write_to_clipboard(ClipboardItem::new_string(d.message)),
            Err(e) => {
                let text = error_text(&e);
                toast(Notification::error(text.clone()), &text, cx);
            }
        });
    })
    .detach();
}

/// Geste `a` : l'espace du graphe relu (fichiers modifiés), le plan, puis sa suite.
fn execute(view: WeakEntity<GraphView>, a: GraphAction, window: &mut Window, cx: &mut App) {
    let (Some(space), Some(conn)) = (
        space_of(&view, cx),
        Link::global(cx).and_then(|l| l.read(cx).connection()),
    ) else {
        return crate::terminal::view::offline_hint(cx);
    };
    let s = space.clone();
    let task = crate::sidebar::call(cx, async move { conn.git_status_get(&s).await });
    window
        .spawn(cx, async move |cx| {
            let got = task.await;
            cx.update(|window, cx| {
                let status = match got {
                    Ok(status) => status,
                    Err(e) => {
                        let text = error_text(&e);
                        return toast(Notification::error(text.clone()), &text, cx);
                    }
                };
                let mut ctx = exec_ctx(&space, cx);
                if let Some(here) = &mut ctx.here {
                    // Non suivis : ni perdus par une réinitialisation dure, ni remisés.
                    here.changed = (status.entries.iter())
                        .filter(|e| e.x != "?")
                        .map(|e| e.path.clone())
                        .collect();
                    here.dirty = !here.changed.is_empty();
                }
                let p = plan(&a, &ctx);
                follow(view, a, p, window, cx)
            })
            .ok();
        })
        .detach();
}

/// Suite du plan `p` de `a` : refus dit ; espace sale : « Remiser puis continuer » ; sinon confirmé
/// s'il le faut, puis lancé.
fn follow(view: WeakEntity<GraphView>, a: GraphAction, p: Plan, window: &mut Window, cx: &mut App) {
    match p {
        Plan::Refuse(text) => toast(Notification::info(text.clone()), &text, cx),
        Plan::NeedsStash { workspace_id, then } => {
            let text = "Modifications locales non validées".to_owned();
            offer(
                text,
                "Remiser puis continuer",
                "graph-stash-continue",
                move |cx| {
                    let (v, a, then) = (view.clone(), a.clone(), then.clone());
                    let next: RefThen = Rc::new(move |_, cx| {
                        let (v, a, then) = (v.clone(), a.clone(), *then.clone());
                        in_window(cx, move |w, cx| follow(v, a, then, w, cx))
                    });
                    let stash = ref_kind(v1::GitRefKind::StashPush);
                    ref_with(&workspace_id, stash, next, None, cx)
                },
                cx,
            )
        }
        Plan::Run {
            workspace_id,
            pre,
            op,
            confirm: question,
        } => {
            let go = move |_: &mut Window, cx: &mut App| {
                launch(&view, &a, &workspace_id, pre.clone(), op.clone(), cx)
            };
            match question {
                Some(text) => {
                    let (title, description) = text.split_once('\n').unwrap_or((&text, ""));
                    let (title, description) = (title.to_owned(), description.to_owned());
                    confirm(window, cx, title, description, "Confirmer", go)
                }
                None => go(window, cx),
            }
        }
    }
}

/// `op` dans `ws`, après l'extraction `pre` ; l'espace noté pour ⌘Z.
fn launch(
    view: &WeakEntity<GraphView>,
    a: &GraphAction,
    ws: &str,
    pre: Option<v1::GitRefOp>,
    op: Op,
    cx: &mut App,
) {
    view.update(cx, |v, _| v.last_space = Some(ws.to_owned()))
        .ok();
    let failed = failed(view.clone(), a.clone());
    let (space, f) = (ws.to_owned(), failed.clone());
    let run: Rc<dyn Fn(&mut App)> = Rc::new(move |cx| match &op {
        Op::Ref(req) => {
            let s = space.clone();
            let then: RefThen = Rc::new(move |r, cx| toast_if_journaled(&s, &r, cx));
            ref_with(&space, req.clone(), then, Some(f.clone()), cx)
        }
        Op::Remote(r) => remote(&space, r.kind(), false, None, cx),
    });
    match pre {
        Some(pre) => ref_with(ws, pre, Rc::new(move |_, cx| run(cx)), Some(failed), cx),
        None => run(cx),
    }
}

/// Refus d'un geste du graphe : une branche non fusionnée demande une seconde confirmation (puis
/// `force`) ; l'approbation et la branche distante seule suivent le panneau ; le reste en toast (le
/// panneau peut montrer un autre espace).
fn failed(view: WeakEntity<GraphView>, a: GraphAction) -> RefFailed {
    Rc::new(move |e, cx| {
        let ClientError::Daemon(d) = e else {
            return false;
        };
        if let GraphAction::BranchDelete { full, force: false } = &a
            && d.code == "git_failed"
            && d.message.contains("not fully merged")
        {
            let forced = GraphAction::BranchDelete {
                full: full.clone(),
                force: true,
            };
            let v = view.clone();
            in_window(cx, move |w, cx| execute(v, forced, w, cx));
            return true;
        }
        if matches!(d.code.as_str(), "git_trust_required" | "remote_only_branch") {
            return false;
        }
        let text = error_text(e);
        toast(Notification::error(text.clone()), &text, cx);
        true
    })
}

/// Champs du dialogue d'un nom (et d'un message facultatif).
struct NameForm {
    name: Entity<InputState>,
    message: Option<Entity<InputState>>,
}

impl Render for NameForm {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap_2()
            .child(Input::new(&self.name))
            .children(self.message.as_ref().map(Input::new))
    }
}

/// Dialogue qui demande un nom (prérempli `initial`) et, `with_message`, un message facultatif (un tag
/// annoté ; vide : léger) ; « `ok` » ou Entrée lance `run`, rien sans nom.
fn ask(
    title: String,
    initial: String,
    with_message: bool,
    ok: &'static str,
    run: impl Fn(String, Option<String>, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let name = cx.new(|cx| InputState::new(window, cx).placeholder("Nom"));
    name.update(cx, |i, cx| i.set_value(initial, window, cx));
    let message = with_message.then(|| {
        cx.new(|cx| InputState::new(window, cx).placeholder("Message (tag annoté), facultatif"))
    });
    let form = cx.new(|_| NameForm {
        name: name.clone(),
        message: message.clone(),
    });
    let submit = {
        let name = name.clone();
        Rc::new(move |window: &mut Window, cx: &mut App| {
            let value = name.read(cx).value().trim().to_owned();
            if value.is_empty() {
                return;
            }
            let message = (message.as_ref())
                .map(|m| m.read(cx).value().trim().to_owned())
                .filter(|m| !m.is_empty());
            window.close_dialog(cx);
            run(value, message, window, cx);
        })
    };
    window.open_dialog(cx, move |dialog, _, _| {
        let (enter, click) = (submit.clone(), submit.clone());
        dialog
            .title(title.clone())
            .keyboard(true)
            .w(px(420.))
            .child(form.clone())
            .on_ok(move |_, window, cx| {
                enter(window, cx);
                false
            })
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("graph-name-cancel")
                            .label("Annuler")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("graph-name-ok")
                            .label(ok)
                            .on_click(move |_, window, cx| click(window, cx)),
                    ),
            )
    });
    name.update(cx, |i, cx| i.focus(window, cx));
}
