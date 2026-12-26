//! Panneau « Modifications » de la barre de droite (spec J5 §5.7) : fichiers de l'espace montré par
//! section, gestes (indexer, retirer, abandonner, marquer résolu), message, valider, pousser et
//! tirer, annuler. Le démon tient l'état : chaque geste est une requête, le statut relu suit.
//!
//! Le modèle (`ScModel`) est par espace et tenu par `Link` ; la vue (`ScPanel`) est par fenêtre et
//! suit l'espace qu'elle montre.

pub(crate) mod commit_box;
pub(crate) mod list;
pub(crate) mod model;

use std::collections::HashSet;
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Subscription, UniformListScrollHandle,
    WeakEntity, Window, div, prelude::*,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _};
use gpui_kit::component::{h_flex, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::{ClientError, Connection};
use nyris_ui::zoom::scaled;

use crate::daemon_link::Link;
use crate::menus::show_toast;
use crate::shell::Shell;
use crate::sidebar::trust::enter_presses_the_button;
use crate::sidebar::{call, mask};
use model::{ScModel, View};

/// Durée du toast « Annuler : <libellé> ».
pub(crate) const UNDO_TOAST: Duration = Duration::from_secs(8);

#[cfg(test)]
thread_local! {
    /// Textes des toasts du panneau montrés.
    pub(crate) static TOASTS: std::cell::RefCell<Vec<String>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// Confirmations ouvertes : titre, texte.
    pub(crate) static CONFIRMS: std::cell::RefCell<Vec<(String, String)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn toast(note: Notification, text: &str, cx: &mut App) {
    #[cfg(test)]
    TOASTS.with(|t| t.borrow_mut().push(text.to_owned()));
    let _ = text;
    show_toast(note, cx);
}

/// Refus du démon dit dans le panneau : les codes de J5a d'abord (certains ont ailleurs un autre
/// texte), puis ceux de la barre de gauche. Seul `git_failed` montre la sortie de git, masquée.
pub(crate) fn error_text(e: &ClientError) -> String {
    let ClientError::Daemon(d) = e else {
        return crate::sidebar::error_text(e);
    };
    let message = d.message.as_str();
    match d.code.as_str() {
        // `Connection::require` : capacité `git.v1` absente, rien d'envoyé.
        "unknown_method" => crate::daemon_link::NO_GIT.into(),
        "unsupported" => "Pas encore pris en charge par ce démon".into(),
        "too_large" => "Trop volumineux".into(),
        "not_a_git_repository" => "Pas un dépôt git".into(),
        "conflicts" if message.contains("abort") => {
            "Abandonnez d'abord l'opération en cours".into()
        }
        // Marqueurs laissés, `git am` en cours : le texte précis de la barre de gauche.
        "conflicts" if message.starts_with("conflict markers") || message.contains("git am") => {
            crate::sidebar::error_text(e)
        }
        "conflicts" => "Conflits à résoudre d'abord".into(),
        "dirty_worktree" => "Modifications locales non validées".into(),
        "rejected_non_fast_forward" => "Le distant a des commits que vous n'avez pas".into(),
        "hook_failed" => "Un crochet git a refusé le commit".into(),
        "signing_failed" => "Signature du commit impossible".into(),
        "snapshot_too_large" => {
            "Fichiers trop gros ou trop nombreux pour être gardés en vue d'une annulation".into()
        }
        _ => crate::sidebar::error_text(e),
    }
}

/// Taille en français, unités binaires : « 2,3 Go », « 100 Mo ».
pub(crate) fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["o", "Ko", "Mo", "Go", "To"];
    let (mut value, mut unit) = (bytes as f64, 0);
    while value >= 1024. && unit < UNITS.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    let number = if unit == 0 || value >= 10. {
        format!("{value:.0}")
    } else {
        format!("{value:.1}").replace('.', ",")
    };
    format!("{number} {}", UNITS[unit])
}

/// « 1 fichier » / « N fichiers ».
fn files(n: usize) -> String {
    if n == 1 {
        "1 fichier".into()
    } else {
        format!("{n} fichiers")
    }
}

/// Confirmation d'un abandon : « N fichiers, changements perdus — on peut annuler ».
pub(crate) fn discard_text(n: usize) -> String {
    format!("{}, changements perdus — on peut annuler", files(n))
}

/// Seconde confirmation, l'abandon ne pouvant être gardé (`too_large`, `snapshot_too_large`) ;
/// `None` pour un autre refus.
pub(crate) fn permanent_text(e: &ClientError) -> Option<String> {
    let ClientError::Daemon(d) = e else {
        return None;
    };
    match d.code.as_str() {
        "too_large" => {
            let bytes = d.message.split(' ').next()?.parse().ok()?;
            Some(format!(
                "{} de fichiers non suivis : suppression définitive, sans annulation",
                size_text(bytes)
            ))
        }
        "snapshot_too_large" => Some(
            "Fichiers trop gros ou trop nombreux pour être gardés : suppression définitive, sans annulation"
                .into(),
        ),
        _ => None,
    }
}

fn code(e: &ClientError) -> &str {
    match e {
        ClientError::Daemon(d) => &d.code,
        _ => "",
    }
}

/// Modèle de l'espace `space`, s'il est tenu (panneau ouvert dessus).
pub(crate) fn model_of(space: &str, cx: &App) -> Option<Entity<ScModel>> {
    Link::global(cx)?.read(cx).scm.get(space).cloned()
}

fn conn(cx: &App) -> Option<Arc<Connection>> {
    Link::global(cx)?.read(cx).connection()
}

/// Statut de `space` relu, l'erreur du dernier geste effacée.
fn reread(space: &str, cx: &mut App) {
    if let (Some(m), Some(conn)) = (model_of(space, cx), conn(cx)) {
        m.update(cx, |m, cx| {
            m.error = None;
            m.trust = false;
            m.refresh(conn, cx)
        });
    }
}

/// Refus d'un geste sur `space` : son texte dans le panneau.
fn refused(space: &str, e: &ClientError, cx: &mut App) {
    let (text, trust) = (error_text(e), code(e) == "git_trust_required");
    match model_of(space, cx) {
        Some(m) => m.update(cx, |m, cx| {
            m.error = Some(text);
            m.trust = trust;
            m.committing = false;
            cx.notify();
        }),
        None => toast(Notification::error(text.clone()), &text, cx),
    }
}

/// Envoie la requête de `space` faite par `request` ; `done` reçoit sa réponse.
fn send<R, F>(
    space: &str,
    cx: &mut App,
    request: impl FnOnce(Arc<Connection>, String) -> F,
    done: impl FnOnce(Result<R, ClientError>, &mut App) + 'static,
) where
    R: Send + 'static,
    F: Future<Output = Result<R, ClientError>> + Send + 'static,
{
    let Some(conn) = conn(cx) else {
        crate::terminal::view::offline_hint(cx);
        return;
    };
    let task = call(cx, request(conn, space.to_owned()));
    cx.spawn(async move |cx| {
        let got = task.await;
        cx.update(|cx| done(got, cx));
    })
    .detach();
}

/// Geste simple (indexer, retirer, marquer résolu) : relu s'il est fait, son refus montré sinon.
pub(crate) fn stage(space: &str, paths: Vec<String>, unstage: bool, cx: &mut App) {
    if paths.is_empty() {
        return;
    }
    let ws = space.to_owned();
    send(
        space,
        cx,
        move |conn, workspace_id| async move {
            let req = v1::GitStage {
                workspace_id,
                paths,
                unstage,
                ..Default::default()
            };
            conn.git_stage(req).await
        },
        move |got, cx| match got {
            Ok(()) => reread(&ws, cx),
            Err(e) => refused(&ws, &e, cx),
        },
    );
}

/// Abandon de `paths` : confirmé (« on peut annuler ») ; trop gros pour être gardé, confirmé une
/// seconde fois (définitif) ; fait et journalisé, toast « Annuler : <libellé> ».
pub(crate) fn discard(space: &str, paths: Vec<String>, window: &mut Window, cx: &mut App) {
    if paths.is_empty() {
        return;
    }
    let space = space.to_owned();
    let title = "Abandonner les modifications ?".to_owned();
    confirm(
        window,
        cx,
        title,
        discard_text(paths.len()),
        "Abandonner",
        move |window, cx| discard_sent(&space, paths.clone(), false, window, cx),
    );
}

fn discard_sent(
    space: &str,
    paths: Vec<String>,
    permanent: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(conn) = conn(cx) else {
        crate::terminal::view::offline_hint(cx);
        return;
    };
    let (ws, again) = (space.to_owned(), paths.clone());
    let req = v1::GitDiscard {
        workspace_id: space.to_owned(),
        paths,
        allow_permanent: permanent,
        ..Default::default()
    };
    let task = call(cx, async move { conn.git_discard(req).await });
    window
        .spawn(cx, async move |cx| {
            let got = task.await;
            cx.update(|window, cx| match got {
                Ok(()) => {
                    reread(&ws, cx);
                    // Définitif : rien de journalisé, rien à annuler.
                    if !permanent {
                        undo_toast(&ws, cx);
                    }
                }
                Err(e) => match permanent_text(&e).filter(|_| !permanent) {
                    Some(text) => confirm(
                        window,
                        cx,
                        "Supprimer définitivement ?".into(),
                        text,
                        "Supprimer définitivement",
                        move |window, cx| discard_sent(&ws, again.clone(), true, window, cx),
                    ),
                    None => refused(&ws, &e, cx),
                },
            })
            .ok();
        })
        .detach();
}

/// Valide le message de `space` (`amend` : modifie le dernier commit ; `then` : pousse ou
/// synchronise ensuite). L'issue arrive par `OperationDone`, réclamée par `ProjectsModel::claim`.
pub(crate) fn commit(space: &str, message: String, amend: bool, then: v1::GitThen, cx: &mut App) {
    if let Some(m) = model_of(space, cx) {
        m.update(cx, |m, cx| {
            m.committing = true;
            m.in_flight = None;
            m.sent = message.clone();
            m.error = None;
            cx.notify();
        });
    }
    let ws = space.to_owned();
    send(
        space,
        cx,
        move |conn, workspace_id| async move {
            let req = v1::GitCommit {
                workspace_id,
                message,
                amend,
                then: then as i32,
            };
            conn.git_commit(req).await
        },
        move |got, cx| match got {
            Ok(op_id) => {
                if let Some(m) = model_of(&ws, cx) {
                    m.update(cx, |m, _| {
                        if m.committing {
                            m.in_flight = Some(op_id.clone());
                        }
                    });
                }
                let id = op_id.clone();
                claim(&op_id, cx, move |outcome, cx| {
                    let current = commit_done(&ws, &id, outcome.is_ok(), cx);
                    match outcome {
                        Ok(()) => {
                            reread(&ws, cx);
                            undo_toast(&ws, cx);
                        }
                        Err(e) if current => refused(&ws, &e, cx),
                        // Issue d'une validation lâchée (connexion perdue) : son erreur, sans
                        // toucher à la validation en cours.
                        Err(e) => {
                            if let Some(m) = model_of(&ws, cx) {
                                m.update(cx, |m, cx| {
                                    m.error = Some(error_text(&e));
                                    cx.notify();
                                });
                            }
                        }
                    }
                })
            }
            Err(e) => refused(&ws, &e, cx),
        },
    );
}

/// Issue de la validation `op_id` sur `space` : la validation en cours (`in_flight`) est finie ;
/// réussie, texte inchangé depuis l'envoi (`draft`), le champ est remis (`committed`). L'issue
/// d'une validation lâchée ne touche ni à l'en-cours ni au message tapé depuis. Rend « en cours ».
fn commit_done(space: &str, op_id: &str, ok: bool, cx: &mut App) -> bool {
    let Some(m) = model_of(space, cx) else {
        return false;
    };
    m.update(cx, |m, cx| {
        let current = m.in_flight.as_deref() == Some(op_id);
        if current {
            m.committing = false;
            m.in_flight = None;
            let unchanged = m.draft.as_ref().is_none_or(|d| *d == m.sent);
            if ok && unchanged {
                m.draft = None;
                m.committed += 1;
            }
        }
        cx.notify();
        current
    })
}

/// L'issue de l'opération `op_id`, réclamée une fois (`ProjectsModel::claim`).
fn claim(
    op_id: &str,
    cx: &mut App,
    then: impl FnOnce(Result<(), ClientError>, &mut App) + 'static,
) {
    let Some(link) = Link::global(cx) else {
        return;
    };
    let projects = link.read(cx).projects.clone();
    let then = Box::new(move |done: v1::OperationDone, cx: &mut App| {
        let outcome = match done.outcome {
            Some(v1::operation_done::Outcome::Error(e)) => Err(ClientError::Daemon(e)),
            _ => Ok(()),
        };
        then(outcome, cx)
    });
    projects.update(cx, |m, cx| m.claim(op_id, then, cx));
}

/// Opération distante sur `space`. Refus : `rejected_non_fast_forward` → toast « Tirer puis
/// pousser » ; `dirty_worktree` sur un tirer → « Remiser et tirer » ; autres : dans le panneau. Faite :
/// `next` suit (« Tirer puis pousser »).
pub(crate) fn remote(
    space: &str,
    kind: v1::GitRemoteKind,
    force: bool,
    autostash: bool,
    next: Option<v1::GitRemoteKind>,
    cx: &mut App,
) {
    let ws = space.to_owned();
    let failed = move |e: ClientError, cx: &mut App| match (code(&e), kind) {
        ("rejected_non_fast_forward", _) => {
            let space = ws.clone();
            offer(
                error_text(&e),
                "Tirer puis pousser",
                "pull-then-push",
                move |cx| {
                    let pull = v1::GitRemoteKind::Pull;
                    remote(
                        &space,
                        pull,
                        false,
                        false,
                        Some(v1::GitRemoteKind::Push),
                        cx,
                    )
                },
                cx,
            )
        }
        ("dirty_worktree", v1::GitRemoteKind::Pull) => {
            let space = ws.clone();
            offer(
                error_text(&e),
                "Remiser et tirer",
                "stash-and-pull",
                move |cx| remote(&space, v1::GitRemoteKind::Pull, false, true, next, cx),
                cx,
            )
        }
        _ => refused(&ws, &e, cx),
    };
    let ws = space.to_owned();
    send(
        space,
        cx,
        move |conn, workspace_id| async move {
            let req = v1::GitRemoteOp {
                workspace_id,
                kind: kind as i32,
                force,
                autostash,
                ..Default::default()
            };
            conn.git_remote_op(req).await
        },
        move |got, cx| match got {
            Ok(op_id) => claim(&op_id, cx, move |outcome, cx| match outcome {
                Ok(()) => {
                    reread(&ws, cx);
                    if let Some(next) = next {
                        remote(&ws, next, false, false, None, cx);
                    }
                }
                Err(e) => failed(e, cx),
            }),
            Err(e) => failed(e, cx),
        },
    );
}

/// Opération de références (remiser, restaurer le dernier stash) sur `space`.
pub(crate) fn ref_op(space: &str, kind: v1::GitRefKind, cx: &mut App) {
    let ws = space.to_owned();
    send(
        space,
        cx,
        move |conn, workspace_id| async move {
            let req = v1::GitRefOp {
                workspace_id,
                kind: kind as i32,
                ..Default::default()
            };
            conn.git_ref_op(req).await
        },
        move |got, cx| match got {
            Ok(op_id) => claim(&op_id, cx, move |outcome, cx| match outcome {
                Ok(()) => reread(&ws, cx),
                Err(e) => refused(&ws, &e, cx),
            }),
            Err(e) => refused(&ws, &e, cx),
        },
    );
}

/// Toast d'un refus qui propose sa suite (`label`).
fn offer(
    text: String,
    label: &'static str,
    id: &'static str,
    run: impl Fn(&mut App) + 'static,
    cx: &mut App,
) {
    struct Offer;
    let run = Arc::new(run);
    let note = Notification::warning(text.clone())
        .id::<Offer>()
        .action(move |_, _, cx| {
            let (note, run) = (cx.entity().downgrade(), run.clone());
            Button::new(id)
                .label(label)
                .debug_selector(move || id.into())
                .on_click(move |_, window, cx| {
                    run(cx);
                    note.update(cx, |n, cx| n.dismiss(window, cx)).ok();
                })
        });
    toast(note, &format!("{text} [{label}]"), cx);
}

/// Toasts « Annuler » montrés : le minuteur d'un toast remplacé ne retire pas le suivant.
static UNDO_SHOWN: AtomicU64 = AtomicU64::new(0);

/// Après une action journalisée de `space` : toast de 8 s « Annuler : <libellé> » (libellé du journal,
/// lu par `git_undo { dry_run }`), qui ouvre la confirmation d'annulation.
pub(crate) fn undo_toast(space: &str, cx: &mut App) {
    let ws = space.to_owned();
    send(
        space,
        cx,
        |conn, workspace_id| async move {
            let req = v1::GitUndo {
                workspace_id,
                dry_run: true,
            };
            conn.git_undo(req).await
        },
        move |got, cx| {
            let Ok(plan) = got else {
                return;
            };
            struct UndoToast;
            let shown = UNDO_SHOWN.fetch_add(1, Ordering::SeqCst) + 1;
            let text = format!("Annuler : {}", plan.label);
            let note =
                Notification::info(text.clone())
                    .id::<UndoToast>()
                    .action(move |_, _, cx| {
                        let (note, space) = (cx.entity().downgrade(), ws.clone());
                        Button::new("undo-toast")
                            .label("Annuler")
                            .debug_selector(|| "undo-toast".into())
                            .on_click(move |_, window, cx| {
                                undo(&space, window, cx);
                                note.update(cx, |n, cx| n.dismiss(window, cx)).ok();
                            })
                    });
            toast(note, &text, cx);
            cx.spawn(async move |cx| {
                cx.background_executor().timer(UNDO_TOAST).await;
                if UNDO_SHOWN.load(Ordering::SeqCst) != shown {
                    return;
                }
                cx.update(|cx| {
                    if let Some(window) = crate::menus::toast_window(cx) {
                        window
                            .update(cx, |_, w, cx| w.remove_notification::<UndoToast>(cx))
                            .ok();
                    }
                });
            })
            .detach();
        },
    );
}

/// Annuler la dernière action de `space` (⌘Z, toast, palette) : son plan (`dry_run`) confirmé,
/// puis exécuté ; des fichiers modifiés depuis ne sont pas remis (toast).
pub(crate) fn undo(space: &str, window: &mut Window, cx: &mut App) {
    let Some(conn) = conn(cx) else {
        crate::terminal::view::offline_hint(cx);
        return;
    };
    let ws = space.to_owned();
    let req = v1::GitUndo {
        workspace_id: ws.clone(),
        dry_run: true,
    };
    let task = call(cx, async move { conn.git_undo(req).await });
    window
        .spawn(cx, async move |cx| {
            let got = task.await;
            cx.update(|window, cx| match got {
                Ok(plan) => {
                    let mut text = plan.steps.join("\n");
                    if plan.already_pushed {
                        text.push_str(
                            "\nCe commit est déjà poussé : l'annuler demandera de forcer",
                        );
                    }
                    let title = format!("Annuler : {}", plan.label);
                    confirm(window, cx, title, text, "Annuler l'action", move |_, cx| {
                        undo_run(&ws, cx)
                    });
                }
                Err(e) => {
                    let text = error_text(&e);
                    toast(Notification::warning(text.clone()), &text, cx);
                }
            })
            .ok();
        })
        .detach();
}

fn undo_run(space: &str, cx: &mut App) {
    let ws = space.to_owned();
    send(
        space,
        cx,
        |conn, workspace_id| async move {
            let req = v1::GitUndo {
                workspace_id,
                dry_run: false,
            };
            conn.git_undo(req).await
        },
        move |got, cx| match got {
            Ok(plan) => {
                reread(&ws, cx);
                if !plan.refused_paths.is_empty() {
                    let text = format!(
                        "Non remis, modifiés depuis : {}",
                        plan.refused_paths
                            .iter()
                            .map(|p| crate::terminal::hyperlink::display(p))
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                    toast(Notification::warning(text.clone()), &text, cx);
                }
            }
            Err(e) => {
                let text = error_text(&e);
                toast(Notification::error(text.clone()), &text, cx);
            }
        },
    );
}

/// Dialogue de confirmation : « Annuler » (Échap) ou `ok` (danger), qui lance `run`.
fn confirm(
    window: &mut Window,
    cx: &mut App,
    title: String,
    description: String,
    ok: &'static str,
    run: impl Fn(&mut Window, &mut App) + 'static,
) {
    #[cfg(test)]
    CONFIRMS.with(|c| c.borrow_mut().push((title.clone(), description.clone())));
    let run = Arc::new(run);
    window.open_alert_dialog(cx, move |alert, _, _| {
        let run = run.clone();
        alert
            .title(title.clone())
            .description(description.clone())
            .keyboard(true)
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("scm-confirm-cancel")
                            .label("Annuler")
                            .debug_selector(|| "scm-confirm-cancel".into())
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("scm-confirm-ok")
                            .label(ok)
                            .danger()
                            .debug_selector(|| "scm-confirm-ok".into())
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                run(window, cx);
                            }),
                    ),
            )
            .on_ok(enter_presses_the_button)
    });
}

