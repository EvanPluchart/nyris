//! Page de PR (J5d T5, GitHub) et de MR (T6, GitLab) : `ReviewGet`, `ReviewAction` et références
//! `refs/nyris/{pull,merge-requests}/<distant>/<n>/{head,base}` de l'emplacement.
//!
//! Hors de `mutates()` : un appel de `gh` ne tient jamais la barrière d'écriture. Une action passe
//! `enter()` d'abord (arrêt commencé : `db`, rien lancé), fait ses appels dans une tâche à part attendue en
//! `select!` contre `closing()` (l'arrêt gagne : `db` aussitôt, `gh` finit seul et garde son créneau) ;
//! seule l'écriture du cache qui suit entre dans la barrière. Une écriture n'est jamais réessayée
//! (`Intent::Write`).
//!
//! Une action ne vise que la PR d'un espace vivant du projet, identité relue avant toute écriture : dépôt de
//! l'hébergeur du projet (jamais celui du client), numéro retenu pour l'espace, et tête de la PR fraîche =
//! amont de l'espace (même hôte, dépôt et branche, relus là), sauf lien explicite. Un emplacement non
//! approuvé à clé de transport : aucun appel ; `ReviewGet` répond du cache, une action est refusée.
//!
//! Textes de l'hébergeur (corps, commentaires, logins) bornés ici, gardés bruts : l'app les échappe
//! (table des caractères cachés).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use nyris_protocol::v1;

use super::budget::Bucket;
use super::cadence::{ITEMS_MAX, Upstream, cache_row, link_number, net_check, upstream_of};
use super::checks;
use super::exec::{Cli, CliOutput, Forge, ForgeCall, Intent, host_ok, repo_ok};
use super::github::{self, Full, PAGES_MAX};
use super::gitlab;
use super::poll::RepoKey;
use crate::projects::discovery::db_err;
use crate::projects::git::{self, Mode};
use crate::projects::{Projects, err};
use crate::scm::admission::Queue;
use crate::scm::exec::{GitCmd, Kind};
use crate::server::WriteGate;

/// Plus long corps envoyé (limite de GitHub), en caractères.
const BODY_CHARS_MAX: usize = 65_536;
/// Relecteurs ajoutés ou retirés au plus par action.
const REVIEWERS_MAX: usize = 100;

/// Ce dont la page a besoin.
#[derive(Clone)]
pub(crate) struct Ctx {
    pub forge: &'static Forge,
    pub projects: Arc<Projects>,
    pub writes: WriteGate,
    /// `gh` et `glab` (rendus par `locate`).
    pub gh: Option<PathBuf>,
    pub glab: Option<PathBuf>,
    /// Lectures de geste (planchers du budget passés) ; faux pour une relecture sur événement (`refresh`).
    pub gesture: bool,
}

/// `ReviewGet` (bras 71) : la PR (GitHub) ou la MR (GitLab) de l'espace, ou `project_id` + `number`.
/// Lectures de geste, de fond pour `refresh` ; emplacement non approuvé : `git_trust_required`.
/// Références récupérées hors de la réponse.
pub(crate) async fn get(ctx: &Ctx, req: v1::ReviewGet) -> Result<v1::Review, v1::Error> {
    let ctx = &Ctx {
        gesture: !req.refresh,
        ..ctx.clone()
    };
    let (project_id, number, place) = which(&ctx.projects, &req)?;
    let (key, remote) = repo_of(&ctx.projects, &project_id)?;
    net_check(&ctx.projects, locations(&ctx.projects, &project_id)).await?;
    let bin = bin_of(ctx, &key)?;
    let (full, review) = match cli_of(&key) {
        Cli::Gh => github_page(ctx, &bin, &key, number).await?,
        Cli::Glab => gitlab_page(ctx, &bin, &key, number).await?,
    };
    let mut review = review;
    assignables(ctx, &bin, &key, &mut review).await;
    let ids = review.threads.iter().map(|t| t.id.clone()).collect();
    ctx.forge.threads_fetched(&key, number, ids);
    let summary = review
        .summary
        .clone()
        .unwrap_or_else(|| summary(ctx, &key, &full));
    store(ctx, &key, &full, &summary).await;
    refs(ctx, &mut review, place, &remote, &key, &full).await;
    Ok(review)
}

/// Personnes assignables du dépôt (GitHub `assignees`, GitLab membres du projet ; une page de 100), pour
/// les mentions : ajoutées après les participants, sans doublon (casse ignorée), `ITEMS_MAX` en tout. Leur
/// lecture refusée se tait : la page reste.
async fn assignables(ctx: &Ctx, bin: &Path, key: &RepoKey, review: &mut v1::Review) {
    let path = match cli_of(key) {
        Cli::Gh => github::assignees_path(&key.repo),
        Cli::Glab => gitlab::members_path(&key.repo),
    };
    let Ok(out) = read(ctx, bin, key, vec!["api".into(), path], Bucket::Core).await else {
        return;
    };
    let users: Vec<serde_json::Value> = serde_json::from_slice(&out.body).unwrap_or_default();
    let logins = users.iter().filter_map(|u| {
        let login = u.get("login").or_else(|| u.get("username"))?.as_str()?;
        Some(github::short(login))
    });
    for login in logins {
        let known = review
            .participants
            .iter()
            .any(|p| p.eq_ignore_ascii_case(&login));
        if review.participants.len() >= ITEMS_MAX {
            break;
        }
        if !login.is_empty() && !known {
            review.participants.push(login);
        }
    }
}

/// Page GitHub : `pulls/N`, GraphQL paginée (fils, réglages, revues), commentaires.
async fn github_page(
    ctx: &Ctx,
    bin: &Path,
    key: &RepoKey,
    number: u32,
) -> Result<(Full, v1::Review), v1::Error> {
    let full = pull(ctx, bin, key, number).await?;
    let mut page = github::Page::new(&full, &key.host, summary(ctx, key, &full));
    let mut after: Option<String> = None;
    for i in 0..PAGES_MAX {
        let q = github::review_query(&key.repo, number, after.as_deref())
            .ok_or_else(|| err("invalid_argument", "forge repository refused"))?;
        let args = vec![
            "api".into(),
            "graphql".into(),
            "-f".into(),
            format!("query={q}"),
        ];
        // Refusée par `gh` (réponse à `errors`, jeton sans accès) : la page sans fils, `truncated` ;
        // hors ligne, budget ou authentification : l'erreur.
        let out = match read(ctx, bin, key, args, Bucket::Graphql).await {
            Ok(out) => out,
            Err(e) if e.code == "forge_failed" => {
                page.review.truncated = true;
                break;
            }
            Err(e) => return Err(e),
        };
        after = page.graphql(&out.body, i == 0);
        if after.is_none() {
            break;
        }
        page.review.truncated |= i + 1 == PAGES_MAX;
    }
    for p in 1..=PAGES_MAX {
        let args = vec!["api".into(), github::comments_path(&key.repo, number, p)];
        let out = read(ctx, bin, key, args, Bucket::Core).await?;
        if !page.comments(&out.body) {
            break;
        }
        page.review.truncated |= p == PAGES_MAX;
    }
    Ok((full, page.review))
}

/// Page GitLab : `merge_requests/:iid` (pipeline de tête compris), approbations, discussions paginées.
/// GitLab fusionne selon le réglage du projet (commit de fusion, semi-linéaire, avance rapide) : `merge` et
/// `squash` sont offertes ; une branche en retard se rebase à part (`needs_rebase`, action REBASE).
async fn gitlab_page(
    ctx: &Ctx,
    bin: &Path,
    key: &RepoKey,
    iid: u32,
) -> Result<(Full, v1::Review), v1::Error> {
    let d = mr(ctx, bin, key, iid).await?;
    let args = vec!["api".into(), gitlab::approvals_path(&key.repo, iid)];
    let approved = gitlab::parse_approved(&read(ctx, bin, key, args, Bucket::Core).await?.body)
        .unwrap_or_default();
    let mut s = summary(ctx, key, &d.full);
    s.checks = d.checks.clone();
    s.decision = approved.decision;
    let mut page = github::Page::new(&d.full, &key.host, s);
    let r = &mut page.review;
    r.merge_methods = vec!["merge".into(), "squash".into()];
    r.can_merge = d.can_merge;
    r.needs_rebase = d.needs_rebase;
    for login in approved.by {
        r.reviewers.retain(|x| x.login != login);
        r.reviewers.push(v1::Reviewer {
            login,
            state: "approved".into(),
        });
    }
    for p in 1..=PAGES_MAX {
        let args = vec!["api".into(), gitlab::discussions_path(&key.repo, iid, p)];
        let out = read(ctx, bin, key, args, Bucket::Core).await?;
        if !gitlab::discussions(&mut page, &out.body, &d.full.pr.url) {
            break;
        }
        page.review.truncated |= p == PAGES_MAX;
    }
    let r = &mut page.review;
    let authors = r
        .threads
        .iter()
        .flat_map(|t| &t.comments)
        .chain(&r.comments);
    let mut participants = vec![r.author.clone()];
    for c in authors {
        if participants.len() > ITEMS_MAX {
            break;
        }
        if !participants.contains(&c.author) {
            participants.push(c.author.clone());
        }
    }
    participants.retain(|l| !l.is_empty());
    participants.truncate(ITEMS_MAX);
    r.participants = participants;
    Ok((d.full, page.review))
}

/// `ReviewAction` (bras 72), hors de `mutates()`.
pub(crate) async fn action(ctx: &Ctx, mut req: v1::ReviewAction) -> Result<(), v1::Error> {
    drop(ctx.writes.enter().await?);
    let (key, _) = repo_of(&ctx.projects, &req.project_id)?;
    check(&req, cli_of(&key))?;
    req.expected_head.make_ascii_lowercase();
    // Un fil vient du client : il doit être l'un de ceux que la page de cette PR a lus (identifiant global,
    // il viserait sinon la PR d'un autre dépôt).
    if matches!(
        req.kind(),
        v1::ReviewActionKind::Reply
            | v1::ReviewActionKind::ResolveThread
            | v1::ReviewActionKind::UnresolveThread
    ) && !ctx.forge.thread_known(&key, req.number, &req.thread_id)
    {
        return Err(err("invalid_argument", "unknown thread: reload the page"));
    }
    net_check(&ctx.projects, locations(&ctx.projects, &req.project_id)).await?;
    let bin = bin_of(ctx, &key)?;
    let closing = ctx.writes.closing();
    let launched = Arc::new(AtomicBool::new(false));
    let work = {
        let (ctx, launched) = (ctx.clone(), launched.clone());
        tokio::spawn(async move { act(&ctx, &bin, &key, &req, &launched).await })
    };
    tokio::select! {
        done = work => done.map_err(|e| err("forge_failed", format!("review action interrupted: {e}")))?,
        // Écriture lancée : elle finit seule et a pu aboutir.
        () = closing => match launched.load(Ordering::SeqCst) {
            true => Err(err("forge_uncertain", "daemon shutting down during a write")),
            false => Err(err("db", "daemon shutting down")),
        },
    }
}

/// L'action, une fois admise : PR relue, identité vérifiée, écritures (dans l'ordre, la première en échec
/// arrête), relecture, cache, événement.
async fn act(
    ctx: &Ctx,
    bin: &Path,
    key: &RepoKey,
    req: &v1::ReviewAction,
    launched: &AtomicBool,
) -> Result<(), v1::Error> {
    // Relecteurs GitLab résolus d'abord : la liste de la MR lue juste avant le `PUT` qui la remplace.
    let added = match (cli_of(key), req.kind()) {
        (Cli::Glab, v1::ReviewActionKind::Reviewers) => {
            let mut ids = Vec::new();
            for login in &req.add_reviewers {
                let args = vec!["api".into(), gitlab::users_path(login)];
                let out = read(ctx, bin, key, args, Bucket::Core).await?;
                let id = gitlab::user_id(&out.body, login)
                    .ok_or_else(|| err("invalid_argument", "unknown GitLab user"))?;
                ids.push(id);
            }
            ids
        }
        _ => Vec::new(),
    };
    let detail = match cli_of(key) {
        Cli::Glab => Some(mr(ctx, bin, key, req.number).await?),
        Cli::Gh => None,
    };
    let full = match &detail {
        Some(d) => d.full.clone(),
        None => pull(ctx, bin, key, req.number).await?,
    };
    let spaces = attached(ctx, &req.project_id, key, &full).await?;
    let head = &full.pr.head_sha;
    if !req.expected_head.is_empty() && !req.expected_head.eq_ignore_ascii_case(head) {
        return Err(err("forge_head_moved", "head moved"));
    }
    let bound = seen_base(req.kind());
    if bound && req.expected_base != full.base {
        return Err(err("forge_base_moved", "base moved"));
    }
    // Jamais une description coupée (la page la borne à `BODY_MAX`) : changée alors qu'elle dépasse, refus.
    if req.kind() == v1::ReviewActionKind::Edit
        && edited(req, "body")
        && full.body.len() > github::BODY_MAX
    {
        return Err(err("invalid_argument", "description too long to edit here"));
    }
    let pipeline = detail.as_ref().and_then(|d| d.pipeline.clone());
    let writes = match &detail {
        _ if req.kind() == v1::ReviewActionKind::RerunFailed => {
            checks::rerun_writes(ctx, bin, key, req, pipeline).await?
        }
        Some(d) => gitlab_writes(ctx, bin, key, req, d, &added).await?,
        None => {
            if req.kind() == v1::ReviewActionKind::AutoMerge && full.node_id.is_empty() {
                return Err(err("forge_failed", "pull request without a node id"));
            }
            vec![github::write_of(&key.repo, req, &full).ok_or_else(unsupported)?]
        }
    };
    for (i, w) in writes.into_iter().enumerate() {
        // Arrêt commencé pendant la relecture : l'écriture n'est pas lancée.
        drop(ctx.writes.enter().await?);
        let bucket = match w.args.get(1).is_some_and(|a| a == "graphql") {
            true => Bucket::Graphql,
            false => Bucket::Core,
        };
        let call = ForgeCall {
            stdin: w.stdin,
            intent: Intent::Write,
            include: w.api,
            ..forge_call(bin, key, w.args, bucket)
        };
        launched.store(true, Ordering::SeqCst);
        if let Err(e) = ctx.forge.run(call).await {
            // Une écriture d'avant a abouti (approuver puis noter) : ni échec net, ni « head moved ».
            if i > 0 {
                return Err(err("forge_uncertain", "an earlier step went through"));
            }
            // Une fusion liée à la tête vue (`sha`) refusée par l'hébergeur : la tête a pu bouger entre-temps.
            // Relue (lecture), une autre tête donne « head moved » ; rien n'est réessayé. Écriture peut-être
            // faite (`forge_uncertain`) : rien à conclure de la relecture.
            if e.code != "forge_uncertain"
                && !req.expected_head.is_empty()
                && let Ok(now) = reread(ctx, bin, key, req.number).await
                && !req.expected_head.eq_ignore_ascii_case(&now.pr.head_sha)
            {
                return Err(err("forge_head_moved", "head moved"));
            }
            return Err(e);
        }
    }
    // Relecture hors cadence : le cache et les résumés suivent l'action.
    if let Ok(after) = reread(ctx, bin, key, req.number).await {
        let s = summary(ctx, key, &after);
        store(ctx, key, &after, &s).await;
    }
    ctx.forge.refresh_project(&req.project_id);
    for (ws, checkout) in spaces {
        review_changed(&ctx.projects, ws, checkout);
    }
    Ok(())
}

