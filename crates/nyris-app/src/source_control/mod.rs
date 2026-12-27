//! Panneau « Modifications » de la barre de droite (spec J5 §5.7) : fichiers de l'espace montré par
//! section, gestes (indexer, retirer, abandonner, marquer résolu), message, valider, pousser et
//! tirer, annuler. Le démon tient l'état : chaque geste est une requête, le statut relu suit.
//!
//! Le modèle (`ScModel`) est par espace et tenu par `Link` ; la vue (`ScPanel`) est par fenêtre et
//! suit l'espace qu'elle montre.

pub(crate) mod banners;
pub(crate) mod commit_box;
pub(crate) mod header;
pub(crate) mod list;
pub(crate) mod model;
pub(crate) mod trust_dialog;

use std::collections::HashSet;
use std::future::Future;
use std::rc::Rc;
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
use trust_dialog::Retry;
#[cfg(test)]
pub(crate) use trust_dialog::{commands, shown, trust_lines};

/// « Restaurer le dernier stash » sans stash : l'entrée du menu ⋯ grisée, la commande refusée.
pub(crate) const NO_STASH: &str = "Aucun stash à restaurer";

/// Stashes de `space` d'après son dernier statut lu ; `None` : statut pas encore lu.
fn stash_count(space: &str, cx: &App) -> Option<u32> {
    let model = model_of(space, cx)?;
    model.read(cx).status.as_ref().map(|s| s.stashes)
}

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

pub(crate) fn toast(note: Notification, text: &str, cx: &mut App) {
    #[cfg(test)]
    TOASTS.with(|t| t.borrow_mut().push(text.to_owned()));
    let _ = text;
    show_toast(note, cx);
}

/// Refus du démon dit dans le panneau : les codes de J5a d'abord (certains ont ailleurs un autre
/// texte), puis ceux de la barre de gauche. `git_failed`, `hook_failed` et `signing_failed` montrent la
/// sortie de git, masquée.
pub(crate) fn error_text(e: &ClientError) -> String {
    let ClientError::Daemon(d) = e else {
        return crate::sidebar::error_text(e);
    };
    let message = d.message.as_str();
    match d.code.as_str() {
        // `Connection::require` : capacité `git.v1` absente, rien d'envoyé.
        "unknown_method" => crate::daemon_link::NO_GIT.into(),
        // Démon J5a : une sorte de geste plus récente que lui (« Accélérer le graphe ») lui arrive vide.
        "invalid_argument" if message == "unknown ref operation" => {
            crate::daemon_link::NO_GIT.into()
        }
        "unsupported" => "Pas encore pris en charge par ce démon".into(),
        "too_large" => "Trop volumineux".into(),
        "not_a_git_repository" => "Pas un dépôt git".into(),
        // `GitDiffFile` sur un fichier en conflit, quelle que soit sa lettre.
        "conflicts" if message == "open the conflict view" => {
            "Fichier en conflit : ouvrez la vue de conflit (« Ouvrir la vue de conflit »)".into()
        }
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
        // Sortie du crochet ou de la signature, masquée par le démon : ses 5 dernières lignes, chacune
        // sans caractère caché (une sortie de lint-staged pousserait sinon le champ hors de vue).
        "hook_failed" | "signing_failed" => {
            let lines: Vec<&str> = message.lines().filter(|l| !l.trim().is_empty()).collect();
            let tail = lines[lines.len().saturating_sub(5)..]
                .iter()
                .map(|l| crate::terminal::hyperlink::display(l))
                .collect::<Vec<_>>()
                .join("\n");
            crate::sidebar::error_text(&ClientError::Daemon(v1::Error {
                code: d.code.clone(),
                message: tail,
            }))
        }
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
            m.retried = false;
            m.refresh(conn, cx)
        });
    }
}

/// Refus d'un geste sur `space` : son texte dans le panneau ; `git_trust_required` ouvre aussi la
/// boîte d'approbation, qui relance `retry` (le geste) une fois le dépôt approuvé. Le geste relancé,
/// refusé encore, dit seulement son erreur.
fn refused(space: &str, e: &ClientError, retry: Option<Retry>, cx: &mut App) {
    let (text, trust) = (error_text(e), code(e) == "git_trust_required");
    let again =
        model_of(space, cx).is_some_and(|m| m.update(cx, |m, _| std::mem::take(&mut m.retried)));
    if trust
        && !again
        && let Some(retry) = retry
    {
        trust_dialog::ask(space, Some(retry), cx);
    }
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
    let req = v1::GitStage {
        workspace_id: space.to_owned(),
        paths,
        unstage,
        ..Default::default()
    };
    stage_req(req, cx);
}