/// L'espace `space` du dernier instantané, et sa configuration exécutable.
fn location(space: &str, cx: &App) -> Option<(v1::Workspace, Option<v1::GitTrust>)> {
    let link = Link::global(cx)?;
    let projects = link.read(cx).projects.read(cx);
    let snap = projects.snapshot()?;
    let ws = snap.workspaces.iter().find(|w| w.id == space)?.clone();
    let trust = snap
        .projects
        .iter()
        .flat_map(|p| &p.checkouts)
        .find(|c| c.id == ws.checkout_id)
        .and_then(|c| c.git_trust.clone());
    Some((ws, trust))
}

/// Entrées de la confirmation d'approbation, (clé, valeur) : « Crochet » et son nom, ou la clé de
/// configuration et sa valeur, montrée entière (`shown`). Seule exception : l'identité d'une valeur
/// d'une clé d'URL qui est une URL entière, sans caractère du shell (`masked_url`), et c'est dit.
/// Au-delà de 200 caractères, la longueur suit.
pub(crate) fn trust_lines(trust: &v1::GitTrust) -> Vec<(String, String)> {
    let value = |raw: &str, key: &str| {
        let (text, note) = match masked_url(key, raw) {
            Some(masked) => (shown(&masked), " (identifiants masqués)"),
            None => (shown(raw), ""),
        };
        let n = raw.chars().count();
        let length = if n > 200 {
            format!(" ({n} caractères)")
        } else {
            String::new()
        };
        format!("{text}{note}{length}")
    };
    let hooks = trust
        .hooks
        .iter()
        .map(|h| ("Crochet".to_owned(), value(h, "")));
    let keys = trust
        .keys
        .iter()
        .map(|k| (shown(&k.key), value(&k.value, &k.key)));
    hooks.chain(keys).collect()
}

