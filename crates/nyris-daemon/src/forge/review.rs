//! Page de PR (J5d T5) : `ReviewGet`, `ReviewAction` (GitHub ; GitLab en tâche 6) et références
//! `refs/nyris/pull/<distant>/<n>/{head,base}` de l'emplacement.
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
use super::cadence::{Upstream, cache_row, link_number, net_allowed, upstream_of};
use super::exec::{Cli, CliOutput, Forge, ForgeCall, Intent, host_ok, repo_ok};
use super::github::{self, Full, PAGES_MAX};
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
    /// `gh` (rendu par `locate`).
    pub gh: Option<PathBuf>,
}

/// `ReviewGet` (bras 71) : la PR de l'espace, ou `project_id` + `number`. Lectures de geste ; emplacement à
/// clé de transport non approuvée : le cache seul. Références récupérées hors de la réponse.
pub(crate) async fn get(ctx: &Ctx, req: v1::ReviewGet) -> Result<v1::Review, v1::Error> {
    let (project_id, number, place) = which(&ctx.projects, &req)?;
    let (key, remote) = repo_of(&ctx.projects, &project_id)?;
    if !net_allowed(&ctx.projects, locations(&ctx.projects, &project_id)).await {
        return Err(trust_required());
    }
    let bin = ctx.gh.clone().ok_or_else(cli_missing)?;
    let full = pull(ctx, &bin, &key, number).await?;
    let summary = summary(ctx, &key, &full);
    let mut page = github::Page::new(&full, &key.host, summary.clone());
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
        let out = read(ctx, &bin, &key, args, Bucket::Graphql).await?;
        after = page.graphql(&out.body, i == 0);
        if after.is_none() {
            break;
        }
        page.review.truncated |= i + 1 == PAGES_MAX;
    }
    for p in 1..=PAGES_MAX {
        let args = vec!["api".into(), github::comments_path(&key.repo, number, p)];
        let out = read(ctx, &bin, &key, args, Bucket::Core).await?;
        if !page.comments(&out.body) {
            break;
        }
        page.review.truncated |= p == PAGES_MAX;
    }
    let ids = page.review.threads.iter().map(|t| t.id.clone()).collect();
    ctx.forge.threads_fetched(&key, number, ids);
    let summary = page.review.summary.clone().unwrap_or(summary);
    store(ctx, &key, &full, &summary).await;
    refs(ctx, &mut page.review, place, &remote, &full).await;
    Ok(page.review)
}

/// `ReviewAction` (bras 72), hors de `mutates()`.
pub(crate) async fn action(ctx: &Ctx, mut req: v1::ReviewAction) -> Result<(), v1::Error> {
    drop(ctx.writes.enter().await?);
    check(&req)?;
    req.expected_head.make_ascii_lowercase();
    let (key, _) = repo_of(&ctx.projects, &req.project_id)?;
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
    if !net_allowed(&ctx.projects, locations(&ctx.projects, &req.project_id)).await {
        return Err(trust_required());
    }
    let bin = ctx.gh.clone().ok_or_else(cli_missing)?;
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

/// L'action, une fois admise : PR relue, identité vérifiée, écriture, relecture, cache, événement.
async fn act(
    ctx: &Ctx,
    bin: &Path,
    key: &RepoKey,
    req: &v1::ReviewAction,
    launched: &AtomicBool,
) -> Result<(), v1::Error> {
    let full = pull(ctx, bin, key, req.number).await?;
    let spaces = attached(ctx, &req.project_id, key, &full).await?;
    let head = &full.pr.head_sha;
    if !req.expected_head.is_empty() && !req.expected_head.eq_ignore_ascii_case(head) {
        return Err(err("invalid_argument", "head moved"));
    }
    // Jamais une description coupée (la page la borne à `BODY_MAX`) : changée alors qu'elle dépasse, refus.
    if req.kind() == v1::ReviewActionKind::Edit
        && full.body.len() > github::BODY_MAX
        && req.body != github::capped(&full.body)
    {
        return Err(err("invalid_argument", "description too long to edit here"));
    }
    if req.kind() == v1::ReviewActionKind::AutoMerge && full.node_id.is_empty() {
        return Err(err("forge_failed", "pull request without a node id"));
    }
    let w = github::write_of(&key.repo, req, &full).ok_or_else(unsupported)?;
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
        ..gh_call(bin, key, w.args, bucket)
    };
    launched.store(true, Ordering::SeqCst);
    if let Err(e) = ctx.forge.run(call).await {
        // Un avis ou une fusion liés à la tête vue (`commit_id`, `sha`) refusés par l'hébergeur : la tête a
        // pu bouger entre-temps. Relue (lecture), une autre tête donne « head moved » ; rien n'est réessayé.
        // Écriture peut-être faite (`forge_uncertain`) : rien à conclure de la relecture.
        if e.code != "forge_uncertain"
            && !req.expected_head.is_empty()
            && let Ok(now) = pull(ctx, bin, key, req.number).await
            && !req.expected_head.eq_ignore_ascii_case(&now.pr.head_sha)
        {
            return Err(err("invalid_argument", "head moved"));
        }
        return Err(e);
    }
    // Relecture hors cadence : le cache et les résumés suivent l'action.
    if let Ok(after) = pull(ctx, bin, key, req.number).await {
        let s = summary(ctx, key, &after);
        store(ctx, key, &after, &s).await;
    }
    ctx.forge.refresh_project(&req.project_id);
    for (ws, checkout) in spaces {
        review_changed(&ctx.projects, ws, checkout);
    }
    Ok(())
}