/// « Garder l'actuel » / « Garder l'entrant » d'un fichier en conflit (`checkout --ours|--theirs`).
pub(crate) fn take(space: &str, path: String, side: v1::ConflictSide, cx: &mut App) {
    let req = v1::GitStage {
        workspace_id: space.to_owned(),
        paths: vec![path],
        take: side as i32,
        ..Default::default()
    };
    stage_req(req, cx);
}

/// `GitStage` envoyé ; des marqueurs restés (« Marquer résolu ») : un toast qui nomme le fichier.
fn stage_req(req: v1::GitStage, cx: &mut App) {
    let (ws, again) = (req.workspace_id.clone(), req.clone());
    send(
        &ws.clone(),
        cx,
        move |conn, _| async move { conn.git_stage(req).await },
        move |got, cx| match got {
            Ok(()) => reread(&ws, cx),
            Err(e) => match banners::markers_left(&e) {
                Some(text) => toast(Notification::warning(text.clone()), &text, cx),
                None => refused(
                    &ws,
                    &e,
                    Some(Rc::new(move |cx| stage_req(again.clone(), cx))),
                    cx,
                ),
            },
        },
    );
}

/// `run` dans la fenêtre des toasts : relance d'un geste qui demande une fenêtre (abandon, annuler).
pub(crate) fn in_window(cx: &mut App, run: impl FnOnce(&mut Window, &mut App) + 'static) {
    if let Some(window) = crate::menus::toast_window(cx) {
        window.update(cx, |_, window, cx| run(window, cx)).ok();
    }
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
                    None => {
                        let (s, p) = (ws.clone(), again.clone());
                        let retry: Retry = Rc::new(move |cx| {
                            let (s, p) = (s.clone(), p.clone());
                            in_window(cx, move |w, cx| discard_sent(&s, p, permanent, w, cx))
                        });
                        refused(&ws, &e, Some(retry), cx)
                    }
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
            m.typed = Some(message.clone());
            m.error = None;
            cx.notify();
        });
    }
    let retry: Retry = {
        let (space, message) = (space.to_owned(), message.clone());
        Rc::new(move |cx| commit(&space, message.clone(), amend, then, cx))
    };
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
                claim_done(&op_id, cx, move |done, cx| {
                    // Le démon pousse ou synchronise dans la même opération : il dit si le commit est
                    // fait (`committed`), et c'est alors la suite qui a échoué.
                    let committed = done.committed;
                    match outcome_of(done) {
                        Ok(result) => {
                            commit_done(&ws, &id, true, cx);
                            reread(&ws, cx);
                            // Absent (démon d'avant le champ) : un commit fait est toujours journalisé.
                            if result.journaled != Some(false) {
                                undo_toast(&ws, cx);
                            }
                        }
                        Err(e) => commit_failed(&ws, &id, &e, committed, then, retry, cx),
                    }
                })
            }
            Err(e) => refused(&ws, &e, Some(retry), cx),
        },
    );
}

/// Échec `e` de la validation `op_id` sur `space`. `committed` (dit par le démon) : le commit est fait,
/// seule la suite `then` a échoué ; traité comme un commit réussi suivi d'un refus distant
/// (`remote_failed`, qui propose « Tirer puis pousser »).
fn commit_failed(
    space: &str,
    op_id: &str,
    e: &ClientError,
    committed: bool,
    then: v1::GitThen,
    retry: Retry,
    cx: &mut App,
) {
    let current = commit_done(space, op_id, committed, cx);
    if committed {
        reread(space, cx);
        undo_toast(space, cx);
        let kind = match then {
            v1::GitThen::Sync => v1::GitRemoteKind::Sync,
            _ => v1::GitRemoteKind::Push,
        };
        return remote_failed(space, kind, false, None, e, cx);
    }
    if current {
        return refused(space, e, Some(retry), cx);
    }
    // Issue d'une validation lâchée (connexion perdue) : son erreur, sans toucher à la validation
    // en cours.
    if let Some(m) = model_of(space, cx) {
        m.update(cx, |m, cx| {
            m.error = Some(error_text(e));
            cx.notify();
        });
    }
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
            let unchanged = m.typed.as_ref().is_none_or(|t| *t == m.sent);
            if ok && unchanged {
                m.draft = None;
                m.typed = None;
                m.committed += 1;
            }
        }
        cx.notify();
        current
    })
}