/// « N commande(s) », au-dessus de la liste : rien ne s'y cache en bas.
pub(crate) fn commands(n: usize) -> String {
    if n == 1 {
        "1 commande".into()
    } else {
        format!("{n} commandes")
    }
}

/// `raw` à identité masquée, refait de l'URL analysée, si `key` est une clé d'URL (`http.proxy`,
/// `remote.*.url`, `url.*.insteadOf`) et `raw` une URL entière avec identité, sans blanc, caractère
/// caché ni caractère du shell ; sinon `None` : montrée entière.
fn masked_url(key: &str, raw: &str) -> Option<String> {
    const SHELL: &str = ";|&$`<>()\\'\"*?[]{}!~#";
    let key = key.to_ascii_lowercase();
    let url_key = key == "http.proxy"
        || (key.starts_with("remote.") && key.ends_with(".url"))
        || (key.starts_with("url.") && key.ends_with(".insteadof"));
    let plain = !raw.chars().any(|c| {
        use crate::terminal::hyperlink::{blank, hidden};
        c.is_whitespace() || SHELL.contains(c) || hidden(c) || blank(c)
    });
    let url = url::Url::parse(raw).ok().filter(|_| url_key && plain)?;
    // Fait de l'URL analysée (jamais d'un découpage au dernier `@`) : l'hôte montré est le sien.
    (!url.username().is_empty() || url.password().is_some()).then(|| {
        format!(
            "{}://***@{}",
            url.scheme(),
            &url[url::Position::BeforeHost..]
        )
    })
}

