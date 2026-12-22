//! « Supprimer l'espace » (spec J3 §5.7) : l'état lu par le démon (`DeleteCheck`), sa confirmation,
//! puis l'issue de l'opération (archive en échec, branche gardée, commits sauvés). Rien n'est forcé
//! que l'utilisateur n'ait vu : `force` part seulement si l'état montré était sale, et l'archive
//! seulement avec l'empreinte du script montré.
//!
//! Enchaînement (checkout principal et dossier à part, vérification, confirmation passée si le
//! réglage le dit et que rien n'est perdu) d'après Orca (MIT, « Copyright (c) 2026 Lovecast Inc. ») :
//! `src/renderer/src/components/sidebar/workspace-actions/deletion/delete-worktree-flow.ts`.

use std::sync::Arc;

use gpui::{
    AnyWindowHandle, App, AppContext, Context, Task, WeakEntity, Window, div, prelude::*, px,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::{DialogFooter, DialogId};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, WindowExt as _, v_flex};
use nyris_protocol::v1;
use nyris_protocol::v1::operation_done::Outcome;
use nyris_runtime::client::{ClientError, Connection};
use serde_json::{Map, Value};

use super::operations::{self, Claim};
use super::pending::deletion;
use super::trust::{self, Script, TrustChoice, enter_presses_the_button, visible};
use super::{call, error_text, menu, model, plan, project_conn};
use crate::menus::{AppSettings, save_settings, show_toast};
use crate::settings::Settings;
use crate::shell::Shell;

/// Fichiers modifiés que le démon liste, au plus.
const FILES: usize = 50;

/// Espace à supprimer, et de quoi le demander.
#[derive(Clone)]
struct Target {
    shell: WeakEntity<Shell>,
    conn: Arc<Connection>,
    ws: v1::Workspace,
}

/// ⌘⇧⌫, palette et menu : l'espace visé ; rien sur un projet.
pub fn delete_target(shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    if let Some(ws) = menu::space(shell, window, cx) {
        delete_workspace(shell, &ws.id, false, window, cx);
    }
}

/// Supprime l'espace `id` après confirmation : un worktree par son dialogue, la racine d'un projet
/// (ou un checkout principal) en retirant le projet, un dossier ou un espace disparu en l'oubliant.
/// `ask` : toujours par le dialogue (touche seule, « Réessayer ») ; sinon le réglage « Ne plus
/// demander » le passe quand rien ne serait perdu (C11).
pub fn delete_workspace(
    shell: &Shell,
    id: &str,
    ask: bool,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    if window.has_active_dialog(cx) {
        return;
    }
    let Some(snap) = shell.projects.read(cx).snapshot() else {
        return;
    };
    let Some(ws) = snap.workspaces.iter().find(|w| w.id == id).cloned() else {
        return;
    };
    if ws.kind == "main" || menu::is_project_root(&ws, snap) {
        return leave("main", shell, ws, window, cx);
    }
    if ws.kind == "folder" || ws.gone_at.is_some() {
        return leave("folder", shell, ws, window, cx);
    }
    if deletion(snap, id).is_some_and(|op| op.error.is_none()) {
        // Déjà en route : la carte le montre.
        return;
    }
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    if !model::worktree_supported(&conn) {
        operations::unavailable(cx);
        return;
    }
    let target = Target {
        shell: cx.weak_entity(),
        conn,
        ws,
    };
    if ask || confirms(cx) {
        show(target, None, window, cx);
    } else {
        delete_quietly(target, window, cx);
    }
}

/// Modes de `DeleteCheck` qui ne se suppriment pas (`leave`).
fn stays(mode: &str) -> bool {
    matches!(mode, "main" | "folder")
}

/// Ni un checkout principal ni un dossier ne se suppriment : le projet se retire, l'espace s'oublie
/// (confirmations de J3b), et le dossier reste sur le disque.
fn leave(
    mode: &str,
    shell: &Shell,
    ws: v1::Workspace,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    if mode == "folder" {
        return menu::forget_space(shell, ws, window, cx);
    }
    let snap = shell.projects.read(cx).snapshot();
    let project = snap.and_then(|s| s.projects.iter().find(|p| p.id == ws.project_id));
    if let Some(p) = project.cloned() {
        menu::remove(shell, p, window, cx);
    }
}

/// `workspaces.confirm_delete` ; vrai par défaut.
fn confirms(cx: &App) -> bool {
    let settings = cx.try_global::<AppSettings>().map(|s| &s.settings);
    let table = settings.and_then(|s| s.root_value("workspaces"));
    table.and_then(|t| t.get("confirm_delete")) != Some(&Value::Bool(false))
}

/// « Ne plus demander » : `workspaces.confirm_delete` à faux, en mémoire et dans `settings.json`.
fn stop_asking(cx: &mut App) {
    fn edit(s: &mut Settings) {
        let mut table = match s.root_value("workspaces") {
            Some(Value::Object(table)) => table.clone(),
            _ => Map::new(),
        };
        table.insert("confirm_delete".into(), Value::Bool(false));
        s.set_root_value("workspaces", Value::Object(table));
    }
    if !cx.has_global::<AppSettings>() {
        return;
    }
    let state = cx.global_mut::<AppSettings>();
    edit(&mut state.settings);
    let path = state.path.clone();
    if let Some(message) = path.and_then(|path| save_settings(&path, edit).err()) {
        tracing::error!("{message}");
        show_toast(
            Notification::error(message).title("Réglage non enregistré"),
            cx,
        );
    }
}