/// Écritures GitLab de `req` : relecteurs résolus (`users?username=`, nom exact) pour REVIEWERS, approbation
/// de l'utilisateur relue pour REQUEST_CHANGES ; lectures seulement.
async fn gitlab_writes(
    ctx: &Ctx,
    bin: &Path,
    key: &RepoKey,
    req: &v1::ReviewAction,
    d: &gitlab::Detail,
    added: &[u64],
) -> Result<Vec<github::Write>, v1::Error> {
    let mut ids = Vec::new();
    let mut approved = false;
    // Pipeline de tête lié à la tête vue (même sha, ou résultat fusionné strict) : un pipeline encore en
    // cours sur une ancienne tête ne compte pas.
    let bound = match req.kind() {
        v1::ReviewActionKind::AutoMerge => {
            let head = &d.full.pr.head_sha;
            checks::linked(ctx, bin, key, head, req.number, d.pipeline.clone())
                .await?
                .is_some()
        }
        _ => false,
    };
    match req.kind() {
        // Sans pipeline de tête actif pour cette tête, GitLab fusionnerait aussitôt (même après un échec).
        v1::ReviewActionKind::AutoMerge if !bound || d.checks != "pending" => {
            return Err(err(
                "invalid_argument",
                "auto-merge needs a running pipeline",
            ));
        }
        v1::ReviewActionKind::Rebase if !d.needs_rebase => {
            return Err(err("invalid_argument", "rebase not needed"));
        }
        // Sans marque de brouillon à retirer, le `PUT` ne ferait rien et se dirait réussi.
        v1::ReviewActionKind::Ready
            if gitlab::undraft(&d.full.pr.title) == d.full.pr.title.trim_start() =>
        {
            return Err(err("invalid_argument", "draft mark not found in the title"));
        }
        // Sans `diff_refs`, l'hôte refuserait la position (400) : dit avant toute écriture.
        v1::ReviewActionKind::LineComment
            if d.full.base_sha.is_empty() || d.start_sha.is_empty() =>
        {
            return Err(err("forge_failed", "merge request without diff refs"));
        }
        v1::ReviewActionKind::Reviewers if d.reviewers_truncated => {
            return Err(err("invalid_argument", "too many reviewers to edit here"));
        }
        // `reviewer_ids` remplace la liste : actuels − retirés + ajoutés (résolus avant la lecture).
        v1::ReviewActionKind::Reviewers => {
            let removed = |l: &str| {
                req.remove_reviewers
                    .iter()
                    .any(|r| r.eq_ignore_ascii_case(l))
            };
            ids.extend(
                d.reviewers
                    .iter()
                    .filter(|(_, l)| !removed(l))
                    .map(|(id, _)| *id),
            );
            for id in added {
                if !ids.contains(id) {
                    ids.push(*id);
                }
            }
        }
        v1::ReviewActionKind::RequestChanges => {
            let args = vec![
                "api".into(),
                gitlab::approvals_path(&key.repo, d.full.pr.number),
            ];
            let out = read(ctx, bin, key, args, Bucket::Core).await?;
            approved = gitlab::parse_approved(&out.body)
                .ok_or_else(|| err("forge_failed", "unreadable approvals"))?
                .mine;
        }
        _ => {}
    }
    gitlab::writes_of(&key.repo, req, d, &ids, approved).ok_or_else(unsupported)
}

/// Vérification du client, avant tout appel (`invalid_argument`).
fn check(a: &v1::ReviewAction, cli: Cli) -> Result<(), v1::Error> {
    use v1::ReviewActionKind as K;
    let bad = |m: &str| Err(err("invalid_argument", m));
    let kind = a.kind();
    if a.number == 0 {
        return bad("number required");
    }
    if a.body.chars().count() > BODY_CHARS_MAX {
        return bad("body over 65536 characters");
    }
    if matches!(
        kind,
        K::Comment | K::Reply | K::RequestChanges | K::LineComment
    ) && a.body.trim().is_empty()
    {
        return bad("body required");
    }
    if matches!(kind, K::Reply | K::ResolveThread | K::UnresolveThread) && !thread_ok(&a.thread_id)
    {
        return bad("thread_id: [A-Za-z0-9_=-]");
    }
    if !a.expected_head.is_empty() && !sha_ok(&a.expected_head) {
        return bad("expected_head: 40 or 64 hexadecimal characters");
    }
    // Avis, fusion et rebase liés à la base vue : une PR reciblée depuis n'est ni approuvée, ni jugée, ni
    // fusionnée, ni rebasée.
    if seen_base(kind) {
        if a.expected_base.is_empty() {
            return bad("expected_base required");
        }
        if !ref_ok(&a.expected_base) {
            return bad("expected_base: branch name");
        }
    }
    match kind {
        K::Unspecified => Err(unsupported()),
        // Liée à la tête vue et aux vérifications vues : rien d'autre n'est relancé.
        K::RerunFailed => {
            let many = a.check_ids.is_empty() || a.check_ids.len() > super::cadence::ITEMS_MAX;
            match (
                a.expected_head.is_empty(),
                many || !a.check_ids.iter().all(|i| checks::id_ok(i)),
            ) {
                (true, _) => bad("expected_head required"),
                (_, true) => bad("check_ids: 1 to 100 job ids"),
                _ => Ok(()),
            }
        }
        K::Rebase if cli == Cli::Gh => Err(unsupported()),
        K::Edit => {
            let known = a
                .edit_fields
                .iter()
                .all(|f| matches!(f.as_str(), "title" | "body"));
            if a.edit_fields.is_empty() || !known {
                return bad("edit_fields: title, body");
            }
            match edited(a, "title") && (a.title.trim().is_empty() || a.title.chars().count() > 256)
            {
                true => bad("title: 1 to 256 characters"),
                false => Ok(()),
            }
        }
        K::Reviewers => {
            let all = a.add_reviewers.iter().chain(&a.remove_reviewers);
            let none = a.add_reviewers.is_empty() && a.remove_reviewers.is_empty();
            let many = a.add_reviewers.len().max(a.remove_reviewers.len()) > REVIEWERS_MAX;
            let ok = |l: &String| match cli {
                Cli::Gh => github_login_ok(l),
                Cli::Glab => gitlab_login_ok(l),
            };
            match (none || many || !all.clone().all(ok), cli) {
                (true, Cli::Gh) => bad("reviewers: GitHub logins"),
                (true, Cli::Glab) => bad("reviewers: GitLab logins"),
                (false, _) => Ok(()),
            }
        }
        // Avis et commentaire de ligne liés au commit vu (`commit_id`) : jamais posés sur des commits
        // poussés depuis.
        K::Approve | K::RequestChanges | K::LineComment | K::Rebase
            if a.expected_head.is_empty() =>
        {
            bad("expected_head required")
        }
        // GitLab : « rebase » n'est pas une sorte de fusion (action REBASE à part).
        K::Merge | K::AutoMerge => {
            match (a.merge_method.as_str(), cli) {
                ("merge" | "squash", _) | ("rebase", Cli::Gh) => {}
                (_, Cli::Gh) => return bad("merge_method: merge | squash | rebase"),
                (_, Cli::Glab) => return bad("merge_method: merge | squash"),
            }
            match a.expected_head.is_empty() {
                true => bad("expected_head required"),
                false => Ok(()),
            }
        }
        K::LineComment => {
            if !matches!(a.side.as_str(), "LEFT" | "RIGHT") {
                return bad("side: LEFT | RIGHT");
            }
            let old_ok = a.old_path.is_empty() || path_ok(&a.old_path);
            match a.line >= 1 && path_ok(&a.path) && old_ok {
                true => Ok(()),
                false => bad("path and line"),
            }
        }
        _ => Ok(()),
    }
}

/// `Edit` : `field` (`title`, `body`) changé par l'utilisateur, donc envoyé.
pub(crate) fn edited(a: &v1::ReviewAction, field: &str) -> bool {
    a.edit_fields.iter().any(|f| f == field)
}

/// Login GitHub (passé en argument de `gh pr edit`).
fn github_login_ok(login: &str) -> bool {
    let b = login.as_bytes();
    (1..=39).contains(&b.len())
        && b[0].is_ascii_alphanumeric()
        && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'-')
}

/// Login GitLab (passé en valeur de `users?username=`, encodé).
fn gitlab_login_ok(login: &str) -> bool {
    let b = login.as_bytes();
    (1..=255).contains(&b.len())
        && (b[0].is_ascii_alphanumeric() || matches!(b[0], b'_' | b'.'))
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-'))
}

fn thread_ok(id: &str) -> bool {
    (1..=256).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'=' | b'-'))
}