/// Texte montré dans la confirmation : suite de 3 blancs ou plus (espaces, blancs Unicode, U+2800,
/// remplissages hangul…) en `␠×N`, chaque autre caractère caché échappé (`\u{202e}`) : rien ne
/// s'étend sur deux lignes, ne se fait passer pour autre chose ni ne pousse la suite hors de vue.
pub(crate) fn shown(s: &str) -> String {
    use crate::terminal::hyperlink::display;
    let blank = |c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '\u{2800}'
                    | '\u{3164}'
                    | '\u{115f}'
                    | '\u{1160}'
                    | '\u{ffa0}'
                    | '\u{200b}'
                    | '\u{feff}'
            )
    };
    let mut out = String::with_capacity(s.len());
    let mut run = String::new();
    let flush = |out: &mut String, run: &mut String| {
        match run.chars().count() {
            0..3 => out.push_str(&display(run)),
            n => out.push_str(&format!("␠×{n}")),
        }
        run.clear();
    };
    for c in s.chars() {
        if blank(c) {
            run.push(c);
            continue;
        }
        flush(&mut out, &mut run);
        out.push_str(&display(&c.to_string()));
    }
    flush(&mut out, &mut run);
    out
}

/// « Approuver ce dépôt… » : ce que l'emplacement lance (crochets, clés), dans une liste qui
/// défile sous leur nombre, chaque entrée repliée dans son cadre, confirmé, puis retenu
/// (`HookTrust` de sorte `git-checkout`). La boîte complète vient avec la tâche 11.
pub(crate) fn approve(space: &str, window: &mut Window, cx: &mut App) {
    let Some((ws, Some(trust))) =
        location(space, cx).filter(|(_, t)| t.as_ref().is_some_and(|t| !t.hash.is_empty()))
    else {
        let text = "Configuration du dépôt pas encore lue : réessayez dans un instant".to_owned();
        toast(Notification::warning(text.clone()), &text, cx);
        return;
    };
    let lines = trust_lines(&trust);
    let space = space.to_owned();
    let run = Arc::new(move |cx: &mut App| {
        let (ws, hash, space) = (ws.clone(), trust.hash.clone(), space.clone());
        send(
            &space.clone(),
            cx,
            move |conn, _| async move {
                let req = v1::HookTrust {
                    project_id: ws.project_id.clone(),
                    file: ws.checkout_id.clone(),
                    kind: "git-checkout".into(),
                    hash,
                    always: false,
                };
                conn.hook_trust(req).await
            },
            move |got, cx| match got {
                Ok(()) => reread(&space, cx),
                Err(e) => refused(&space, &e, cx),
            },
        );
    });
    window.open_dialog(cx, move |dialog, _, cx| {
        let run = run.clone();
        let theme = cx.theme();
        let list = v_flex()
            .id("scm-trust-lines")
            .debug_selector(|| "scm-trust-lines".into())
            .max_h(scaled(240., cx))
            .overflow_y_scroll()
            .gap(scaled(4., cx))
            .text_sm()
            .font_family(theme.mono_font_family.clone())
            .children(lines.iter().map(|(key, value)| {
                // Chaque entrée dans son cadre : la clé, puis sa valeur, repliée (mot long compris).
                v_flex()
                    .w_full()
                    .min_w_0()
                    .px(scaled(6., cx))
                    .py(scaled(2., cx))
                    .rounded(scaled(4., cx))
                    .bg(theme.muted)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.muted_foreground)
                            .whitespace_normal()
                            .child(key.clone()),
                    )
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .whitespace_normal()
                            .child(value.clone()),
                    )
            }));
        let intro = if lines.is_empty() {
            "Aucune commande relevée".to_owned()
        } else {
            format!("Nyris lancera {} :", commands(lines.len()))
        };
        dialog
            .title("Approuver ce dépôt ?")
            .keyboard(true)
            .child(div().text_sm().child(intro))
            .child(list)
            .on_ok(enter_presses_the_button)
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("scm-trust-cancel")
                            .label("Annuler")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("scm-trust-ok")
                            .label("Approuver")
                            .danger()
                            .debug_selector(|| "scm-trust-ok".into())
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                run(cx);
                            }),
                    ),
            )
    });
}

