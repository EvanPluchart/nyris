//! Créer la PR (GitHub) ou la MR (GitLab) de l'espace : `ReviewCreate` (J5d T10).
//!
//! Ordre des modèles de description : Orca `pull-request-template.ts:5-20` (MIT).
//!
//! La requête (tenue par la barrière d'écriture) ne fait que des lectures locales : geste approuvé,
//! branche, amont, distant d'envoi, identité de la tête chez l'hébergeur. `dry_run` rend le brouillon ;
//! sinon une opération `git-forge-create` (famille git de J5a : ni carte en attente, ni conflit avec un
//! autre `git-*`) fait, hors de la barrière : PR ouverte déjà là ? (lecture) → envoi de la branche dans
//! le même `OpHandle` (`remote::push_pinned`, jamais `operations::start`) → création (écriture, corps sur
//! stdin, jamais réessayée). Échec après l'envoi : `forge_pushed_not_created`, jamais un succès.
//!
//! La création est liée à ce que la confirmation a montré (`expected_*` : tête, sha, dépôt, base) : relu
//! avant l'opération, puis branche et sha revérifiés sous le verrou d'écriture juste avant l'envoi, qui
//! pousse ce sha (`<sha>:refs/heads/<branche>`), jamais la branche telle qu'elle serait devenue.

use std::future::Future;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::pin::pin;

use nyris_protocol::v1;
use serde_json::{Value, json};

use super::budget::Bucket;
use super::cadence::{encode, link_number, net_allowed, repo_at};
use super::exec::{Cli, ForgeCall, Intent};
use super::poll::RepoKey;
use super::review::{
    self, Ctx, bin_of, cli_of, forge_call, locations, ref_ok, repo_of, trust_required,
};
use super::{github, gitlab};
use crate::projects::discovery::db_err;
use crate::projects::err;
use crate::projects::operations::{self, OpCtx, OpHandle};
use crate::scm::config::Neutral;
use crate::scm::remote;
use crate::scm::{self, Gesture};

/// Modèles, dans l'ordre (Orca `pull-request-template.ts:5-20`).
const TEMPLATES: [&str; 7] = [
    ".gitlab/merge_request_templates/Default.md",
    ".gitlab/merge_request_templates/default.md",
    ".gitlab/merge_request_template.md",
    ".github/pull_request_template.md",
    ".github/PULL_REQUEST_TEMPLATE.md",
    "PULL_REQUEST_TEMPLATE.md",
    "docs/PULL_REQUEST_TEMPLATE.md",
];
/// Plus gros modèle lu.
const TEMPLATE_MAX: u64 = 64 * 1024;
/// Titre (limite de GitHub) et corps envoyés au plus, en caractères.
const TITLE_MAX: usize = 256;
const BODY_MAX: usize = 65_536;
/// Commits listés au plus dans le corps proposé.
const COMMITS_LISTED: usize = 50;

/// Premier modèle de `root` : (chemin relatif, contenu). Un lien symbolique (le fichier ou un dossier du
/// chemin) est ignoré : il lirait hors du dépôt. Plus de 64 Kio : ignoré.
pub(crate) fn find_template(root: &Path) -> Option<(PathBuf, String)> {
    TEMPLATES.iter().find_map(|rel| {
        let mut at = root.to_path_buf();
        for part in Path::new(rel) {
            at.push(part);
            if std::fs::symlink_metadata(&at)
                .ok()?
                .file_type()
                .is_symlink()
            {
                return None;
            }
        }
        let meta = std::fs::symlink_metadata(&at).ok()?;
        if !meta.is_file() || meta.len() > TEMPLATE_MAX {
            return None;
        }
        // Borné même si le fichier grandit après le contrôle de taille.
        let mut text = String::new();
        std::io::Read::take(std::fs::File::open(&at).ok()?, TEMPLATE_MAX)
            .read_to_string(&mut text)
            .ok()?;
        Some((PathBuf::from(rel), text))
    })
}