/// Sans dialogue si l'état lu est propre ; sinon le dialogue, sur cet état.
fn delete_quietly(target: Target, window: &mut Window, cx: &mut App) {
    window
        .spawn(cx, async move |cx| {
            let check = check(&target, cx).await;
            let sent = cx.update(|window, cx| match check {
                Ok(c) if c.mode == "worktree" && !c.dirty => {
                    let branch = c.branch;
                    let req = v1::WorkspaceDelete {
                        workspace_id: target.ws.id.clone(),
                        ..Default::default()
                    };
                    Some(launch(&target, branch, req, None, window, cx))
                }
                // Un autre dialogue ouvert pendant la lecture : il garde la place.
                Ok(_) if window.has_active_dialog(cx) => None,
                Ok(c) if stays(&c.mode) => {
                    let (shell, ws) = (target.shell, target.ws);
                    shell
                        .update(cx, |s, cx| leave(&c.mode, s, ws, window, cx))
                        .ok();
                    None
                }
                Ok(c) => {
                    show(target, Some(c), window, cx);
                    None
                }
                Err(e) => Some(Task::ready(Err(e))),
            });
            if let Ok(Some(sent)) = sent
                && let Err(e) = sent.await
            {
                cx.update(|_, cx| not_deleted(&e, cx)).ok();
            }
        })
        .detach();
}

fn not_deleted(e: &ClientError, cx: &mut App) {
    show_toast(
        Notification::error(error_text(e)).title("Espace non supprimé"),
        cx,
    );
}

fn check(target: &Target, cx: &impl AppContext) -> Task<Result<v1::DeleteCheck, ClientError>> {
    let (conn, id) = (target.conn.clone(), target.ws.id.clone());
    call(cx, async move { conn.workspace_delete_check(&id).await })
}

/// Envoie `req` (la confiance `trust` d'abord : refusée, rien n'est supprimé) et réclame l'issue ;
/// acceptée, l'échec précédent de cet espace, que sa carte montrait, est fermé.
fn launch(
    target: &Target,
    branch: String,
    req: v1::WorkspaceDelete,
    trust: Option<v1::HookTrust>,
    window: &mut Window,
    cx: &mut App,
) -> Task<Result<(), ClientError>> {
    let (target, handle) = (target.clone(), window.window_handle());
    // Relevés avant l'envoi : la nouvelle opération peut paraître avant la réponse.
    let failed: Vec<String> = target
        .shell
        .upgrade()
        .and_then(|s| {
            let snap = s.read(cx).projects.read(cx).snapshot()?;
            let old = |op: &&v1::Operation| {
                op.kind == "delete" && op.workspace_id == req.workspace_id && op.error.is_some()
            };
            let ops = snap.operations.iter().filter(old);
            Some(ops.map(|op| op.op_id.clone()).collect())
        })
        .unwrap_or_default();
    window.spawn(cx, async move |cx| {
        let (conn, sent) = (target.conn.clone(), req.clone());
        let op_id = call(cx, async move {
            if let Some(trust) = trust {
                conn.hook_trust(trust).await?;
            }
            conn.workspace_delete(sent).await
        })
        .await?;
        let shell = target.shell.clone();
        shell
            .update(cx, |s, cx| {
                for old in failed {
                    let conn = target.conn.clone();
                    call(cx, async move { conn.operation_cancel(&old).await }).detach();
                }
                let then = finish(target, branch, req, handle);
                s.projects.update(cx, |m, cx| m.claim(&op_id, then, cx))
            })
            .ok();
        Ok(())
    })
}

/// Issue d'une suppression lancée ici. Un échec se lit sur la carte (« Réessayer », « Fermer ») ;
/// celui du script d'archive a son dialogue, sauf si un autre est ouvert.
fn finish(
    target: Target,
    branch: String,
    req: v1::WorkspaceDelete,
    window: AnyWindowHandle,
) -> Claim {
    Box::new(move |done, cx| match done.outcome {
        Some(Outcome::Result(result)) => {
            let title = "Espace supprimé, avec des avertissements";
            operations::warnings_toast(title, &result.warnings, cx);
            if result.branch_kept {
                branch_toast(&target, branch, cx);
            }
            if !result.saved_branch.is_empty() {
                let text = format!("Commits sauvés dans {}", result.saved_branch);
                show_toast(Notification::info(text).autohide(false), cx);
            }
        }
        Some(Outcome::Error(e)) if e.code == "archive_hook_failed" => {
            window
                .update(cx, |_, window, cx| {
                    if !window.has_active_dialog(cx) {
                        archive_failed(target, branch, req, &e.message, window, cx);
                    }
                })
                .ok();
        }
        _ => {}
    })
}

/// « Espace supprimé, branche gardée » et « Supprimer la branche ».
fn branch_toast(target: &Target, branch: String, cx: &mut App) {
    struct BranchKept;
    let (conn, project) = (target.conn.clone(), target.ws.project_id.clone());
    let toast = Notification::info(branch.clone())
        .title("Espace supprimé, branche gardée")
        .id1::<BranchKept>(gpui::SharedString::from(target.ws.id.clone()))
        .when(!branch.is_empty(), |toast| {
            toast.action(move |_, _, cx| {
                let (conn, project, branch) = (conn.clone(), project.clone(), branch.clone());
                let note = cx.entity().downgrade();
                Button::new("delete-branch")
                    .label("Supprimer la branche")
                    .debug_selector(|| "delete-branch".into())
                    .on_click(move |_, window, cx| {
                        let (conn, project) = (conn.clone(), project.clone());
                        let (name, done) = (branch.clone(), format!("Branche {branch} supprimée"));
                        menu::request(
                            cx,
                            async move { conn.branch_delete(&project, &name).await },
                            |cx| show_toast(Notification::info(done), cx),
                        );
                        note.update(cx, |n, cx| n.dismiss(window, cx)).ok();
                    })
            })
        });
    show_toast(toast, cx);
}

