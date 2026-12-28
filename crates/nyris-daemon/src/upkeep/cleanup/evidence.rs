//! Preuves d'un espace pour le nettoyage : bloquants locaux (mode, épingle, espace montré, terminaux),
//! puis, quand une règle peut le viser, les preuves git (statut, base, avance, preuve de squash,
//! commits non poussés, fichiers ignorés à risque). Tout doute garde l'espace : une erreur, une échéance,
//! un plafond ou un état inconnu donnent un bloquant, jamais « propre ».
//!
//! Frontière (spec) : chaque git passe par `GitCmd` en `Queue::Background` (le statut, par `read_status`,
//! en `Queue::Status`, sa file d'arrière-plan), avec la neutralisation de `read_location`,
//! `GIT_NO_LAZY_FETCH`, aucun transport, `GIT_NO_REPLACE_OBJECTS`. Le `write_lock` de l'espace
//! (`status_lock`) n'est tenu que pendant les git, jamais pendant les comparaisons de fichiers, et son
//! attente cède à l'arrêt du démon. Révisions données à git : SHA vérifiés ou `refs/…` après
//! `--end-of-options` ; la branche vient du dépôt, elle passe par `ref_ok`.
//!
//! Repris d'Orca (commit aa011193), Copyright (c) 2026 Lovecast Inc., licence MIT (voir
//! `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`) : `src/main/ipc/workspace-cleanup/
//! workspace-cleanup-git-evidence.ts`, `workspace-cleanup-merge-evidence.ts`,
//! `workspace-cleanup-candidate.ts` et `src/renderer/src/store/slices/workspace-cleanup/
//! workspace-cleanup-local-evidence.ts`, `src/shared/worktree/base-refs/base-ref.ts`,
//! `src/shared/git/branches/git-branch-tree-proof.ts` (ordre des preuves, choix de la base, preuve de
//! squash, commits non poussés).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use nyris_protocol::v1;

use super::at_risk::{self, AtRisk, Caps};
use super::policy::Rules;
use super::rules::{self, Blocker, Dismissal, Input, MergeEvidence};
use crate::db::{CheckoutRow, ProjectRow, WorkspaceRow};
use crate::projects::bases;
use crate::projects::delete::{self, mode_of};
use crate::projects::operations::OpCtx;
use crate::projects::orca_import::sha256_hex;
use crate::scm::admission::Queue;
use crate::scm::catfile::is_sha;
use crate::scm::exec::{GitCmd, Kind};
use crate::scm::graph::preview::{blocking_keys, in_quarantine};
use crate::scm::journal::ref_ok;
use crate::scm::{Reader, read_location, status, version};
use crate::upkeep::ports::scan::cut;

/// Octets de la branche gardés dans l'empreinte : l'empreinte entière tient sous `TEXT_MAX`, jamais coupée à
/// l'envoi.
const FINGERPRINT_BRANCH: usize = 256;

/// Délais et plafonds d'une évaluation ; abaissés par les tests.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    /// Chaque lecture de références (Orca : 8 s).
    pub read: Duration,
    /// La fusion en quarantaine de la preuve de squash.
    pub merge: Duration,
    pub at_risk: Caps,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            read: Duration::from_secs(8),
            merge: Duration::from_secs(15),
            at_risk: Caps::default(),
        }
    }
}

/// Lignes de la base d'un espace.
#[derive(Debug, Clone)]
pub(crate) struct Target {
    pub ws: WorkspaceRow,
    pub checkout: Option<CheckoutRow>,
    pub project: Option<ProjectRow>,
}

/// Ce qui vaut pour tous les espaces d'une évaluation.
pub(crate) struct Scope<'a> {
    pub rules: &'a Rules,
    pub shown: &'a HashSet<String>,
    pub dismissed: &'a HashMap<String, Dismissal>,
    pub limits: &'a Limits,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Candidate {
    pub workspace_id: String,
    pub input: Input,
    pub fingerprint: String,
    /// Relevé des fichiers ignorés, s'il a été fait.
    pub at_risk: Option<AtRisk>,
}

/// Preuves git d'un espace.
#[derive(Debug, Default)]
struct Git {
    blockers: Vec<Blocker>,
    merge: Option<MergeEvidence>,
    checked: bool,
    clean: Option<bool>,
    branch: String,
    head: String,
    at_risk: Option<AtRisk>,
}

impl Git {
    fn error() -> Git {
        Git {
            blockers: vec![Blocker::GitStatusError],
            ..Git::default()
        }
    }
}