/// Base proposée : la branche du parent (PR empilée), sinon la base de l'espace, sinon `default`.
pub(crate) fn default_base(
    parent_branch: Option<&str>,
    ws_base: Option<&str>,
    default: &str,
) -> String {
    [parent_branch, ws_base]
        .into_iter()
        .flatten()
        .find(|b| !b.is_empty())
        .unwrap_or(default)
        .to_owned()
}

/// Ce que la requête a établi, sans réseau.
struct Plan {
    ws_id: String,
    checkout_id: String,
    project_id: String,
    key: RepoKey,
    /// Distant de l'hébergeur (`Project.forge`), pour lire la base.
    forge_remote: String,
    /// Distant d'envoi et branche extraite.
    remote: String,
    branch: String,
    /// Tête pour l'hébergeur : `branche`, ou `propriétaire:branche` (fork GitHub).
    head: String,
    /// Dépôt (`propriétaire/nom`, chemin GitLab) de la seule URL d'envoi : `key.repo`, ou le fork.
    head_repo: String,
    /// Cette URL, relue sous le verrou avant l'envoi.
    push_url: String,
    /// Commit de tête (HEAD), sha complet en minuscules.
    sha: String,
    /// Envoi à faire d'abord : publier (sans amont) ou pousser (commits d'avance).
    push: Option<v1::GitRemoteKind>,
}

/// `ReviewCreate` (bras 73). Tenu par la barrière d'écriture : lectures locales seulement.
pub(crate) async fn create(
    ctx: &OpCtx,
    rc: &Ctx,
    req: v1::ReviewCreate,
) -> Result<v1::response::Result, v1::Error> {
    let invalid = |m: &str| err("invalid_argument", m.to_owned());
    if !req.dry_run {
        let title = req.title.trim();
        if title.is_empty()
            || title.chars().count() > TITLE_MAX
            || title.chars().any(char::is_control)
        {
            return Err(invalid("title: 1 to 256 characters, no control character"));
        }
        if req.body.chars().count() > BODY_MAX {
            return Err(invalid("body larger than 65536 characters"));
        }
    }
    if !req.base.is_empty() && !ref_ok(&req.base) {
        return Err(invalid("base: branch name"));
    }
    // Ce que la confirmation a montré : exigé, jamais pris de l'état courant.
    if !req.dry_run
        && [
            &req.base,
            &req.expected_head,
            &req.expected_head_sha,
            &req.expected_repo,
            &req.expected_base,
            &req.expected_head_repo,
        ]
        .iter()
        .any(|v| v.is_empty())
    {
        return Err(invalid(
            "base, expected_head, expected_head_sha, expected_repo, expected_base and \
             expected_head_repo required",
        ));
    }
    if !req.dry_run && req.expected_base != req.base {
        return Err(invalid("expected_base differs from base"));
    }
    let first = scm::gesture_guard(ctx, &req.workspace_id).await?;
    let (plan, n) = plan(ctx, rc, &req.workspace_id, &first).await?;
    if req.dry_run {
        return draft(ctx, &plan, &first, &n, &req.base)
            .await
            .map(v1::response::Result::ReviewDraft);
    }
    // Branche, commit ou dépôt changés depuis l'aperçu : la PR ne serait pas celle confirmée.
    if plan.head != req.expected_head
        || !plan.sha.eq_ignore_ascii_case(&req.expected_head_sha)
        || !repo_name(&plan.key).eq_ignore_ascii_case(&req.expected_repo)
        || !head_repo_name(&plan).eq_ignore_ascii_case(&req.expected_head_repo)
    {
        return Err(err(
            "forge_moved",
            "branch, commit or repository changed since the preview",
        ));
    }
    // Refus que l'hébergeur ferait après l'envoi (la branche serait poussée pour rien).
    if req.base == plan.branch && plan.head_repo == plan.key.repo {
        return Err(invalid("base is the head branch"));
    }
    if cli_of(&plan.key) == Cli::Glab && mr_title(req.title.trim(), req.draft).chars().count() > 255
    {
        return Err(invalid(
            "title: 255 characters at most on GitLab, « Draft: » included",
        ));
    }
    if !net_allowed(&ctx.projects, locations(&ctx.projects, &plan.project_id)).await {
        return Err(trust_required());
    }
    let bin = bin_of(rc, &plan.key)?;
    let noun = match cli_of(&plan.key) {
        Cli::Gh => "Créer la PR",
        Cli::Glab => "Créer la MR",
    };
    let op = operations::start(
        &ctx.projects,
        v1::Operation {
            kind: "git-forge-create".into(),
            project_id: plan.project_id.clone(),
            workspace_id: plan.ws_id.clone(),
            label: noun.into(),
            ..Default::default()
        },
    )?;
    let started = v1::OperationStarted {
        op_id: op.op_id.clone(),
    };
    let (ctx, rc) = (ctx.clone(), rc.clone());
    tokio::spawn(async move {
        let (project_id, ws_id) = (plan.project_id.clone(), plan.ws_id.clone());
        let outcome = run(&ctx, &rc, &op, &bin, plan, &req, first).await;
        if let Err(e) = &outcome {
            tracing::warn!(op = %op.op_id, code = %e.code, "git-forge-create : {}", e.message);
        }
        op.done(outcome.map(|()| v1::OperationResult {
            project_id,
            workspace_id: ws_id,
            journaled: Some(false),
            ..Default::default()
        }));
    });
    Ok(v1::response::Result::OperationStarted(started))
}

