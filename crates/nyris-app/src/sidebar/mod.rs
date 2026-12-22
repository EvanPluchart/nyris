//! Barre de projets : groupes, projets et espaces du démon (J3b).

use std::future::Future;

use gpui::{AppContext, Task};
use nyris_protocol::v1;
use nyris_runtime::client::ClientError;

use crate::gpui_tokio::Tokio;

pub mod add;
pub mod card;
pub mod delete;
pub mod empty;
pub mod import;
pub mod menu;
pub mod model;
pub mod nav;
pub mod new_workspace;
pub mod operations;
pub mod options;
pub mod pending;
pub mod plan;
pub mod state;
pub mod text_order;
pub mod trust;
pub mod view;

/// Refus du démon en français. Son message anglais n'est repris que là où il dit la cause
/// (`dubious_ownership`, `git_failed`, code inconnu) ; une autre erreur (connexion…) telle quelle.
pub fn error_text(e: &ClientError) -> String {
    let ClientError::Daemon(e) = e else {
        return e.to_string();
    };
    let message = &e.message;
    match e.code.as_str() {
        "not_found" => "Dossier introuvable".into(),
        "not_a_git_repository" => "Ce dossier n'est pas un dépôt git".into(),
        "dubious_ownership" => format!("Git refuse ce dépôt (propriétaire différent) : {message}"),
        "git_missing" => "git est introuvable".into(),
        "git_timeout" => "git ne répond pas".into(),
        "git_failed" => format!("git a échoué : {message}"),
        "invalid_name" => "Nom invalide".into(),
        "target_not_empty" => "Le dossier existe et n'est pas vide".into(),
        "git_identity_missing" => {
            "Identité git absente : renseignez user.name et user.email".into()
        }
        "unknown_project" | "unknown_workspace" | "unknown_group" => {
            "Introuvable : la liste a changé".into()
        }
        "invalid_argument" => "Action refusée par le démon".into(),
        "not_gone" => "Cet espace existe encore : seul un espace disparu s'oublie".into(),
        "orca_not_found" => "Aucun profil Orca sur cette machine".into(),
        "orca_busy" => "Orca écrit en ce moment : réessayez".into(),
        "orca_unreadable" => "Profil Orca illisible".into(),
        "unknown_method" => "Démon trop ancien".into(),
        // J3c (C22).
        "setup_decision_required" => "Script de setup non approuvé".into(),
        "branch_exists" => "Cette branche existe déjà ou est extraite ailleurs".into(),
        "dirty_worktree" => "L'espace a des changements non commités".into(),
        "archive_hook_failed" => format!("Le script d'archive a échoué : {message}"),
        "cancelled" => "Annulé".into(),
        "conflict" => "Changé ailleurs entre-temps : réessayez".into(),
        "setup_trust_mismatch" => {
            "Le script de setup de cet espace n'est pas celui approuvé : il n'a pas été exécuté"
                .into()
        }
        _ if message.is_empty() => e.code.clone(),
        _ => message.clone(),
    }
}

/// Avertissement d'une opération (`OperationResult.warnings`) en français ; un code inconnu (ou un
/// message du démon) tel quel (C29).
pub fn warning_text(code: &str) -> String {
    match code {
        "archive_untrusted" => "Script d'archive non approuvé : il n'a pas été exécuté".into(),
        _ => code.into(),
    }
}

/// Connexion pour une commande « Projets » : hors ligne, ou démon sans projets (le toast de la
/// barre, comme le flottant de J2c2), rien n'est ouvert.
pub(crate) fn project_conn(
    shell: &crate::shell::Shell,
    cx: &mut gpui::App,
) -> Option<std::sync::Arc<nyris_runtime::client::Connection>> {
    let Some(conn) = shell.connection(cx) else {
        crate::terminal::view::offline_hint(cx);
        return None;
    };
    if !model::supported(&conn) {
        model::unavailable(cx);
        return None;
    }
    Some(conn)
}

/// Espace racine du projet `id` : celui au chemin de son emplacement (décision 8 du plan ; un
/// worktree lié ajouté par son chemin est sa propre racine).
pub fn root_workspace<'a>(snap: &'a v1::ProjectSnapshot, id: &str) -> Option<&'a v1::Workspace> {
    snap.workspaces
        .iter()
        .find(|w| w.project_id == id && menu::is_project_root(w, snap))
}

/// Requête au démon sur Tokio, rendue au thread de l'app ; tâche perdue : erreur d'E/S.
pub(crate) fn call<R: Send + 'static>(
    cx: &impl AppContext,
    request: impl Future<Output = Result<R, ClientError>> + Send + 'static,
) -> Task<Result<R, ClientError>> {
    let task = Tokio::spawn(cx, request);
    cx.background_spawn(async move {
        task.await
            .unwrap_or_else(|e| Err(ClientError::Io(std::io::Error::other(e))))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused(code: &str, message: &str) -> ClientError {
        ClientError::Daemon(v1::Error {
            code: code.into(),
            message: message.into(),
        })
    }

    #[test]
    fn error_texts_are_french() {
        assert_eq!(
            error_text(&refused("not_a_git_repository", "not a git repository")),
            "Ce dossier n'est pas un dépôt git"
        );
        assert_eq!(
            error_text(&refused("git_identity_missing", "user.name unset")),
            "Identité git absente : renseignez user.name et user.email"
        );
        assert_eq!(
            error_text(&refused("orca_not_found", "no profile")),
            "Aucun profil Orca sur cette machine"
        );
        assert_eq!(
            error_text(&refused("dubious_ownership", "owned by someone else")),
            "Git refuse ce dépôt (propriétaire différent) : owned by someone else"
        );
        assert_eq!(
            error_text(&refused("git_failed", "fatal: bad object")),
            "git a échoué : fatal: bad object"
        );
        assert_eq!(
            error_text(&refused("not_gone", "workspace still exists")),
            "Cet espace existe encore : seul un espace disparu s'oublie"
        );
        assert_eq!(
            error_text(&refused("mystery", "")),
            "mystery",
            "message vide : le code"
        );
        // J3c (C22).
        for (code, french) in [
            ("setup_decision_required", "Script de setup non approuvé"),
            (
                "branch_exists",
                "Cette branche existe déjà ou est extraite ailleurs",
            ),
            ("dirty_worktree", "L'espace a des changements non commités"),
            ("cancelled", "Annulé"),
            ("conflict", "Changé ailleurs entre-temps : réessayez"),
        ] {
            assert_eq!(error_text(&refused(code, "english")), french, "{code}");
        }
        assert_eq!(
            error_text(&refused("archive_hook_failed", "exit 1")),
            "Le script d'archive a échoué : exit 1"
        );
        assert_eq!(
            error_text(&refused("db", "shutting down")),
            "shutting down",
            "code inconnu : le message tel quel"
        );
    }
}