pub(super) fn sha_ok(sha: &str) -> bool {
    matches!(sha.len(), 40 | 64) && sha.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Chemin relatif au dépôt : ni racine, ni `..`, ni NUL.
fn path_ok(path: &str) -> bool {
    let b = path.as_bytes();
    !path.is_empty()
        && path.len() <= 4096
        && !path.contains('\0')
        && !matches!(b[0], b'/' | b'\\')
        && !(b[0].is_ascii_alphabetic() && b.get(1) == Some(&b':'))
        && !path.split(['/', '\\']).any(|c| c == "..")
}

/// Sortes liées à la base vue (`expected_base`), comme la porte « diff vu » de la page.
fn seen_base(kind: v1::ReviewActionKind) -> bool {
    use v1::ReviewActionKind as K;
    matches!(
        kind,
        K::Approve | K::RequestChanges | K::Merge | K::AutoMerge | K::Rebase
    )
}

fn unsupported() -> v1::Error {
    err("invalid_argument", "action not supported on this host")
}

pub(super) fn cli_of(key: &RepoKey) -> Cli {
    match key.provider.as_str() {
        "gitlab" => Cli::Glab,
        _ => Cli::Gh,
    }
}

/// `gh` ou `glab`, d'après l'hébergeur du dépôt.
pub(super) fn bin_of(ctx: &Ctx, key: &RepoKey) -> Result<PathBuf, v1::Error> {
    let cli = cli_of(key);
    let bin = match cli {
        Cli::Gh => &ctx.gh,
        Cli::Glab => &ctx.glab,
    };
    bin.clone()
        .ok_or_else(|| err("forge_cli_missing", format!("{} not found", cli.name())))
}

/// Dépôt du projet, emplacement approuvé, CLI présent : ce qu'il faut avant toute lecture de geste.
pub(super) async fn admitted(ctx: &Ctx, project_id: &str) -> Result<(RepoKey, PathBuf), v1::Error> {
    let (key, _) = repo_of(&ctx.projects, project_id)?;
    net_check(&ctx.projects, locations(&ctx.projects, project_id)).await?;
    let bin = bin_of(ctx, &key)?;
    Ok((key, bin))
}

/// Emplacement d'une page : dossier, checkout, espace (vide : le projet).
type Place = (PathBuf, String, String);

/// Projet, numéro et emplacement de la requête.
fn which(projects: &Projects, req: &v1::ReviewGet) -> Result<(String, u32, Place), v1::Error> {
    let db = projects.db();
    let checkouts = db.checkouts().map_err(db_err)?;
    if !req.workspace_id.is_empty() {
        let workspaces = db.workspaces().map_err(db_err)?;
        let w = workspaces
            .into_iter()
            .find(|w| w.id == req.workspace_id && w.gone_at.is_none())
            .ok_or_else(|| err("unknown_workspace", "no such workspace"))?;
        let c = checkouts
            .into_iter()
            .find(|c| Some(&c.id) == w.checkout_id.as_ref())
            .ok_or_else(|| err("unknown_workspace", "workspace without project"))?;
        let number = projects
            .reviewed(&w.id)
            .review
            .map(|r| r.number)
            .ok_or_else(|| err("invalid_argument", "workspace without a review"))?;
        return Ok((c.project_id, number, (PathBuf::from(&w.path), c.id, w.id)));
    }
    if req.project_id.is_empty() || req.number == 0 {
        return Err(err(
            "invalid_argument",
            "workspace_id, or project_id and number, required",
        ));
    }
    let c = checkouts
        .into_iter()
        .find(|c| c.project_id == req.project_id)
        .ok_or_else(|| err("unknown_project", "no such project"))?;
    let place = (PathBuf::from(&c.path), c.id, String::new());
    Ok((req.project_id.clone(), req.number, place))
}

/// Hébergeur du projet (`Project.forge`), revérifié. Rend aussi le distant choisi.
pub(super) fn repo_of(
    projects: &Projects,
    project_id: &str,
) -> Result<(RepoKey, String), v1::Error> {
    let known = projects.db().projects().map_err(db_err)?;
    if !known.iter().any(|p| p.id == project_id) {
        return Err(err("unknown_project", "no such project"));
    }
    let f = projects
        .forge_of(project_id)
        .ok_or_else(|| err("invalid_argument", "project without a known forge"))?;
    let cli = match f.provider.as_str() {
        "github" => Cli::Gh,
        "gitlab" => Cli::Glab,
        _ => return Err(unsupported()),
    };
    if !host_ok(&f.host) || !repo_ok(cli, &f.repo) {
        return Err(err("invalid_argument", "forge repository refused"));
    }
    let key = RepoKey {
        provider: f.provider,
        host: f.host.to_ascii_lowercase(),
        repo: f.repo,
    };
    Ok((key, f.remote))
}

/// `(dossier, checkout)` de chaque emplacement du projet, comme la cadence : ses checkouts.
pub(super) fn locations(projects: &Projects, project_id: &str) -> Vec<(PathBuf, String)> {
    let checkouts = projects.db().checkouts().unwrap_or_default();
    checkouts
        .into_iter()
        .filter(|c| c.project_id == project_id)
        .map(|c| (PathBuf::from(&c.path), c.id))
        .collect()
}

pub(super) fn forge_call(
    bin: &Path,
    key: &RepoKey,
    args: Vec<String>,
    bucket: Bucket,
) -> ForgeCall {
    ForgeCall {
        cli: cli_of(key),
        bin: bin.to_path_buf(),
        host: key.host.clone(),
        repo: Some(key.repo.clone()),
        args: args.into_iter().map(Into::into).collect(),
        stdin: None,
        gesture: true,
        bucket,
        intent: Intent::Read,
        include: true,
        log: false,
    }
}

pub(super) async fn read(
    ctx: &Ctx,
    bin: &Path,
    key: &RepoKey,
    args: Vec<String>,
    bucket: Bucket,
) -> Result<CliOutput, v1::Error> {
    let call = ForgeCall {
        gesture: ctx.gesture,
        ..forge_call(bin, key, args, bucket)
    };
    ctx.forge.run(call).await
}

/// `pulls/N`, lu pour la page ou une action.
pub(super) async fn pull(ctx: &Ctx, bin: &Path, key: &RepoKey, n: u32) -> Result<Full, v1::Error> {
    let args = vec!["api".into(), github::pull_path(&key.repo, n)];
    let out = read(ctx, bin, key, args, Bucket::Core).await?;
    github::parse_full(&out.body, &key.host)
        .filter(|f| f.pr.number == n)
        .ok_or_else(|| err("forge_unreadable", "unreadable pull request"))
}

/// `merge_requests/:iid`, lu pour la page ou une action.
pub(super) async fn mr(
    ctx: &Ctx,
    bin: &Path,
    key: &RepoKey,
    iid: u32,
) -> Result<gitlab::Detail, v1::Error> {
    let args = vec!["api".into(), gitlab::mr_path(&key.repo, iid)];
    let out = read(ctx, bin, key, args, Bucket::Core).await?;
    gitlab::parse_detail(&out.body, &key.host, &key.repo)
        .filter(|d| d.full.pr.number == iid)
        .ok_or_else(|| err("forge_unreadable", "unreadable merge request"))
}

/// PR ou MR relue après une écriture.
pub(super) async fn reread(
    ctx: &Ctx,
    bin: &Path,
    key: &RepoKey,
    n: u32,
) -> Result<Full, v1::Error> {
    match cli_of(key) {
        Cli::Gh => pull(ctx, bin, key, n).await,
        Cli::Glab => Ok(mr(ctx, bin, key, n).await?.full),
    }
}

fn summary(ctx: &Ctx, key: &RepoKey, full: &Full) -> v1::ReviewSummary {
    let p = &full.pr;
    v1::ReviewSummary {
        provider: key.provider.clone(),
        number: p.number,
        title: p.title.clone(),
        state: p.state.clone(),
        checks: String::new(),
        decision: String::new(),
        url: p.url.clone(),
        fetched_at: ctx.forge.now(),
        stale: false,
        head_branch: p.head_branch.clone(),
        fork: p.fork(&key.repo),
        head_sha: p.head_sha.clone(),
    }
}

/// Résumé lu écrit au cache, sous la barrière (refusé dès l'arrêt : rien écrit).
async fn store(ctx: &Ctx, key: &RepoKey, full: &Full, s: &v1::ReviewSummary) {
    let Ok(_entered) = ctx.writes.enter().await else {
        return;
    };
    if let Err(e) = ctx.projects.db().cache_put(&cache_row(key, &full.pr, s)) {
        tracing::warn!(code = %db_err(e).code, "cache des PR : écriture en échec");
    }
}

/// Emplacement à approuver et non approuvé (ou relevé en échec) : ni page ni action (SPEC BOUNDARY).
pub(super) fn trust_required() -> v1::Error {
    err(
        "git_trust_required",
        "this repository runs commands: approve it to see its pull requests",
    )
}

/// Espaces vivants du projet dont la PR retenue est `full`, son identité relue : lien explicite, ou tête de
/// la PR = amont de l'espace (même hôte que le dépôt, même dépôt de tête, même branche). Aucun : refus.
async fn attached(
    ctx: &Ctx,
    project_id: &str,
    key: &RepoKey,
    full: &Full,
) -> Result<Vec<(String, String)>, v1::Error> {
    let (workspaces, checkouts, links) = {
        let db = ctx.projects.db();
        (
            db.workspaces().map_err(db_err)?,
            db.checkouts().map_err(db_err)?,
            db.workspace_links_all().map_err(db_err)?,
        )
    };
    let n = full.pr.number;
    let mut found = Vec::new();
    for w in workspaces.iter().filter(|w| w.gone_at.is_none()) {
        let Some(c) = checkouts
            .iter()
            .find(|c| Some(&c.id) == w.checkout_id.as_ref() && c.project_id == project_id)
        else {
            continue;
        };
        if ctx
            .projects
            .reviewed(&w.id)
            .review
            .is_none_or(|r| r.number != n)
        {
            continue;
        }
        let link = links.get(&w.id).and_then(|(review, _)| review.as_ref());
        let ok = link_number(link, &key.provider) == Some(n) || {
            let remotes = git::remote_urls(Path::new(&c.path))
                .await
                .unwrap_or_default();
            let up = upstream_of(
                ctx.projects.scm.summary(&w.id),
                &remotes,
                ctx.forge,
                &key.host,
            );
            matches!(up, Upstream::Known(Some((repo, branch)))
                if full.pr.head_branch == branch && !full.pr.fork(&repo))
        };
        if ok {
            found.push((w.id.clone(), c.id.clone()));
        }
    }
    match found.is_empty() {
        true => Err(err(
            "invalid_argument",
            "not the review of a workspace of this project",
        )),
        false => Ok(found),
    }
}

fn review_changed(projects: &Projects, workspace_id: String, checkout_id: String) {
    projects.publish(v1::event::Kind::GitChanged(v1::GitChanged {
        workspace_id,
        checkout_id,
        kinds: vec!["review".into()],
    }));
}

/// Nom de référence sûr : composants `[A-Za-z0-9._-]` séparés par `/`, aucun vide, aucun commençant par
/// `.` ou `-`, aucun finissant par `.lock` ou `.`, ni `..` ; rien d'un refspec (`+ : * ^ ~`), d'une option
/// ou d'une révision (`@{`).
pub(crate) fn ref_ok(name: &str) -> bool {
    name.len() <= 255
        && name.split('/').all(|c| {
            !c.is_empty()
                && !c.starts_with(['.', '-'])
                && !c.ends_with('.')
                && !c.ends_with(".lock")
                && !c.contains("..")
                && c.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        })
}

/// Espace de noms des références d'une PR (`pull`, GitHub) ou d'une MR (`merge-requests`, GitLab), chez
/// l'hébergeur comme sous `refs/nyris/`.
pub(super) fn ref_ns(key: &RepoKey) -> &'static str {
    match cli_of(key) {
        Cli::Gh => "pull",
        Cli::Glab => "merge-requests",
    }
}

/// Références de la PR `n` de `remote` : (tête, base ou `None` si la branche de base est refusée), et les
/// refspecs de leur récupération. `None` : distant refusé.
pub(super) fn ref_names(
    ns: &str,
    remote: &str,
    n: u32,
    base: &str,
) -> Option<(String, Option<String>, Vec<String>)> {
    if remote.contains('/') || !ref_ok(remote) {
        return None;
    }
    let at = format!("refs/nyris/{ns}/{remote}/{n}");
    let head = format!("{at}/head");
    let mut specs = vec![format!("+refs/{ns}/{n}/head:{head}")];
    let base_ref = (ref_ok(base)).then(|| format!("{at}/base"));
    if let Some(b) = &base_ref {
        specs.push(format!("+refs/heads/{base}:{b}"));
    }
    ref_ok(&head).then_some((head, base_ref, specs))
}

/// `head_ref` / `base_ref` s'ils sont là (tête à jour) ; sinon récupération dans une tâche détachée,
/// `GitChanged{review}` à sa fin. Sans distant sûr, sans réseau permis : rien.
async fn refs(
    ctx: &Ctx,
    review: &mut v1::Review,
    place: Place,
    remote: &str,
    key: &RepoKey,
    full: &Full,
) {
    let ns = ref_ns(key);
    let Some((head, base, specs)) = ref_names(ns, remote, full.pr.number, &full.base) else {
        return;
    };
    let (root, checkout, ws) = place;
    let prefix = format!("refs/nyris/{ns}/{remote}/{}/", full.pr.number);
    let args = ["for-each-ref", "--format=%(refname) %(objectname)", &prefix];
    let listed = git::git(&root, &args, &[], Mode::Read)
        .await
        .unwrap_or_default();
    let at = |name: &str| {
        listed
            .lines()
            .find_map(|l| l.strip_prefix(name)?.strip_prefix(' ').map(str::to_owned))
    };
    let fresh = at(&head).is_some_and(|sha| sha.eq_ignore_ascii_case(&full.pr.head_sha));
    // Base vérifiée : celle de l'hébergeur (GitHub `base.sha`, GitLab `diff_refs.base_sha`, la base de
    // fusion) est un ancêtre de la branche de base récupérée. Sinon (PR reciblée, base usurpée ou
    // périmée) : rien rendu, récupération ; sans base vérifiée, rien ne s'approuve ni ne se fusionne.
    let verified = match &base {
        Some(b) if at(b).is_some() => base_in(&root, &full.base_sha, b).await,
        _ => false,
    };
    // Branche de base refusée, ou déjà récupérée sans la base de la PR : l'app le dit (la récupération
    // repart quand même).
    review.base_unverified = !verified && base.as_ref().is_none_or(|b| at(b).is_some());
    if fresh && verified {
        review.head_ref = head;
        if let Some(b) = base {
            review.base_ref = b;
            review.base_ref_sha = full.base_sha.to_ascii_lowercase();
        }
        return;
    }
    let projects = ctx.projects.clone();
    let mut operands = vec![remote.to_owned()];
    operands.extend(specs);
    let want = full.pr.head_sha.clone();
    let base_sha = full.base_sha.clone();
    let Some(flight) = InFlight::claim((root.clone(), prefix)) else {
        return;
    };
    tokio::spawn(async move {
        let _flight = flight;
        match fetch(&projects, root.clone(), checkout.clone(), operands).await {
            // Seulement si la tête récupérée est celle de la PR : sinon la page rechargée relancerait un
            // `fetch` à chaque ouverture.
            Ok(true) => {
                let got = git::git(
                    &root,
                    &["rev-parse", "--verify", "-q", &head],
                    &[],
                    Mode::Read,
                )
                .await
                .unwrap_or_default();
                let based = match &base {
                    Some(b) => base_in(&root, &base_sha, b).await,
                    None => false,
                };
                if !want.is_empty() && got.trim().eq_ignore_ascii_case(&want) && based {
                    review_changed(&projects, ws, checkout);
                }
            }
            Ok(false) => {}
            Err(e) => tracing::debug!(code = %e.code, "références de PR non récupérées"),
        }
    });
}

/// Récupérations de références en vol, par (emplacement, PR) : deux `ReviewGet` rapprochés n'en lancent
/// qu'une.
static FETCHING: std::sync::Mutex<Vec<(PathBuf, String)>> = std::sync::Mutex::new(Vec::new());

/// La place de `key` tant que la valeur vit ; `None` : une récupération est déjà en vol.
struct InFlight((PathBuf, String));

impl InFlight {
    fn claim(key: (PathBuf, String)) -> Option<InFlight> {
        let mut held = FETCHING.lock().unwrap_or_else(|p| p.into_inner());
        if held.contains(&key) {
            return None;
        }
        held.push(key.clone());
        Some(InFlight(key))
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        let mut held = FETCHING.lock().unwrap_or_else(|p| p.into_inner());
        held.retain(|k| *k != self.0);
    }
}

/// `sha` (de l'hébergeur) est un commit ancêtre de (ou égal à) la référence `base` de `root`.
async fn base_in(root: &Path, sha: &str, base: &str) -> bool {
    if sha.is_empty() || !sha_ok(sha) {
        return false;
    }
    let args = ["merge-base", "--is-ancestor", sha, base];
    git::git(root, &args, &[], Mode::Read).await.is_ok()
}

/// `fetch` des refspecs : relevé sous `status_lock`, lâché avant le réseau ; crochets coupés, jamais dans
/// les sous-modules ; neutralisé si non approuvé ; `no_net` : rien (faux). Un geste : jamais tué.
pub(super) async fn fetch(
    projects: &Projects,
    root: PathBuf,
    checkout: String,
    operands: Vec<String>,
) -> Result<bool, v1::Error> {
    let held = crate::scm::status::status_lock(&root).await?;
    let r = crate::scm::read_location(projects, root.clone(), checkout, Queue::Interactive).await?;
    if r.neutral.no_net {
        return Ok(false);
    }
    let args = [
        "fetch",
        "--quiet",
        "--no-tags",
        "--no-recurse-submodules",
        "--no-write-fetch-head",
    ];
    let mut cmd = GitCmd::new(&root, Queue::Interactive, Kind::Net, &args);
    cmd.operands = operands.into_iter().map(Into::into).collect();
    r.neutral.apply(&mut cmd);
    cmd.config
        .extend(crate::scm::config::hooks_off(&r.classified));
    drop(held);
    cmd.run(None, |_| {}).await.map(|_| true)
}