/// L'issue de l'opération `op_id`, réclamée une fois (`ProjectsModel::claim`).
pub(crate) fn claim(
    op_id: &str,
    cx: &mut App,
    then: impl FnOnce(Result<(), ClientError>, &mut App) + 'static,
) {
    claim_result(op_id, cx, move |outcome, cx| then(outcome.map(drop), cx))
}

/// `claim`, avec le résultat de l'opération réussie.
fn claim_result(
    op_id: &str,
    cx: &mut App,
    then: impl FnOnce(Result<v1::OperationResult, ClientError>, &mut App) + 'static,
) {
    claim_done(op_id, cx, move |done, cx| then(outcome_of(done), cx))
}

/// Issue de `done` : son résultat, ou son erreur.
fn outcome_of(done: v1::OperationDone) -> Result<v1::OperationResult, ClientError> {
    match done.outcome {
        Some(v1::operation_done::Outcome::Error(e)) => Err(ClientError::Daemon(e)),
        Some(v1::operation_done::Outcome::Result(r)) => Ok(r),
        None => Ok(v1::OperationResult::default()),
    }
}

/// `claim`, avec l'`OperationDone` entier.
fn claim_done(op_id: &str, cx: &mut App, then: impl FnOnce(v1::OperationDone, &mut App) + 'static) {
    let Some(link) = Link::global(cx) else {
        return;
    };
    let projects = link.read(cx).projects.clone();
    let then = Box::new(then);
    projects.update(cx, |m, cx| m.claim(op_id, then, cx));
}

/// Opération distante sur `space`. Refus : `remote_failed`. Faite : `next` suit (« Tirer puis
/// pousser »).
pub(crate) fn remote(
    space: &str,
    kind: v1::GitRemoteKind,
    force: bool,
    next: Option<v1::GitRemoteKind>,
    cx: &mut App,
) {
    let ws = space.to_owned();
    let failed = move |e: ClientError, cx: &mut App| remote_failed(&ws, kind, force, next, &e, cx);
    let ws = space.to_owned();
    send(
        space,
        cx,
        move |conn, workspace_id| async move {
            let req = v1::GitRemoteOp {
                workspace_id,
                kind: kind as i32,
                force,
                ..Default::default()
            };
            conn.git_remote_op(req).await
        },
        move |got, cx| match got {
            Ok(op_id) => claim_result(&op_id, cx, move |outcome, cx| match outcome {
                Ok(result) => {
                    reread(&ws, cx);
                    toast_if_journaled(&ws, &result, cx);
                    if let Some(next) = next {
                        remote(&ws, next, false, None, cx);
                    }
                }
                Err(e) => failed(e, cx),
            }),
            Err(e) => failed(e, cx),
        },
    );
}

/// Toast « Annuler » d'un geste fini qui a écrit une ligne au journal (Ruling B2) : un tirer déjà à
/// jour ou un remisage sans rien à remiser n'en écrit pas, le toast viserait l'opération d'avant.
pub(crate) fn toast_if_journaled(space: &str, result: &v1::OperationResult, cx: &mut App) {
    if result.journaled == Some(true) {
        undo_toast(space, cx);
    }
}

/// Refus de l'opération distante `kind` de `space` : `rejected_non_fast_forward` → toast « Tirer
/// puis pousser » ; `dirty_worktree` sur un tirer → « Remiser et tirer » ; autres : dans le panneau,
/// l'opération relancée après approbation.
fn remote_failed(
    space: &str,
    kind: v1::GitRemoteKind,
    force: bool,
    next: Option<v1::GitRemoteKind>,
    e: &ClientError,
    cx: &mut App,
) {
    let ws = space.to_owned();
    match (code(e), kind) {
        ("rejected_non_fast_forward", _) => offer(
            error_text(e),
            "Tirer puis pousser",
            "pull-then-push",
            move |cx| {
                let push = Some(v1::GitRemoteKind::Push);
                remote(&ws, v1::GitRemoteKind::Pull, false, push, cx)
            },
            cx,
        ),
        ("dirty_worktree", v1::GitRemoteKind::Pull) => offer(
            error_text(e),
            "Remiser et tirer",
            "stash-and-pull",
            move |cx| stash_and_pull(&ws, next, cx),
            cx,
        ),
        _ => {
            let retry: Retry = Rc::new(move |cx| remote(&ws, kind, force, next, cx));
            refused(space, e, Some(retry), cx)
        }
    }
}