/// Vérification du client, avant tout appel (`invalid_argument`).
fn check(a: &v1::ReviewAction) -> Result<(), v1::Error> {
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
    match kind {
        K::Unspecified | K::RerunFailed => Err(unsupported()),
        K::Edit if a.title.trim().is_empty() || a.title.chars().count() > 256 => {
            bad("title: 1 to 256 characters")
        }
        K::Reviewers => {
            let all = a.add_reviewers.iter().chain(&a.remove_reviewers);
            let none = a.add_reviewers.is_empty() && a.remove_reviewers.is_empty();
            let many = a.add_reviewers.len().max(a.remove_reviewers.len()) > REVIEWERS_MAX;
            match none || many || !all.clone().all(|l| github_login_ok(l)) {
                true => bad("reviewers: GitHub logins"),
                false => Ok(()),
            }
        }
        // Avis et commentaire de ligne liés au commit vu (`commit_id`) : jamais posés sur des commits
        // poussés depuis.
        K::Approve | K::RequestChanges | K::LineComment if a.expected_head.is_empty() => {
            bad("expected_head required")
        }
        K::Merge | K::AutoMerge => {
            if !matches!(a.merge_method.as_str(), "merge" | "squash" | "rebase") {
                return bad("merge_method: merge | squash | rebase");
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
            match a.line >= 1 && path_ok(&a.path) {
                true => Ok(()),
                false => bad("path and line"),
            }
        }
        _ => Ok(()),
    }
}

/// Login GitHub (passé en argument de `gh pr edit`).
fn github_login_ok(login: &str) -> bool {
    let b = login.as_bytes();
    (1..=39).contains(&b.len())
        && b[0].is_ascii_alphanumeric()
        && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'-')
}

fn thread_ok(id: &str) -> bool {
    (1..=256).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'=' | b'-'))
}

