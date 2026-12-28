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
pub mod details;
pub mod drag;
pub mod empty;
pub mod external;
pub mod filters;
pub mod folder;
pub mod form;
pub mod icon;
pub mod import;
pub mod lineage;
pub mod menu;
pub mod model;
pub mod nav;
pub mod new_workspace;
pub mod operations;
pub mod options;
pub mod org;
pub mod pending;
pub mod picker;
pub mod plan;
pub mod project_settings;
pub mod setup_invite;
pub mod sleep;
pub mod state;
pub mod statuses;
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
    !user.is_empty()
        && !user.ends_with(['/', '\\'])
        && host.split_once('/').is_some_and(|(host, _)| url(host))
}

/// Refus du démon en français, identifiants d'URL masqués. Son message anglais n'est repris que là où il dit la cause
/// (`dubious_ownership`, `git_failed`, code inconnu) ; une autre erreur (connexion…) telle quelle.
pub fn error_text(e: &ClientError) -> String {
    mask(&refusal_text(e))
}

/// Refus d'une opération `kind` (`"clone"`, `"create"`, `"scan"`…) : `error_text`, sauf
/// `invalid_parent` d'un clonage, qui vise son dossier parent et non un groupe ni un espace, et un
/// parcours de dossier (J3d) : chemin refusé, et les codes des avertissements (`<chemin>\t<code>`, sans
/// message), dits ici sans lui.
pub(crate) fn op_error_text(kind: &str, e: &ClientError) -> String {
    match e {
        ClientError::Daemon(d) if kind == "clone" && d.code == "invalid_parent" => {
            "Dossier parent invalide ou impossible à créer".into()
        }
        ClientError::Daemon(d) if kind == "scan" => match d.code.as_str() {
            "invalid_argument" => "Chemin de dossier invalide".into(),
            "dubious_ownership" => "Git refuse ce dépôt (propriétaire différent)".into(),
            "git_failed" => "git a échoué".into(),
            "io" => "Erreur d'entrée-sortie".into(),
            "db" => "Base du démon indisponible".into(),
            _ => error_text(e),
        },
        _ => error_text(e),
    }
}