/// « Remiser et tirer » de `space` : remiser, tirer, puis restaurer le stash, chaque pas un geste du
/// démon (jamais `--autostash`, spec §5.6, erratum J5a final), puis `next`. Le stash restauré est le
/// sien, par son sha (`refs/stash` est partagé par les worktrees) ; rien remisé : aucune restauration.
/// Tirer refusé : arrêt, les changements restent dans le stash. Restauration en conflit : le démon
/// garde le stash, c'est dit.
fn stash_and_pull(space: &str, next: Option<v1::GitRemoteKind>, cx: &mut App) {
    let ws = space.to_owned();
    // Absent (démon qui ne le dit pas) : le stash n'est pas restauré à l'aveugle.
    let pulled = Rc::new(move |result: v1::OperationResult, cx: &mut App| {
        pull_then_pop(&ws, result.stash, next, cx)
    });
    ref_then(space, ref_kind(v1::GitRefKind::StashPush), pulled, cx);
}

/// Tirer de « Remiser et tirer », puis restaurer `stash` (sha du stash créé ; vide : rien remisé ;
/// `None` : inconnu). Tirer refusé : le stash gardé, dit, « Réessayer » refait ce pas-ci.
fn pull_then_pop(
    space: &str,
    stash: Option<String>,
    next: Option<v1::GitRemoteKind>,
    cx: &mut App,
) {
    let ws = space.to_owned();
    let kept = {
        let stash = stash.clone();
        move |ws: &str, e: &ClientError, cx: &mut App| {
            let text = format!("{} : vos changements restent dans le stash", error_text(e));
            let (s, st) = (ws.to_owned(), stash.clone());
            offer(
                text,
                "Réessayer",
                "stash-pull-retry",
                move |cx| pull_then_pop(&s, st.clone(), next, cx),
                cx,
            );
            reread(ws, cx);
        }
    };
    let failed = kept.clone();
    send(
        space,
        cx,
        |conn, workspace_id| async move {
            let req = v1::GitRemoteOp {
                workspace_id,
                kind: v1::GitRemoteKind::Pull as i32,
                ..Default::default()
            };
            conn.git_remote_op(req).await
        },
        move |got, cx| match got {
            Ok(op_id) => claim(&op_id, cx, move |outcome, cx| match (outcome, stash) {
                (Err(e), _) => kept(&ws, &e, cx),
                (Ok(()), Some(sha)) if !sha.is_empty() => {
                    let s = ws.clone();
                    let popped = Rc::new(move |_, cx: &mut App| popped(&s, next, cx));
                    let pop = v1::GitRefOp {
                        target: sha,
                        ..ref_kind(v1::GitRefKind::StashPop)
                    };
                    ref_then(&ws, pop, popped, cx)
                }
                (Ok(()), Some(_)) => {
                    reread(&ws, cx);
                    if let Some(next) = next {
                        remote(&ws, next, false, None, cx);
                    }
                }
                (Ok(()), None) => {
                    let text = "Tiré ; vos changements sont dans le dernier stash";
                    toast(Notification::warning(text), text, cx);
                    reread(&ws, cx);
                }
            }),
            Err(e) => failed(&ws, &e, cx),
        },
    );
}

/// Statut illisible après la restauration du stash : la suite (pousser) n'est pas lancée à l'aveugle.
const STATUS_UNREADABLE: &str =
    "Statut illisible : le stash est restauré, vérifiez avant de pousser";

/// Stash restauré par « Remiser et tirer » : des conflits restés disent le stash gardé ; un statut
/// illisible arrête là ; sinon `next`.
fn popped(space: &str, next: Option<v1::GitRemoteKind>, cx: &mut App) {
    let ws = space.to_owned();
    send(
        space,
        cx,
        |conn, workspace_id| async move { conn.git_status_get(&workspace_id).await },
        move |got, cx| match got {
            Err(_) => toast(
                Notification::warning(STATUS_UNREADABLE),
                STATUS_UNREADABLE,
                cx,
            ),
            Ok(s) if s.entries.iter().any(|e| !e.conflict.is_empty()) => {
                let text = "Tiré, mais vos changements reviennent en conflit : le stash est gardé";
                toast(Notification::warning(text), text, cx);
            }
            Ok(_) => {
                if let Some(next) = next {
                    remote(&ws, next, false, None, cx);
                }
            }
        },
    );
}