/// Bloquants et raisons de l'espace `t`.
pub(crate) async fn collect(ctx: &OpCtx, t: &Target, s: &Scope<'_>) -> Candidate {
    let ws = &t.ws;
    let mut blockers = Vec::new();
    let mode = mode_of(ws, t.checkout.as_ref(), t.project.as_ref());
    match mode {
        "main" => blockers.push(Blocker::MainWorktree),
        "folder" => blockers.push(Blocker::FolderRepo),
        _ => {}
    }
    if ws.pinned {
        blockers.push(Blocker::Pinned);
    }
    if s.shown.contains(&ws.id) {
        blockers.push(Blocker::ActiveWorkspace);
    }
    // PR ou MR ouverte, du cache de l'hébergeur seul (périmée comprise, jamais relue ici) : gardé (J5d).
    let review = ctx.projects.reviewed(&ws.id).review;
    if review
        .as_ref()
        .is_some_and(|r| crate::forge::is_open(&r.state))
    {
        blockers.push(Blocker::OpenPr);
    }
    // Fusionnée, de tête connue : preuve que HEAD vit sur l'hébergeur, si c'est cette tête.
    let merged = review
        .as_ref()
        .filter(|r| r.state == "merged" && !r.head_sha.is_empty())
        .map(|r| (r.number, r.head_sha.as_str()));
    let removable = mode == "worktree";
    if removable {
        blockers.extend(terminal_blockers(ctx, &ws.id).await);
    }
    // Aucun espace n'est d'un bot avant J13 : seule une règle générale peut viser l'espace.
    let bot_associated = false;
    let targeted = s.rules.has_enabled_general() || (s.rules.bot_workspaces && bot_associated);
    let git = match (&t.checkout, removable && !ws.pinned && targeted) {
        (Some(checkout), true) => git_evidence(ctx, ws, checkout, s.limits, merged).await,
        _ => Git::default(),
    };
    blockers.extend(git.blockers.iter().copied());
    // Aucun résumé retenu (démon relancé, avant le premier tour de la cadence) : une ligne ouverte du cache
    // pour son lien ou sa branche garde l'espace. Jamais une preuve de fusion.
    if review.is_none() && cached_open(ctx, t, &git.branch) {
        blockers.push(Blocker::OpenPr);
    }
    let mut seen = HashSet::new();
    blockers.retain(|b| seen.insert(b.id()));
    let last_activity_ms = ws.last_activity_at.max(ws.created_at);
    let fingerprint = rules::fingerprint(
        &cut(&git.branch, FINGERPRINT_BRANCH),
        &git.head,
        git.clean,
        &at_risk_digest(git.at_risk.as_ref()),
        last_activity_ms,
    );
    if s.dismissed
        .get(&ws.id)
        .is_some_and(|d| d.masks(&fingerprint))
    {
        blockers.push(Blocker::Dismissed);
    }
    Candidate {
        workspace_id: ws.id.clone(),
        input: Input {
            reasons: rules::merge_reasons(git.merge.as_ref()),
            blockers,
            last_activity_ms,
            git_checked: git.checked,
            git_clean: git.clean,
            bot_associated,
        },
        fingerprint,
        at_risk: git.at_risk,
    }
}

/// `review_cache` du dépôt du projet : la PR liée à l'espace, ou une PR (pas d'un fork) de sa branche, est
/// ouverte. Hébergeur inconnu, cache illisible : non (le résumé de la cadence décide alors).
fn cached_open(ctx: &OpCtx, t: &Target, branch: &str) -> bool {
    let Some(f) = t
        .project
        .as_ref()
        .and_then(|p| ctx.projects.forge_of(&p.id))
    else {
        return false;
    };
    let db = ctx.projects.db();
    let host = f.host.to_ascii_lowercase();
    let summary = |row: crate::db::forge::CacheRow| crate::forge::summary_of(&row.summary_json);
    let linked = db.workspace_links(&t.ws.id).ok().and_then(|l| l.0);
    if let Some((provider, n)) = linked.as_deref().and_then(|l| l.split_once(':'))
        && provider == f.provider
        && let Ok(n) = n.parse::<u32>()
        && let Ok(Some(row)) = db.cache_get(&f.provider, &host, &f.repo, n)
        && summary(row).is_some_and(|s| crate::forge::is_open(&s.state))
    {
        return true;
    }
    // Une PR d'un fork de même nom de branche n'est pas celle de l'espace.
    !branch.is_empty()
        && (db.cache_by_branch(&f.provider, &host, &f.repo, branch))
            .unwrap_or_default()
            .into_iter()
            .filter_map(summary)
            .any(|s| crate::forge::is_open(&s.state) && !s.fork)
}

/// Les fichiers ignorés relevés, dans l'empreinte (m1) : un fichier créé après l'aperçu la change, et le lot
/// saute l'espace (`changed`) plutôt que d'emporter un fichier que le dialogue n'a pas montré. Sans relevé :
/// `-`.
fn at_risk_digest(a: Option<&AtRisk>) -> String {
    a.map_or_else(
        || "-".into(),
        |a| {
            let paths = sha256_hex(&a.paths.join("\0"));
            format!("{}:{}:{}", a.count, u8::from(a.complete), &paths[..16])
        },
    )
}

/// `live-agent` si un agent y travaille ou attend l'utilisateur (J6c), `running-terminal` si un
/// terminal vivant de l'espace est occupé, `terminal-liveness-unknown` si l'un d'eux ne se sonde pas.
/// Un terminal parti entre-temps ne compte pas.
async fn terminal_blockers(ctx: &OpCtx, ws: &str) -> Vec<Blocker> {
    let mut out = Vec::new();
    let live = ctx.terminals.live_in(ws);
    // J6c : un agent qui travaille ou attend l'utilisateur garde l'espace (avant `running-terminal`).
    if ctx.agents.as_ref().is_some_and(|a| a.live_agent(&live)) {
        out.push(Blocker::LiveAgent);
    }
    let mut states = Vec::new();
    for id in live {
        states.push(match ctx.terminals.probe(&id).await {
            Ok(state) => Some(state),
            Err(e) if e.code == "not_found" => continue,
            Err(_) => None,
        });
    }
    if states.contains(&Some(v1::ProbeState::Busy)) {
        out.push(Blocker::RunningTerminal);
    }
    if states
        .iter()
        .any(|s| matches!(s, None | Some(v1::ProbeState::Unknown)))
    {
        out.push(Blocker::TerminalLivenessUnknown);
    }
    out
}