/// « Le script d'archive a échoué » : sa sortie, et « Supprimer quand même », qui renvoie `req` en
/// passant outre l'archive seulement.
fn archive_failed(
    target: Target,
    branch: String,
    req: v1::WorkspaceDelete,
    output: &str,
    window: &mut Window,
    cx: &mut App,
) {
    let output = Script::view(None, output, cx);
    let name = plan::label(&target.ws);
    window.open_dialog(cx, move |dialog, _, _| {
        let (target, branch, req) = (target.clone(), branch.clone(), req.clone());
        dialog
            .title("Le script d'archive a échoué")
            .keyboard(true)
            .w(px(640.))
            .child(div().text_sm().child(format!("{name} n'est pas supprimé.")))
            .child(output.clone())
            .on_ok(enter_presses_the_button)
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("delete-anyway-cancel")
                            .label("Annuler")
                            .debug_selector(|| "delete-anyway-cancel".into())
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("delete-anyway")
                            .label("Supprimer quand même")
                            .danger()
                            .debug_selector(|| "delete-anyway".into())
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                let req = v1::WorkspaceDelete {
                                    ignore_archive_failure: true,
                                    ..req.clone()
                                };
                                let sent = launch(&target, branch.clone(), req, None, window, cx);
                                cx.spawn(async move |cx| {
                                    if let Err(e) = sent.await {
                                        cx.update(|cx| not_deleted(&e, cx));
                                    }
                                })
                                .detach();
                            }),
                    ),
            )
    });
}

/// Ouvre « Supprimer l'espace » sur l'état `known`, ou le lit (« Vérification… »).
fn show(target: Target, known: Option<v1::DeleteCheck>, window: &mut Window, cx: &mut App) {
    let load = known.is_none();
    let view = cx.new(|_| DeleteSpace {
        target,
        check: known,
        unread: false,
        approval: None,
        dont_ask: false,
        busy: false,
        error: None,
        dialog: None,
        closed: false,
    });
    #[cfg(test)]
    tests::OPEN.with(|c| *c.borrow_mut() = Some(view.clone()));
    let opened = view.clone();
    let id = window.open_dialog(cx, move |dialog, _, cx| {
        let v = view.read(cx);
        let (label, busy, ready) = (v.ok_label(), v.busy, v.check.is_some());
        let (submit, cancel, closed) = (view.clone(), view.clone(), view.clone());
        dialog
            .title("Supprimer l'espace")
            .keyboard(true)
            .w(px(520.))
            .child(view.clone())
            .on_ok(enter_presses_the_button)
            .on_close(move |_, _, cx| closed.update(cx, |v, _| v.closed = true))
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("delete-cancel")
                            .label("Annuler")
                            .debug_selector(|| "delete-cancel".into())
                            .on_click(move |_, window, cx| {
                                // `close_dialog` n'appelle pas `on_close`.
                                cancel.update(cx, |v, _| v.closed = true);
                                window.close_dialog(cx)
                            }),
                    )
                    .child(
                        Button::new("delete-confirm")
                            .label(label)
                            .danger()
                            .disabled(!ready)
                            .loading(busy)
                            .debug_selector(|| "delete-confirm".into())
                            .on_click(move |_, window, cx| {
                                submit.update(cx, |v, cx| v.submit(window, cx))
                            }),
                    ),
            )
    });
    opened.update(cx, |v, cx| {
        v.dialog = Some(id);
        if load {
            v.load(window, cx);
        }
    });
}

/// Contenu du dialogue.
pub(crate) struct DeleteSpace {
    target: Target,
    /// État montré ; `None` pendant la vérification.
    check: Option<v1::DeleteCheck>,
    /// La vérification a échoué.
    unread: bool,
    /// Archive de `check` approuvée ici ; vrai : pour tout le projet.
    approval: Option<bool>,
    dont_ask: bool,
    busy: bool,
    error: Option<String>,
    dialog: Option<DialogId>,
    closed: bool,
}