fn refusal_text(e: &ClientError) -> String {
    let ClientError::Daemon(e) = e else {
        return e.to_string();
    };
    // Sortie de git, noms et chemins du dépôt : chaque ligne sans caractère caché, sauts de ligne gardés.
    let message = &(e.message.split('\n'))
        .map(crate::terminal::hyperlink::display)
        .collect::<Vec<_>>()
        .join("\n");
    match e.code.as_str() {
        "not_found" => "Dossier introuvable".into(),
        "not_a_git_repository" => "Ce dossier n'est pas un dépôt git".into(),
        "dubious_ownership" => format!("Git refuse ce dépôt (propriétaire différent) : {message}"),
        "git_missing" => "git est introuvable".into(),
        "git_timeout" => "git ne répond pas".into(),
        "git_failed" if message == "nothing to commit" => "Rien à valider : indexez d'abord".into(),
        "git_failed" => format!("git a échoué : {message}"),
        "invalid_name" => "Nom invalide".into(),
        "target_not_empty" => "Le dossier existe et n'est pas vide".into(),
        "git_identity_missing" => {
            "Identité git absente : renseignez user.name et user.email".into()
        }
        "unknown_project" | "unknown_workspace" | "unknown_group" => {
            "Introuvable : la liste a changé".into()
        }
        "invalid_argument" if message.ends_with("is a nested repository: delete it by hand") => {
            "Dépôt imbriqué : supprimez-le à la main".into()
        }
        "invalid_argument" if message.ends_with("is a submodule conflict: resolve it in a terminal") => {
            "Conflit de sous-module : résolvez-le dans un terminal".into()
        }
        "invalid_argument" if message.ends_with("is a symbolic link: keep a side") => {
            "Lien symbolique en conflit : gardez un côté".into()
        }
        "invalid_argument" if message == "not in conflict" => "Ce fichier n'est plus en conflit".into(),
        "invalid_argument" if message == "description too long to edit here" => {
            "Description trop longue pour être modifiée ici : modifiez-la sur l'hébergeur".into()
        }
        "invalid_argument" if message == "unknown thread: reload the page" => {
            "Fil inconnu : rechargez la page".into()
        }
        "invalid_argument" if message == "auto-merge needs a running pipeline" => {
            "Fusion automatique impossible sans pipeline en cours : fusionnez directement ou relancez le pipeline".into()
        }
        "invalid_argument" if message == "draft mark not found in the title" => {
            "Aucune marque de brouillon dans le titre".into()
        }
        "invalid_argument" if message == "rebase not needed" => {
            "Rebase inutile : la branche est déjà à jour avec sa cible".into()
        }
        "invalid_argument" if message == "merge_method: merge | squash" => {
            "GitLab fusionne ou écrase les commits ; pour rebaser, utilisez « Rebaser la branche »".into()
        }
        "invalid_argument" if message == "too many notes" => {
            "200 notes au plus par espace : résolvez-en ou supprimez-en".into()
        }
        "invalid_argument" => "Action refusée par le démon".into(),
        "not_gone" => "Cet espace existe encore : seul un espace disparu s'oublie".into(),
        "orca_not_found" => "Aucun profil Orca sur cette machine".into(),
        "orca_busy" => "Orca écrit en ce moment : réessayez".into(),
        "orca_unreadable" => "Profil Orca illisible".into(),
        "unknown_method" => "Démon trop ancien".into(),
        // J6a : refus d'un événement de hook d'agent.
        "bad_agent_token" => "Jeton d'agent refusé : relancez le terminal".into(),
        "not_an_agent_terminal" => "Ce terminal n'est pas connu du démon".into(),
        // J6b : intégrations, lancement, reprise.
        "agent_not_installed" => "Cet agent n'est pas installé".into(),
        "agent_disabled" => "Cet agent est désactivé dans les réglages".into(),
        "integration_unreadable" => {
            format!("Réglages de l'agent illisibles, laissés tels quels : {message}")
        }
        "integration_needs_approval" => {
            "Ouvrez Codex : il proposera d'approuver les hooks de Nyris".into()
        }
        "resume_invalid" => "Session non reprise : identifiant ou dossier invalide".into(),
        "codex_app_server_failed" => "Le serveur d'app de Codex a échoué".into(),
        // J3c (C22).
        "setup_decision_required" => "Script de setup non approuvé".into(),
        "branch_exists" => "Cette branche existe déjà ou est extraite ailleurs".into(),
        "branch_diverged" => {
            "Une branche locale de ce nom existe et diffère de la PR : renommez-la ou supprimez-la".into()
        }
        "dirty_worktree" => "L'espace a des changements non commités".into(),
        "submodule_refused" => "git ne supprime pas un espace qui contient des sous-modules".into(),
        "archive_hook_failed" => format!("Le script d'archive a échoué : {message}"),
        "cancelled" => "Annulé".into(),
        "conflict" => "Changé ailleurs entre-temps : réessayez".into(),
        "layout_too_new" => "Disposition d'une version plus récente : mettez Nyris à jour".into(),
        "setup_trust_mismatch" => {
            "Le script de setup de cet espace n'est pas celui approuvé : il n'a pas été exécuté"
                .into()
        }
        "shared_link_left" => {
            "Un lien de dossier partagé mène ailleurs ou n'a pas pu être retiré : rien n'est supprimé"
                .into()
        }
        "invalid_url" => "Adresse de dépôt invalide".into(),
        "transport_not_allowed" => {
            "Protocole refusé : https, http, ssh, git ou file seulement".into()
        }
        "protocol_blocked" => {
            "Transport refusé par Nyris (seuls https, http, ssh, git et file sont permis)".into()
        }
        // J5a : le démon dit « Git 2.38 or newer required (found: <v>) ».
        "git_too_old" => {
            let found = message.rsplit_once("found: ").map_or("?", |(_, v)| v);
            format!("Git 2.38 ou plus récent requis (trouvé : {})", found.trim_end_matches(')'))
        }
        "git_trust_required" if message.starts_with("staging submodule ") => {
            "Indexer un sous-module : approuvez d'abord ce dépôt".into()
        }
        "git_trust_required" => "Ce dépôt lance des commandes : approuvez-le d'abord".into(),
        "git_hooks_unreadable" => {
            "Crochets git illisibles, trop gros ou spéciaux : ce dépôt ne peut pas être approuvé".into()
        }
        "git_config_unknown" => {
            "Ce dépôt règle une commande que Nyris ne sait pas neutraliser : approuvez-le d'abord"
                .into()
        }
        // J5a : annuler.
        "nothing_to_undo" => "Rien à annuler".into(),
        "nothing_to_discard" => "Rien à abandonner : ces fichiers sont déjà propres".into(),
        "undo_stale" if message.contains("pruned") => {
            "Instantané effacé par git gc : cette annulation n'est plus possible".into()
        }
        "undo_stale" => "L'historique a bougé depuis : commit fait dans le terminal ?".into(),
        "undo_unsupported" => "Cette annulation ne peut pas être annulée".into(),
        // J5b : diff.
        "stale_diff" => "Le fichier a changé depuis l'affichage du diff".into(),
        "conflict_stale" => "Le fichier en conflit a changé depuis sa lecture : rechargez-le".into(),
        // J5a : indexer, abandonner, valider.
        "conflicts" if message.starts_with("conflict markers left in ") => {
            let path = message.trim_start_matches("conflict markers left in ");
            format!("Marqueurs de conflit encore présents dans {path}")
        }
        "conflicts" if message.contains("git am") => {
            "Terminez ou abandonnez d'abord le git am en cours".into()
        }
        "conflicts" => "Abandonnez d'abord l'opération en cours".into(),
        "too_large" if message.ends_with("bytes of untracked files") => {
            "Plus de 100 Mo de fichiers non suivis : suppression définitive, sans annulation".into()
        }
        "hook_failed" => format!("Un crochet git a refusé le commit : {message}"),
        // J5a : pousser, tirer.
        "rejected_non_fast_forward" => {
            "Le distant a des commits absents d'ici : tirez d'abord".into()
        }
        "pull_include_in_tree" => {
            "Ce dépôt inclut une configuration suivie dans son arbre : tirez depuis un terminal".into()
        }
        "include_in_tree" => {
            "Ce dépôt inclut une configuration suivie dans son arbre : passez par un terminal".into()
        }
        "use_terminal" => "Opération commencée hors de Nyris avec des commandes à exécuter : continuez depuis un terminal".into(),
        "remote_only_branch" => "Cette branche n'existe que sur le distant".into(),
        // J5c : « Preview unavailable: timed out » ou « …: local configuration not approved ».
        "merge_preview_unavailable" if message.ends_with("timed out") => {
            "Aperçu indisponible".into()
        }
        "merge_preview_unavailable" => {
            "Aperçu indisponible : configuration locale non approuvée".into()
        }
        "upstream_name_differs" => {
            "La branche suivie porte un autre nom ; publiez sous le même nom".into()
        }
        "signing_failed" => format!("Signature du commit impossible : {message}"),
        "stash_not_found" => "Ce stash n'est plus dans la liste : rien n'a été touché".into(),
        "snapshot_too_large" => {
            "Fichiers trop gros ou trop nombreux pour être gardés en vue d'une annulation".into()
        }
        "invalid_parent" => "Parent impossible (boucle, ou espace d'un autre projet)".into(),
        "io" => format!("Erreur d'entrée-sortie : {message}"),
        "db" => format!("Base du démon indisponible : {message}"),
        "group_too_deep" => "Six niveaux de groupes au plus".into(),
        // Terminaux.
        "bad_request" => "Requête refusée par le démon".into(),
        "too_large" if message.starts_with("forge output over") => {
            "Réponse de l'hébergeur trop grosse".into()
        }
        "too_large" => "Réponse du démon trop grosse".into(),
        // J5d : gh et glab.
        "forge_cli_missing" => "gh ou glab est introuvable : installez-le".into(),
        "forge_unauthenticated" => {
            "Non connecté à l'hébergeur : lancez gh auth login ou glab auth login dans un terminal"
                .into()
        }
        "forge_offline" => "Hébergeur injoignable : réessayez dans un instant".into(),
        "forge_rate_limited" => "Quota de l'hébergeur épuisé : réessayez plus tard".into(),
        "forge_failed" => format!("gh ou glab a échoué : {message}"),
        "forge_uncertain" => match message.rsplit(' ').next().filter(|u| u.starts_with("https://")) {
            Some(url) => format!(
                "État incertain : l'action a peut-être abouti, vérifiez sur l'hébergeur : {}",
                crate::review::one_line(url, 200)
            ),
            None => "État incertain : l'action a peut-être abouti, rechargez la page".into(),
        },
        "forge_head_moved" => {
            "La PR a changé depuis son affichage : elle a été relue, vérifiez-la avant de recommencer"
                .into()
        }
        "forge_base_moved" => {
            "La branche de base de la PR a changé depuis son affichage : vérifiez son diff avant de recommencer"
                .into()
        }
        "forge_nothing_to_rerun" => "Plus aucune vérification en échec à relancer : rechargez".into(),
        "forge_unreadable" => "Réponse de l'hébergeur illisible : rechargez la page".into(),
        // J5d T10 : créer la PR ou la MR.
        "forge_review_exists" => "Une PR ou une MR est déjà ouverte pour cette branche".into(),
        "forge_moved" => {
            "L'état a changé depuis l'aperçu (branche, commit ou dépôt) : revoyez avant de créer".into()
        }
        "forge_pushed_not_created" => {
            "Branche poussée sur l'hébergeur, mais PR ou MR non créée : relancez la création".into()
        }
        "forge_head_elsewhere" => {
            "La branche part vers un autre dépôt que celui de l'hébergeur du projet : rien créé".into()
        }
        "busy" => "Terminal occupé : réessayez".into(),
        "starting" => "Terminal en cours de lancement".into(),
        "exited" => "Ce terminal est sorti".into(),
        "not_exited" => "Ce terminal tourne encore".into(),
        "exists" => "Ce terminal existe déjà".into(),
        "detached" => "Flux du terminal arrêté".into(),
        "stream_in_use" => "Flux du terminal déjà ouvert".into(),
        "limit" => "Trop de terminaux ouverts".into(),
        "spawn_failed" => format!("Shell non lancé : {message}"),
        "pty_host" => format!("Hôte des terminaux en erreur : {message}"),
        "pty_host_unavailable" => "Hôte des terminaux injoignable".into(),
        "unsupported" => {
            "Hôte des terminaux trop ancien : fermez ses terminaux pour le remplacer".into()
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
        "base_fetch_failed" => {
            "Base non récupérée : espace créé depuis son dernier état connu".into()
        }
        "base_refresh_dirty" => {
            "Branche de base locale non avancée : fichiers modifiés là où elle est extraite".into()
        }
        "base_refresh_diverged" => {
            "Branche de base locale non avancée : elle a ses propres commits".into()
        }
        "base_refresh_failed" => "Branche de base locale non avancée : git a échoué".into(),
        "base_refresh_untrusted" => {
            "Branche de base locale non avancée : dépôt non approuvé".into()
        }
        "base_refresh_terminal" => {
            "Branche de base locale non avancée : sa configuration lance un programme de l'arbre, avancez-la depuis un terminal".into()
        }
        "checkout_hook_failed" => "Le hook post-checkout a échoué ; l'espace est complet".into(),
        "setup_file_invalid" => {
            "nyris.yaml ou orca.yaml illisible dans le nouvel espace : setup ignoré".into()
        }
        "setup_start_failed" => "Le setup n'a pas pu être lancé".into(),
        "default_tab_failed" => "Un onglet par défaut n'a pas pu être ouvert".into(),
        "default_tabs_capped" => {
            "Plus de 10 onglets par défaut dans le fichier du dépôt : les suivants sont ignorés"
                .into()
        }
        "default_tabs_not_run" => {
            "Commandes des onglets par défaut non lancées : contenu non approuvé".into()
        }
        "issue_command_not_run" => {
            "Commande d'issue non lancée : approuvez-la dans le dialogue de création".into()
        }
        "issue_command_refused" => {
            "Commande d'issue refusée : fichier illisible, ou URL ou numéro impossibles à citer".into()
        }
        "shared_dir_not_ignored" => "Dossier partagé non ignoré par git : pas de lien".into(),
        "shared_dir_link_failed" => "Dossier partagé non lié".into(),
        "include_budget_exceeded" => {
            "Copie de .worktreeinclude arrêtée : 2 Gio ou 50 000 entrées atteints".into()
        }
        "include_copy_failed" => "Une entrée de .worktreeinclude n'a pas été copiée".into(),
        // J6b : l'agent demandé à la création n'a pas pu être lancé ; l'espace reste.
        "agent_launch_failed" => "Agent non lancé : l'espace est créé sans lui".into(),
        "include_not_ignored" => {
            "Fichier de .worktreeinclude non ignoré par la branche du nouvel espace : non copié"
                .into()
        }
        _ => mask(code),
    }
}

/// Couleur d'un `#rrggbb` (constante du code, statut validé) ; illisible : noir.
pub(crate) fn hex(s: &str) -> gpui::Hsla {
    nyris_ui::contrast::parse_hex(s).map_or(gpui::black(), |[r, g, b]| {
        gpui::rgb(u32::from_be_bytes([0, r, g, b])).into()
    })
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
    use std::collections::BTreeSet;

    use super::*;

    fn refused(code: &str, message: &str) -> ClientError {
        ClientError::Daemon(v1::Error {
            code: code.into(),
            message: message.into(),
        })
    }

    /// Chemin du dépôt dans « Marqueurs de conflit encore présents dans … » : échappé, jamais brut
    /// (`refusal_text` échappe chaque ligne du message ; guide de rebase J5b, §4.3).
    #[test]
    fn conflict_path_escaped() {
        let text = error_text(&refused("conflicts", "conflict markers left in a\u{202e}b"));
        assert!(
            text.contains("a\\u{202e}b") && !text.contains('\u{202e}'),
            "{text}"
        );
    }

    /// `conflicts` et `too_large` des gestes git : texte selon le message, pas celui d'un autre refus.
    #[test]
    fn git_gesture_texts_follow_the_message() {
        let text = |c: &str, m: &str| error_text(&refused(c, m));
        assert_eq!(
            text("conflicts", "conflict markers left in src/a.rs"),
            "Marqueurs de conflit encore présents dans src/a.rs"
        );
        assert!(text("conflicts", "git am in progress").contains("git am"));
        assert!(text("too_large", "104857600 bytes of untracked files").contains("100 Mo"));
        assert_eq!(text("too_large", "frame"), "Réponse du démon trop grosse");
        assert_eq!(
            text("too_large", "forge output over 8388608 bytes"),
            "Réponse de l'hébergeur trop grosse"
        );
        assert!(
            text(
                "invalid_argument",
                "sub/ is a nested repository: delete it by hand"
            )
            .contains("imbriqué")
        );
        assert!(
            text(
                "invalid_argument",
                "s is a submodule conflict: resolve it in a terminal"
            )
            .contains("sous-module")
        );
        assert_eq!(
            text("invalid_argument", "l is a symbolic link: keep a side"),
            "Lien symbolique en conflit : gardez un côté"
        );
        assert!(
            text(
                "git_trust_required",
                "staging submodule s needs an approved repository"
            )
            .contains("sous-module")
        );
        assert!(text("git_failed", "nothing to commit").starts_with("Rien à valider"));
        assert!(
            text("invalid_argument", "description too long to edit here")
                .contains("sur l'hébergeur")
        );
        // Tête et base qui bougent, relance sans objet, lecture illisible : un code chacun (J5d m1, m3).
        let head = text("forge_head_moved", "head moved");
        assert!(
            head.contains("a changé") && !head.contains("rechargez"),
            "{head}"
        );
        assert!(text("forge_base_moved", "base moved").contains("branche de base"));
        assert!(
            text("forge_nothing_to_rerun", "no failed check to rerun: reload").contains("relancer")
        );
        assert!(text("forge_unreadable", "unreadable pull request").contains("illisible"));
        // État incertain : le lien de la PR que le démon a lue, s'il en donne un.
        let uncertain =
            "created, but the answer was not the expected review https://github.com/o/r/pull/9";
        assert!(text("forge_uncertain", uncertain).ends_with("https://github.com/o/r/pull/9"));
        assert!(
            text("forge_uncertain", "an earlier step went through").ends_with("rechargez la page")
        );
        for (message, want) in [
            ("auto-merge needs a running pipeline", "pipeline en cours"),
            ("rebase not needed", "Rebase inutile"),
            ("draft mark not found in the title", "brouillon"),
            ("merge_method: merge | squash", "Rebaser la branche"),
        ] {
            assert!(
                text("invalid_argument", message).contains(want),
                "{message}"
            );
        }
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
            // Sans utilisateur : un paquet, pas un jeton (`cannot find '@scope/pkg'`).
            ("@types/node", "@types/node"),
            ("cannot find '@scope/pkg'", "cannot find '@scope/pkg'"),
        ] {
            assert_eq!(mask(text), masked, "{text}");
        }
        let git = refused("git_failed", "bad https://u:pw@h");
        assert_eq!(error_text(&git), "git a échoué : bad https://***@h");
        // Sortie de git (noms de références, chemins du dépôt) : caractères cachés échappés ligne à ligne.
        let hostile = refused("git_failed", "fatal: 'a\u{202e}b'\nhint: x\u{200b}");
        assert_eq!(
            error_text(&hostile),
            "git a échoué : fatal: 'a\\u{202e}b'\nhint: x\\u{200b}"
        );
        for code in ["dubious_ownership", "archive_hook_failed", "mystery"] {
            let text = error_text(&refused(code, "x\u{202e}y"));
            assert!(text.contains("x\\u{202e}y"), "{code} : {text:?}");
        }
        assert_eq!(warning_text("bad https://u:pw@h"), "bad https://***@h");
    }

    /// Codes que le démon émet, relevés dans ses sources hors modules de test : erreurs
    /// (`err("…"`, `error("…"`, `code: "…"`) et avertissements (`push("…"`, `push(&mut warnings,
    /// "…"`, `Some("…".into())`, ces deux derniers avec un `_`). Un émetteur d'une autre forme
    /// échappe au relevé.
    fn daemon_codes() -> (BTreeSet<String>, BTreeSet<String>) {
        fn files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let path = e.unwrap().path();
                if path.is_dir() {
                    files(&path, out);
                } else if path.extension().is_some_and(|x| x == "rs") {
                    out.push(path);
                }
            }
        }
        /// Littéral `"code"` juste après `at` (espaces et `&mut warnings,` sautés).
        fn literal(rest: &str) -> Option<&str> {
            let rest = rest.trim_start();
            let rest = rest
                .strip_prefix("&mut warnings,")
                .unwrap_or(rest)
                .trim_start();
            let body = rest.strip_prefix('"')?;
            let code = &body[..body.find('"')?];
            let ok = !code.is_empty() && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
            ok.then_some(code)
        }
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../nyris-daemon/src");
        let mut list = Vec::new();
        files(&src, &mut list);
        let (mut errors, mut warnings) = (BTreeSet::new(), BTreeSet::new());
        for path in list {
            let text = std::fs::read_to_string(&path)
                .unwrap()
                .replace("\r\n", "\n");
            let end = ["\n#[cfg(test)]\nmod ", "\n#[cfg(all(test, unix))]\nmod "]
                .iter()
                .filter_map(|m| text.find(m))
                .min()
                .unwrap_or(text.len());
            let text = &text[..end];
            // Code rendu nu en fin de bloc (`git::failure_code`) : ligne faite du seul littéral.
            for line in text.lines() {
                let line = line.trim();
                if line.ends_with('"')
                    && let Some(code) =
                        literal(line).filter(|c| c.contains('_') && c.len() + 2 == line.len())
                {
                    errors.insert(code.to_owned());
                }
            }
            for (mark, warning) in [
                ("err(", false),
                ("error(", false),
                ("code: ", false),
                ("push(", true),
                ("Some(", true),
            ] {
                for (i, _) in text.match_indices(mark) {
                    let rest = &text[i + mark.len()..];
                    let Some(code) = literal(rest) else { continue };
                    if !warning {
                        errors.insert(code.to_owned());
                    } else if code.contains('_')
                        && (mark == "push("
                            || rest.trim_start()[code.len() + 2..].starts_with(".into())"))
                    {
                        warnings.insert(code.to_owned());
                    }
                }
            }
        }
        (errors, warnings)
    }

    /// Tout code d'erreur ou d'avertissement du démon a son texte français : ni le message anglais
    /// seul, ni le code brut.
    #[test]
    fn every_daemon_code_is_french() {
        let (errors, warnings) = daemon_codes();
        for code in [
            "invalid_url",
            "io",
            "shared_link_left",
            "setup_decision_required",
            "dubious_ownership",
            "git_failed",
            "submodule_refused",
        ] {
            assert!(
                errors.contains(code),
                "relevé incomplet : {code} ; {errors:?}"
            );
        }
        for code in [
            "base_fetch_failed",
            "base_refresh_dirty",
            "base_refresh_untrusted",
            "include_copy_failed",
            "include_not_ignored",
        ] {
            assert!(
                warnings.contains(code),
                "relevé incomplet : {code} ; {warnings:?}"
            );
        }
        let english = "english message";
        let untranslated: Vec<_> = errors
            .iter()
            .filter(|c| {
                let text = error_text(&refused(c, english));
                text == english || text == **c
            })
            .chain(warnings.iter().filter(|c| warning_text(c) == **c))
            .collect();
        assert!(
            untranslated.is_empty(),
            "sans texte français : {untranslated:?}"
        );
    }

    #[test]
    fn error_texts_are_french() {
        assert_eq!(
            error_text(&refused("invalid_argument", "too many notes")),
            "200 notes au plus par espace : résolvez-en ou supprimez-en"
        );
        assert_eq!(
            error_text(&refused("not_a_git_repository", "not a git repository")),
            "Ce dossier n'est pas un dépôt git"
        );
        assert_eq!(
            error_text(&refused("git_identity_missing", "user.name unset")),
            "Identité git absente : renseignez user.name et user.email"
        );
        assert_eq!(
            error_text(&refused(
                "git_too_old",
                "Git 2.38 or newer required (found: 2.37.1)"
            )),
            "Git 2.38 ou plus récent requis (trouvé : 2.37.1)"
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
        // J3d : boucle de groupes ou de lignée, profondeur.
        assert_eq!(
            error_text(&refused("invalid_parent", "group a is b or under it")),
            "Parent impossible (boucle, ou espace d'un autre projet)"
        );
        assert_eq!(
            error_text(&refused("group_too_deep", "6 levels")),
            "Six niveaux de groupes au plus"
        );
        assert_eq!(
            error_text(&refused("db_new", "shutting down")),
            "shutting down",
            "code inconnu : le message tel quel"
        );
        // Report C1 (J5a, tâche 4).
        assert_eq!(
            warning_text("base_refresh_untrusted"),
            "Branche de base locale non avancée : dépôt non approuvé"
        );
        // J6b : agent demandé à la création, non lancé ; un shell occupé.
        assert_eq!(
            warning_text("agent_launch_failed"),
            "Agent non lancé : l'espace est créé sans lui"
        );
        assert_eq!(
            error_text(&refused("busy", "")),
            "Terminal occupé : réessayez"
        );
    }
}