/// Geste d'une entrée du menu ⋯.
type MenuRun = dyn Fn(&mut Window, &mut App);

/// Opération git en cours sur `space` (`ProjectSnapshot.operations`).
fn running_op(space: &str, cx: &App) -> Option<v1::Operation> {
    let link = Link::global(cx)?;
    let projects = link.read(cx).projects.read(cx);
    projects
        .snapshot()?
        .operations
        .iter()
        .find(|op| op.workspace_id == space && op.kind.starts_with("git-") && op.error.is_none())
        .cloned()
}

/// Vue du panneau dans une fenêtre complète : suit l'espace que montre sa coquille.
pub(crate) struct ScPanel {
    shell: WeakEntity<Shell>,
    /// Liste des fichiers (contexte `SourceControlList`) ; la région de la barre lui passe le focus.
    pub(crate) list_focus: FocusHandle,
    pub(crate) scroll: UniformListScrollHandle,
    /// Message du commit (contexte `Input`, frère de la liste).
    pub(crate) message: Entity<TextareaState>,
    /// « Modifier le dernier commit » coché ; le message d'avant, rendu au décochage.
    pub(crate) amend: bool,
    before_amend: Option<String>,
    /// Ligne sélectionnée (`list::Line::key`).
    pub(crate) selected: Option<String>,
    /// Dossiers repliés : `<section>:<chemin>`.
    pub(crate) collapsed: HashSet<String>,
    /// Espace montré, son modèle observé, et ses validations déjà vues.
    shown: Option<(String, Subscription)>,
    commits_seen: u64,
    _subs: Vec<Subscription>,
}

