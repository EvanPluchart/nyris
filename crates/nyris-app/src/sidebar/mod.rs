//! Barre de projets : groupes, projets et espaces du démon (J3b).

use std::future::Future;

use gpui::{AppContext, Task};
use nyris_protocol::v1;
use nyris_runtime::client::ClientError;

use crate::gpui_tokio::Tokio;

pub mod add;
pub mod card;
pub mod clone;
pub mod delete;
pub mod empty;
pub mod form;
pub mod import;
pub mod menu;
pub mod model;
pub mod nav;
pub mod new_workspace;
pub mod operations;
pub mod options;
pub mod pending;
pub mod plan;
pub mod project_settings;
pub mod setup_invite;
pub mod state;
pub mod text_order;
pub mod trust;
pub mod view;

/// `text` sans les identifiants de ses URL (`https://***@hôte`) ni leurs paramètres : une URL de
/// clonage tapée avec un mot de passe ou un jeton revient dans les messages de git et le libellé de
/// l'opération.
pub(crate) fn mask(text: &str) -> String {
    let words = text.split_inclusive(char::is_whitespace);
    words.map(mask_word).collect()
}

/// Un mot, guillemets ouvrants à part. Jusqu'au dernier `@`, quitte à trop masquer : un mot de passe
/// mal encodé peut porter des `@`, `/` ou `:`. Un chemin absolu reste tel quel.
fn mask_word(word: &str) -> String {
    let bare = word.trim_start_matches(['\'', '"', '`', '(', '«']);
    if absolute_path(bare) {
        return word.into();
    }
    let quote = &word[..word.len() - bare.len()];
    let (scheme, rest) = bare.split_at(bare.find("://").map_or(0, |i| i + 3));
    let secret = |user: &str, host: &str| {
        user != "git" && (!scheme.is_empty() || user.contains(':') || token(user, host))
    };
    let (user, host) = match rest.rsplit_once('@') {
        Some((user, host)) if secret(user, host) => ("***@", host),
        _ => ("", rest),
    };
    match host.split_once('?') {
        // Sans schéma, `h/r?access_token=X` se reconnaît à son chemin et à son `=`.
        Some((host, query))
            if !scheme.is_empty() || (host.contains('/') && query.contains('=')) =>
        {
            let end = &query[query.trim_end().len()..];
            format!("{quote}{scheme}{user}{host}?***{end}")
        }
        _ => format!("{quote}{scheme}{user}{host}"),
    }
}

/// `/r/x`, `C:\r\x` ou `C:/r/x` ; ni `//user:pw@h/r`, ni un mot qui porte une URL.
fn absolute_path(word: &str) -> bool {
    let rooted = match word.as_bytes() {
        [b'/', b'/', ..] => false,
        [b'/', ..] => true,
        [drive, b':', b'/' | b'\\', ..] => drive.is_ascii_alphabetic(),
        _ => false,
    };
    rooted && !word.contains("://")
}

/// `user@host…` sans schéma ni `:` dans `user` : un jeton, si un chemin suit l'hôte (`JETON@h/r`,
/// `JETON@h:8443/r`). Pas une adresse SSH (`evan@h:dépôt`), ni un courriel, ni un paquet dans un
/// chemin (`node_modules/@types/x`).
fn token(user: &str, host: &str) -> bool {
    let port = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    let url = |host: &str| host.split_once(':').is_none_or(|(_, p)| port(p));
    !user.ends_with(['/', '\\']) && host.split_once('/').is_some_and(|(host, _)| url(host))
}

/// Refus du démon en français, identifiants d'URL masqués. Son message anglais n'est repris que là où il dit la cause
/// (`dubious_ownership`, `git_failed`, code inconnu) ; une autre erreur (connexion…) telle quelle.
pub fn error_text(e: &ClientError) -> String {
    mask(&refusal_text(e))
}

fn refusal_text(e: &ClientError) -> String {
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
        _ => mask(code),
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

    /// Identifiants d'URL jamais montrés, où qu'ils soient dans le texte ; une adresse scp sans mot
    /// de passe reste lisible.
    #[test]
    fn urls_lose_their_credentials() {
        for (text, masked) in [
            ("https://user:pw@h/r", "https://***@h/r"),
            ("https://TOKEN@h/r", "https://***@h/r"),
            ("https://u:p@ss/w:x@h/r", "https://***@h/r"),
            ("https://u:pw@h", "https://***@h"),
            ("user:pw@h/r", "***@h/r"),
            ("ssh://git@h/r", "ssh://git@h/r"),
            ("git@github.com:org/repo", "git@github.com:org/repo"),
            ("https://h/org/repo.git", "https://h/org/repo.git"),
            ("https://h/r?access_token=X", "https://h/r?***"),
            (
                "fatal: unable to access 'https://u:pw@h/r/': 403\nhttps://T@h",
                "fatal: unable to access 'https://***@h/r/': 403\nhttps://***@h",
            ),
            ("evan@example.com  a", "evan@example.com  a"),
            // Sans schéma : un jeton est caché, un chemin et une adresse SSH restent.
            ("TOKEN@h/r", "***@h/r"),
            ("TOKEN@h:8443/r", "***@h:8443/r"),
            ("TO/KEN@h/r", "***@h/r"),
            ("user:p/w@h/r", "***@h/r"),
            ("//user:pw@h/r", "***@h/r"),
            ("h/r?access_token=X", "h/r?***"),
            ("x://u:pw@h/r", "x://***@h/r"),
            ("/r:https://u:pw@h/r", "/r:https://***@h/r"),
            ("bad 'TOKEN@h/r'", "bad '***@h/r'"),
            ("bad 'git@h/r'", "bad 'git@h/r'"),
            ("git@h:org/repo", "git@h:org/repo"),
            ("evan@h:org/repo", "evan@h:org/repo"),
            (r"C:\r\node_modules\@types\x", r"C:\r\node_modules\@types\x"),
            (r"'C:\r\@types\x'", r"'C:\r\@types\x'"),
            ("C:/r/@types/x", "C:/r/@types/x"),
            ("/r/node_modules/@types/x", "/r/node_modules/@types/x"),
            ("node_modules/@types/x", "node_modules/@types/x"),
            ("quoi ?", "quoi ?"),
        ] {
            assert_eq!(mask(text), masked, "{text}");
        }
        let git = refused("git_failed", "bad https://u:pw@h");
        assert_eq!(error_text(&git), "git a échoué : bad https://***@h");
        assert_eq!(warning_text("bad https://u:pw@h"), "bad https://***@h");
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