/// Preuves git de l'espace `ws`, worktree de `checkout`.
/// `merged` : (numéro, tête) de la PR fusionnée de l'espace, retenue par la cadence.
async fn git_evidence(
    ctx: &OpCtx,
    ws: &WorkspaceRow,
    checkout: &CheckoutRow,
    l: &Limits,
    merged: Option<(u32, &str)>,
) -> Git {
    if version::require_git(ctx.projects.scm.git_version()).is_err() {
        return Git::error();
    }
    let path = PathBuf::from(&ws.path);
    #[cfg(test)]
    if let Some(reached) = ctx.projects.operations.before_lock.lock().unwrap().take() {
        reached.notify_one();
    }
    // Jamais sous un autre `write_lock` ; occupé au-delà de son délai : gardé.
    let held = tokio::select! {
        biased;
        () = ctx.writes.closing() => return Git::error(),
        held = status::status_lock(&path) => match held {
            Ok(held) => held,
            Err(_) => return Git::error(),
        },
    };
    let Ok(r) = read_location(
        &ctx.projects,
        path.clone(),
        checkout.id.clone(),
        Queue::Background,
    )
    .await
    else {
        return Git::error();
    };
    let Ok(st) = status::read_status(&path, true, &r.neutral, None, &held).await else {
        return Git::error();
    };
    // Une opération en cours (fusion, rebase) n'est jamais un état propre ; nos liens de dossiers partagés,
    // vus non suivis, ne sont pas des changements (Orca `sharedLinkPaths`) ; un statut tronqué reste sale.
    let main = Path::new(&checkout.path);
    let shared = delete::shared(main, ws);
    let ours =
        |e: &v1::GitEntry| e.x == "?" && delete::our_shared_link(main, &path, &shared, &e.path);
    let changed = st.entries.iter().filter(|e| !ours(e)).count();
    let clean = changed == 0 && st.total as usize == st.entries.len() && st.operation.is_none();
    let head = if st.unborn || !is_sha(&st.head) {
        String::new()
    } else {
        st.head.clone()
    };
    let branch = match st.detached || st.branch.is_empty() {
        true => String::new(),
        false => st.branch.clone(),
    };
    let mut g = Git {
        checked: true,
        clean: Some(clean),
        branch: branch.clone(),
        head: head.clone(),
        ..Git::default()
    };
    if !head.is_empty() {
        g.merge = merge_evidence(&r, ws, checkout, &branch, &head, l).await;
        // Règle « PR fusionnée » : seulement quand HEAD est la tête fusionnée, base connue ou non (sans base,
        // `ahead` ne compte pas : la PR suffit).
        if let Some((n, sha)) = merged
            && sha.eq_ignore_ascii_case(&head)
        {
            let none = MergeEvidence {
                head_in_base: false,
                ahead: 0,
                merged_review: None,
            };
            g.merge.get_or_insert(none).merged_review = Some((n, true));
        }
    }
    // Non poussé, dans l'ordre d'Orca (`readRefGitEvidence`).
    let landed = g.merge.as_ref().is_some_and(MergeEvidence::head_landed);
    let unpushed = if landed {
        None
    } else if !st.upstream.is_empty() && st.ahead > 0 {
        Some(Blocker::UnpushedCommits)
    } else if !clean {
        None
    } else if head.is_empty() {
        Some(Blocker::UnknownBase)
    } else {
        // Une branche distante effacée se lit encore « 0 en avance » : seul `--remotes` prouve les commits.
        let args = ["rev-list", "--count", "HEAD", "--not", "--remotes"];
        match read(&r, l.read, &args)
            .await
            .and_then(|o| o.parse::<u64>().ok())
        {
            Some(0) => None,
            Some(_) => Some(Blocker::UnpushedCommits),
            None => Some(Blocker::UnknownBase),
        }
    };
    if !clean {
        g.blockers.push(Blocker::DirtyFiles);
    }
    // `refs/stash` est commun à tous les worktrees : seul un stash de cette branche (ou de HEAD détachée)
    // la garde.
    if st.stashes > 0 && stashed(&r, &branch, l.read).await {
        g.blockers.push(Blocker::StashedChanges);
    }
    g.blockers.extend(unpushed);
    // Dernier git : la liste des fichiers ignorés ; le verrou est rendu avant les comparaisons.
    let a = at_risk::read(&path, Some(main), &r.neutral, held, &l.at_risk).await;
    if at_risk::has_risk(&a) {
        g.blockers.push(Blocker::IgnoredFiles);
    }
    g.at_risk = Some(a);
    g
}

/// Un stash pris sur `branch` (`WIP on <branch>:` ou `On <branch>:`) ; HEAD détachée (`branch` vide) : un
/// stash quelconque. Liste illisible ou plafonnée : oui.
async fn stashed(r: &Reader, branch: &str, limit: Duration) -> bool {
    let Some(list) = read_capped(r, limit, &["stash", "list", "--format=%gs"], 256 * 1024).await
    else {
        return true;
    };
    let (wip, on) = (format!("WIP on {branch}: "), format!("On {branch}: "));
    list.lines()
        .any(|s| branch.is_empty() || s.starts_with(&wip) || s.starts_with(&on))
}