impl ScPanel {
    pub(crate) fn new(
        shell: WeakEntity<Shell>,
        region: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let message = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 10)
                .placeholder(commit_box::placeholder())
        });
        let subs = vec![
            cx.subscribe_in(&message, window, |p, _, e: &InputEvent, window, cx| {
                p.on_message(e, window, cx)
            }),
            // F6 et l'ouverture focalisent la région : la liste prend le focus.
            cx.on_focus(region, window, |p, window, cx| {
                window.focus(&p.list_focus, cx)
            }),
        ];
        ScPanel {
            shell,
            list_focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            message,
            amend: false,
            before_amend: None,
            selected: None,
            collapsed: HashSet::new(),
            shown: None,
            commits_seen: 0,
            _subs: subs,
        }
    }

    /// Espace montré par la coquille ; `None` : état vide ou « Hors projet ».
    pub(crate) fn space(&self, cx: &App) -> Option<String> {
        let space = self.shell.upgrade()?.read(cx).current_space(cx);
        (!space.is_empty()).then_some(space)
    }

    pub(crate) fn model(&self, cx: &App) -> Option<Entity<ScModel>> {
        model_of(&self.space(cx)?, cx)
    }

    /// Espace changé : le brouillon de l'ancien gardé dans son modèle, celui du nouveau (ou le modèle
    /// de message du dépôt) posé ; son modèle observé. Une validation faite : champ remis.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let space = self.space(cx);
        let model = space.as_deref().and_then(|s| model_of(s, cx));
        let same = self.shown.as_ref().map(|(s, _)| s) == space.as_ref();
        if !same || (model.is_some() && self.shown.is_none()) {
            if let Some((old, _)) = self.shown.take()
                && let Some(m) = model_of(&old, cx)
                && !self.amend
            {
                let text = self.message.read(cx).value().to_string();
                m.update(cx, |m, _| {
                    if m.draft.is_some() {
                        m.draft = Some(text)
                    }
                });
            }
            self.amend = false;
            self.before_amend = None;
            self.selected = None;
            if let (Some(space), Some(model)) = (space, model.clone()) {
                let sub = cx.observe(&model, |_, _, cx| cx.notify());
                self.shown = Some((space, sub));
                self.commits_seen = model.read(cx).committed;
            }
            let text = model.map(|m| starting_text(m.read(cx))).unwrap_or_default();
            self.message
                .update(cx, |s, cx| s.set_value(text, window, cx));
            return;
        }
        let Some(model) = model else {
            return;
        };
        let m = model.read(cx);
        if m.committed != self.commits_seen {
            self.commits_seen = m.committed;
            self.amend = false;
            self.before_amend = None;
            let text = starting_text(m);
            self.message
                .update(cx, |s, cx| s.set_value(text, window, cx));
        } else if m.draft.is_none() && self.message.read(cx).value().is_empty() && !self.amend {
            // Statut arrivé après l'ouverture : le modèle de message du dépôt.
            let text = starting_text(m);
            if !text.is_empty() {
                self.message
                    .update(cx, |s, cx| s.set_value(text, window, cx));
            }
        }
    }

    fn on_message(&mut self, e: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        match e {
            InputEvent::PressEnter {
                secondary: true, ..
            } => self.commit(v1::GitThen::None, window, cx),
            InputEvent::Change if !self.amend => {
                let text = self.message.read(cx).value().to_string();
                if let Some(m) = self.model(cx) {
                    m.update(cx, |m, _| m.draft = Some(text));
                }
                cx.notify();
            }
            InputEvent::Change => cx.notify(),
            _ => {}
        }
    }

    /// Valide le message (bouton, ⌘↩ / Ctrl-Entrée dans le champ) ; vide : rien.
    pub(crate) fn commit(&mut self, then: v1::GitThen, _: &mut Window, cx: &mut Context<Self>) {
        let message = self.message.read(cx).value().to_string();
        let Some(space) = self.space(cx) else {
            return;
        };
        let committing = self.model(cx).is_some_and(|m| m.read(cx).committing);
        if message.trim().is_empty() || committing || running_op(&space, cx).is_some() {
            return;
        }
        commit(&space, message, self.amend, then, cx);
    }

    /// « Modifier le dernier commit » : coché, le message du dernier commit ; décoché, celui d'avant.
    pub(crate) fn set_amend(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if on == self.amend {
            return;
        }
        self.amend = on;
        let text = if on {
            self.before_amend = Some(self.message.read(cx).value().to_string());
            self.model(cx)
                .and_then(|m| m.read(cx).status.as_ref().map(|s| s.head_message.clone()))
                .unwrap_or_default()
        } else {
            self.before_amend.take().unwrap_or_default()
        };
        self.message
            .update(cx, |s, cx| s.set_value(text, window, cx));
        cx.notify();
    }
}