/// Branche, distant d'envoi, tête chez l'hébergeur et envoi à faire, relus de l'emplacement (git
/// neutralisé du geste). Une tête qui ne serait pas dans le dépôt de l'hébergeur ni (GitHub) dans un fork
/// du même hôte : `forge_head_elsewhere`, rien créé ailleurs.
async fn plan(
    ctx: &OpCtx,
    rc: &Ctx,
    ws_id: &str,
    g: &Gesture,
) -> Result<(Plan, Neutral), v1::Error> {
    let (_, project_id) = scm::undo::checkout_of(ctx, &g.checkout_id)?;
    let (key, forge_remote) = repo_of(&ctx.projects, &project_id)?;
    if forge_remote.starts_with('-') || forge_remote.chars().any(char::is_control) {
        return Err(err("invalid_argument", "invalid forge remote"));
    }
    let n = g.writes();
    let t = remote::target(&g.path, &n, "").await?;
    let branch = remote::branch_of(&t)?.to_owned();
    // Suivie sous un autre nom : la PR viserait une autre branche que celle de l'espace.
    remote::same_name(&t, &branch)?;
    let sha = remote::read(&g.path, &["rev-parse", "--verify", "HEAD^{commit}"], &n)
        .await?
        .to_ascii_lowercase();
    if !review::sha_ok(&sha) {
        return Err(err("invalid_argument", "HEAD without a commit"));
    }
    // Rien à envoyer seulement si la branche suivie est exactement HEAD : en retard, en avance ou
    // divergente, l'envoi du sha confirmé tranche (refusé s'il n'est pas en avance rapide).
    let tracking = format!("refs/remotes/{}/{branch}", t.remote);
    let push = match &t.upstream {
        None => Some(v1::GitRemoteKind::Publish),
        Some(_) => {
            let at = remote::read(&g.path, &["rev-parse", "--verify", "-q", &tracking], &n).await;
            match at.is_ok_and(|at| at.eq_ignore_ascii_case(&sha)) {
                true => None,
                false => Some(v1::GitRemoteKind::Push),
            }
        }
    };
    // Là où git enverrait vraiment (`pushurl`, `insteadOf`…) : une seule URL, du même hôte.
    let elsewhere = |why: String| err("forge_head_elsewhere", why);
    let push_url = match remote::push_urls(&g.path, &n, &t.remote).await?.as_slice() {
        [one] => one.clone(),
        _ => return Err(elsewhere(format!("{} has several push urls", t.remote))),
    };
    let head_repo = match repo_at(&push_url, rc.forge) {
        // Le dépôt du projet à la casse près : le même (jamais lu comme un fork par `run` et `create`).
        Some((host, repo)) if host.eq_ignore_ascii_case(&key.host) => {
            match repo.eq_ignore_ascii_case(&key.repo) {
                true => key.repo.clone(),
                false => repo,
            }
        }
        _ => {
            return Err(elsewhere(format!(
                "{} does not push to {}",
                t.remote, key.host
            )));
        }
    };
    let head = if head_repo.eq_ignore_ascii_case(&key.repo) {
        branch.clone()
    } else {
        let target_owner = key.repo.split_once('/').map_or("", |(o, _)| o);
        match (cli_of(&key), head_repo.split_once('/')) {
            // Même propriétaire, autre nom : `propriétaire:branche` désignerait le dépôt cible.
            (Cli::Gh, Some((owner, name)))
                if owner_ok(owner)
                    && !owner.eq_ignore_ascii_case(target_owner)
                    && !name.is_empty() =>
            {
                format!("{owner}:{branch}")
            }
            _ => {
                return Err(elsewhere(format!(
                    "{} pushes to {head_repo}, not {} or a fork of it",
                    t.remote, key.repo
                )));
            }
        }
    };
    let plan = Plan {
        ws_id: ws_id.to_owned(),
        checkout_id: g.checkout_id.clone(),
        project_id,
        key,
        forge_remote,
        remote: t.remote,
        branch,
        head,
        head_repo,
        push_url,
        sha,
        push,
    };
    Ok((plan, n))
}