impl DeleteSpace {
    /// Lit l'état ; ce qui valait pour le précédent (approbation, « Ne plus demander ») tombe.
    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.check = None;
        self.unread = false;
        self.approval = None;
        self.dont_ask = false;
        let read = check(&self.target, cx);
        cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            this.update_in(cx, |v, window, cx| v.checked(read, window, cx))
                .ok();
        })
        .detach();
    }

    fn checked(
        &mut self,
        read: Result<v1::DeleteCheck, ClientError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.closed {
            return;
        }
        match read {
            // Le démon voit un checkout principal ou un dossier là où l'instantané n'en disait rien.
            Ok(c) if stays(&c.mode) => {
                self.close(window, cx);
                let ws = self.target.ws.clone();
                let shell = self.target.shell.clone();
                shell
                    .update(cx, |s, cx| leave(&c.mode, s, ws, window, cx))
                    .ok();
            }
            Ok(c) => self.check = Some(c),
            Err(e) => {
                self.unread = true;
                self.error = Some(error_text(&e));
            }
        }
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.closed = true;
        if let Some(id) = self.dialog {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn dirty(&self) -> bool {
        self.check.as_ref().is_some_and(|c| c.dirty)
    }

    fn ok_label(&self) -> &'static str {
        if self.dirty() { "Forcer" } else { "Supprimer" }
    }

    fn state_text(&self) -> &'static str {
        match &self.check {
            None if self.unread => "État inconnu",
            None => "Vérification…",
            Some(c) if c.dirty => "Les changements non commités seront perdus",
            Some(_) => "Aucun changement non commité",
        }
    }

    /// Fichiers modifiés ; à la borne du démon, la liste dit qu'elle peut être incomplète.
    fn files(&self) -> Vec<String> {
        let files = self.check.iter().flat_map(|c| &c.dirty_files);
        let mut files: Vec<String> = files.map(|f| visible(f).0).collect();
        if files.len() >= FILES {
            files.push(format!("… ({FILES} fichiers au plus)"));
        }
        files
    }

    /// Le script d'archive ne tournera pas faute d'approbation.
    fn unapproved(&self) -> bool {
        self.approval.is_none()
            && self
                .check
                .as_ref()
                .is_some_and(|c| !c.archive_script.trim().is_empty() && !c.archive_trusted)
    }

    fn archive_text(&self) -> Option<&'static str> {
        let c = self.check.as_ref()?;
        if c.archive_script.trim().is_empty() {
            None
        } else if self.unapproved() {
            Some("Le script d'archive n'est pas approuvé : il ne sera pas exécuté")
        } else {
            Some("Le script d'archive sera exécuté avant la suppression")
        }
    }

    /// « Approuver et exécuter » : l'invite montre le script ; la suppression, elle, se confirme
    /// encore.
    fn approve(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.check.clone() else {
            return;
        };
        let view = cx.weak_entity();
        let hash = c.archive_hash.clone();
        let on = move |choice, _: &mut Window, cx: &mut App| {
            view.update(cx, |v, cx| {
                // L'état a pu être relu sous l'invite : l'approbation vaut pour le script montré.
                let same = v.check.as_ref().is_some_and(|c| c.archive_hash == hash);
                v.approval = match choice {
                    TrustChoice::Skip => None,
                    choice => same.then_some(choice == TrustChoice::Always),
                };
                cx.notify();
            })
            .ok();
        };
        let (file, script) = (&c.archive_file, &c.archive_script);
        trust::prompt(file, "archive", script, &c.archive_hash, on, window, cx);
    }

    /// « Supprimer » ou « Forcer » : lancée, le dialogue se ferme ; refusée, l'erreur s'y lit.
    /// Changé depuis la vérification (`dirty_worktree`) : l'état est relu, rien n'est forcé.
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.check.clone() else {
            return;
        };
        if self.busy || self.closed {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let req = v1::WorkspaceDelete {
            workspace_id: self.target.ws.id.clone(),
            force: c.dirty,
            ignore_archive_failure: false,
            approved_archive_hash: self
                .approval
                .map(|_| c.archive_hash.clone())
                .unwrap_or_default(),
        };
        let trust = (self.approval == Some(true)).then(|| v1::HookTrust {
            project_id: self.target.ws.project_id.clone(),
            file: c.archive_file,
            kind: "archive".into(),
            hash: c.archive_hash,
            always: true,
        });
        let dont_ask = self.dont_ask && !c.dirty;
        let sent = launch(&self.target, c.branch, req, trust, window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let sent = sent.await;
            cx.update(|window, cx| {
                if sent.is_ok() && dont_ask {
                    stop_asking(cx);
                }
                let open = this.update(cx, |v, cx| {
                    if !v.closed {
                        v.answered(&sent, window, cx);
                    }
                    !v.closed
                });
                if let (Ok(false) | Err(_), Err(e)) = (open, &sent) {
                    not_deleted(e, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn answered(
        &mut self,
        sent: &Result<(), ClientError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = false;
        match sent {
            Ok(()) => self.close(window, cx),
            Err(e) => {
                self.error = Some(error_text(e));
                if matches!(e, ClientError::Daemon(d) if d.code == "dirty_worktree") {
                    self.load(window, cx);
                }
            }
        }
        cx.notify();
    }
}

impl Render for DeleteSpace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, danger) = (theme.muted_foreground, theme.danger);
        let mono = theme.mono_font_family.clone();
        let ws = &self.target.ws;
        let path = match &self.check {
            Some(c) if !c.path.is_empty() => &c.path,
            _ => &ws.path,
        };
        let files = self.files();
        let live = self.check.as_ref().map_or(0, |c| c.live_terminals);
        let clean = self.check.is_some() && !self.dirty();
        v_flex()
            .key_context("ProjectDialog")
            .gap_2()
            .child(div().child(plan::label(ws)))
            .child(div().text_sm().text_color(muted).child(visible(path).0))
            .child(
                div()
                    .debug_selector(|| "delete-state".into())
                    .text_sm()
                    .when(self.dirty(), |d| d.text_color(danger))
                    .child(self.state_text()),
            )
            .when(!files.is_empty(), |c| {
                c.child(
                    v_flex()
                        .id("delete-files")
                        .debug_selector(|| "delete-files".into())
                        .max_h(px(160.))
                        .overflow_y_scroll()
                        .pl_2()
                        .text_xs()
                        .font_family(mono)
                        .children(files.into_iter().map(|f| div().flex_shrink_0().child(f))),
                )
            })
            .children(menu::terminals_closed(live).map(|text| {
                div()
                    .debug_selector(|| "delete-terminals".into())
                    .text_sm()
                    .child(text)
            }))
            .children(
                self.archive_text()
                    .map(|text| div().text_sm().text_color(muted).child(text)),
            )
            .when(self.unapproved(), |c| {
                c.child(
                    Button::new("delete-archive-approve")
                        .label("Approuver et exécuter")
                        .debug_selector(|| "delete-archive-approve".into())
                        .on_click(cx.listener(|v, _, window, cx| v.approve(window, cx))),
                )
            })
            .children(self.error.clone().map(|error| {
                div()
                    .debug_selector(|| "delete-error".into())
                    .text_sm()
                    .text_color(danger)
                    .child(error)
            }))
            .when(clean, |c| {
                c.child(
                    div().debug_selector(|| "delete-dont-ask".into()).child(
                        Checkbox::new("delete-dont-ask")
                            .label("Ne plus demander")
                            .checked(self.dont_ask)
                            .on_click(cx.listener(|v, checked: &bool, _, cx| {
                                v.dont_ask = *checked;
                                cx.notify();
                            })),
                    ),
                )
            })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;

    use gpui::{Entity, TestAppContext, VisualTestContext};
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response::Result as Reply;

    use super::*;
    use crate::commands::DeleteWorkspace;
    use crate::sidebar::new_workspace::tests::{
        Asked, WORKTREE, click, click_toast, dialog_open, fake_with, frame, press, refusal,
        round_trip, shell_on, toasts, wait_for,
    };
    use crate::sidebar::{plan, trust};

    thread_local! {
        /// Dernier dialogue de suppression ouvert.
        pub(crate) static OPEN: RefCell<Option<Entity<DeleteSpace>>> = const { RefCell::new(None) };
    }

    fn opened() -> Entity<DeleteSpace> {
        OPEN.with(|c| c.borrow().clone()).expect("dialogue")
    }

    fn clean() -> v1::DeleteCheck {
        v1::DeleteCheck {
            mode: "worktree".into(),
            path: "/r/w10".into(),
            branch: "evan/w10".into(),
            ..Default::default()
        }
    }

    fn dirty() -> v1::DeleteCheck {
        v1::DeleteCheck {
            dirty: true,
            dirty_files: vec!["src/a.rs".into(), "b\u{202e}.txt".into()],
            live_terminals: 2,
            ..clean()
        }
    }

    /// Archive du dépôt pas encore approuvée.
    fn untrusted_archive() -> v1::DeleteCheck {
        v1::DeleteCheck {
            archive_script: "rm -rf dist".into(),
            archive_hash: trust::tests::HASH.into(),
            archive_file: "orca.yaml".into(),
            ..clean()
        }
    }

    /// Faux démon qui rend `check`, et lance chaque suppression sous `op-<n>`.
    fn daemon(
        cx: &mut TestAppContext,
        check: impl Fn() -> v1::DeleteCheck + Send + 'static,
    ) -> (Arc<Connection>, tempfile::TempDir, Asked) {
        let started = std::sync::atomic::AtomicUsize::new(0);
        fake_with(cx, &WORKTREE, move |m| match m {
            Method::WorkspaceDeleteCheck(c) if c.workspace_id != "fin" => {
                Some(Reply::DeleteCheck(check()))
            }
            Method::WorkspaceDelete(_) => {
                let n = started.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                Some(Reply::OperationStarted(v1::OperationStarted {
                    op_id: format!("op-{n}"),
                }))
            }
            _ => None,
        })
    }

    fn select(shell: &Entity<Shell>, cx: &mut VisualTestContext, key: &str) {
        let sidebar = shell.read_with(cx, |s, _| s.sidebar.clone());
        cx.update(|window, cx| {
            window.focus(&sidebar.read(cx).focus_handle().clone(), cx);
            sidebar.update(cx, |v, _| v.selected = Some(key.into()));
        });
        frame(cx);
    }

    /// Suppression de `w10` demandée par le raccourci, son dialogue ouvert et l'état lu.
    fn open_on(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Entity<DeleteSpace> {
        select(shell, cx, "ws:w10");
        cx.dispatch_action(DeleteWorkspace);
        wait_for(cx, "dialogue", dialog_open);
        let view = opened();
        wait_for(cx, "état lu", |cx| {
            view.read_with(cx, |v, _| v.check.is_some())
        });
        frame(cx);
        view
    }

    fn deletions(asked: &Asked) -> Vec<v1::WorkspaceDelete> {
        let asked = asked.lock().unwrap();
        let delete = |m: &Method| match m {
            Method::WorkspaceDelete(d) => Some(d.clone()),
            _ => None,
        };
        asked.iter().filter_map(delete).collect()
    }

    /// Issue de `op_id`, comme le démon l'annonce.
    fn finished(shell: &Entity<Shell>, cx: &mut VisualTestContext, op_id: &str, outcome: Outcome) {
        let done = v1::Event {
            kind: Some(v1::event::Kind::OperationDone(v1::OperationDone {
                op_id: op_id.into(),
                outcome: Some(outcome),
            })),
        };
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| {
            m.on_event(&done, cx);
        });
        frame(cx);
    }

    /// Réglages lus et écrits dans `path`.
    fn settings_at(cx: &mut VisualTestContext, path: &std::path::Path, text: &str) {
        std::fs::write(path, text).unwrap();
        let crate::settings::Loaded::Ok(settings) = crate::settings::load(path) else {
            panic!("réglages du test");
        };
        cx.update(|_, cx| {
            cx.set_global(AppSettings {
                settings,
                path: Some(path.to_owned()),
            })
        });
    }

    /// Sale : les fichiers (caractères cachés échappés), les terminaux, « Forcer », pas de « Ne plus
    /// demander » ; `force` part avec la requête.
    #[gpui::test]
    fn dirty_shows_force_and_files(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = daemon(cx, dirty);
        let (shell, cx) = shell_on(cx, conn, "w2");
        let view = open_on(&shell, cx);
        view.read_with(cx, |v, _| {
            assert_eq!(v.ok_label(), "Forcer");
            assert_eq!(v.state_text(), "Les changements non commités seront perdus");
            assert_eq!(v.files(), ["src/a.rs", "b\\u{202e}.txt"]);
        });
        assert!(cx.debug_bounds("delete-files").is_some());
        assert!(cx.debug_bounds("delete-terminals").is_some());
        assert!(cx.debug_bounds("delete-dont-ask").is_none());
        // Entrée dès l'ouverture ne force rien : « Annuler » a le focus.
        press(cx, "enter");
        assert!(deletions(&asked).is_empty() && !dialog_open(cx));
        open_on(&shell, cx);
        click(cx, "delete-confirm");
        wait_for(cx, "fermé", |cx| !dialog_open(cx));
        let sent = deletions(&asked);
        assert_eq!(sent.len(), 1);
        assert!(sent[0].force && !sent[0].ignore_archive_failure);
        assert_eq!(sent[0].workspace_id, "w10");
    }

    /// Cinquante fichiers, la borne du démon : la liste dit qu'elle peut être incomplète.
    #[gpui::test]
    fn capped_file_list_says_so(cx: &mut TestAppContext) {
        let (conn, _dir, _) = daemon(cx, || v1::DeleteCheck {
            dirty_files: (0..50).map(|n| format!("f{n}")).collect(),
            ..dirty()
        });
        let (shell, cx) = shell_on(cx, conn, "w2");
        let view = open_on(&shell, cx);
        let last = view.read_with(cx, |v, _| v.files().last().cloned());
        assert_eq!(last.as_deref(), Some("… (50 fichiers au plus)"));
    }

    /// Propre : « Supprimer » sans `force` ; « Ne plus demander » cochée et confirmée s'écrit dans
    /// `settings.json`, les autres clés gardées ; la suppression suivante se passe de dialogue.
    #[gpui::test]
    fn clean_offers_dont_ask_again(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = daemon(cx, clean);
        let (shell, cx) = shell_on(cx, conn, "w2");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        settings_at(
            cx,
            &path,
            r#"{"workspaces": {"dir": "~/w"}, "terminal": {}}"#,
        );
        let view = open_on(&shell, cx);
        view.read_with(cx, |v, _| {
            assert_eq!(v.ok_label(), "Supprimer");
            assert_eq!(v.state_text(), "Aucun changement non commité");
        });
        let b = cx.debug_bounds("delete-dont-ask").expect("case");
        let at = gpui::point(b.left() + px(8.), b.center().y);
        cx.simulate_click(at, gpui::Modifiers::none());
        frame(cx);
        assert!(view.read_with(cx, |v, _| v.dont_ask));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("confirm_delete"), "pas avant la suppression");
        click(cx, "delete-confirm");
        wait_for(cx, "fermé", |cx| !dialog_open(cx));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"confirm_delete\": false"), "{text}");
        assert!(text.contains("\"dir\": \"~/w\""), "{text}");
        assert!(!deletions(&asked)[0].force);

        select(&shell, cx, "ws:w10");
        cx.dispatch_action(DeleteWorkspace);
        wait_for(cx, "sans dialogue", |cx| {
            assert!(!dialog_open(cx));
            deletions(&asked).len() == 2
        });
    }

    /// `confirm_delete` à faux, mais des changements non commités : le dialogue s'ouvre quand même.
    #[gpui::test]
    fn dirty_always_asks(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = daemon(cx, dirty);
        let (shell, cx) = shell_on(cx, conn, "w2");
        let dir = tempfile::tempdir().unwrap();
        let off = r#"{"workspaces": {"confirm_delete": false}}"#;
        settings_at(cx, &dir.path().join("settings.json"), off);
        open_on(&shell, cx);
        assert!(deletions(&asked).is_empty());
    }

    /// Checkout principal : la confirmation de J3b, « Retirer », même sur un démon sans
    /// `CAP_WORKTREE` ; aucune vérification demandée.
    #[gpui::test]
    fn main_checkout_offers_remove_from_nyris(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE[..2], |_| None);
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        select(&shell, cx, "ws:orca");
        cx.dispatch_action(DeleteWorkspace);
        frame(cx);
        assert!(dialog_open(cx));
        click(cx, "sidebar-confirm-ok");
        wait_for(cx, "retiré", |_| {
            let asked = asked.lock().unwrap();
            asked
                .iter()
                .any(|m| matches!(m, Method::ProjectRemove(p) if p.project_id == "p-orca"))
        });
        assert!(deletions(&asked).is_empty());
        // Espace dossier : « Oublier ».
        select(&shell, cx, "ws:notes");
        cx.dispatch_action(DeleteWorkspace);
        frame(cx);
        click(cx, "sidebar-confirm-ok");
        wait_for(cx, "oublié", |_| {
            let asked = asked.lock().unwrap();
            asked
                .iter()
                .any(|m| matches!(m, Method::WorkspaceForget(w) if w.workspace_id == "notes"))
        });
        // Un worktree, lui, demande la capacité.
        select(&shell, cx, "ws:w10");
        cx.dispatch_action(DeleteWorkspace);
        frame(cx);
        assert!(!dialog_open(cx));
        assert_eq!(toasts(cx), 1);
    }

    /// Checkout principal que seul le démon reconnaît, « Ne plus demander » ou non : la confirmation
    /// « Retirer », rien de supprimé.
    #[gpui::test]
    fn daemon_mode_wins(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = daemon(cx, || v1::DeleteCheck {
            mode: "main".into(),
            ..clean()
        });
        let (shell, cx) = shell_on(cx, conn, "w2");
        for confirm in [true, false] {
            cx.update(|_, cx| {
                let table = serde_json::json!({"confirm_delete": confirm});
                let state = cx.global_mut::<AppSettings>();
                state.settings.set_root_value("workspaces", table);
            });
            select(&shell, cx, "ws:w10");
            cx.dispatch_action(DeleteWorkspace);
            wait_for(cx, "Retirer", |cx| {
                cx.debug_bounds("sidebar-confirm-ok").is_some()
            });
            cx.simulate_keystrokes("escape");
            // Fin des transitions de fermeture.
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(1));
            frame(cx);
            assert!(!dialog_open(cx));
        }
        assert!(deletions(&asked).is_empty());
    }

    /// Archive non approuvée : dit, et sautée ; approuvée ici, son empreinte part avec la
    /// suppression ; « Toujours » l'approuve d'abord pour le projet, et un refus arrête tout.
    #[gpui::test]
    fn archive_needs_approval(cx: &mut TestAppContext) {
        let refuse = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let refused = refuse.clone();
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, move |m| match m {
            Method::WorkspaceDeleteCheck(_) => Some(Reply::DeleteCheck(untrusted_archive())),
            Method::HookTrust(_) if refused.load(std::sync::atomic::Ordering::Relaxed) => {
                Some(Reply::Error(refusal("db")))
            }
            Method::WorkspaceDelete(_) => Some(Reply::OperationStarted(v1::OperationStarted {
                op_id: "op".into(),
            })),
            _ => None,
        });
        let (shell, cx) = shell_on(cx, conn, "w2");
        let view = open_on(&shell, cx);
        assert_eq!(
            view.read_with(cx, |v, _| v.archive_text()),
            Some("Le script d'archive n'est pas approuvé : il ne sera pas exécuté")
        );
        click(cx, "delete-confirm");
        wait_for(cx, "fermé", |cx| !dialog_open(cx));
        assert_eq!(deletions(&asked)[0].approved_archive_hash, "");

        for (button, always) in [("trust-run", false), ("trust-always", true)] {
            asked.lock().unwrap().clear();
            let view = open_on(&shell, cx);
            click(cx, "delete-archive-approve");
            trust::tests::shown().read_with(cx, |v, _| assert_eq!(v.text.as_ref(), "rm -rf dist"));
            click(cx, button);
            assert_eq!(
                view.read_with(cx, |v, _| v.archive_text()),
                Some("Le script d'archive sera exécuté avant la suppression")
            );
            assert!(deletions(&asked).is_empty(), "la suppression se confirme");
            click(cx, "delete-confirm");
            wait_for(cx, "fermé", |cx| !dialog_open(cx));
            assert_eq!(
                deletions(&asked)[0].approved_archive_hash,
                trust::tests::HASH
            );
            let trusted = |m: &Method| matches!(m, Method::HookTrust(t) if t.always && t.kind == "archive" && t.project_id == "p-orca" && t.file == "orca.yaml");
            assert_eq!(asked.lock().unwrap().iter().any(trusted), always);
        }

        asked.lock().unwrap().clear();
        refuse.store(true, std::sync::atomic::Ordering::Relaxed);
        open_on(&shell, cx);
        click(cx, "delete-archive-approve");
        click(cx, "trust-always");
        click(cx, "delete-confirm");
        wait_for(cx, "refus montré", |cx| {
            cx.debug_bounds("delete-error").is_some()
        });
        assert!(deletions(&asked).is_empty(), "rien de supprimé");
    }

    /// Changé depuis la vérification : le démon refuse, l'état est relu et montré, rien n'est forcé
    /// sans un nouveau clic.
    #[gpui::test]
    fn state_changed_since_the_check(cx: &mut TestAppContext) {
        let changed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (conn, _dir, asked) = fake_with(cx, &WORKTREE, move |m| match m {
            Method::WorkspaceDeleteCheck(_) => {
                let now = changed.load(std::sync::atomic::Ordering::Relaxed);
                Some(Reply::DeleteCheck(if now { dirty() } else { clean() }))
            }
            Method::WorkspaceDelete(d) if !d.force => {
                changed.store(true, std::sync::atomic::Ordering::Relaxed);
                Some(Reply::Error(refusal("dirty_worktree")))
            }
            Method::WorkspaceDelete(_) => Some(Reply::OperationStarted(v1::OperationStarted {
                op_id: "op".into(),
            })),
            _ => None,
        });
        let (shell, cx) = shell_on(cx, conn, "w2");
        let view = open_on(&shell, cx);
        click(cx, "delete-confirm");
        wait_for(cx, "état relu", |cx| {
            view.read_with(cx, |v, _| v.ok_label() == "Forcer")
        });
        assert_eq!(deletions(&asked).len(), 1);
        assert!(cx.debug_bounds("delete-error").is_some());
        click(cx, "delete-confirm");
        wait_for(cx, "fermé", |cx| !dialog_open(cx));
        assert!(deletions(&asked)[1].force);
    }

    /// Script d'archive en échec : sa sortie (caractères cachés échappés) et « Supprimer quand
    /// même », qui garde le `force` et l'empreinte d'avant ; l'opération échouée est fermée.
    #[gpui::test]
    fn archive_failure_dialog(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = daemon(cx, dirty);
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        open_on(&shell, cx);
        click(cx, "delete-confirm");
        wait_for(cx, "fermé", |cx| !dialog_open(cx));
        round_trip(cx, &conn, &asked);
        let error = v1::Error {
            code: "archive_hook_failed".into(),
            message: "rm: dist\u{1b}[0m".into(),
        };
        // La carte porte l'échec.
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| {
            let mut snap = plan::fixture();
            snap.operations = vec![v1::Operation {
                op_id: "op-0".into(),
                kind: "delete".into(),
                workspace_id: "w10".into(),
                error: Some(error.clone()),
                ..Default::default()
            }];
            m.set_snapshot(snap, cx)
        });
        finished(&shell, cx, "op-0", Outcome::Error(error));
        assert!(dialog_open(cx));
        trust::tests::shown()
            .read_with(cx, |v, _| assert_eq!(v.text.as_ref(), "rm: dist\\u{1b}[0m"));
        press(cx, "enter");
        assert_eq!(deletions(&asked).len(), 1, "Entrée ne passe pas outre");
        assert!(dialog_open(cx));
        click(cx, "delete-anyway");
        wait_for(cx, "relancée", |_| deletions(&asked).len() == 2);
        let again = deletions(&asked).remove(1);
        assert!(again.ignore_archive_failure && again.force);
        wait_for(cx, "échec fermé", |_| {
            let asked = asked.lock().unwrap();
            asked
                .iter()
                .any(|m| matches!(m, Method::OperationCancel(c) if c.op_id == "op-0"))
        });
    }

    /// La nouvelle opération est dans l'instantané avant la réponse du démon : l'échec d'avant est
    /// fermé quand même.
    #[gpui::test]
    fn old_failure_closed_even_if_listed_late(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = daemon(cx, clean);
        let (shell, cx) = shell_on(cx, conn, "w2");
        let op = |id: &str, error: Option<v1::Error>| v1::Operation {
            op_id: id.into(),
            kind: "delete".into(),
            workspace_id: "w10".into(),
            error,
            ..Default::default()
        };
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        let list = |cx: &mut VisualTestContext, operations: Vec<v1::Operation>| {
            let snap = v1::ProjectSnapshot {
                operations,
                ..plan::fixture()
            };
            projects.update(cx, |m, cx| m.set_snapshot(snap, cx));
        };
        let failed = op("vieille", Some(refusal("conflict")));
        list(cx, vec![failed.clone()]);
        open_on(&shell, cx);
        let b = cx.debug_bounds("delete-confirm").unwrap();
        cx.simulate_click(b.center(), gpui::Modifiers::none());
        list(cx, vec![failed, op("op-0", None)]);
        wait_for(cx, "échec fermé", |_| {
            let asked = asked.lock().unwrap();
            asked
                .iter()
                .any(|m| matches!(m, Method::OperationCancel(c) if c.op_id == "vieille"))
        });
        let asked = asked.lock().unwrap();
        let cancelled = asked
            .iter()
            .filter(|m| matches!(m, Method::OperationCancel(_)));
        assert_eq!(cancelled.count(), 1, "pas la nouvelle");
    }

    /// Supprimé, branche gardée : un toast, et « Supprimer la branche » la supprime.
    #[gpui::test]
    fn branch_kept_toast_action(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = daemon(cx, clean);
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        open_on(&shell, cx);
        click(cx, "delete-confirm");
        wait_for(cx, "fermé", |cx| !dialog_open(cx));
        round_trip(cx, &conn, &asked);
        let result = v1::OperationResult {
            branch_kept: true,
            ..Default::default()
        };
        finished(&shell, cx, "op-0", Outcome::Result(result));
        assert_eq!(toasts(cx), 1);
        click_toast(cx, "delete-branch");
        wait_for(cx, "branche supprimée", |_| {
            let asked = asked.lock().unwrap();
            asked.iter().any(|m| {
                matches!(m, Method::BranchDelete(b) if b.project_id == "p-orca" && b.branch == "evan/w10")
            })
        });
    }

    /// Commits d'une HEAD détachée sauvés, et archive sautée (C29) : un toast chacun.
    #[gpui::test]
    fn saved_branch_toast(cx: &mut TestAppContext) {
        let (conn, _dir, asked) = daemon(cx, clean);
        let (shell, cx) = shell_on(cx, conn.clone(), "w2");
        open_on(&shell, cx);
        click(cx, "delete-confirm");
        wait_for(cx, "fermé", |cx| !dialog_open(cx));
        round_trip(cx, &conn, &asked);
        let result = v1::OperationResult {
            saved_branch: "nyris/sauvegarde-w10".into(),
            warnings: vec!["archive_untrusted".into()],
            ..Default::default()
        };
        finished(&shell, cx, "op-0", Outcome::Result(result));
        assert_eq!(toasts(cx), 2);
        assert!(cx.debug_bounds("delete-branch").is_none());
    }
}