/// Texte du champ à l'arrivée sur un espace : son brouillon, sinon le modèle de message du dépôt.
fn starting_text(m: &ScModel) -> String {
    m.draft
        .clone()
        .or_else(|| m.status.as_ref().map(|s| s.template.clone()))
        .unwrap_or_default()
}

/// Ligne d'état du panneau, sous son en-tête (`id` pour les tests).
fn note(
    id: &'static str,
    text: impl Into<gpui::SharedString>,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .px(scaled(12., cx))
        .py(scaled(8., cx))
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

impl Render for ScPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow(window, cx);
        let root = v_flex()
            .id("scm-panel")
            .debug_selector(|| "scm-panel".into())
            .size_full()
            .min_h_0();
        let Some(space) = self.space(cx) else {
            return root.child(note(
                "scm-empty",
                "Aucun dépôt montré : ouvrez un espace d'un projet git",
                cx,
            ));
        };
        let Some(model) = model_of(&space, cx) else {
            return root.child(note("scm-loading", "Chargement…", cx));
        };
        let m = model.read(cx);
        let Some(status) = m.status.clone() else {
            return match m.load_error.clone() {
                Some(text) => root.child(
                    v_flex().child(note("scm-error", text, cx)).child(
                        div().px(scaled(12., cx)).child(
                            Button::new("scm-retry")
                                .label("Réessayer")
                                .small()
                                .debug_selector(|| "scm-retry".into())
                                .on_click(move |_, _, cx| reread(&space, cx)),
                        ),
                    ),
                ),
                None => root.child(note("scm-loading", "Chargement…", cx)),
            };
        };
        let (error, trust) = (m.error.clone(), m.trust);
        let busy = running_op(&space, cx);
        let blocked = busy.is_some();
        let theme = cx.theme();
        let danger = theme.danger;
        let error_line = error.map(|text| {
            let space = space.clone();
            v_flex()
                .px(scaled(12., cx))
                .py(scaled(6., cx))
                .gap(scaled(4., cx))
                .child(
                    div()
                        .id("scm-gesture-error")
                        .debug_selector(|| "scm-gesture-error".into())
                        .text_sm()
                        .text_color(danger)
                        .child(text),
                )
                .when(trust, |el| {
                    el.child(
                        Button::new("scm-approve")
                            .label("Approuver ce dépôt…")
                            .small()
                            .debug_selector(|| "scm-approve".into())
                            .on_click(move |_, window, cx| approve(&space, window, cx)),
                    )
                })
        });
        let busy_line = busy.map(|op| {
            let text = if op.phase == "abandoning" {
                format!("{} : abandonnée, en cours de fin", mask(&op.label))
            } else {
                format!("{} en cours…", mask(&op.label))
            };
            let id = op.op_id.clone();
            h_flex()
                .px(scaled(12., cx))
                .py(scaled(6., cx))
                .gap(scaled(8., cx))
                .child(
                    div()
                        .id("scm-busy")
                        .debug_selector(|| "scm-busy".into())
                        .flex_1()
                        .text_sm()
                        .child(text),
                )
                .when(op.phase != "abandoning", |el| {
                    el.child(
                        Button::new("scm-cancel-op")
                            .label("Annuler")
                            .small()
                            .debug_selector(|| "scm-cancel-op".into())
                            .on_click(move |_, _, cx| {
                                let id = id.clone();
                                let Some(conn) = conn(cx) else {
                                    return;
                                };
                                crate::sidebar::menu::request(
                                    cx,
                                    async move { conn.operation_cancel(&id).await },
                                    |_| {},
                                );
                            }),
                    )
                })
        });
        let truncated = status.truncated.then(|| {
            note(
                "scm-truncated",
                format!(
                    "{} fichiers montrés sur {}",
                    status.entries.len(),
                    status.total
                ),
                cx,
            )
        });
        root.children(busy_line)
            .child(self.render_commit_box(&status, blocked, window, cx))
            .children(error_line)
            .children(truncated)
            .child(self.render_list(&status, window, cx))
            .child(self.render_footer(&space, &status, blocked, cx))
    }
}