#[cfg(test)]
pub(crate) mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::forge::cadence::tests::{Env, env, github_rules, select};
    use v1::ReviewActionKind as K;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn full(n: u64, branch: &str) -> Value {
        json!({ "number": n, "title": format!("PR {n}"), "state": "open", "draft": false,
                "node_id": "PR_kwDO7", "html_url": format!("https://github.com/o/r/pull/{n}"),
                "body": "Description", "user": { "login": "octo" }, "mergeable": true,
                "base": { "ref": "main", "sha": "c".repeat(40) },
                "head": { "ref": branch, "sha": A, "repo": { "full_name": "o/r" } } })
    }

    /// Écritures d'abord (le premier motif contenu gagne), puis `pulls/7` (branche `feat`, celle de `w0`)
    /// et `pulls/8` (`main`), puis la cadence.
    pub(crate) fn rules(write: Value) -> Value {
        let mut first = json!({ "args": ["--method="], "status": 200, "stdout": "{}" });
        for (k, v) in write.as_object().cloned().unwrap_or_default() {
            first[k] = v;
        }
        let mut r = vec![
            first,
            json!({ "args": ["--input"], "status": 200, "stdout": "{}" }),
            json!({ "args": ["--repo="], "stdout": "" }),
            json!({ "args": ["repos/o/r/pulls/7"], "status": 200, "stdout": full(7, "feat").to_string() }),
            json!({ "args": ["repos/o/r/pulls/8"], "status": 200, "stdout": full(8, "main").to_string() }),
        ];
        r.extend(github_rules().as_array().cloned().unwrap());
        Value::Array(r)
    }

    pub(crate) fn ctx_of(e: &Env, writes: WriteGate) -> Ctx {
        let bin = |cli: &str| {
            let dir = e.fake.tmp.path().join("bin");
            Some(dir.join(format!("{cli}{}", std::env::consts::EXE_SUFFIX)))
        };
        Ctx {
            forge: &e.fake.forge,
            projects: e.projects.clone(),
            writes,
            gh: bin("gh"),
            glab: bin("glab"),
            gesture: true,
        }
    }

    /// `w0` sélectionné, sa PR 7 retenue par la cadence.
    pub(crate) async fn ready(write: Value) -> Env {
        let mut e = env("github", 1, rules(write));
        select(&e, "w0");
        e.step().await;
        assert_eq!(e.review("w0").map(|r| r.number), Some(7));
        e
    }

    /// Le dépôt GitHub de `p0`.
    fn key_or() -> RepoKey {
        RepoKey {
            provider: "github".into(),
            host: "github.com".into(),
            repo: "o/r".into(),
        }
    }

    /// Un fil se répond ou se résout seulement s'il est l'un de ceux lus par le démon pour cette PR (même
    /// hôte, dépôt et numéro), jamais d'après le seul identifiant du client : sinon `invalid_argument`,
    /// rien d'appelé.
    #[tokio::test]
    async fn thread_must_be_one_fetched_for_this_review() {
        let e = ready(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let reply = || v1::ReviewAction {
            body: "ok".into(),
            thread_id: "PRRT_kw1".into(),
            ..act_req(K::Reply)
        };
        let resolve = || v1::ReviewAction {
            thread_id: "PRRT_kw1".into(),
            ..act_req(K::ResolveThread)
        };
        let before = e.calls().len();
        for req in [reply(), resolve()] {
            assert_eq!(
                action(&ctx, req).await.unwrap_err().code,
                "invalid_argument"
            );
        }
        e.fake
            .forge
            .threads_fetched(&key_or(), 8, vec!["PRRT_kw1".into()]);
        let other = RepoKey {
            repo: "o/autre".into(),
            ..key_or()
        };
        e.fake
            .forge
            .threads_fetched(&other, 7, vec!["PRRT_kw1".into()]);
        assert_eq!(
            action(&ctx, reply()).await.unwrap_err().code,
            "invalid_argument"
        );
        assert_eq!(e.calls().len(), before, "rien d'appelé");
        // La page lue nomme le fil : la réponse part.
        let page = json!({ "data": { "repository": { "pullRequest": { "reviewThreads": {
            "pageInfo": { "hasNextPage": false },
            "nodes": [{ "id": "PRRT_kw1", "path": "a", "line": 1, "diffSide": "RIGHT",
                        "comments": { "nodes": [] } }] } } } } });
        let mut r = rules(json!({}));
        let r = r.as_array_mut().unwrap();
        r.insert(
            0,
            json!({ "args": ["reviewThreads"], "status": 200, "stdout": page.to_string() }),
        );
        r.insert(
            0,
            json!({ "args": ["issues/7/comments?"], "status": 200, "stdout": "[]" }),
        );
        e.rules(Value::Array(r.clone()));
        let req = v1::ReviewGet {
            workspace_id: "w0".into(),
            ..Default::default()
        };
        get(&ctx, req).await.unwrap();
        action(&ctx, reply()).await.unwrap();
    }

    /// Une récupération de références en vol par (emplacement, PR) ; libérée à sa fin.
    #[test]
    fn one_fetch_in_flight() {
        let key = |n: &str| (PathBuf::from("/r-in-flight"), n.to_owned());
        let first = InFlight::claim(key("refs/nyris/pull/origin/7/"));
        assert!(first.is_some());
        assert!(InFlight::claim(key("refs/nyris/pull/origin/7/")).is_none());
        assert!(InFlight::claim(key("refs/nyris/pull/origin/8/")).is_some());
        drop(first);
        assert!(InFlight::claim(key("refs/nyris/pull/origin/7/")).is_some());
    }

    /// GraphQL de la page en erreur (`gh` sort en 1, jeton sans accès) : la page vient quand même, PR
    /// comprise, sans fils, `truncated`.
    #[tokio::test]
    async fn graphql_error_degrades() {
        let e = ready(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let mut r = rules(json!({})).as_array().cloned().unwrap();
        r.insert(
            0,
            json!({ "args": ["reviewThreads"], "exit": 1, "status": 200,
                    "stdout": "{\"errors\":[{\"message\":\"no\"}]}", "stderr": "gh: no" }),
        );
        r.insert(
            0,
            json!({ "args": ["issues/7/comments?"], "status": 200, "stdout": "[]" }),
        );
        e.rules(Value::Array(r));
        let req = v1::ReviewGet {
            workspace_id: "w0".into(),
            ..Default::default()
        };
        let got = get(&ctx, req).await.unwrap();
        assert!(got.truncated && got.threads.is_empty());
        assert_eq!(got.summary.map(|s| s.number), Some(7));
    }

    /// PR relue illisible (réponse qui n'est pas une PR) : son code (`forge_unreadable`), jamais un message
    /// anglais derrière « gh ou glab a échoué ».
    #[tokio::test]
    async fn unreadable_review_has_its_code() {
        let e = ready(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let mut r = rules(json!({})).as_array().cloned().unwrap();
        r.insert(
            0,
            json!({ "args": ["repos/o/r/pulls/7"], "status": 200, "stdout": "[]" }),
        );
        e.rules(Value::Array(r));
        let mut req = act_req(K::Comment);
        req.body = "vu".into();
        let got = action(&ctx, req).await.unwrap_err();
        assert_eq!(got.code, "forge_unreadable", "{got:?}");
    }

    /// `ReviewGet.refresh` (relecture sur événement) : lectures de fond, refusées sous le plancher du
    /// budget ; la même page ouverte par l'utilisateur (geste) passe.
    #[tokio::test]
    async fn refresh_reads_are_background() {
        let e = ready(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let page = json!({ "data": { "repository": { "pullRequest": {
            "participants": { "nodes": [] },
            "reviewThreads": { "pageInfo": { "hasNextPage": false }, "nodes": [] } } } } });
        let mut r = rules(json!({})).as_array().cloned().unwrap();
        r.insert(
            0,
            json!({ "args": ["reviewThreads"], "status": 200, "stdout": page.to_string() }),
        );
        r.insert(
            0,
            json!({ "args": ["issues/7/comments?"], "status": 200, "stdout": "[]" }),
        );
        e.rules(Value::Array(r));
        let now = ctx.forge.now();
        let w = json!({ "limit": 5000, "remaining": 10, "reset": now / 1000 + 600 });
        let low = json!({ "resources": { "core": w, "graphql": w } });
        ctx.forge
            .budget("github.com", |b| b.update_github(&low, now));
        let req = |refresh| v1::ReviewGet {
            workspace_id: "w0".into(),
            refresh,
            ..Default::default()
        };
        let got = get(&ctx, req(true)).await.unwrap_err();
        assert_eq!(got.code, "forge_rate_limited", "{got:?}");
        get(&ctx, req(false)).await.unwrap();
    }

    /// Personnes assignables (`repos/o/r/assignees`, une page) ajoutées après les participants de la page,
    /// sans doublon (casse ignorée) ; leur lecture refusée ne fait pas échouer la page.
    #[tokio::test]
    async fn assignables_follow_participants() {
        let e = ready(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let page = json!({ "data": { "repository": { "pullRequest": {
            "participants": { "nodes": [{ "login": "octo" }, { "login": "rev" }] },
            "reviewThreads": { "pageInfo": { "hasNextPage": false }, "nodes": [] } } } } });
        let assignees = json!([{ "login": "Octo" }, { "login": "zoe" }]);
        let base = rules(json!({}));
        let with = |assignees: Value| {
            let mut r = base.as_array().cloned().unwrap();
            r.insert(
                0,
                json!({ "args": ["reviewThreads"], "status": 200, "stdout": page.to_string() }),
            );
            r.insert(
                0,
                json!({ "args": ["issues/7/comments?"], "status": 200, "stdout": "[]" }),
            );
            r.insert(0, assignees);
            Value::Array(r)
        };
        e.rules(with(
            json!({ "args": ["repos/o/r/assignees?per_page=100"], "status": 200,
                             "stdout": assignees.to_string() }),
        ));
        let req = || v1::ReviewGet {
            workspace_id: "w0".into(),
            ..Default::default()
        };
        let r = get(&ctx, req()).await.unwrap();
        assert_eq!(r.participants, ["octo", "rev", "zoe"]);
        e.rules(with(
            json!({ "args": ["repos/o/r/assignees?per_page=100"], "status": 403,
                             "stdout": "{}" }),
        ));
        let r = get(&ctx, req()).await.unwrap();
        assert_eq!(r.participants, ["octo", "rev"]);
    }

    /// `Edit` n'envoie jamais une description coupée : copie de la page inchangée → le titre seul ;
    /// description changée alors que la page l'a coupée (> 64 Kio) → refus, rien d'écrit.
    #[tokio::test]
    async fn edit_never_sends_a_cut_description() {
        let e = ready(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let long = "é".repeat(40_000);
        let mut pr = full(7, "feat");
        pr["body"] = json!(long);
        let mut r = rules(json!({}));
        r[3] = json!({ "args": ["repos/o/r/pulls/7"], "status": 200, "stdout": pr.to_string() });
        e.rules(r);
        let page_copy = github::capped(&long);
        assert!(page_copy.len() < long.len());
        action(&ctx, edit(&["title"], "Nouveau titre", &page_copy))
            .await
            .unwrap();
        let patches = || -> Vec<Value> {
            e.calls()
                .into_iter()
                .filter(|c| args(c).iter().any(|a| a == "--method=PATCH"))
                .collect()
        };
        let sent: Value = serde_json::from_str(patches()[0]["stdin"].as_str().unwrap()).unwrap();
        assert_eq!(sent, json!({ "title": "Nouveau titre" }), "titre seul");
        let refused = action(&ctx, edit(&["body"], "", "court"))
            .await
            .unwrap_err();
        assert_eq!(
            (refused.code.as_str(), refused.message.as_str()),
            ("invalid_argument", "description too long to edit here")
        );
        assert_eq!(patches().len(), 1, "rien d'écrit");
    }

    fn edit(fields: &[&str], title: &str, body: &str) -> v1::ReviewAction {
        v1::ReviewAction {
            title: title.into(),
            body: body.into(),
            edit_fields: fields.iter().map(|f| (*f).to_owned()).collect(),
            ..act_req(K::Edit)
        }
    }

    /// Corps JSON des écritures `--method=<method>` envoyées depuis l'appel `from`.
    fn sent(e: &Env, from: usize, method: &str) -> Vec<Value> {
        let flag = format!("--method={method}");
        e.calls()[from..]
            .iter()
            .filter(|c| args(c).contains(&flag))
            .map(|c| serde_json::from_str(c["stdin"].as_str().unwrap()).unwrap())
            .collect()
    }

    /// `Edit` n'envoie que les champs changés par l'utilisateur (`edit_fields`) : un titre seul ne renvoie
    /// jamais la description (changée sur l'hébergeur depuis la page : la page avait lu « Ancienne »), une
    /// description seule jamais le titre ; aucun champ, champ inconnu ou titre vide : refus, rien d'appelé.
    #[tokio::test]
    async fn edit_sends_only_changed_fields() {
        for gitlab in [false, true] {
            let e = match gitlab {
                false => ready(json!({})).await,
                true => ready_gitlab(json!({})).await,
            };
            let ctx = ctx_of(&e, WriteGate::default());
            let (method, body) = match gitlab {
                false => ("PATCH", "body"),
                true => ("PUT", "description"),
            };
            let from = e.calls().len();
            action(&ctx, edit(&["title"], "Nouveau titre", "Ancienne"))
                .await
                .unwrap();
            action(&ctx, edit(&["body"], "", "Nouvelle")).await.unwrap();
            assert_eq!(
                sent(&e, from, method),
                [
                    json!({ "title": "Nouveau titre" }),
                    json!({ body: "Nouvelle" })
                ],
                "gitlab : {gitlab}"
            );
            let before = e.calls().len();
            for bad in [
                edit(&[], "T", "x"),
                edit(&["state"], "T", "x"),
                edit(&["title"], " ", "x"),
            ] {
                let got = action(&ctx, bad.clone()).await.unwrap_err();
                assert_eq!(got.code, "invalid_argument", "{bad:?}");
            }
            assert_eq!(e.calls().len(), before, "rien d'appelé");
        }
    }

    pub(crate) fn act_req(kind: K) -> v1::ReviewAction {
        v1::ReviewAction {
            project_id: "p0".into(),
            number: 7,
            kind: kind.into(),
            expected_base: "main".into(),
            ..Default::default()
        }
    }

    /// Approuver, demander des changements, fusionner et rebaser liés à la base vue : sans base, refus ;
    /// PR reciblée (autre base relue), « base moved », rien d'écrit.
    #[tokio::test]
    async fn approve_and_merge_bound_to_seen_base() {
        for gitlab in [false, true] {
            let e = match gitlab {
                false => ready(json!({})).await,
                true => ready_gitlab(json!({})).await,
            };
            bound_to_seen_base(&e, gitlab).await;
        }
    }

    async fn bound_to_seen_base(e: &Env, gitlab: bool) {
        let ctx = ctx_of(e, WriteGate::default());
        let kinds: &[K] = match gitlab {
            false => &[K::Approve, K::Merge, K::AutoMerge, K::RequestChanges],
            true => &[K::RequestChanges, K::Rebase],
        };
        for &kind in kinds {
            let mut req = act_req(kind);
            req.body = "à revoir".into();
            req.merge_method = "merge".into();
            req.expected_head = A.into();
            req.expected_base.clear();
            let missing = action(&ctx, req.clone()).await.unwrap_err();
            assert_eq!(missing.message, "expected_base required", "{kind:?}");
            req.expected_base = "dev".into();
            let moved = action(&ctx, req).await.unwrap_err();
            assert_eq!(
                (moved.code.as_str(), moved.message.as_str()),
                ("forge_base_moved", "base moved"),
                "{kind:?}"
            );
        }
        let writes = e
            .calls()
            .iter()
            // Une lecture GraphQL de la cadence n'est pas une écriture : seules les mutations comptent.
            .filter(|c| {
                args(c).iter().any(|a| a.starts_with("--method="))
                    || c["stdin"].as_str().is_some_and(|i| i.contains("mutation"))
            })
            .count();
        assert_eq!(writes, 0, "rien d'écrit");
    }

    fn args(c: &Value) -> Vec<String> {
        c["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().to_owned())
            .collect()
    }

    /// Chaque sorte : relecture de la PR, une écriture (argv sans corps, corps sur stdin), relecture.
    #[tokio::test]
    async fn actions_argv_and_stdin() {
        let e = ready(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        e.fake
            .forge
            .threads_fetched(&key_or(), 7, vec!["PRRT_kw1".into()]);
        let body = |i: usize| format!("CORPS-{i} `$(rm -rf ~)` --approve");
        let mut cases: Vec<(v1::ReviewAction, &[&str], &[&str])> = Vec::new();
        let mut push = |kind: K,
                        f: &dyn Fn(&mut v1::ReviewAction),
                        argv: &'static [&'static str],
                        stdin: &'static [&'static str]| {
            let mut r = act_req(kind);
            f(&mut r);
            cases.push((r, argv, stdin));
        };
        push(
            K::Comment,
            &|r| r.body = body(0),
            &["repos/o/r/issues/7/comments", "--method=POST"],
            &["CORPS-0"],
        );
        push(
            K::Reply,
            &|r| {
                r.body = body(1);
                r.thread_id = "PRRT_kw1".into()
            },
            &["graphql", "--input"],
            &["CORPS-1", "addPullRequestReviewThreadReply", "PRRT_kw1"],
        );
        push(
            K::ResolveThread,
            &|r| r.thread_id = "PRRT_kw1".into(),
            &["graphql"],
            &["resolveReviewThread"],
        );
        push(
            K::UnresolveThread,
            &|r| r.thread_id = "PRRT_kw1".into(),
            &["graphql"],
            &["unresolveReviewThread"],
        );
        push(
            K::Edit,
            &|r| {
                r.title = "Titre".into();
                r.body = body(4);
                r.edit_fields = vec!["title".into(), "body".into()]
            },
            &["repos/o/r/pulls/7", "--method=PATCH"],
            &["CORPS-4", "Titre"],
        );
        push(
            K::Reviewers,
            &|r| {
                r.add_reviewers = vec!["alice".into(), "bob".into()];
                r.remove_reviewers = vec!["carol".into()]
            },
            &[
                "--add-reviewer=alice,bob",
                "--remove-reviewer=carol",
                "--repo=github.com/o/r",
            ],
            &[],
        );
        push(K::Ready, &|_| {}, &["ready", "--repo=github.com/o/r"], &[]);
        push(
            K::Approve,
            &|r| {
                r.body = body(7);
                r.expected_head = A.into()
            },
            &["repos/o/r/pulls/7/reviews", "--method=POST", "--input"],
            &["CORPS-7", "\"event\":\"APPROVE\"", "\"commit_id\":\"aaaa"],
        );
        push(
            K::RequestChanges,
            &|r| {
                r.body = body(8);
                r.expected_head = A.into()
            },
            &["repos/o/r/pulls/7/reviews", "--method=POST"],
            &[
                "CORPS-8",
                "\"event\":\"REQUEST_CHANGES\"",
                "\"commit_id\":\"aaaa",
            ],
        );
        push(
            K::Merge,
            &|r| {
                r.merge_method = "squash".into();
                r.expected_head = A.into()
            },
            &["repos/o/r/pulls/7/merge", "--method=PUT"],
            &["\"squash\"", A],
        );
        push(K::Close, &|_| {}, &["--method=PATCH"], &["\"closed\""]);
        push(K::Reopen, &|_| {}, &["--method=PATCH"], &["\"open\""]);
        push(
            K::LineComment,
            &|r| {
                r.body = body(12);
                r.path = "src/a.rs".into();
                r.line = 3;
                r.side = "RIGHT".into();
                r.expected_head = A.into()
            },
            &["repos/o/r/pulls/7/comments", "--method=POST"],
            &["CORPS-12", A, "src/a.rs", "RIGHT"],
        );
        for (req, argv, stdin) in cases {
            let kind = req.kind();
            let before = e.calls().len();
            action(&ctx, req)
                .await
                .unwrap_or_else(|x| panic!("{kind:?} : {x:?}"));
            let calls = e.calls()[before..].to_vec();
            assert_eq!(calls.len(), 3, "{kind:?} : relecture, écriture, relecture");
            assert!(args(&calls[0]).iter().any(|a| a == "repos/o/r/pulls/7"));
            let write = &calls[1];
            let a = args(write);
            assert!(
                !a.iter().any(|x| x.contains("CORPS")),
                "{kind:?} : corps dans l'argv {a:?}"
            );
            for want in argv {
                assert!(
                    a.iter().any(|x| x.contains(want)),
                    "{kind:?} : {want} absent de {a:?}"
                );
            }
            let input = write["stdin"].as_str().unwrap();
            for want in stdin {
                assert!(
                    input.contains(want),
                    "{kind:?} : {want} absent du stdin {input}"
                );
            }
        }
    }

    /// Une écriture en échec (502) n'est jamais réessayée.
    #[tokio::test]
    async fn write_never_retried() {
        let e =
            ready(json!({ "exit": 1, "status": 502, "stderr": "gh: HTTP 502: Bad Gateway" })).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let mut req = act_req(K::Comment);
        req.body = "x".into();
        assert!(action(&ctx, req).await.is_err());
        let posts = e
            .calls()
            .iter()
            .filter(|c| args(c).iter().any(|a| a == "--method=POST"))
            .count();
        assert_eq!(posts, 1);
    }

    /// Fusion automatique : `expectedHeadOid` = la tête attendue, en variable (jamais dans la requête) ;
    /// une autre tête : refus, rien d'écrit.
    #[tokio::test]
    async fn github_auto_merge_expected_head() {
        let e = ready(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let mut req = act_req(K::AutoMerge);
        req.merge_method = "rebase".into();
        // En majuscules : envoyée en minuscules.
        req.expected_head = A.to_ascii_uppercase();
        action(&ctx, req.clone()).await.unwrap();
        let calls = e.calls();
        let w = calls
            .iter()
            .find(|c| {
                args(c).iter().any(|a| a == "graphql") && args(c).iter().any(|a| a == "--input")
            })
            .unwrap();
        let sent: Value = serde_json::from_str(w["stdin"].as_str().unwrap()).unwrap();
        assert!(
            sent["query"]
                .as_str()
                .unwrap()
                .contains("enablePullRequestAutoMerge")
        );
        assert!(
            !sent["query"].as_str().unwrap().contains(A),
            "tête en variable"
        );
        assert_eq!(
            sent["variables"],
            json!({ "id": "PR_kwDO7", "method": "REBASE", "oid": A })
        );
        let before = e.calls().len();
        req.expected_head = B.into();
        let refused = action(&ctx, req).await.unwrap_err();
        assert_eq!(
            (refused.code.as_str(), refused.message.as_str()),
            ("forge_head_moved", "head moved")
        );
        assert_eq!(e.calls().len(), before + 1, "relecture seule");
    }

    /// Approuver ou demander des changements sans la tête vue : refusé avant tout appel (l'avis serait posé
    /// sur des commits que l'utilisateur n'a pas vus).
    #[tokio::test]
    async fn review_verdict_requires_expected_head() {
        let e = ready(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let before = e.calls().len();
        for kind in [K::Approve, K::RequestChanges] {
            let mut req = act_req(kind);
            req.body = "ok".into();
            let refused = action(&ctx, req).await.unwrap_err();
            assert_eq!(refused.code, "invalid_argument", "{kind:?}");
        }
        assert_eq!(e.calls().len(), before, "aucun appel");
    }

    /// La tête bouge entre la relecture et la fusion : GitHub refuse le `sha` (409), la PR relue a une autre
    /// tête → « head moved », jamais réessayé. (Un avis, lui, est accepté sur un commit qui n'est plus la
    /// tête : son lien au commit vu tient au contrôle d'avant l'écriture.)
    #[tokio::test]
    async fn merge_head_moved_during_write() {
        let e = ready(json!({ "wait_for": "suite", "exit": 1, "status": 409,
                              "stderr": "gh: Head branch was modified. (HTTP 409)" }))
        .await;
        let ctx = ctx_of(&e, WriteGate::default());
        let mut req = act_req(K::Merge);
        req.merge_method = "merge".into();
        req.expected_head = A.into();
        let pending = tokio::spawn(async move { action(&ctx, req).await });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !e
            .calls()
            .iter()
            .any(|c| args(c).iter().any(|a| a == "--method=PUT"))
        {
            assert!(std::time::Instant::now() < deadline, "PUT jamais lancé");
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let mut moved = full(7, "feat");
        moved["head"]["sha"] = json!(B);
        let mut r = rules(json!({ "exit": 1, "status": 409 }));
        r[3] = json!({ "args": ["repos/o/r/pulls/7"], "status": 200, "stdout": moved.to_string() });
        e.rules(r);
        std::fs::write(e.fake.path("suite"), "").unwrap();
        let refused = pending.await.unwrap().unwrap_err();
        assert_eq!(
            (refused.code.as_str(), refused.message.as_str()),
            ("forge_head_moved", "head moved")
        );
        let posts = e
            .calls()
            .iter()
            .filter(|c| args(c).iter().any(|a| a == "--method=PUT"))
            .count();
        assert_eq!(posts, 1, "jamais réessayé");
    }

    /// Une écriture en échec qui a pu aboutir (502 : réponse de serveur, pas un refus) : « état incertain »,
    /// jamais « head moved » même si la relecture montre une autre tête. Refus avant tout envoi (hôte
    /// introuvable) : l'erreur telle quelle.
    #[tokio::test]
    async fn failed_write_maybe_landed_is_uncertain() {
        let cases = [
            ("gh: HTTP 502: Bad Gateway", 502, true, "forge_uncertain"),
            ("gh: HTTP 502: Bad Gateway", 502, false, "forge_uncertain"),
            (
                "dial tcp: lookup api.github.com: no such host",
                0,
                false,
                "forge_offline",
            ),
        ];
        for (stderr, status, moved, code) in cases {
            let e = ready(json!({ "wait_for": "suite", "exit": 1, "status": status,
                                  "stderr": stderr }))
            .await;
            let ctx = ctx_of(&e, WriteGate::default());
            let mut req = act_req(K::Approve);
            req.expected_head = A.into();
            let pending = tokio::spawn(async move { action(&ctx, req).await });
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while !e
                .calls()
                .iter()
                .any(|c| args(c).iter().any(|a| a == "--method=POST"))
            {
                assert!(std::time::Instant::now() < deadline, "POST jamais lancé");
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            if moved {
                let mut head = full(7, "feat");
                head["head"]["sha"] = json!(B);
                let mut r = rules(json!({ "exit": 1, "status": status, "stderr": stderr }));
                r[3] = json!({ "args": ["repos/o/r/pulls/7"], "status": 200, "stdout": head.to_string() });
                e.rules(r);
            }
            std::fs::write(e.fake.path("suite"), "").unwrap();
            let refused = pending.await.unwrap().unwrap_err();
            assert_eq!(refused.code, code, "{stderr} {moved} : {refused:?}");
        }
    }

    /// Commentaire de ligne : posé sur la tête vue (`expected_head`, exigée), jamais sur la tête lue.
    #[tokio::test]
    async fn line_comment_bound_to_seen_head() {
        let e = ready(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let mut req = act_req(K::LineComment);
        req.body = "ici".into();
        req.path = "src/a.rs".into();
        req.line = 3;
        req.side = "RIGHT".into();
        let before = e.calls().len();
        let refused = action(&ctx, req.clone()).await.unwrap_err();
        assert_eq!(refused.code, "invalid_argument");
        assert_eq!(e.calls().len(), before, "aucun appel");
        let mut read =
            github::parse_full(full(7, "feat").to_string().as_bytes(), "github.com").unwrap();
        read.pr.head_sha = A.into();
        req.expected_head = B.into();
        let w = github::write_of("o/r", &req, &read).unwrap();
        let sent: Value = serde_json::from_slice(&w.stdin.unwrap()).unwrap();
        assert_eq!(sent["commit_id"], json!(B));
    }

    /// Fusion : la tête a bougé → `invalid_argument` « head moved », aucun `PUT`.
    #[tokio::test]
    async fn merge_refused_when_head_moved() {
        let e = ready(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let mut req = act_req(K::Merge);
        req.merge_method = "merge".into();
        req.expected_head = B.into();
        let refused = action(&ctx, req).await.unwrap_err();
        assert_eq!(
            (refused.code.as_str(), refused.message.as_str()),
            ("forge_head_moved", "head moved")
        );
        assert!(
            !e.calls()
                .iter()
                .any(|c| args(c).iter().any(|a| a == "--method=PUT"))
        );
    }

    /// Une PR qui n'est pas celle d'un espace (8), ou dont l'amont de l'espace a changé d'hôte : refus,
    /// rien d'écrit. Client invalide : refusé avant tout appel.
    #[tokio::test]
    async fn action_only_on_the_workspace_review() {
        let e = ready(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let mut req = act_req(K::Close);
        req.number = 8;
        assert_eq!(
            action(&ctx, req).await.unwrap_err().code,
            "invalid_argument"
        );
        e.origin(0, "https://ghe.example.com/o/r");
        assert_eq!(
            action(&ctx, act_req(K::Close)).await.unwrap_err().code,
            "invalid_argument"
        );
        assert!(
            !e.calls()
                .iter()
                .any(|c| args(c).iter().any(|a| a.starts_with("--method=")))
        );
        let before = e.calls().len();
        for bad in [
            v1::ReviewAction {
                add_reviewers: vec!["-x".into()],
                ..act_req(K::Reviewers)
            },
            v1::ReviewAction {
                add_reviewers: vec!["a,b".into()],
                ..act_req(K::Reviewers)
            },
            v1::ReviewAction {
                merge_method: "octopus".into(),
                expected_head: A.into(),
                ..act_req(K::Merge)
            },
            v1::ReviewAction {
                merge_method: "merge".into(),
                ..act_req(K::Merge)
            },
            v1::ReviewAction {
                thread_id: "a b".into(),
                body: "x".into(),
                ..act_req(K::Reply)
            },
            v1::ReviewAction {
                body: "x".repeat(BODY_CHARS_MAX + 1),
                ..act_req(K::Comment)
            },
            v1::ReviewAction {
                body: "x".into(),
                path: "../etc".into(),
                line: 1,
                side: "RIGHT".into(),
                ..act_req(K::LineComment)
            },
            v1::ReviewAction {
                body: "x".into(),
                path: "a".into(),
                line: 1,
                side: "UP".into(),
                ..act_req(K::LineComment)
            },
            v1::ReviewAction {
                body: "x".into(),
                path: "a".into(),
                old_path: "../etc".into(),
                line: 1,
                side: "RIGHT".into(),
                expected_head: "a".repeat(40),
                ..act_req(K::LineComment)
            },
            act_req(K::Unspecified),
        ] {
            assert!(action(&ctx, bad.clone()).await.is_err(), "{bad:?}");
        }
        assert_eq!(e.calls().len(), before, "rien lancé");
    }

    /// Emplacement à approuver et non approuvé (clé de transport, ou seulement exécutable) : la page dit
    /// `git_trust_required`, une action aussi, et rien n'est appelé.
    #[tokio::test]
    async fn review_get_unapproved_says_trust_required() {
        for (key, value, gitlab) in [
            ("http.proxy", "http://127.0.0.1:9", false),
            ("core.fsmonitor", "./x", false),
            ("core.fsmonitor", "./x", true),
        ] {
            let mut e = match gitlab {
                true => ready_gitlab(json!({})).await,
                false => ready(json!({})).await,
            };
            let calls = e.calls().len();
            let root = e.dir.path().join("p0").join("repo");
            crate::projects::test_git::sh_git(&root, &["config", key, value]);
            e.fake.forge.advance(1);
            let ctx = ctx_of(&e, WriteGate::default());
            let req = v1::ReviewGet {
                workspace_id: "w0".into(),
                ..Default::default()
            };
            let refused = get(&ctx, req).await.unwrap_err();
            assert_eq!(refused.code, "git_trust_required", "{key}");
            let refused = action(&ctx, act_req(K::Close)).await.unwrap_err();
            assert_eq!(refused.code, "git_trust_required", "{key}");
            e.step().await;
            assert_eq!(e.calls().len(), calls, "{key} : aucun appel");
        }
    }

    /// Emplacement illisible (dépôt disparu) : la page garde le code de la lecture, pas
    /// `git_trust_required` (rien à approuver n'y changerait rien) ; rien n'est appelé.
    #[tokio::test]
    async fn unreadable_location_keeps_its_code() {
        let mut e = ready(json!({})).await;
        let calls = e.calls().len();
        let root = e.dir.path().join("p0").join("repo");
        std::fs::remove_dir_all(root.join(".git")).unwrap();
        e.fake.forge.advance(1);
        let ctx = ctx_of(&e, WriteGate::default());
        let req = v1::ReviewGet {
            workspace_id: "w0".into(),
            ..Default::default()
        };
        let refused = get(&ctx, req).await.unwrap_err();
        assert_ne!(refused.code, "git_trust_required", "{refused:?}");
        e.step().await;
        assert_eq!(e.calls().len(), calls, "aucun appel");
    }

    const C: &str = "cccccccccccccccccccccccccccccccccccccccc";
    const D: &str = "dddddddddddddddddddddddddddddddddddddddd";

    /// MR `n` de `g/p0` (gitlab.example.com), en brouillon, tête `A`.
    fn mr_json(n: u64, branch: &str) -> Value {
        json!({ "iid": n, "title": "Draft: MR", "state": "opened", "draft": true,
                "source_branch": branch, "target_branch": "main",
                "source_project_id": 1, "target_project_id": 1, "sha": A,
                "web_url": format!("https://gitlab.example.com/g/p0/-/merge_requests/{n}"),
                "description": "Description", "author": { "id": 1, "username": "ana" },
                "reviewers": [{ "id": 5, "username": "bob" }],
                "diff_refs": { "base_sha": C, "start_sha": D, "head_sha": A },
                "detailed_merge_status": "mergeable", "merge_when_pipeline_succeeds": false,
                "user": { "can_merge": true },
                "head_pipeline": { "status": "success", "sha": A } })
    }

    /// Écritures d'abord (`write` fusionné dans la première), puis lectures de la page et de la cadence.
    fn gitlab_rules(write: Value) -> Value {
        let mut first = json!({ "args": ["--method="], "status": 201, "stdout": "{}" });
        for (k, v) in write.as_object().cloned().unwrap_or_default() {
            first[k] = v;
        }
        let discussion = json!([
            { "id": "d1", "individual_note": false, "notes": [
                { "id": 11, "body": "Ici", "author": { "username": "bob" }, "created_at": "2026-01-02T03:04:05.000Z",
                  "resolvable": true, "resolved": false,
                  "position": { "new_path": "src/a.rs", "old_path": "src/a.rs", "new_line": 4 } }] },
            { "id": "d2", "individual_note": true, "notes": [
                { "id": 12, "body": "Merci", "author": { "username": "ana" }, "created_at": "2026-01-02T03:04:05Z" }] }
        ]);
        let approvals = json!({ "approved": false, "approvals_left": 1, "user_has_approved": true,
                                "approved_by": [{ "user": { "username": "carol" } }] });
        json!([
            first,
            { "args": ["--sha="], "stdout": "" },
            { "args": ["--method=POST"], "status": 201, "stdout": "{}" },
            { "args": ["users?username=alice"], "status": 200,
              "stdout": json!([{ "id": 42, "username": "alice" }]).to_string() },
            { "args": ["users?username="], "status": 200, "stdout": "[]" },
            { "args": ["/discussions"], "status": 200, "stdout": discussion.to_string() },
            { "args": ["/users?per_page=100"], "status": 200,
              "stdout": json!([{ "username": "Ana" }, { "username": "zed" }]).to_string() },
            { "args": ["/approvals"], "status": 200, "stdout": approvals.to_string() },
            { "args": ["merge_requests/7"], "status": 200, "stdout": mr_json(7, "feat").to_string() },
            { "args": ["merge_requests/8"], "status": 200, "stdout": mr_json(8, "main").to_string() },
            { "args": ["merge_requests?state=opened"], "status": 200,
              "stdout": json!([mr_json(7, "feat")]).to_string() },
            { "args": ["merge_requests?state=all"], "status": 200, "stdout": "[]" },
        ])
    }

    /// `w0` sélectionné, sa MR 7 retenue par la cadence.
    async fn ready_gitlab(write: Value) -> Env {
        let mut e = env("gitlab", 1, gitlab_rules(write));
        select(&e, "w0");
        e.step().await;
        assert_eq!(e.review("w0").map(|r| r.number), Some(7));
        e
    }

    fn gitlab_key() -> RepoKey {
        RepoKey {
            provider: "gitlab".into(),
            host: "gitlab.example.com".into(),
            repo: "g/p0".into(),
        }
    }

    /// Page de MR : MR, approbations, discussions (fil sur `new_line`, note seule en commentaire), relecteurs
    /// (demandé, approuvé), pipeline et décision ; chaque `glab api` porte `--hostname=`.
    #[tokio::test]
    async fn gitlab_page() {
        let e = ready_gitlab(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let before = e.calls().len();
        let req = v1::ReviewGet {
            workspace_id: "w0".into(),
            ..Default::default()
        };
        let r = get(&ctx, req).await.unwrap();
        let s = r.summary.clone().unwrap();
        assert_eq!(
            (
                s.provider.as_str(),
                s.state.as_str(),
                s.checks.as_str(),
                s.decision.as_str()
            ),
            ("gitlab", "draft", "success", "review_required")
        );
        assert_eq!(
            (r.base.as_str(), r.head_sha.as_str(), r.base_sha.as_str()),
            ("main", A, C)
        );
        assert!(r.can_merge && r.mergeable && !r.auto_merge);
        assert_eq!(r.merge_methods, ["merge", "squash"]);
        let reviewers: Vec<_> = r
            .reviewers
            .iter()
            .map(|x| (x.login.as_str(), x.state.as_str()))
            .collect();
        assert_eq!(reviewers, [("bob", "requested"), ("carol", "approved")]);
        assert_eq!(r.threads.len(), 1);
        let t = &r.threads[0];
        assert_eq!(
            (t.id.as_str(), t.path.as_str(), t.line, t.side.as_str()),
            ("d1", "src/a.rs", 4, "RIGHT")
        );
        assert_eq!(
            t.comments[0].url,
            "https://gitlab.example.com/g/p0/-/merge_requests/7#note_11"
        );
        assert_eq!(r.comments.len(), 1);
        // Puis les membres du projet (une page), sans doublon.
        assert_eq!(r.participants, ["ana", "bob", "zed"]);
        let calls = e.calls()[before..].to_vec();
        assert!(calls.len() >= 3);
        for c in &calls {
            assert_eq!(c["cli"], "glab");
            assert!(
                args(c).iter().any(|a| a == "--hostname=gitlab.example.com"),
                "{c}"
            );
        }
        assert!(ctx.forge.thread_known(&gitlab_key(), 7, "d1"));
    }

    /// Chaque sorte GitLab : écritures attendues dans l'ordre (argv sans corps, corps sur stdin), tête vue
    /// pour approuver, fusionner et commenter une ligne ; `--hostname=` ou `--repo=` sur chaque appel.
    #[tokio::test]
    async fn gitlab_actions_argv_and_stdin() {
        let e = ready_gitlab(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        ctx.forge
            .threads_fetched(&gitlab_key(), 7, vec!["d1".into()]);
        let mr = "projects/g%2Fp0/merge_requests/7";
        type Write = (&'static [&'static str], &'static [&'static str]);
        let cases: Vec<(v1::ReviewAction, Vec<Write>)> = vec![
            (
                v1::ReviewAction {
                    body: "CORPS-0".into(),
                    ..act_req(K::Comment)
                },
                vec![(
                    &["/merge_requests/7/notes", "--method=POST", "--input"],
                    &["CORPS-0"],
                )],
            ),
            (
                v1::ReviewAction {
                    body: "CORPS-1".into(),
                    thread_id: "d1".into(),
                    ..act_req(K::Reply)
                },
                vec![(&["/discussions/d1/notes", "--method=POST"], &["CORPS-1"])],
            ),
            (
                v1::ReviewAction {
                    thread_id: "d1".into(),
                    ..act_req(K::ResolveThread)
                },
                vec![(&["/discussions/d1", "--method=PUT"], &["\"resolved\":true"])],
            ),
            (
                v1::ReviewAction {
                    thread_id: "d1".into(),
                    ..act_req(K::UnresolveThread)
                },
                vec![(
                    &["/discussions/d1", "--method=PUT"],
                    &["\"resolved\":false"],
                )],
            ),
            (
                edit(&["title", "body"], "Titre", "CORPS-4"),
                vec![(&["--method=PUT"], &["Titre", "\"description\":\"CORPS-4"])],
            ),
            (
                v1::ReviewAction {
                    add_reviewers: vec!["alice".into()],
                    remove_reviewers: vec!["bob".into()],
                    ..act_req(K::Reviewers)
                },
                vec![(&["--method=PUT"], &["\"reviewer_ids\":[42]"])],
            ),
            (
                act_req(K::Ready),
                vec![(&["--method=PUT"], &["{\"title\":\"MR\"}"])],
            ),
            (
                v1::ReviewAction {
                    body: "CORPS-7".into(),
                    expected_head: A.into(),
                    ..act_req(K::Approve)
                },
                vec![
                    (
                        &["approve", "7", "--repo=https://gitlab.example.com/g/p0"],
                        &[],
                    ),
                    (&["/notes", "--method=POST"], &["CORPS-7"]),
                ],
            ),
            (
                v1::ReviewAction {
                    body: "CORPS-8".into(),
                    expected_head: A.into(),
                    ..act_req(K::RequestChanges)
                },
                vec![
                    (&["/merge_requests/7/unapprove", "--method=POST"], &[]),
                    (&["/notes", "--method=POST"], &["CORPS-8"]),
                ],
            ),
            (
                v1::ReviewAction {
                    merge_method: "merge".into(),
                    expected_head: A.into(),
                    ..act_req(K::Merge)
                },
                vec![(
                    &["/merge_requests/7/merge", "--method=PUT", "--input"],
                    &["\"squash\":false", A],
                )],
            ),
            (
                act_req(K::Close),
                vec![(&["--method=PUT"], &["\"state_event\":\"close\""])],
            ),
            (
                act_req(K::Reopen),
                vec![(&["--method=PUT"], &["\"state_event\":\"reopen\""])],
            ),
            (
                v1::ReviewAction {
                    body: "CORPS-12".into(),
                    path: "src/a.rs".into(),
                    line: 3,
                    side: "LEFT".into(),
                    expected_head: A.into(),
                    ..act_req(K::LineComment)
                },
                vec![(
                    &["/merge_requests/7/discussions", "--method=POST"],
                    &[
                        "CORPS-12",
                        "\"old_line\":3",
                        "\"position_type\":\"text\"",
                        "\"start_sha\":\"dddd",
                        "\"base_sha\":\"cccc",
                        "\"head_sha\":\"aaaa",
                        "\"new_path\":\"src/a.rs",
                    ],
                )],
            ),
            // Ligne de contexte d'un fichier renommé : les deux numéros et les deux chemins.
            (
                v1::ReviewAction {
                    body: "CORPS-13".into(),
                    path: "src/a.rs".into(),
                    old_path: "src/old.rs".into(),
                    line: 4,
                    old_line: 2,
                    side: "RIGHT".into(),
                    expected_head: A.into(),
                    ..act_req(K::LineComment)
                },
                vec![(
                    &["/merge_requests/7/discussions", "--method=POST"],
                    &[
                        "CORPS-13",
                        "\"new_line\":4",
                        "\"old_line\":2",
                        "\"old_path\":\"src/old.rs",
                        "\"new_path\":\"src/a.rs",
                    ],
                )],
            ),
        ];
        let sha = format!("--sha={A}");
        for (req, writes) in cases {
            let kind = req.kind();
            let before = e.calls().len();
            action(&ctx, req)
                .await
                .unwrap_or_else(|x| panic!("{kind:?} : {x:?}"));
            let calls = e.calls()[before..].to_vec();
            // MR relue d'abord ; seuls les relecteurs ajoutés sont résolus avant elle.
            let read_at = calls
                .iter()
                .position(|c| args(c).iter().any(|a| a.ends_with(mr)));
            let read_at = read_at.unwrap_or_else(|| panic!("{kind:?} : MR relue"));
            assert!(
                calls[..read_at]
                    .iter()
                    .all(|c| args(c).iter().any(|a| a.contains("users?username="))),
                "{kind:?} : MR relue d'abord"
            );
            let sent: Vec<&Value> = calls
                .iter()
                .filter(|c| {
                    args(c)
                        .iter()
                        .any(|a| a.starts_with("--method=") || a.starts_with("--sha="))
                })
                .collect();
            assert_eq!(sent.len(), writes.len(), "{kind:?} : {sent:?}");
            for (w, (argv, stdin)) in sent.iter().zip(writes) {
                let a = args(w);
                assert!(
                    !a.iter().any(|x| x.contains("CORPS")),
                    "{kind:?} : corps dans l'argv {a:?}"
                );
                for want in argv {
                    assert!(
                        a.iter().any(|x| x.contains(want)),
                        "{kind:?} : {want} absent de {a:?}"
                    );
                }
                if a[0] != "api" {
                    assert!(a.contains(&sha), "{kind:?} : tête vue {a:?}");
                }
                let input = w["stdin"].as_str().unwrap();
                for want in stdin {
                    assert!(
                        input.contains(want),
                        "{kind:?} : {want} absent du stdin {input}"
                    );
                }
            }
            for c in &calls {
                let a = args(c);
                let want = match a[0] == "api" {
                    true => "--hostname=gitlab.example.com",
                    false => "--repo=https://gitlab.example.com/g/p0",
                };
                assert!(a.iter().any(|x| x == want), "{kind:?} : {a:?}");
            }
        }
    }

    /// GitLab : tête vue ≠ tête de la MR → « head moved », rien d'écrit ; login hors forme GitLab, ou inconnu
    /// de l'hôte → `invalid_argument` sans écriture ; fil non lu → refus.
    #[tokio::test]
    async fn gitlab_refusals() {
        let e = ready_gitlab(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let wrote = || {
            e.calls()
                .iter()
                .filter(|c| {
                    args(c)
                        .iter()
                        .any(|a| a.starts_with("--method=") || a.starts_with("--sha="))
                })
                .count()
        };
        let moved = action(
            &ctx,
            v1::ReviewAction {
                expected_head: B.into(),
                ..act_req(K::Approve)
            },
        )
        .await
        .unwrap_err();
        assert_eq!(
            (moved.code.as_str(), moved.message.as_str()),
            ("forge_head_moved", "head moved")
        );
        for bad in ["-x", "a,b", "a b"] {
            let req = v1::ReviewAction {
                add_reviewers: vec![bad.into()],
                ..act_req(K::Reviewers)
            };
            assert_eq!(
                action(&ctx, req).await.unwrap_err().code,
                "invalid_argument",
                "{bad}"
            );
        }
        let unknown = v1::ReviewAction {
            add_reviewers: vec!["zed".into()],
            ..act_req(K::Reviewers)
        };
        assert_eq!(
            action(&ctx, unknown).await.unwrap_err().code,
            "invalid_argument"
        );
        let thread = v1::ReviewAction {
            thread_id: "d9".into(),
            ..act_req(K::ResolveThread)
        };
        assert_eq!(
            action(&ctx, thread).await.unwrap_err().code,
            "invalid_argument"
        );
        assert_eq!(wrote(), 0);
        // `_` en tête : un login GitLab, accepté.
        let ok = v1::ReviewAction {
            add_reviewers: vec!["_alice".into()],
            ..act_req(K::Reviewers)
        };
        assert_ne!(
            action(&ctx, ok).await.unwrap_err().message,
            "reviewers: GitLab logins"
        );
    }

    /// GitLab : la tête bouge entre la relecture et la fusion, GitLab refuse le `sha` (409) et la MR relue a
    /// une autre tête → `forge_head_moved`, jamais réessayé.
    #[tokio::test]
    async fn gitlab_merge_head_moved_during_write() {
        let e = ready_gitlab(json!({ "wait_for": "suite", "exit": 1, "status": 409,
                                     "stderr": "glab: 409 Conflict" }))
        .await;
        let ctx = ctx_of(&e, WriteGate::default());
        let req = v1::ReviewAction {
            merge_method: "merge".into(),
            expected_head: A.into(),
            ..act_req(K::Merge)
        };
        let pending = tokio::spawn(async move { action(&ctx, req).await });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let put = |e: &Env| {
            e.calls()
                .iter()
                .filter(|c| args(c).iter().any(|a| a == "--method=PUT"))
                .count()
        };
        while put(&e) == 0 {
            assert!(std::time::Instant::now() < deadline, "PUT jamais lancé");
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let mut moved = mr_json(7, "feat");
        moved["sha"] = json!(B);
        moved["diff_refs"]["head_sha"] = json!(B);
        let mut r = gitlab_rules(json!({ "exit": 1, "status": 409 }))
            .as_array()
            .cloned()
            .unwrap();
        r.insert(
            0,
            json!({ "args": ["merge_requests/7"], "status": 200, "stdout": moved.to_string() }),
        );
        e.rules(Value::Array(r));
        std::fs::write(e.fake.path("suite"), "").unwrap();
        let refused = pending.await.unwrap().unwrap_err();
        assert_eq!(
            (refused.code.as_str(), refused.message.as_str()),
            ("forge_head_moved", "head moved")
        );
        assert_eq!(put(&e), 1, "jamais réessayé");
    }

    /// GitLab : relecteurs résolus avant la lecture de la MR (sa liste, la plus fraîche possible au `PUT`) ;
    /// liste lue bornée (plus de 100) : refus, rien d'écrit (le `PUT` remplacerait la liste entière).
    #[tokio::test]
    async fn gitlab_reviewers_need_the_whole_list() {
        let e = ready_gitlab(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let add = || v1::ReviewAction {
            add_reviewers: vec!["alice".into()],
            ..act_req(K::Reviewers)
        };
        let before = e.calls().len();
        action(&ctx, add()).await.unwrap();
        let calls: Vec<Vec<String>> = e.calls()[before..].iter().map(args).collect();
        let at = |needle: &str| {
            calls
                .iter()
                .position(|a| a.iter().any(|x| x.contains(needle)))
        };
        assert!(
            at("users?username=alice") < at("merge_requests/7"),
            "{calls:?}"
        );
        let mut many = mr_json(7, "feat");
        many["reviewers"] = (1..=101)
            .map(|i| json!({ "id": i, "username": format!("u{i}") }))
            .collect();
        let mut r = gitlab_rules(json!({})).as_array().cloned().unwrap();
        r.insert(
            0,
            json!({ "args": ["merge_requests/7"], "status": 200, "stdout": many.to_string() }),
        );
        e.rules(Value::Array(r));
        let before = e.calls().len();
        let refused = action(&ctx, add()).await.unwrap_err();
        assert_eq!(refused.code, "invalid_argument", "{refused:?}");
        let wrote = e.calls()[before..]
            .iter()
            .any(|c| args(c).iter().any(|a| a == "--method=PUT"));
        assert!(!wrote, "rien d'écrit");
    }

    /// GitLab : fusionner par `PUT …/merge` (une requête, `sha` = tête vue ; jamais `glab mr merge`, qui
    /// rebase sans sha puis relance sur 406) ; `rebase` n'est pas une sorte de fusion GitLab (refus, absente
    /// de la page) ; fusion automatique seulement sur un pipeline de tête actif (sinon GitLab fusionne
    /// aussitôt) ; « Rebaser la branche » (`PUT …/rebase`) seulement si la MR le demande, liée à la tête
    /// vue, et jamais sur GitHub.
    #[tokio::test]
    async fn gitlab_merge_rebase_and_auto_merge() {
        let e = ready_gitlab(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let merge = |kind: K, method: &str| v1::ReviewAction {
            merge_method: method.into(),
            expected_head: A.into(),
            ..act_req(kind)
        };
        let page = || {
            get(
                &ctx,
                v1::ReviewGet {
                    workspace_id: "w0".into(),
                    ..Default::default()
                },
            )
        };
        let r = page().await.unwrap();
        assert_eq!(
            (r.merge_methods, r.needs_rebase),
            (vec!["merge".to_owned(), "squash".into()], false)
        );
        let from = e.calls().len();
        action(&ctx, merge(K::Merge, "squash")).await.unwrap();
        assert_eq!(sent(&e, from, "PUT"), [json!({ "sha": A, "squash": true })]);
        let calls = e.calls()[from..].to_vec();
        assert!(calls.iter().all(|c| args(c)[0] == "api"), "{calls:?}");
        assert!(
            calls
                .iter()
                .any(|c| args(c).contains(&"projects/g%2Fp0/merge_requests/7/merge".to_owned()))
        );
        let before = e.calls().len();
        let refusals = [
            (merge(K::Merge, "rebase"), "merge_method: merge | squash"),
            (
                merge(K::AutoMerge, "merge"),
                "auto-merge needs a running pipeline",
            ),
            (merge(K::Rebase, ""), "rebase not needed"),
            (act_req(K::Rebase), "expected_head required"),
        ];
        for (req, message) in refusals {
            let got = action(&ctx, req).await.unwrap_err();
            assert_eq!(
                (got.code.as_str(), got.message.as_str()),
                ("invalid_argument", message)
            );
        }
        assert_eq!(
            check(&merge(K::Rebase, ""), Cli::Gh).unwrap_err().code,
            "invalid_argument"
        );
        let writes = |from: usize| {
            e.calls()[from..]
                .iter()
                .filter(|c| args(c).iter().any(|a| a.starts_with("--method=")))
                .count()
        };
        assert_eq!(writes(before), 0, "rien d'écrit");
        // Pipeline de tête en cours, MR à rebaser.
        let mut mr = mr_json(7, "feat");
        mr["head_pipeline"] = json!({ "id": 55, "status": "running", "sha": A });
        mr["detailed_merge_status"] = json!("need_rebase");
        let mut rules = gitlab_rules(json!({}));
        rules[7] = json!({ "args": ["merge_requests/7"], "status": 200, "stdout": mr.to_string() });
        e.rules(rules);
        assert!(page().await.unwrap().needs_rebase);
        let from = e.calls().len();
        action(&ctx, merge(K::AutoMerge, "merge")).await.unwrap();
        action(&ctx, merge(K::Rebase, "")).await.unwrap();
        assert_eq!(
            sent(&e, from, "PUT"),
            [
                json!({ "sha": A, "squash": false, "merge_when_pipeline_succeeds": true,
                        "auto_merge": true }),
                json!({})
            ]
        );
        assert!(
            e.calls()[from..]
                .iter()
                .any(|c| args(c).contains(&"projects/g%2Fp0/merge_requests/7/rebase".to_owned()))
        );
    }

    /// RERUN_FAILED : tête vue et vérifications vues exigées, identifiants de job en chiffres ; une
    /// vérification vue qui n'est plus en échec ne relance rien (`invalid_argument`, rien d'écrit).
    #[tokio::test]
    async fn rerun_failed_bound_to_what_was_seen() {
        let rerun = |head: &str, ids: &[&str]| v1::ReviewAction {
            expected_head: head.into(),
            check_ids: ids.iter().map(|i| (*i).to_owned()).collect(),
            ..act_req(K::RerunFailed)
        };
        for (req, message) in [
            (rerun("", &["1"]), "expected_head required"),
            (rerun(A, &[]), "check_ids: 1 to 100 job ids"),
            (
                rerun(A, &["../../user/keys"]),
                "check_ids: 1 to 100 job ids",
            ),
        ] {
            assert_eq!(check(&req, Cli::Gh).unwrap_err().message, message);
        }
        let actions = json!({ "id": 15368, "slug": "github-actions" });
        let job_url = |id: u64| format!("https://github.com/o/r/actions/runs/9/job/{id}");
        let run = |id: u64, conclusion: &str, app: &Value| {
            json!({ "id": id, "name": format!("t{id}"), "status": "completed",
                    "conclusion": conclusion, "app": app, "check_suite": { "id": 1 },
                    "details_url": job_url(id), "html_url": job_url(id) })
        };
        // 1 réussi ; 2 en échec mais son job dit une autre tête ; 3 d'une autre app, URL d'un job Actions.
        let runs = json!({ "check_runs": [
            run(1, "success", &actions), run(2, "failure", &actions),
            run(3, "failure", &json!({ "id": 666, "slug": "evil" })) ] });
        let job2 = json!({ "id": 2, "run_id": 9, "head_sha": B, "conclusion": "failure" });
        let mut r = rules(json!({}));
        let r = r.as_array_mut().unwrap();
        r.insert(
            0,
            json!({ "args": ["/check-runs"], "status": 200, "stdout": runs.to_string() }),
        );
        r.insert(
            0,
            json!({ "args": ["/statuses?"], "status": 200, "stdout": "[]" }),
        );
        r.insert(
            0,
            json!({ "args": ["actions/jobs/2"], "status": 200, "stdout": job2.to_string() }),
        );
        let e = ready(Value::Null).await;
        e.rules(Value::Array(r.clone()));
        let ctx = ctx_of(&e, WriteGate::default());
        for ids in [&["1"][..], &["2"], &["3"]] {
            let got = action(&ctx, rerun(A, ids)).await.unwrap_err();
            assert_eq!(
                (got.code.as_str(), got.message.as_str()),
                ("forge_nothing_to_rerun", "no failed check to rerun: reload"),
                "{ids:?}"
            );
        }
        assert!(
            e.calls().iter().all(|c| args(c)[0] != "run"),
            "rien de relancé"
        );
        let jobs: Vec<Vec<String>> = e
            .calls()
            .iter()
            .map(args)
            .filter(|a| a.iter().any(|x| x.contains("actions/jobs/")))
            .collect();
        assert_eq!(jobs.len(), 1, "job de l'autre app jamais lu : {jobs:?}");
    }

    /// GitHub : jobs choisis d'un même run (même `check_suite`) : un seul relu, une seule relance.
    #[tokio::test]
    async fn rerun_reads_one_job_per_suite() {
        let actions = json!({ "id": 15368, "slug": "github-actions" });
        let run = |id: u64| {
            json!({ "id": id, "name": format!("t{id}"), "status": "completed", "conclusion": "failure",
                    "app": actions, "check_suite": { "id": 2 } })
        };
        let runs = json!({ "check_runs": [run(4), run(5), run(6)] });
        let job =
            |id: u64| json!({ "id": id, "run_id": 10, "head_sha": A, "conclusion": "failure" });
        let mut r = rules(json!({ "args": ["run", "rerun"], "stdout": "" }));
        let r = r.as_array_mut().unwrap();
        for (args, out) in [
            ("/check-runs", runs.to_string()),
            ("/statuses?", "[]".into()),
            ("actions/jobs/4", job(4).to_string()),
            ("actions/jobs/5", job(5).to_string()),
            ("actions/jobs/6", job(6).to_string()),
        ] {
            r.insert(0, json!({ "args": [args], "status": 200, "stdout": out }));
        }
        let e = ready(Value::Null).await;
        e.rules(Value::Array(r.clone()));
        let ctx = ctx_of(&e, WriteGate::default());
        let req = v1::ReviewAction {
            expected_head: A.into(),
            check_ids: vec!["4".into(), "5".into(), "6".into()],
            ..act_req(K::RerunFailed)
        };
        action(&ctx, req).await.unwrap();
        let calls: Vec<Vec<String>> = e.calls().iter().map(args).collect();
        let jobs = calls
            .iter()
            .filter(|a| a.iter().any(|x| x.contains("actions/jobs/")))
            .count();
        let reruns = calls.iter().filter(|a| a[0] == "run").count();
        assert_eq!((jobs, reruns), (1, 1), "{calls:?}");
    }

    /// GitHub : statuts lus dans `commits/<tête>/statuses` (tous, avec leur auteur) : un succès d'un autre
    /// auteur ne cache pas l'échec du même contexte ; dans un même groupe, le plus récent (le premier)
    /// gagne. Check-runs lus page par page ; trois pages pleines : `truncated`.
    #[tokio::test]
    async fn checks_statuses_by_creator_and_pages() {
        let run = |id: u64| {
            json!({ "id": id, "name": format!("t{id}"), "status": "completed", "conclusion": "success",
                    "app": { "id": 1, "slug": "ci" }, "check_suite": { "id": 1 } })
        };
        let page = |from: u64, n: u64| json!({ "total_count": 300, "check_runs": (from..from + n).map(run).collect::<Vec<_>>() });
        let statuses = json!([
            { "context": "ci", "state": "success", "creator": { "id": 7, "login": "intrus" } },
            { "context": "ci", "state": "failure", "creator": { "id": 1, "login": "vraie-ci" } },
            { "context": "ci", "state": "success", "creator": { "id": 1, "login": "vraie-ci" } },
        ]);
        let with = |runs: &[Value]| {
            let mut r = rules(json!({}));
            let r2 = r.as_array_mut().unwrap();
            for (i, p) in runs.iter().enumerate() {
                r2.insert(
                    0,
                    json!({ "args": ["/check-runs", format!("&page={}", i + 1)],
                                     "status": 200, "stdout": p.to_string() }),
                );
            }
            r2.insert(
                0,
                json!({ "args": ["/statuses?"], "status": 200, "stdout": statuses.to_string() }),
            );
            r
        };
        let e = ready(Value::Null).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let req = || v1::ChecksGet {
            project_id: "p0".into(),
            number: 7,
            ..Default::default()
        };
        e.rules(with(&[page(1, 100), page(101, 100), page(201, 100)]));
        let got = checks::get(&ctx, req()).await.unwrap();
        assert!(got.truncated);
        let ci: Vec<&str> = got
            .checks
            .iter()
            .filter(|c| c.name == "ci")
            .map(|c| c.state.as_str())
            .collect();
        assert_eq!(
            ci,
            ["success", "failure"],
            "un statut par auteur, le plus récent"
        );
        assert_eq!(got.checks.len(), 302);
        e.rules(with(&[page(1, 100), page(101, 3)]));
        let got = checks::get(&ctx, req()).await.unwrap();
        assert!(!got.truncated);
        assert_eq!(got.checks.len(), 105);
        let statuses_calls: Vec<Vec<String>> = e
            .calls()
            .iter()
            .map(args)
            .filter(|a| a.iter().any(|x| x.contains("/status")))
            .collect();
        assert!(
            statuses_calls
                .iter()
                .all(|a| a.iter().any(|x| x.contains("/statuses?"))),
            "jamais la vue combinée : {statuses_calls:?}"
        );
    }

    /// GitLab : un pipeline de tête dont le sha n'est pas la tête de la MR ne compte que si c'est un
    /// pipeline de résultat fusionné de cette tête (ref `refs/merge-requests/7/{merge,train}`, commit à deux
    /// parents dont le second est la tête) ; sinon aucune vérification, et rien n'est relancé.
    #[tokio::test]
    async fn gitlab_stale_pipeline_ignored() {
        let e = ready_gitlab(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let jobs = json!([{ "id": 11, "name": "test", "stage": "test", "status": "failed" }]);
        let with_ref = |sha: &str, git_ref: &str, parents: &[&str]| {
            let mut mr = mr_json(7, "feat");
            mr["head_pipeline"] =
                json!({ "id": 55, "sha": sha, "ref": git_ref, "status": "failed" });
            let mut rules = gitlab_rules(json!({}));
            rules[7] =
                json!({ "args": ["merge_requests/7"], "status": 200, "stdout": mr.to_string() });
            let r = rules.as_array_mut().unwrap();
            r.insert(
                0,
                json!({ "args": ["pipelines/55/jobs"], "status": 200, "stdout": jobs.to_string() }),
            );
            r.insert(0, json!({ "args": [format!("repository/commits/{sha}")], "status": 200,
                                "stdout": json!({ "id": sha, "parent_ids": parents }).to_string() }));
            e.rules(rules);
        };
        let req = || v1::ChecksGet {
            project_id: "p0".into(),
            number: 7,
            ..Default::default()
        };
        let rerun = v1::ReviewAction {
            expected_head: A.into(),
            check_ids: vec!["11".into()],
            ..act_req(K::RerunFailed)
        };
        let with =
            |sha: &str, parents: &[&str]| with_ref(sha, "refs/merge-requests/7/merge", parents);
        with(A, &[]);
        assert_eq!(checks::get(&ctx, req()).await.unwrap().checks.len(), 1);
        // Pas un résultat fusionné de cette tête : simple descendant (tête en premier parent), trois
        // parents, autre ref, ref d'une autre MR, branche.
        for (git_ref, parents) in [
            ("refs/merge-requests/7/merge", &[A, C][..]),
            ("refs/merge-requests/7/merge", &[C, D, A]),
            ("refs/merge-requests/7/merge", &[A]),
            ("refs/merge-requests/8/merge", &[C, A]),
            ("refs/merge-requests/7/head", &[C, A]),
            ("feat", &[C, A]),
        ] {
            with_ref(B, git_ref, parents);
            let got = checks::get(&ctx, req()).await.unwrap();
            assert!(got.checks.is_empty(), "{git_ref} {parents:?}");
        }
        with(B, &[C]);
        assert!(checks::get(&ctx, req()).await.unwrap().checks.is_empty());
        let got = action(&ctx, rerun.clone()).await.unwrap_err();
        assert_eq!(
            (got.code.as_str(), got.message.as_str()),
            ("forge_nothing_to_rerun", "no failed check to rerun: reload")
        );
        assert!(
            e.calls()
                .iter()
                .all(|c| !args(c).iter().any(|a| a.ends_with("/retry")))
        );
        // Résultat fusionné : `B` a pour parents la cible et la tête `A`.
        with_ref(B, "refs/merge-requests/7/train", &[C, A]);
        assert_eq!(checks::get(&ctx, req()).await.unwrap().checks.len(), 1);
        with(B, &[C, A]);
        assert_eq!(checks::get(&ctx, req()).await.unwrap().checks.len(), 1);
        action(&ctx, rerun).await.unwrap();
    }

    /// Gardes sur la MR relue : fusion automatique sans pipeline actif (échoué, absent), READY sans marque de
    /// brouillon, commentaire de ligne sans `diff_refs` : refus, rien d'écrit.
    #[tokio::test]
    async fn gitlab_guards_on_reread_mr() {
        let e = ready_gitlab(json!({})).await;
        let ctx = ctx_of(&e, WriteGate::default());
        let with = |f: &dyn Fn(&mut Value)| {
            let mut mr = mr_json(7, "feat");
            f(&mut mr);
            let mut rules = gitlab_rules(json!({}));
            rules[7] =
                json!({ "args": ["merge_requests/7"], "status": 200, "stdout": mr.to_string() });
            // Commit d'un pipeline de résultat fusionné qui n'est pas celui de la tête (second parent).
            let commit = json!({ "parent_ids": [B, C] });
            rules.as_array_mut().unwrap().insert(
                0,
                json!({ "args": [format!("repository/commits/{OTHER}")], "status": 200,
                        "stdout": commit.to_string() }),
            );
            e.rules(rules);
        };
        let auto = || v1::ReviewAction {
            merge_method: "merge".into(),
            expected_head: A.into(),
            ..act_req(K::AutoMerge)
        };
        let line = || v1::ReviewAction {
            body: "x".into(),
            path: "a".into(),
            line: 1,
            side: "RIGHT".into(),
            expected_head: A.into(),
            ..act_req(K::LineComment)
        };
        const OTHER: &str = "9999999999999999999999999999999999999999";
        let before = e.calls().len();
        type Change<'a> = &'a dyn Fn(&mut Value);
        let cases: [(Change, v1::ReviewAction, &str); 6] = [
            // Pipeline en cours sur une autre tête (la nouvelle n'en a pas) : GitLab fusionnerait aussitôt.
            (
                &|m| m["head_pipeline"] = json!({ "id": 55, "status": "running", "sha": OTHER }),
                auto(),
                "auto-merge needs a running pipeline",
            ),
            // Ref de résultat fusionné de cette MR, mais commit qui n'a pas la tête en second parent.
            (
                &|m| {
                    m["head_pipeline"] = json!({ "id": 55, "status": "running", "sha": OTHER,
                                                 "ref": "refs/merge-requests/7/merge" })
                },
                auto(),
                "auto-merge needs a running pipeline",
            ),
            (
                &|m| m["head_pipeline"] = json!({ "status": "failed" }),
                auto(),
                "auto-merge needs a running pipeline",
            ),
            (
                &|m| m["head_pipeline"] = json!(null),
                auto(),
                "auto-merge needs a running pipeline",
            ),
            (
                &|m| m["title"] = json!("MR prête"),
                act_req(K::Ready),
                "draft mark not found in the title",
            ),
            (
                &|m| m["diff_refs"] = json!(null),
                line(),
                "merge request without diff refs",
            ),
        ];
        for (f, req, message) in cases {
            with(f);
            assert_eq!(action(&ctx, req).await.unwrap_err().message, message);
        }
        let wrote = e.calls()[before..]
            .iter()
            .filter(|c| args(c).iter().any(|a| a.starts_with("--method=")))
            .count();
        assert_eq!(wrote, 0, "rien d'écrit");
    }

    /// Écritures en chaîne (approuver puis noter) : la note refusée après une approbation faite rend
    /// `forge_uncertain`, jamais un échec net ni « head moved » ; rien n'est réessayé.
    #[tokio::test]
    async fn gitlab_partial_write_is_uncertain() {
        let e =
            ready_gitlab(json!({ "exit": 1, "status": 422, "stderr": "glab: 422 Unprocessable" }))
                .await;
        let ctx = ctx_of(&e, WriteGate::default());
        let req = v1::ReviewAction {
            body: "ok".into(),
            expected_head: A.into(),
            ..act_req(K::Approve)
        };
        let refused = action(&ctx, req).await.unwrap_err();
        assert_eq!(refused.code, "forge_uncertain", "{refused:?}");
        let count = |needle: &str| {
            e.calls()
                .iter()
                .filter(|c| args(c).iter().any(|a| a.starts_with(needle)))
                .count()
        };
        assert_eq!((count("--sha="), count("--method=POST")), (1, 1));
    }

    #[test]
    fn ref_names_safe() {
        let (head, base, specs) = ref_names("pull", "origin", 7, "main").unwrap();
        assert_eq!(head, "refs/nyris/pull/origin/7/head");
        assert_eq!(base.as_deref(), Some("refs/nyris/pull/origin/7/base"));
        assert_eq!(
            specs,
            [
                "+refs/pull/7/head:refs/nyris/pull/origin/7/head",
                "+refs/heads/main:refs/nyris/pull/origin/7/base",
            ]
        );
        for remote in [
            "-o", "a/b", "a:b", "a..b", "+x", "x*", "x.lock", ".x", "", "a b", "x^", "é",
        ] {
            assert_eq!(ref_names("pull", remote, 7, "main"), None, "{remote:?}");
        }
        for base in [
            "a:b", "-x", "a..b", "x@{1}", "*", "a//b", "a/", "a b", "x.lock", "~1",
        ] {
            let (_, b, specs) = ref_names("pull", "origin", 7, base).unwrap();
            assert_eq!((b, specs.len()), (None, 1), "{base:?}");
        }
        assert!(
            ref_names("pull", "origin", 7, "feature/x-1.2")
                .unwrap()
                .1
                .is_some()
        );
        let (head, _, specs) = ref_names("merge-requests", "origin", 7, "main").unwrap();
        assert_eq!(head, "refs/nyris/merge-requests/origin/7/head");
        assert_eq!(
            specs[0],
            "+refs/merge-requests/7/head:refs/nyris/merge-requests/origin/7/head"
        );
    }
}