/// Opération de références de `space` (remiser, créer une branche, continuer, abandonner…) :
/// `req` sans espace, qui est posé ici.
pub(crate) fn ref_op(space: &str, req: v1::GitRefOp, cx: &mut App) {
    let ws = space.to_owned();
    ref_then(
        space,
        req,
        Rc::new(move |result, cx| toast_if_journaled(&ws, &result, cx)),
        cx,
    )
}

/// Suite d'une opération de références faite, avec son résultat.
pub(crate) type RefThen = Rc<dyn Fn(v1::OperationResult, &mut App)>;

/// Refus d'une opération de références que l'appelant dit lui-même : vrai s'il l'a traité.
pub(crate) type RefFailed = Rc<dyn Fn(&ClientError, &mut App) -> bool>;

/// `ref_op`, puis `then` une fois faite.
fn ref_then(space: &str, req: v1::GitRefOp, then: RefThen, cx: &mut App) {
    ref_with(space, req, then, None, cx)
}

/// `ref_then` ; un refus passe d'abord par `failed`. Extraire une branche distante seule
/// (`remote_only_branch`) propose « Créer une branche locale » qui la suit ; autres refus : `refused`.
pub(crate) fn ref_with(
    space: &str,
    req: v1::GitRefOp,
    then: RefThen,
    failed: Option<RefFailed>,
    cx: &mut App,
) {
    let req = v1::GitRefOp {
        workspace_id: space.to_owned(),
        ..req
    };
    let (ws, again, next, f) = (space.to_owned(), req.clone(), then.clone(), failed.clone());
    let retry: Retry = Rc::new(move |cx| {
        let space = again.workspace_id.clone();
        ref_with(&space, again.clone(), next.clone(), f.clone(), cx)
    });
    let name = req.name.clone();
    let fail = Rc::new(move |e: &ClientError, cx: &mut App| {
        if failed.as_ref().is_some_and(|f| f(e, cx)) {
            return;
        }
        if code(e) == "remote_only_branch"
            && let Some(local) = crate::graph::actions::local_of(&name)
        {
            let track = v1::GitRefOp {
                name: local.to_owned(),
                target: name.clone(),
                checkout: true,
                ..ref_kind(v1::GitRefKind::BranchCreate)
            };
            let s = ws.clone();
            return offer(
                error_text(e),
                "Créer une branche locale",
                "track-remote",
                move |cx| ref_op(&s, track.clone(), cx),
                cx,
            );
        }
        refused(&ws, e, Some(retry.clone()), cx)
    });
    let (ws, f2) = (space.to_owned(), fail.clone());
    send(
        space,
        cx,
        move |conn, _| async move { conn.git_ref_op(req).await },
        move |got, cx| match got {
            Ok(op_id) => claim_result(&op_id, cx, move |outcome, cx| match outcome {
                Ok(result) => {
                    reread(&ws, cx);
                    then(result, cx)
                }
                Err(e) => f2(&e, cx),
            }),
            Err(e) => fail(&e, cx),
        },
    );
}

/// Forcer la poussée de `space` (sa branche `branch`), toujours confirmé ; rien au journal.
pub(crate) fn force_push(space: &str, branch: &str, window: &mut Window, cx: &mut App) {
    let s = space.to_owned();
    confirm(
        window,
        cx,
        format!(
            "Forcer la poussée de {} ?",
            crate::terminal::hyperlink::display(branch)
        ),
        "Les commits du distant absents ici seront perdus, sans annulation".into(),
        "Forcer la poussée",
        move |_, cx| remote(&s, v1::GitRemoteKind::Push, true, None, cx),
    )
}

/// Continuer, passer ou abandonner l'opération en cours de `space`. Passer et abandonner perdent du
/// travail sans ligne au journal (spec J5 §5.12) : confirmés, « sans annulation ».
pub(crate) fn operation_step(space: &str, kind: v1::GitRefKind, window: &mut Window, cx: &mut App) {
    let (title, text, ok) = match kind {
        v1::GitRefKind::Abort => (
            "Abandonner l'opération en cours ?",
            "Les résolutions déjà faites seront perdues, sans annulation",
            "Abandonner",
        ),
        v1::GitRefKind::Skip => (
            "Passer le commit en cours ?",
            "Ses changements ne seront pas appliqués, sans annulation",
            "Passer",
        ),
        _ => return ref_op(space, ref_kind(kind), cx),
    };
    let s = space.to_owned();
    confirm(window, cx, title.into(), text.into(), ok, move |_, cx| {
        ref_op(&s, ref_kind(kind), cx)
    })
}