impl ScPanel {
    /// Pied : pousser, tirer, arbre ou liste, et le menu ⋯.
    fn render_footer(
        &self,
        space: &str,
        status: &v1::GitStatus,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let view = View::read(cx);
        let (s1, s2, s3) = (space.to_owned(), space.to_owned(), space.to_owned());
        let push = format!("Pousser ↑{}", status.ahead);
        let pull = format!("Tirer ↓{}", status.behind);
        let branch = status.branch.clone();
        h_flex()
            .flex_none()
            .px(scaled(8., cx))
            .py(scaled(6., cx))
            .gap(scaled(4., cx))
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                Button::new("scm-push")
                    .label(push)
                    .small()
                    .ghost()
                    .disabled(busy)
                    .debug_selector(|| "scm-push".into())
                    .on_click(move |_, _, cx| {
                        remote(&s1, v1::GitRemoteKind::Push, false, false, None, cx)
                    }),
            )
            .child(
                Button::new("scm-pull")
                    .label(pull)
                    .small()
                    .ghost()
                    .disabled(busy)
                    .debug_selector(|| "scm-pull".into())
                    .on_click(move |_, _, cx| {
                        remote(&s2, v1::GitRemoteKind::Pull, false, false, None, cx)
                    }),
            )
            .child(div().flex_1())
            .child(
                Button::new("scm-view")
                    .label(match view {
                        View::Tree => "Liste",
                        View::List => "Arbre",
                    })
                    .accessibility_label(match view {
                        View::Tree => "Montrer en liste",
                        View::List => "Montrer en arbre",
                    })
                    .small()
                    .ghost()
                    .debug_selector(|| "scm-view".into())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        let next = match view {
                            View::Tree => View::List,
                            View::List => View::Tree,
                        };
                        next.write(cx);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("scm-more")
                    .icon(gpui_kit::assets::IconName::Ellipsis)
                    .accessibility_label("Plus d'actions git")
                    .small()
                    .ghost()
                    .disabled(busy)
                    .debug_selector(|| "scm-more".into())
                    .dropdown_menu(move |menu, _, _| {
                        let item = |label: &'static str, run: Box<MenuRun>| {
                            PopupMenuItem::new(label).on_click(move |_, window, cx| run(window, cx))
                        };
                        let s = s3.clone();
                        let remote_item = move |kind| {
                            let s = s.clone();
                            Box::new(move |_: &mut Window, cx: &mut App| {
                                remote(&s, kind, false, false, None, cx)
                            }) as Box<MenuRun>
                        };
                        let (sf, sb, sr) = (s3.clone(), branch.clone(), s3.clone());
                        let (ss, sp) = (s3.clone(), s3.clone());
                        menu.item(item("Récupérer", remote_item(v1::GitRemoteKind::Fetch)))
                            .item(item(
                                "Forcer la poussée",
                                Box::new(move |window, cx| {
                                    let s = sf.clone();
                                    confirm(
                                        window,
                                        cx,
                                        format!("Forcer la poussée de {sb} ?"),
                                        "Les commits du distant absents ici seront perdus".into(),
                                        "Forcer la poussée",
                                        move |_, cx| {
                                            remote(
                                                &s,
                                                v1::GitRemoteKind::Push,
                                                true,
                                                false,
                                                None,
                                                cx,
                                            )
                                        },
                                    )
                                }),
                            ))
                            .item(item("Synchroniser", remote_item(v1::GitRemoteKind::Sync)))
                            .item(item(
                                "Publier la branche",
                                remote_item(v1::GitRemoteKind::Publish),
                            ))
                            .item(item(
                                "Remiser",
                                Box::new(move |_, cx| ref_op(&ss, v1::GitRefKind::StashPush, cx)),
                            ))
                            .item(item(
                                "Restaurer le dernier stash",
                                Box::new(move |_, cx| ref_op(&sp, v1::GitRefKind::StashPop, cx)),
                            ))
                            .item(item(
                                "Annuler la dernière action",
                                Box::new(move |window, cx| undo(&sr, window, cx)),
                            ))
                    }),
            )
    }
}

#[cfg(test)]
pub(crate) mod tests;