/// Propriétaire GitHub : `[A-Za-z0-9-]`, 39 au plus, sans `-` en tête.
fn owner_ok(owner: &str) -> bool {
    (1..=39).contains(&owner.len())
        && !owner.starts_with('-')
        && owner
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Brouillon : base proposée (ou `wanted`), titre, corps (modèle, sinon commits), `Closes` du ticket lié.
async fn draft(
    ctx: &OpCtx,
    plan: &Plan,
    g: &Gesture,
    n: &Neutral,
    wanted: &str,
) -> Result<v1::ReviewDraft, v1::Error> {
    let base = match wanted {
        "" => proposed_base(ctx, plan, g, n).await,
        w => w.to_owned(),
    };
    let ws = &g.path;
    let range = format!("{}..HEAD", base_rev(ws, n, &plan.forge_remote, &base).await);
    let count = remote::read(ws, &["rev-list", "--count", &range], n)
        .await
        .ok()
        .and_then(|c| c.parse::<usize>().ok())
        .unwrap_or(0);
    let title = match count {
        1 => remote::read(ws, &["log", "-1", "--format=%s", "HEAD"], n)
            .await
            .unwrap_or_default(),
        _ => plan.branch.clone(),
    };
    let (template, body) = match find_template(ws) {
        Some((path, text)) => (path.display().to_string(), text),
        None => {
            let max = format!("--max-count={COMMITS_LISTED}");
            let mut list = remote::read(ws, &["log", "--format=- %s", &max, &range], n)
                .await
                .unwrap_or_default();
            if count > COMMITS_LISTED {
                list.push_str(&format!("\n… et {} autres", count - COMMITS_LISTED));
            }
            (String::new(), list)
        }
    };
    let issue = ctx
        .projects
        .db()
        .workspace_links(&plan.ws_id)
        .map_err(db_err)?
        .1;
    let closes = link_number(issue.as_ref(), &plan.key.provider)
        .map(|n| format!("Closes #{n}"))
        .unwrap_or_default();
    Ok(v1::ReviewDraft {
        title: title.chars().take(TITLE_MAX).collect(),
        body: body.chars().take(BODY_MAX).collect(),
        base,
        template,
        needs_push: plan.push.is_some(),
        closes,
        head: plan.head.clone(),
        head_sha: plan.sha.clone(),
        repo: repo_name(&plan.key),
        head_repo: head_repo_name(plan),
    })
}

/// Dépôt cible montré et renvoyé par la confirmation : `<hôte>/<chemin>`.
fn repo_name(key: &RepoKey) -> String {
    format!("{}/{}", key.host, key.repo)
}

/// Dépôt de tête montré et renvoyé : `<hôte>/<chemin>`.
fn head_repo_name(plan: &Plan) -> String {
    format!("{}/{}", plan.key.host, plan.head_repo)
}

/// Titre d'une MR : « Draft: » devant un brouillon, jamais deux fois.
fn mr_title(title: &str, draft: bool) -> String {
    let bare = gitlab::undraft(title);
    match draft {
        true => format!("Draft: {bare}"),
        false => title.to_owned(),
    }
}

/// Branche de la base telle que l'hébergeur la voit : `refs/remotes/<distant>/<base>` si connue, sinon
/// la branche locale.
async fn base_rev(ws: &Path, n: &Neutral, forge_remote: &str, base: &str) -> String {
    let tracking = format!("refs/remotes/{forge_remote}/{base}");
    let known = remote::read(ws, &["rev-parse", "--verify", "-q", &tracking], n).await;
    match known {
        Ok(sha) if !sha.is_empty() => tracking,
        _ => format!("refs/heads/{base}"),
    }
}

/// Base proposée : branche de l'espace parent, sinon base de l'espace, sinon base détectée du dépôt ;
/// préfixe de distant retiré (`origin/main` → `main`).
async fn proposed_base(ctx: &OpCtx, plan: &Plan, g: &Gesture, n: &Neutral) -> String {
    let workspaces = ctx.projects.db().workspaces().unwrap_or_default();
    let me = workspaces.iter().find(|w| w.id == plan.ws_id);
    let parent = me.and_then(|w| w.parent_id.as_ref()).and_then(|p| {
        workspaces
            .iter()
            .find(|w| &w.id == p && w.gone_at.is_none())
    });
    let parent_branch = match parent {
        Some(p) => remote::read(
            Path::new(&p.path),
            &["symbolic-ref", "--short", "-q", "HEAD"],
            n,
        )
        .await
        .ok(),
        None => None,
    };
    let strip = |b: &str| {
        b.strip_prefix("refs/heads/")
            .or_else(|| b.strip_prefix(&format!("{}/", plan.forge_remote)))
            .or_else(|| b.strip_prefix(&format!("{}/", plan.remote)))
            .unwrap_or(b)
            .to_owned()
    };
    let ws_base = me.and_then(|w| w.base_ref.as_deref()).map(strip);
    let detected = strip(&crate::projects::bases::detect(&g.path).await);
    let default = if detected.is_empty() {
        "main"
    } else {
        &detected
    };
    let base = default_base(parent_branch.as_deref(), ws_base.as_deref(), default);
    match ref_ok(&base) && base != plan.branch {
        true => base,
        false => default.to_owned(),
    }
}

/// `work` mené à sa fin ; annulé : l'opération s'abandonne (`OpHandle::abandon`), puis le vrai résultat
/// est attendu quand même (un `gh` n'est jamais signalé, une écriture lancée a pu aboutir).
pub(super) async fn guarded<T>(op: &OpHandle, work: impl Future<Output = T>) -> T {
    let mut work = pin!(work);
    tokio::select! {
        biased;
        out = &mut work => out,
        () = op.cancelled() => {
            op.abandon();
            work.await
        }
    }
}

/// L'opération : PR déjà ouverte → refus ; envoi ; création ; lien de l'espace.
async fn run(
    ctx: &OpCtx,
    rc: &Ctx,
    op: &OpHandle,
    bin: &Path,
    plan: Plan,
    req: &v1::ReviewCreate,
    first: Gesture,
) -> Result<(), v1::Error> {
    op.progress("Recherche d'une PR ouverte", None, "");
    if let Some(n) = guarded(op, existing(rc, bin, &plan)).await? {
        rc.forge.refresh_project(&plan.project_id);
        return Err(err(
            "forge_review_exists",
            format!("#{n} is already open for this branch"),
        ));
    }
    op.check()?;
    if plan.head_repo != plan.key.repo {
        guarded(op, fork_of_target(rc, bin, &plan)).await?;
        op.check()?;
    }
    let pushed = match plan.push {
        Some(kind) => {
            let pin = remote::Pinned {
                workspace_id: &plan.ws_id,
                remote: &plan.remote,
                branch: &plan.branch,
                sha: &plan.sha,
                push_url: &plan.push_url,
                set_upstream: kind == v1::GitRemoteKind::Publish,
            };
            remote::push_pinned(ctx, op, &pin, first).await?;
            true
        }
        None => {
            // Rien poussé : la branche de l'hébergeur doit être le commit confirmé (suivi périmé,
            // branche forcée ailleurs).
            let at = guarded(op, remote_head(rc, bin, &plan)).await?;
            if !at.eq_ignore_ascii_case(&plan.sha) {
                return Err(err(
                    "forge_moved",
                    "the remote branch is not the confirmed commit",
                ));
            }
            false
        }
    };
    let not_created = |why: &str| {
        err(
            "forge_pushed_not_created",
            format!("branch pushed, review not created: {why}"),
        )
    };
    if pushed && op.check().is_err() {
        return Err(not_created("cancelled"));
    }
    op.progress(
        match cli_of(&plan.key) {
            Cli::Gh => "Création de la PR",
            Cli::Glab => "Création de la MR",
        },
        None,
        "",
    );
    let number = match guarded(op, post(rc, bin, &plan, req)).await {
        Ok(n) => n,
        Err(e) if pushed && e.code != "forge_uncertain" => return Err(not_created(&e.code)),
        Err(e) => return Err(e),
    };
    // Lien de l'espace : la PR créée est la sienne, même avant que la cadence la relise.
    if let Ok(_entered) = ctx.writes.enter().await {
        let db = ctx.projects.db();
        let issue = db
            .workspace_links(&plan.ws_id)
            .map(|l| l.1)
            .unwrap_or_default();
        let review = format!("{}:{number}", plan.key.provider);
        if let Err(e) = db.set_links(&plan.ws_id, Some(&review), issue.as_deref()) {
            tracing::warn!(code = %db_err(e).code, "lien de la PR créée : écriture en échec");
        }
    }
    ctx.projects.changed();
    rc.forge.refresh_project(&plan.project_id);
    ctx.projects
        .publish(v1::event::Kind::GitChanged(v1::GitChanged {
            workspace_id: plan.ws_id.clone(),
            checkout_id: plan.checkout_id.clone(),
            kinds: vec!["review".into()],
        }));
    Ok(())
}

/// PR (MR) ouverte de cette tête, dans le dépôt de l'hébergeur : son numéro.
async fn existing(rc: &Ctx, bin: &Path, plan: &Plan) -> Result<Option<u32>, v1::Error> {
    let key = &plan.key;
    let path = match cli_of(key) {
        Cli::Gh => {
            let head = match plan.head.contains(':') {
                true => plan.head.clone(),
                false => format!(
                    "{}:{}",
                    key.repo.split_once('/').map_or("", |(o, _)| o),
                    plan.branch
                ),
            };
            format!(
                "repos/{}/pulls?state=open&head={}&per_page=5",
                key.repo,
                encode(&head)
            )
        }
        Cli::Glab => format!(
            "projects/{}/merge_requests?state=opened&source_branch={}&per_page=5",
            encode(&key.repo),
            encode(&plan.branch)
        ),
    };
    let out = review::read(rc, bin, key, vec!["api".into(), path], Bucket::Core).await?;
    let prs = match cli_of(key) {
        Cli::Gh => github::parse_list(&out.body, &key.host),
        Cli::Glab => gitlab::parse_list(&out.body, &key.host, &key.repo),
    }
    .ok_or_else(|| err("forge_failed", "unreadable review list"))?;
    let head_repo = &plan.head_repo;
    Ok(prs
        .iter()
        .find(|p| {
            matches!(p.state.as_str(), "open" | "draft")
                && p.head_branch == plan.branch
                && !p.fork(head_repo)
        })
        .map(|p| p.number))
}

/// La création, une fois (`Intent::Write`, jamais réessayée) ; corps JSON sur stdin. Rend le numéro, la
/// réponse vérifiée : GitHub, même dépôt de base ; GitLab, projets source et cible = celui de l'hébergeur.
async fn post(rc: &Ctx, bin: &Path, plan: &Plan, req: &v1::ReviewCreate) -> Result<u32, v1::Error> {
    let key = &plan.key;
    let title = req.title.trim();
    let w = match cli_of(key) {
        Cli::Gh => github::api(
            format!("repos/{}/pulls", key.repo),
            "POST",
            &json!({ "title": title, "head": plan.head, "base": req.base, "body": req.body,
                     "draft": req.draft }),
        ),
        Cli::Glab => {
            let title = mr_title(title, req.draft);
            github::api(
                format!("projects/{}/merge_requests", encode(&key.repo)),
                "POST",
                &json!({ "source_branch": plan.branch, "target_branch": req.base, "title": title,
                         "description": req.body }),
            )
        }
    };
    let call = ForgeCall {
        stdin: w.stdin,
        intent: Intent::Write,
        include: w.api,
        ..forge_call(bin, key, w.args, Bucket::Core)
    };
    let out = rc.forge.run(call).await?;
    let unexpected = |url: &str| {
        err(
            "forge_uncertain",
            format!("created, but the answer was not the expected review {url}"),
        )
    };
    let v: Value = serde_json::from_slice(&out.body).map_err(|_| unexpected(""))?;
    let same = |a: &Value, b: &str| a.as_str().is_some_and(|a| a.eq_ignore_ascii_case(b));
    match cli_of(key) {
        Cli::Gh => {
            let pr = github::parse_pull(&out.body, &key.host).ok_or_else(|| unexpected(""))?;
            // Base, dépôt de tête et commit de tête : ceux confirmés, sinon jamais un succès.
            let ok = same(&v["base"]["repo"]["full_name"], &key.repo)
                && same(&v["head"]["repo"]["full_name"], &plan.head_repo)
                && same(&v["head"]["sha"], &plan.sha);
            match ok {
                true => Ok(pr.number),
                false => Err(unexpected(&pr.url)),
            }
        }
        Cli::Glab => {
            let (pr, _) =
                gitlab::parse_mr(&out.body, &key.host, &key.repo).ok_or_else(|| unexpected(""))?;
            let (source, target) = (&v["source_project_id"], &v["target_project_id"]);
            let ok = source.is_u64()
                && source == target
                && v["source_branch"] == plan.branch.as_str()
                && same(&v["sha"], &plan.sha);
            match ok {
                true => Ok(pr.number),
                false => Err(unexpected(&pr.url)),
            }
        }
    }
}

/// Le dépôt de tête est un fork du dépôt cible (GitHub `repos/<tête>` : `fork`, `parent` ou `source`) ;
/// sinon `forge_head_elsewhere`, rien poussé.
async fn fork_of_target(rc: &Ctx, bin: &Path, plan: &Plan) -> Result<(), v1::Error> {
    let key = &plan.key;
    let path = format!("repos/{}", plan.head_repo);
    let out = review::read(rc, bin, key, vec!["api".into(), path], Bucket::Core).await?;
    let v: Value = serde_json::from_slice(&out.body).unwrap_or_default();
    let of = |k: &str| {
        v[k]["full_name"]
            .as_str()
            .is_some_and(|r| r.eq_ignore_ascii_case(&key.repo))
    };
    match v["fork"] == true && (of("parent") || of("source")) {
        true => Ok(()),
        false => Err(err(
            "forge_head_elsewhere",
            format!("{} is not a fork of {}", plan.head_repo, key.repo),
        )),
    }
}

/// Commit de la branche de tête chez l'hébergeur (GitHub `branches/<b>`, GitLab
/// `repository/branches/<b>`) ; illisible : vide.
async fn remote_head(rc: &Ctx, bin: &Path, plan: &Plan) -> Result<String, v1::Error> {
    let key = &plan.key;
    let (path, sha) = match cli_of(key) {
        Cli::Gh => (
            format!("repos/{}/branches/{}", plan.head_repo, encode(&plan.branch)),
            "/commit/sha",
        ),
        Cli::Glab => (
            format!(
                "projects/{}/repository/branches/{}",
                encode(&key.repo),
                encode(&plan.branch)
            ),
            "/commit/id",
        ),
    };
    let out = review::read(rc, bin, key, vec!["api".into(), path], Bucket::Core).await?;
    let v: Value = serde_json::from_slice(&out.body).unwrap_or_default();
    Ok(v.pointer(sha)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ordre d'Orca : GitLab d'abord ; un lien symbolique (fichier ou dossier) ignoré ; plus de 64 Kio
    /// ignoré.
    #[test]
    fn template_order_and_symlink_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let put = |rel: &str, text: &str| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        assert_eq!(find_template(root), None);
        put("docs/PULL_REQUEST_TEMPLATE.md", "docs");
        put(".github/pull_request_template.md", "github");
        assert_eq!(
            find_template(root),
            Some((
                PathBuf::from(".github/pull_request_template.md"),
                "github".into()
            ))
        );
        put(
            ".gitlab/merge_request_template.md",
            &"x".repeat(64 * 1024 + 1),
        );
        assert_eq!(find_template(root).unwrap().1, "github", "trop gros");
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().unwrap();
            std::fs::write(outside.path().join("secret.md"), "dehors").unwrap();
            std::fs::create_dir_all(root.join(".gitlab/merge_request_templates")).unwrap();
            std::os::unix::fs::symlink(
                outside.path().join("secret.md"),
                root.join(".gitlab/merge_request_templates/Default.md"),
            )
            .unwrap();
            assert_eq!(find_template(root).unwrap().1, "github", "lien ignoré");
            std::fs::remove_file(root.join(".github/pull_request_template.md")).unwrap();
            std::fs::remove_dir(root.join(".github")).unwrap();
            std::os::unix::fs::symlink(outside.path(), root.join(".github")).unwrap();
            std::fs::write(outside.path().join("pull_request_template.md"), "dehors").unwrap();
            assert_eq!(
                find_template(root).unwrap().1,
                "docs",
                "dossier lien ignoré"
            );
            std::fs::remove_file(root.join(".gitlab/merge_request_templates/Default.md")).unwrap();
        }
        put(".gitlab/merge_request_templates/default.md", "gitlab");
        assert_eq!(find_template(root).unwrap().1, "gitlab");
    }

    /// PR empilée : sur la branche du parent ; sinon la base de l'espace ; sinon le défaut.
    #[test]
    fn stacked_base() {
        assert_eq!(default_base(Some("feat-a"), Some("dev"), "main"), "feat-a");
        assert_eq!(default_base(None, Some("dev"), "main"), "dev");
        assert_eq!(default_base(Some(""), None, "main"), "main");
        assert_eq!(default_base(None, None, "main"), "main");
    }

    /// « Draft: » une seule fois devant un brouillon ; le titre tel quel sinon.
    #[test]
    fn mr_title_drafts_once() {
        assert_eq!(mr_title("Ma PR", true), "Draft: Ma PR");
        assert_eq!(mr_title("Draft: Ma PR", true), "Draft: Ma PR");
        assert_eq!(mr_title("Ma PR", false), "Ma PR");
    }

    #[test]
    fn fork_owner_checked() {
        assert!(owner_ok("octo-cat"));
        for bad in ["", "-x", "a b", "a:b", &"o".repeat(40)] {
            assert!(!owner_ok(bad), "{bad}");
        }
    }
}