// « Annuler la dernière opération git » du menu Git : sans liaison, donc sans équivalent clavier.
// Avec `nyris::GitUndo`, macOS montrerait ⌘Z au menu et y ferait tomber tout ⌘Z non traité
// (terminal compris), hors du contexte `SourceControl`.
gpui::actions!(source_control, [UndoFromMenu]);

/// Valider ou modifier depuis une fenêtre d'onglets, qui n'a pas de message.
pub(crate) const FULL_WINDOW_ONLY: &str =
    "Valider et modifier un commit se font dans une fenêtre complète, depuis Modifications";

/// Commande « Git » de la palette, du menu ou d'un raccourci.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Command {
    Fetch,
    Pull,
    Push,
    ForcePush,
    Sync,
    Publish,
    Commit,
    CommitAndPush,
    Amend,
    Stash,
    StashPop,
    Undo,
    Continue,
    Abort,
    Skip,
}

/// `command` sur l'espace de la fenêtre de `shell`. La barre de droite s'ouvre sur Modifications,
/// où se lisent l'avancement et les refus ; sans espace git, elle prend aussi le focus, sur l'état
/// vide du panneau. Fenêtre d'onglets (pas de barre) : les gestes sans le message.
pub(crate) fn run(shell: &Shell, command: Command, window: &mut Window, cx: &mut App) {
    use crate::right_bar::Panel;
    use v1::GitRemoteKind as Remote;
    let message = matches!(
        command,
        Command::Commit | Command::CommitAndPush | Command::Amend
    );
    if message && shell.kind == crate::windows::doc::WinKind::Tabs {
        return toast(Notification::info(FULL_WINDOW_ONLY), FULL_WINDOW_ONLY, cx);
    }
    let bar = shell.right_shown(cx).cloned();
    let was_open = bar.as_ref().is_some_and(|b| b.read(cx).open);
    let space = shell.current_space(cx);
    let git = !space.is_empty() && location(&space, cx).is_some_and(|(ws, _)| ws.kind != "folder");
    if let Some(bar) = &bar {
        bar.update(cx, |b, cx| {
            if git {
                b.reveal(Panel::Changes, cx)
            } else {
                b.show(Panel::Changes, window, cx)
            }
        });
    }
    if !git {
        return;
    }
    let remote_op = |kind, cx: &mut App| remote(&space, kind, false, None, cx);
    match command {
        Command::Fetch => remote_op(Remote::Fetch, cx),
        Command::Pull => remote_op(Remote::Pull, cx),
        Command::Push => remote_op(Remote::Push, cx),
        Command::Sync => remote_op(Remote::Sync, cx),
        Command::Publish => remote_op(Remote::Publish, cx),
        Command::ForcePush => {
            let branch = model_of(&space, cx)
                .and_then(|m| m.read(cx).status.as_ref().map(|s| s.branch.clone()))
                .or_else(|| location(&space, cx).map(|(ws, _)| ws.branch))
                .unwrap_or_default();
            force_push(&space, &branch, window, cx)
        }
        Command::Stash => ref_op(&space, ref_kind(v1::GitRefKind::StashPush), cx),
        Command::StashPop if stash_count(&space, cx) == Some(0) => {
            toast(Notification::info(NO_STASH), NO_STASH, cx)
        }
        Command::StashPop => ref_op(&space, ref_kind(v1::GitRefKind::StashPop), cx),
        Command::Undo => undo(&space, window, cx),
        Command::Continue => operation_step(&space, v1::GitRefKind::Continue, window, cx),
        Command::Abort => operation_step(&space, v1::GitRefKind::Abort, window, cx),
        Command::Skip => operation_step(&space, v1::GitRefKind::Skip, window, cx),
        Command::Commit | Command::CommitAndPush | Command::Amend => {
            let Some(panel) = bar.map(|b| b.read(cx).changes.clone()) else {
                return;
            };
            // Hors de la mise à jour de la coquille, que le panneau lit (`ScPanel::space`).
            window.defer(cx, move |window, cx| {
                panel.update(cx, |p, cx| {
                    // Le message est celui de l'espace montré avant, tant que `follow` n'a pas suivi :
                    // barre fermée ou autre espace, rien n'est validé, le message prend le focus.
                    let seen = was_open && p.showing() == Some(space.as_str());
                    p.follow(window, cx);
                    if matches!(command, Command::Amend) {
                        p.set_amend(true, window, cx);
                    }
                    let ready = seen && !p.message.read(cx).value().trim().is_empty();
                    match command {
                        Command::Commit if ready => p.commit(v1::GitThen::None, window, cx),
                        Command::CommitAndPush if ready => p.commit(v1::GitThen::Push, window, cx),
                        _ => p.message.update(cx, |m, cx| m.focus(window, cx)),
                    }
                })
            })
        }
    }
}