/// Git de lecture dans l'espace de `r` : arrière-plan, neutralisé, aucun transport, sans `refs/replace`.
pub(super) fn cmd(r: &Reader, limit: Duration, args: &[&str]) -> GitCmd {
    let mut cmd = GitCmd::new(&r.path, Queue::Background, Kind::Read(limit), args);
    r.neutral.apply(&mut cmd);
    cmd.no_net = true;
    cmd.env.push(("GIT_NO_REPLACE_OBJECTS".into(), "1".into()));
    cmd
}

/// Sortie de `git <args>` sans sa fin de ligne ; échec, échéance ou sortie hors plafond : `None`.
pub(super) async fn read(r: &Reader, limit: Duration, args: &[&str]) -> Option<String> {
    read_capped(r, limit, args, 4096).await
}

/// `read`, sortie de `max` octets au plus.
pub(super) async fn read_capped(
    r: &Reader,
    limit: Duration,
    args: &[&str],
    max: usize,
) -> Option<String> {
    let (out, tally) = cmd(r, limit, args).run_capped(max).await.ok()?;
    if tally.bytes > out.stdout.len() as u64 {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    Some(text.trim_end().to_owned())
}

/// SHA du commit `rev` (`refs/…` ou SHA).
pub(super) async fn commit(r: &Reader, limit: Duration, rev: &str) -> Option<String> {
    let rev = format!("{rev}^{{commit}}");
    let args = ["rev-parse", "--verify", "-q", "--end-of-options", &rev];
    read(r, limit, &args).await.filter(|s| is_sha(s))
}

/// Base de l'espace (Orca `resolveWorkspaceCleanupBaseOid`) : la sienne, puis celle de l'emplacement,
/// puis la branche par défaut. Seule une branche peut porter du travail fusionné : un SHA, une étiquette,
/// ou la branche même de l'espace (une branche reprise se donne elle-même pour base, et tout paraîtrait
/// fusionné) ne sont jamais une base.
async fn base(
    r: &Reader,
    ws: &WorkspaceRow,
    checkout: &CheckoutRow,
    branch: &str,
    limit: Duration,
) -> Option<String> {
    let stored = [ws.base_ref.as_deref(), checkout.base_ref.as_deref()];
    for name in stored.into_iter().flatten() {
        if let Some(sha) = branch_base(r, name, branch, limit).await {
            return Some(sha);
        }
    }
    // Le git de J3 (`detect`) n'est pas neutralisé : jamais sur un dépôt non approuvé qui ferait tourner une
    // commande (même garde que `plan::repo`) ; sans base, l'espace est gardé.
    if r.unapproved_commands() {
        return None;
    }
    let detected = bases::detect(Path::new(&checkout.path)).await;
    branch_base(r, &detected, branch, limit).await
}

async fn branch_base(r: &Reader, name: &str, branch: &str, limit: Duration) -> Option<String> {
    let name = name.trim();
    if name.is_empty() || is_sha(name) {
        return None;
    }
    let qualified = match name.starts_with("refs/") {
        true => vec![name.to_owned()],
        false => vec![format!("refs/remotes/{name}"), format!("refs/heads/{name}")],
    };
    for q in qualified.iter().filter(|q| ref_ok(q)) {
        let family = match (
            q.strip_prefix("refs/heads/"),
            q.strip_prefix("refs/remotes/"),
        ) {
            (Some(b), _) => b,
            (_, Some(rest)) => rest.split_once('/').map_or("", |(_, b)| b),
            _ => return None,
        };
        // Un distant sans branche, ni son `HEAD` (Orca), n'est pas une base ; la branche même de l'espace
        // jamais.
        if family.is_empty() || (q.starts_with("refs/remotes/") && family == "HEAD") {
            continue;
        }
        if family == branch {
            return None;
        }
        if let Some(sha) = commit(r, limit, q).await {
            return Some(sha);
        }
    }
    None
}

/// `MergeEvidence` de HEAD (`head`, SHA) sur la base ; base introuvable ou avance illisible : `None`.
async fn merge_evidence(
    r: &Reader,
    ws: &WorkspaceRow,
    checkout: &CheckoutRow,
    branch: &str,
    head: &str,
    l: &Limits,
) -> Option<MergeEvidence> {
    let base = base(r, ws, checkout, branch, l.read).await?;
    let range = format!("{base}..{head}");
    let args = ["rev-list", "--count", "--end-of-options", &range];
    let ahead: u32 = read(r, l.read, &args).await?.parse().ok()?;
    let head_in_base = ahead == 0 || squash_proof(r, branch, head, &base, l).await;
    Some(MergeEvidence {
        head_in_base,
        ahead,
        merged_review: None,
    })
}

/// La branche de l'espace, encore à HEAD, n'apporte rien à la base : sa fusion en quarantaine rend
/// l'arbre de la base. Jamais tentée quand une clé du dépôt non approuvé ferait tourner une commande
/// pendant la fusion (`blocking_keys`).
async fn squash_proof(r: &Reader, branch: &str, head: &str, base: &str, l: &Limits) -> bool {
    let tip = format!("refs/heads/{branch}");
    if branch.is_empty() || !ref_ok(&tip) || !blocking_keys(&r.classified, r.approved).is_empty() {
        return false;
    }
    if commit(r, l.read, &tip).await.as_deref() != Some(head) {
        return false;
    }
    let tree = format!("{base}^{{tree}}");
    let args = ["rev-parse", "--verify", "-q", "--end-of-options", &tree];
    let Some(base_tree) = read(r, l.read, &args).await else {
        return false;
    };
    let merge = ["merge-tree", "--write-tree", "--no-messages", base, head];
    let merged = in_quarantine(
        r,
        Queue::Background,
        &merge,
        l.merge,
        |mut cmd| async move {
            cmd.env.push(("GIT_NO_REPLACE_OBJECTS".into(), "1".into()));
            cmd.run_capped(4096).await
        },
    )
    .await;
    // Sortie 0 : l'arbre seul ; un conflit sort en 1, donc en erreur.
    merged.is_ok_and(|(out, _)| String::from_utf8_lossy(&out.stdout).trim_end() == base_tree)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use nyris_protocol::upkeep::TEXT_MAX;

    use super::*;
    use crate::projects::Projects;
    use crate::projects::create::tests::{ctx, project};
    use crate::projects::git::set_env;
    use crate::projects::test_git::{isolated_env, repo, sh_git};
    use crate::upkeep::cleanup::policy::Rules;

    /// Dépôt nu `origin.git` (`file://`), son clone `clone` (emplacement `c` du projet `p`) et le worktree
    /// lié `lie` sur la branche `lie` (espace `w`).
    struct Bench {
        dir: tempfile::TempDir,
        clone: PathBuf,
        wt: PathBuf,
        projects: Arc<Projects>,
    }

    fn bench() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        let src = repo(&root);
        set_env(isolated_env(&root));
        let origin = root.join("origin.git");
        sh_git(
            &root,
            &[
                "clone",
                "-q",
                "--bare",
                src.to_str().unwrap(),
                origin.to_str().unwrap(),
            ],
        );
        let url = format!("file://{}", origin.display());
        sh_git(&root, &["clone", "-q", &url, "clone"]);
        let clone = root.join("clone");
        let wt = root.join("lie");
        sh_git(
            &clone,
            &["worktree", "add", "-q", "-b", "lie", wt.to_str().unwrap()],
        );
        let projects = project(&root, "git", &clone);
        projects
            .db()
            .workspace_upsert(&WorkspaceRow {
                id: "w".into(),
                checkout_id: Some("c".into()),
                path: wt.display().to_string(),
                kind: "worktree".into(),
                instance_id: "w".into(),
                origin: "nyris".into(),
                ..Default::default()
            })
            .unwrap();
        Bench {
            dir,
            clone,
            wt,
            projects,
        }
    }

    impl Bench {
        fn target(&self) -> Target {
            let db = self.projects.db();
            Target {
                ws: db.workspace("w").unwrap().unwrap(),
                checkout: db.checkouts().unwrap().into_iter().next(),
                project: db.projects().unwrap().into_iter().next(),
            }
        }

        fn commit(&self, at: &Path, file: &str, text: &str) {
            std::fs::write(at.join(file), text).unwrap();
            sh_git(at, &["add", file]);
            sh_git(at, &["commit", "-q", "--no-verify", "-m", file]);
        }

        fn objects(&self) -> String {
            let out = std::process::Command::new("git")
                .args(["count-objects", "-v"])
                .current_dir(&self.clone)
                .output()
                .unwrap();
            String::from_utf8(out.stdout).unwrap()
        }

        async fn collect_with(&self, ctx: &OpCtx, limits: &Limits) -> Candidate {
            let rules = Rules {
                merged: true,
                ..Rules::default()
            };
            let (shown, dismissed) = (HashSet::new(), HashMap::new());
            let scope = Scope {
                rules: &rules,
                shown: &shown,
                dismissed: &dismissed,
                limits,
            };
            collect(ctx, &self.target(), &scope).await
        }

        async fn collect(&self) -> Candidate {
            let ctx = ctx(&self.projects, self.dir.path());
            self.collect_with(&ctx, &Limits::default()).await
        }
    }

    /// J5d : un espace dont la PR (ou MR) est ouverte en cache, périmée comprise, est gardé (`open-pr`) ;
    /// fusionnée ou fermée, il redevient proposable.
    #[tokio::test]
    async fn open_review_keeps_the_workspace() {
        let b = bench();
        b.commit(&b.wt, "f", "un");
        sh_git(&b.clone, &["merge", "-q", "--squash", "lie"]);
        sh_git(&b.clone, &["commit", "-q", "--no-verify", "-m", "squash"]);
        sh_git(&b.clone, &["push", "-q", "origin", "main"]);
        let review = |state: &str, stale: bool| crate::projects::Reviewed {
            review: Some(v1::ReviewSummary {
                number: 7,
                state: state.into(),
                stale,
                ..Default::default()
            }),
            issue: None,
        };
        for (state, stale) in [("open", true), ("draft", false)] {
            b.projects.set_reviewed("w", review(state, stale));
            let c = b.collect().await;
            assert!(
                c.input.blockers.contains(&Blocker::OpenPr),
                "{state} : {c:?}"
            );
        }
        for state in ["merged", "closed"] {
            b.projects.set_reviewed("w", review(state, false));
            let c = b.collect().await;
            assert!(
                !c.input.blockers.contains(&Blocker::OpenPr),
                "{state} : {c:?}"
            );
            assert_eq!(c.input.reasons, [rules::Reason::Merged], "{state}");
        }
    }

    /// Règle « PR fusionnée » (J5d) : une PR fusionnée dont la tête est le HEAD de l'espace le rend
    /// « fusionné » sans preuve locale (base pas à jour) et sans commits « non poussés » ; une autre tête,
    /// ou une tête inconnue (cache d'avant `head_sha`), ne prouve rien.
    #[tokio::test]
    async fn merged_review_needs_the_merged_head() {
        let b = bench();
        b.commit(&b.wt, "f", "un");
        let head = crate::projects::test_git::sh_git_out(&b.wt, &["rev-parse", "HEAD"]);
        let merged = |sha: &str| crate::projects::Reviewed {
            review: Some(v1::ReviewSummary {
                number: 7,
                state: "merged".into(),
                head_sha: sha.into(),
                ..Default::default()
            }),
            issue: None,
        };
        b.projects
            .set_reviewed("w", merged(&head.to_ascii_uppercase()));
        let c = b.collect().await;
        assert_eq!(c.input.reasons, [rules::Reason::Merged], "{c:?}");
        assert!(c.input.blockers.is_empty(), "{c:?}");
        for other in ["b".repeat(40), String::new()] {
            b.projects.set_reviewed("w", merged(&other));
            let c = b.collect().await;
            assert!(c.input.reasons.is_empty(), "{other:?} : {c:?}");
            assert!(
                c.input.blockers.contains(&Blocker::UnpushedCommits),
                "{c:?}"
            );
        }
    }

    /// Sans résumé retenu (démon relancé), une ligne ouverte du cache garde l'espace : celle de sa branche
    /// (pas d'un fork) ou celle de son lien ; fermée, ou d'un fork de même branche, rien.
    #[tokio::test]
    async fn open_review_from_cache_without_summary() {
        use crate::db::forge::CacheRow;
        let b = bench();
        b.commit(&b.wt, "f", "un");
        let forge = v1::ForgeRef {
            provider: "github".into(),
            host: "github.com".into(),
            repo: "o/r".into(),
            ..Default::default()
        };
        b.projects.set_forge("p", Some(forge));
        let put = |number: u32, branch: &str, state: &str, fork: bool| {
            let json = serde_json::json!({
                "number": number, "state": state, "head_branch": branch, "fork": fork,
            });
            let row = CacheRow {
                provider: "github".into(),
                host: "github.com".into(),
                repo: "o/r".into(),
                number,
                head_branch: branch.into(),
                summary_json: json.to_string(),
                fetched_at: 5,
                ..Default::default()
            };
            b.projects.db().cache_put(&row).unwrap();
        };
        async fn open_pr(b: &Bench) -> bool {
            b.collect().await.input.blockers.contains(&Blocker::OpenPr)
        }
        put(3, "lie", "open", true);
        put(4, "lie", "closed", false);
        assert!(!open_pr(&b).await, "fork et fermée : rien");
        put(5, "lie", "draft", false);
        assert!(open_pr(&b).await, "brouillon de la branche");
        put(5, "lie", "merged", false);
        put(9, "autre", "open", false);
        assert!(!open_pr(&b).await);
        b.projects
            .db()
            .set_links("w", Some("github:9"), None)
            .unwrap();
        assert!(open_pr(&b).await, "PR liée ouverte");
    }

    #[tokio::test]
    async fn squash_proof_in_quarantine() {
        let b = bench();
        b.commit(&b.wt, "f", "un");
        // Fusion par squash dans `main`, poussée.
        sh_git(&b.clone, &["merge", "-q", "--squash", "lie"]);
        sh_git(&b.clone, &["commit", "-q", "--no-verify", "-m", "squash"]);
        sh_git(&b.clone, &["push", "-q", "origin", "main"]);
        let before = b.objects();
        let c = b.collect().await;
        assert_eq!(b.objects(), before, "aucun objet écrit dans le dépôt");
        assert_eq!(c.input.reasons, [rules::Reason::Merged], "{c:?}");
        assert!(c.input.blockers.is_empty(), "{c:?}");
        assert_eq!((c.input.git_checked, c.input.git_clean), (true, Some(true)));
        // Un commit de plus de chaque côté : la fusion en quarantaine écrit un arbre neuf, jamais dans le
        // dépôt.
        b.commit(&b.wt, "g", "deux");
        b.commit(&b.clone, "h", "trois");
        sh_git(&b.clone, &["push", "-q", "origin", "main"]);
        let before = b.objects();
        let c = b.collect().await;
        assert_eq!(b.objects(), before, "aucun objet écrit dans le dépôt");
        assert!(c.input.reasons.is_empty(), "{c:?}");
    }

    #[tokio::test]
    async fn unapproved_driver_skips_proof() {
        let b = bench();
        b.commit(&b.wt, "f", "un");
        sh_git(&b.clone, &["merge", "-q", "--squash", "lie"]);
        sh_git(&b.clone, &["commit", "-q", "--no-verify", "-m", "squash"]);
        sh_git(&b.clone, &["push", "-q", "origin", "main"]);
        let witness = b.dir.path().join("temoin");
        let driver = format!("touch {} ; false", witness.display());
        sh_git(&b.clone, &["config", "merge.x.driver", &driver]);
        std::fs::write(b.wt.join(".gitattributes"), "* merge=x\n").unwrap();
        let c = b.collect().await;
        assert!(c.input.reasons.is_empty(), "preuve sautée : {c:?}");
        assert!(!witness.exists(), "pilote lancé");
    }

    /// Dépôt non approuvé qui ferait tourner une commande : aucune base détectée par le git de J3 (sans
    /// neutralisation), donc aucune raison de fusion (m3).
    #[tokio::test]
    async fn unapproved_repo_detects_no_base() {
        let b = bench();
        let c = b.collect().await;
        assert_eq!(
            c.input.reasons,
            [rules::Reason::Unchanged],
            "témoin : {c:?}"
        );
        let witness = b.dir.path().join("temoin");
        let driver = format!("touch {} ; false", witness.display());
        sh_git(&b.clone, &["config", "merge.x.driver", &driver]);
        let c = b.collect().await;
        assert!(
            c.input.reasons.is_empty(),
            "base détectée sans approbation : {c:?}"
        );
    }

    /// Un fichier ignoré créé après l'aperçu change l'empreinte : le dialogue ne l'a pas montré (m1).
    #[tokio::test]
    async fn new_ignored_file_changes_fingerprint() {
        let b = bench();
        b.commit(&b.wt, ".gitignore", ".env\n");
        let before = b.collect().await;
        std::fs::write(b.wt.join(".env"), "SECRET=1").unwrap();
        let after = b.collect().await;
        assert!(
            after.at_risk.as_ref().is_some_and(|a| a.count == 1),
            "{after:?}"
        );
        assert_ne!(before.fingerprint, after.fingerprint);
    }

    #[tokio::test]
    async fn unpushed_and_unknown_base() {
        let b = bench();
        b.commit(&b.wt, "f", "un");
        let c = b.collect().await;
        assert!(
            c.input.blockers.contains(&Blocker::UnpushedCommits),
            "{c:?}"
        );
        // Branche poussée (amont à jour) : rien de non poussé.
        sh_git(&b.wt, &["push", "-q", "-u", "origin", "lie"]);
        let c = b.collect().await;
        assert!(
            !c.input.blockers.contains(&Blocker::UnpushedCommits),
            "{c:?}"
        );
        // Lecture qui n'aboutit pas : jamais « poussé ».
        let ctx = ctx(&b.projects, b.dir.path());
        let limits = Limits {
            read: Duration::ZERO,
            ..Limits::default()
        };
        let c = b.collect_with(&ctx, &limits).await;
        assert!(c.input.blockers.contains(&Blocker::UnknownBase), "{c:?}");
    }

    /// Branche reprise qui se donne pour base : jamais « inchangée », ses commits restent protégés.
    #[tokio::test]
    async fn own_branch_never_a_base() {
        let b = bench();
        b.commit(&b.wt, "f", "un");
        let mut row = b.target().ws;
        row.base_ref = Some("lie".into());
        b.projects.db().workspace_upsert(&row).unwrap();
        let c = b.collect().await;
        assert!(
            !c.input.reasons.contains(&rules::Reason::Unchanged),
            "{c:?}"
        );
        assert!(
            c.input.blockers.contains(&Blocker::UnpushedCommits),
            "{c:?}"
        );
    }

    #[tokio::test]
    async fn dirty_and_ignored_reported() {
        let b = bench();
        std::fs::write(b.wt.join("nouveau"), "x").unwrap();
        let c = b.collect().await;
        assert!(c.input.blockers.contains(&Blocker::DirtyFiles), "{c:?}");
        assert_eq!(c.input.git_clean, Some(false));
    }

    /// Lien de dossier partagé posé et retenu par Nyris (`node_modules` vers le principal) : pas « sale ».
    /// Le même lien jamais retenu, ou retenu mais menant ailleurs : sale.
    #[cfg(unix)]
    #[tokio::test]
    async fn shared_link_not_dirty() {
        use crate::projects::shared_files::links_json;
        let b = bench();
        std::fs::create_dir(b.clone.join("node_modules")).unwrap();
        let link = b.wt.join("node_modules");
        std::os::unix::fs::symlink(b.clone.join("node_modules"), &link).unwrap();
        let c = b.collect().await;
        assert!(
            c.input.blockers.contains(&Blocker::DirtyFiles),
            "jamais retenu : {c:?}"
        );
        let mut row = b.target().ws;
        row.extra_json = links_json(&["node_modules".into()]);
        b.projects.db().workspace_upsert(&row).unwrap();
        let c = b.collect().await;
        assert!(!c.input.blockers.contains(&Blocker::DirtyFiles), "{c:?}");
        assert_eq!(c.input.git_clean, Some(true), "{c:?}");
        std::fs::remove_file(&link).unwrap();
        std::fs::create_dir(b.dir.path().join("autre")).unwrap();
        std::os::unix::fs::symlink(b.dir.path().join("autre"), &link).unwrap();
        let c = b.collect().await;
        assert!(
            c.input.blockers.contains(&Blocker::DirtyFiles),
            "ailleurs : {c:?}"
        );
    }

    /// `refs/remotes/<r>/HEAD` n'est jamais une base (Orca `base-ref.ts`).
    #[tokio::test]
    async fn remote_head_never_a_base() {
        let b = bench();
        let mut row = b.target().ws;
        row.base_ref = Some("refs/remotes/origin/HEAD".into());
        b.projects.db().workspace_upsert(&row).unwrap();
        let ctx = ctx(&b.projects, b.dir.path());
        let r = read_location(&b.projects, b.wt.clone(), "c".into(), Queue::Background)
            .await
            .unwrap();
        let base = branch_base(
            &r,
            "refs/remotes/origin/HEAD",
            "lie",
            Limits::default().read,
        )
        .await;
        assert_eq!(base, None);
        drop(ctx);
    }

    /// Branche très longue : l'empreinte tient sous `TEXT_MAX`, jamais coupée à l'envoi.
    #[test]
    fn fingerprint_fits_text_max() {
        let branch = "b".repeat(TEXT_MAX);
        let f = rules::fingerprint(
            &cut(&branch, FINGERPRINT_BRANCH),
            &"a".repeat(40),
            Some(true),
            &at_risk_digest(Some(&AtRisk {
                count: u32::MAX,
                ..AtRisk::default()
            })),
            0,
        );
        assert!(f.len() <= TEXT_MAX, "{}", f.len());
    }

    /// Un stash de la branche de l'espace la garde ; celui d'une autre branche, commun au dépôt, non.
    #[tokio::test]
    async fn stash_of_the_branch_blocks() {
        let b = bench();
        std::fs::write(b.clone.join("s"), "x").unwrap();
        sh_git(&b.clone, &["stash", "push", "-q", "-u"]);
        let c = b.collect().await;
        assert!(
            !c.input.blockers.contains(&Blocker::StashedChanges),
            "{c:?}"
        );
        std::fs::write(b.wt.join("t"), "x").unwrap();
        sh_git(&b.wt, &["stash", "push", "-q", "-u"]);
        let c = b.collect().await;
        assert!(c.input.blockers.contains(&Blocker::StashedChanges), "{c:?}");
        assert_eq!(c.input.git_clean, Some(true), "{c:?}");
    }

    #[tokio::test]
    async fn busy_terminal_blocks() {
        use crate::terminals::tests::add_in_phase;
        let b = bench();
        let ctx = ctx(&b.projects, b.dir.path());
        add_in_phase(&ctx.terminals, "t1", "w", Some(v1::CommandPhase::Running));
        let c = b.collect_with(&ctx, &Limits::default()).await;
        assert!(
            c.input.blockers.contains(&Blocker::RunningTerminal),
            "{c:?}"
        );
        assert!(!c.input.blockers.contains(&Blocker::TerminalLivenessUnknown));
        add_in_phase(&ctx.terminals, "t2", "w", None);
        add_in_phase(
            &ctx.terminals,
            "t3",
            "autre",
            Some(v1::CommandPhase::Running),
        );
        let c = b.collect_with(&ctx, &Limits::default()).await;
        assert!(
            c.input.blockers.contains(&Blocker::TerminalLivenessUnknown),
            "{c:?}"
        );
    }

    /// Contexte de `bench` avec des agents sur ses terminaux.
    fn ctx_with_agents(b: &Bench) -> OpCtx {
        let mut ctx = ctx(&b.projects, b.dir.path());
        let db = Arc::new(std::sync::Mutex::new(
            crate::db::open(&b.dir.path().join("agents.db")).unwrap(),
        ));
        ctx.agents = Some(crate::agents::Agents::new(
            ctx.terminals.clone(),
            db,
            b.dir.path(),
        ));
        ctx
    }

    /// J6c : un agent qui travaille dans un terminal de l'espace, terminal occupé → `live-agent`, qui
    /// nomme la cause avant `running-terminal`.
    #[tokio::test]
    async fn live_agent_blocks_cleanup() {
        use crate::terminals::tests::add_in_phase;
        let b = bench();
        let ctx = ctx_with_agents(&b);
        add_in_phase(&ctx.terminals, "t1", "w", Some(v1::CommandPhase::Running));
        ctx.agents
            .as_ref()
            .unwrap()
            .test_hook("t1", "UserPromptSubmit");
        let c = b.collect_with(&ctx, &Limits::default()).await;
        assert!(c.input.blockers.contains(&Blocker::LiveAgent), "{c:?}");
        assert!(
            c.input.blockers.contains(&Blocker::RunningTerminal),
            "{c:?}"
        );
        let cause = rules::PROTECTIONS
            .iter()
            .find(|(b, _)| c.input.blockers.contains(b))
            .map(|(_, k)| k.id());
        assert_eq!(cause, Some("agent-running"));
    }

    /// Un agent au repos ou qui a fini ne garde pas l'espace (le terminal, lui, le peut).
    #[tokio::test]
    async fn idle_agent_does_not_block() {
        use crate::terminals::tests::add_in_phase;
        let b = bench();
        let ctx = ctx_with_agents(&b);
        add_in_phase(&ctx.terminals, "t1", "w", None);
        let agents = ctx.agents.as_ref().unwrap();
        agents.test_hook("t1", "Stop");
        let c = b.collect_with(&ctx, &Limits::default()).await;
        assert!(!c.input.blockers.contains(&Blocker::LiveAgent), "{c:?}");
        agents.test_hook("t1", "SessionStart");
        let c = b.collect_with(&ctx, &Limits::default()).await;
        assert!(!c.input.blockers.contains(&Blocker::LiveAgent), "{c:?}");
    }

    /// Espace occupé (son `write_lock` tenu) et démon qui s'arrête : rendu sans attendre, gardé.
    #[tokio::test]
    async fn shutdown_during_evidence_returns_within_budget() {
        let b = bench();
        let ctx = ctx(&b.projects, b.dir.path());
        let _held = crate::projects::git::write_lock(&b.wt).await;
        let closing = ctx.writes.clone();
        tokio::spawn(async move { closing.close().await });
        let c = tokio::time::timeout(
            Duration::from_secs(5),
            b.collect_with(&ctx, &Limits::default()),
        )
        .await
        .expect("rendu dans le délai de l'arrêt");
        assert!(c.input.blockers.contains(&Blocker::GitStatusError), "{c:?}");
        assert!(!c.input.git_checked);
    }
}