fn sha_ok(sha: &str) -> bool {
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

fn unsupported() -> v1::Error {
    err("unsupported", "not implemented yet")
}

fn cli_missing() -> v1::Error {
    err("forge_cli_missing", "gh not found")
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

/// Hébergeur du projet (`Project.forge`), revérifié ; GitLab : tâche 6. Rend aussi le distant choisi.
fn repo_of(projects: &Projects, project_id: &str) -> Result<(RepoKey, String), v1::Error> {
    let known = projects.db().projects().map_err(db_err)?;
    if !known.iter().any(|p| p.id == project_id) {
        return Err(err("unknown_project", "no such project"));
    }
    let f = projects
        .forge_of(project_id)
        .ok_or_else(|| err("invalid_argument", "project without a known forge"))?;
    if f.provider != "github" {
        return Err(unsupported());
    }
    if !host_ok(&f.host) || !repo_ok(Cli::Gh, &f.repo) {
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
fn locations(projects: &Projects, project_id: &str) -> Vec<(PathBuf, String)> {
    let checkouts = projects.db().checkouts().unwrap_or_default();
    checkouts
        .into_iter()
        .filter(|c| c.project_id == project_id)
        .map(|c| (PathBuf::from(&c.path), c.id))
        .collect()
}

fn gh_call(bin: &Path, key: &RepoKey, args: Vec<String>, bucket: Bucket) -> ForgeCall {
    ForgeCall {
        cli: Cli::Gh,
        bin: bin.to_path_buf(),
        host: key.host.clone(),
        repo: Some(key.repo.clone()),
        args: args.into_iter().map(Into::into).collect(),
        stdin: None,
        gesture: true,
        bucket,
        intent: Intent::Read,
        include: true,
    }
}

async fn read(
    ctx: &Ctx,
    bin: &Path,
    key: &RepoKey,
    args: Vec<String>,
    bucket: Bucket,
) -> Result<CliOutput, v1::Error> {
    ctx.forge.run(gh_call(bin, key, args, bucket)).await
}

/// `pulls/N`, lu pour la page ou une action.
async fn pull(ctx: &Ctx, bin: &Path, key: &RepoKey, n: u32) -> Result<Full, v1::Error> {
    let args = vec!["api".into(), github::pull_path(&key.repo, n)];
    let out = read(ctx, bin, key, args, Bucket::Core).await?;
    github::parse_full(&out.body, &key.host)
        .filter(|f| f.pr.number == n)
        .ok_or_else(|| err("forge_failed", "unreadable pull request"))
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
fn trust_required() -> v1::Error {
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

/// Références de la PR `n` de `remote` : (tête, base ou `None` si la branche de base est refusée), et les
/// refspecs de leur récupération. `None` : distant refusé.
fn ref_names(remote: &str, n: u32, base: &str) -> Option<(String, Option<String>, Vec<String>)> {
    if remote.contains('/') || !ref_ok(remote) {
        return None;
    }
    let at = format!("refs/nyris/pull/{remote}/{n}");
    let head = format!("{at}/head");
    let mut specs = vec![format!("+refs/pull/{n}/head:{head}")];
    let base_ref = (ref_ok(base)).then(|| format!("{at}/base"));
    if let Some(b) = &base_ref {
        specs.push(format!("+refs/heads/{base}:{b}"));
    }
    ref_ok(&head).then_some((head, base_ref, specs))
}

/// `head_ref` / `base_ref` s'ils sont là (tête à jour) ; sinon récupération dans une tâche détachée,
/// `GitChanged{review}` à sa fin. Sans distant sûr, sans réseau permis : rien.
async fn refs(ctx: &Ctx, review: &mut v1::Review, place: Place, remote: &str, full: &Full) {
    let Some((head, base, specs)) = ref_names(remote, full.pr.number, &full.base) else {
        return;
    };
    let (root, checkout, ws) = place;
    let prefix = format!("refs/nyris/pull/{remote}/{}/", full.pr.number);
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
    if fresh {
        review.head_ref = head;
        if let Some(b) = base.filter(|b| at(b).is_some()) {
            review.base_ref = b;
        }
        return;
    }
    let projects = ctx.projects.clone();
    let mut operands = vec![remote.to_owned()];
    operands.extend(specs);
    let want = full.pr.head_sha.clone();
    tokio::spawn(async move {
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
                if !want.is_empty() && got.trim().eq_ignore_ascii_case(&want) {
                    review_changed(&projects, ws, checkout);
                }
            }
            Ok(false) => {}
            Err(e) => tracing::debug!(code = %e.code, "références de PR non récupérées"),
        }
    });
}

/// `fetch` des refspecs : relevé sous `status_lock`, lâché avant le réseau ; crochets coupés, jamais dans
/// les sous-modules ; neutralisé si non approuvé ; `no_net` : rien (faux). Un geste : jamais tué.
async fn fetch(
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
        let gh = e
            .fake
            .tmp
            .path()
            .join("bin")
            .join(format!("gh{}", std::env::consts::EXE_SUFFIX));
        Ctx {
            forge: &e.fake.forge,
            projects: e.projects.clone(),
            writes,
            gh: Some(gh),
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
        let edit = |body: &str| v1::ReviewAction {
            title: "Nouveau titre".into(),
            body: body.into(),
            ..act_req(K::Edit)
        };
        action(&ctx, edit(&page_copy)).await.unwrap();
        let patches = || -> Vec<Value> {
            e.calls()
                .into_iter()
                .filter(|c| args(c).iter().any(|a| a == "--method=PATCH"))
                .collect()
        };
        let sent: Value = serde_json::from_str(patches()[0]["stdin"].as_str().unwrap()).unwrap();
        assert_eq!(sent, json!({ "title": "Nouveau titre" }), "titre seul");
        let refused = action(&ctx, edit("court")).await.unwrap_err();
        assert_eq!(
            (refused.code.as_str(), refused.message.as_str()),
            ("invalid_argument", "description too long to edit here")
        );
        assert_eq!(patches().len(), 1, "rien d'écrit");
    }

    pub(crate) fn act_req(kind: K) -> v1::ReviewAction {
        v1::ReviewAction {
            project_id: "p0".into(),
            number: 7,
            kind: kind.into(),
            ..Default::default()
        }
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
                r.body = body(4)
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
            ("invalid_argument", "head moved")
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
            ("invalid_argument", "head moved")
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
            ("invalid_argument", "head moved")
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
        for (key, value) in [
            ("http.proxy", "http://127.0.0.1:9"),
            ("core.fsmonitor", "./x"),
        ] {
            let mut e = ready(json!({})).await;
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

    #[test]
    fn ref_names_safe() {
        let (head, base, specs) = ref_names("origin", 7, "main").unwrap();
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
            assert_eq!(ref_names(remote, 7, "main"), None, "{remote:?}");
        }
        for base in [
            "a:b", "-x", "a..b", "x@{1}", "*", "a//b", "a/", "a b", "x.lock", "~1",
        ] {
            let (_, b, specs) = ref_names("origin", 7, base).unwrap();
            assert_eq!((b, specs.len()), (None, 1), "{base:?}");
        }
        assert!(ref_names("origin", 7, "feature/x-1.2").unwrap().1.is_some());
    }
}