/// `GitRefOp` d'une seule sorte (`kind`), sans nom ni cible.
pub(crate) fn ref_kind(kind: v1::GitRefKind) -> v1::GitRefOp {
    v1::GitRefOp {
        kind: kind as i32,
        ..Default::default()
    }
}

/// Toast d'un refus qui propose sa suite (`label`).
pub(crate) fn offer(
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
            let text = format!(
                "Annuler : {}",
                crate::terminal::hyperlink::display(&plan.label)
            );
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
                    // Noms de référence et sujet viennent du dépôt : sans caractère caché.
                    let display = crate::terminal::hyperlink::display;
                    let steps: Vec<String> = plan.steps.iter().map(|s| display(s)).collect();
                    let mut text = steps.join("\n");
                    if plan.already_pushed {
                        text.push_str(
                            "\nCe commit est déjà poussé : l'annuler demandera de forcer",
                        );
                    }
                    let title = format!("Annuler : {}", display(&plan.label));
                    confirm(window, cx, title, text, "Annuler l'action", move |_, cx| {
                        undo_run(&ws, cx)
                    });
                }
                Err(e) if code(&e) == "git_trust_required" => {
                    let s = ws.clone();
                    let retry: Retry = Rc::new(move |cx| {
                        in_window(cx, {
                            let s = s.clone();
                            move |w, cx| undo(&s, w, cx)
                        })
                    });
                    refused(&ws, &e, Some(retry), cx)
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
            Err(e) if code(&e) == "git_trust_required" => {
                let s = ws.clone();
                refused(&ws, &e, Some(Rc::new(move |cx| undo_run(&s, cx))), cx)
            }
            Err(e) => {
                let text = error_text(&e);
                toast(Notification::error(text.clone()), &text, cx);
            }
        },
    );
}

/// Dialogue de confirmation : « Annuler » (Échap) ou `ok` (danger), qui lance `run`.
pub(crate) fn confirm(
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
pub(crate) fn location(space: &str, cx: &App) -> Option<(v1::Workspace, Option<v1::GitTrust>)> {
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
    /// Suivi par la ligne choisie, jamais gardé : le menu de la ligne s'y ouvre, sous elle.
    row_focus: FocusHandle,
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
        let mut subs = vec![
            cx.subscribe_in(&message, window, |p, _, e: &InputEvent, window, cx| {
                p.on_message(e, window, cx)
            }),
            // F6 et l'ouverture focalisent la région : la liste prend le focus, si la barre montre
            // ce panneau (sinon, c'est Ports qui le prend).
            cx.on_focus(region, window, |p, window, cx| {
                if p.in_bar(cx) {
                    window.focus(&p.list_focus, cx)
                }
            }),
        ];
        let row_focus = cx.focus_handle();
        // Un clic sur la ligne, ou la fermeture de son menu, la focaliserait : la liste le reprend.
        subs.push(cx.on_focus(&row_focus, window, |p, window, cx| {
            window.focus(&p.list_focus, cx)
        }));
        ScPanel {
            shell,
            list_focus: cx.focus_handle(),
            row_focus,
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

    /// La barre de droite de la fenêtre montre ce panneau.
    fn in_bar(&self, cx: &App) -> bool {
        let bar = self
            .shell
            .upgrade()
            .and_then(|s| s.read(cx).right_bar.clone());
        bar.is_none_or(|b| b.read(cx).current(cx) == crate::right_bar::Panel::Changes)
    }

    /// Espace montré par la coquille ; `None` : état vide ou « Hors projet ».
    pub(crate) fn space(&self, cx: &App) -> Option<String> {
        let space = self.shell.upgrade()?.read(cx).current_space(cx);
        (!space.is_empty()).then_some(space)
    }

    /// Espace dont le champ porte le message (le dernier suivi par `follow`).
    fn showing(&self) -> Option<&str> {
        self.shown.as_ref().map(|(s, _)| s.as_str())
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
            InputEvent::Change => {
                let (text, amend) = (self.message.read(cx).value().to_string(), self.amend);
                if let Some(m) = self.model(cx) {
                    m.update(cx, |m, _| {
                        // Le brouillon gardé est celui d'un commit nouveau, jamais celui d'une modification.
                        if !amend {
                            m.draft = Some(text.clone());
                        }
                        m.typed = Some(text);
                    });
                }
                cx.notify();
            }
            _ => {}
        }
    }

    /// Valide le message (bouton, ⌘↩ / Ctrl-Entrée dans le champ) ; vide : rien.
    pub(crate) fn commit(&mut self, then: v1::GitThen, _: &mut Window, cx: &mut Context<Self>) {
        let message = self.message.read(cx).value().to_string();
        let Some(space) = self.space(cx) else {
            return;
        };
        // Le champ porte le message d'un autre espace tant que `follow` n'a pas suivi : refusé.
        if self.showing() != Some(space.as_str()) {
            return;
        }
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
        // Curseur à la fin (sans prendre le focus) : la frappe continue le message.
        let end = text.len();
        self.message.update(cx, |s, cx| {
            s.set_value(text, window, cx);
            s.set_selected_range(end..end, cx);
        });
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
            // ⌘Z (Ctrl-Z) : la dernière opération git ; le message, plus profond, garde la sienne.
            .key_context("SourceControl")
            .size_full()
            .min_h_0();
        let Some(space) = self.space(cx) else {
            return root.child(note(
                "scm-empty",
                "Aucun dépôt montré : ouvrez un espace d'un projet git",
                cx,
            ));
        };
        let place = location(&space, cx);
        if place.as_ref().is_some_and(|(ws, _)| ws.kind == "folder") {
            return root.child(note("scm-not-repo", banners::NOT_REPO, cx));
        }
        if let Some(text) = Link::global(cx).and_then(|l| l.read(cx).git_too_old.clone()) {
            return root.child(banners::too_old(text, cx));
        }
        let Some(model) = model_of(&space, cx) else {
            return root.child(note("scm-loading", "Chargement…", cx));
        };
        let m = model.read(cx);
        let Some(status) = m.status.clone() else {
            return match m.load_error.clone() {
                Some(_) if m.load_code == "not_a_git_repository" => {
                    root.child(note("scm-not-repo", banners::NOT_REPO, cx))
                }
                Some(text) if m.load_code == "git_too_old" => {
                    root.child(banners::too_old(text, cx))
                }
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
                            .on_click(move |_, window, cx| {
                                trust_dialog::open(&space, None, window, cx)
                            }),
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
        let truncated = status
            .truncated
            .then(|| note("scm-truncated", banners::too_many(status.total), cx));
        let untrusted = place
            .as_ref()
            .and_then(|(_, t)| t.as_ref())
            .filter(|t| banners::untrusted(t))
            .map(|_| banners::untrusted_banner(&space, cx));
        let conflicts = status
            .entries
            .iter()
            .filter(|e| !e.conflict.is_empty())
            .count();
        let operation = status
            .operation
            .as_ref()
            .filter(|op| !op.kind.is_empty())
            .map(|op| banners::operation_banner(&space, op, conflicts, blocked, cx));
        root.child(self.render_header(&space, &status, blocked, cx))
            .children(busy_line)
            .children(untrusted)
            .children(operation)
            .child(self.render_commit_box(&status, blocked, window, cx))
            .children(error_line)
            .children(truncated)
            .child(self.render_list(&status, window, cx))
            .child(self.render_footer(&space, &status, blocked, cx))
    }
}

impl ScPanel {
    /// Pied : pousser, tirer, arbre ou liste.
    fn render_footer(
        &self,
        space: &str,
        status: &v1::GitStatus,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let view = View::read(cx);
        let (s1, s2) = (space.to_owned(), space.to_owned());
        let push = format!("Pousser ↑{}", status.ahead);
        let pull = format!("Tirer ↓{}", status.behind);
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
                        remote(&s1, v1::GitRemoteKind::Push, false, None, cx)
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
                        remote(&s2, v1::GitRemoteKind::Pull, false, None, cx)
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
    }
}

#[cfg(test)]
pub(crate) mod tests;
