//! Pousser, forcer, tirer, récupérer, publier, synchroniser (spec §5.2) : opérations longues `git-*`, tout
//! git réseau par `git::run_net`, jamais tué. Classement des erreurs et repli `--no-rebase` d'un tirer
//! divergent d'après Orca (MIT, commit `aa011193`, `src/shared/git/remotes/git-remote-error.ts:219-237`),
//! code écrit pour Nyris.

use std::path::Path;
use std::pin::pin;
use std::process::Output;

use nyris_protocol::v1;
use tokio::sync::OwnedMutexGuard;

use super::Gesture;
use super::admission::Queue;
use super::config::Neutral;
use super::exec::{GitCmd, Kind};
use super::journal::{self, HEAD, OP_PULL};
use crate::projects::err;
use crate::projects::git::GIT_TIMEOUT;
use crate::projects::operations::{self, OpCtx, OpHandle};

/// Motif d'échec d'un git distant, lu dans son stderr (anglais : `LANGUAGE=C` de `git::command`).
#[derive(Debug, PartialEq)]
pub(crate) enum RemoteError {
    /// Tirer sans réglage sur des branches divergentes (git 2.27 et plus).
    Divergent,
    /// Changements locaux qui empêchent le tirer.
    DirtyForRebase,
    /// Le distant a des commits absents d'ici, ou une avance rapide impossible.
    NonFastForward,
    /// Bail périmé (`--force-with-lease`), ou référence distante jamais intégrée (`--force-if-includes`).
    StaleLease,
    /// Transport refusé (`GIT_ALLOW_PROTOCOL`).
    Protocol,
    Other,
}

/// Motif de `stderr` (pur).
pub(crate) fn classify_remote_error(stderr: &str) -> RemoteError {
    let rejected = |why: &str| {
        stderr
            .lines()
            .any(|l| l.contains("[rejected]") && l.contains(why))
    };
    if stderr.contains("Need to specify how to reconcile divergent branches") {
        RemoteError::Divergent
    } else if stderr.contains("cannot pull with rebase:")
        || stderr.contains("Your local changes to the following files would be overwritten")
    {
        RemoteError::DirtyForRebase
    } else if rejected("(stale info)") || rejected("(remote ref updated since checkout)") {
        RemoteError::StaleLease
    } else if rejected("(non-fast-forward)")
        || rejected("(fetch first)")
        || stderr.contains("Not possible to fast-forward")
    {
        RemoteError::NonFastForward
    } else if stderr.contains("transport '") && stderr.contains("' not allowed") {
        RemoteError::Protocol
    } else {
        RemoteError::Other
    }
}

/// Code stable d'un échec : seul `git_failed` est reclassé, tout autre code (`git_trust_required`,
/// `protocol_blocked`, `dubious_ownership`…) reste.
fn mapped(e: v1::Error) -> v1::Error {
    if e.code != "git_failed" {
        return e;
    }
    match classify_remote_error(&e.message) {
        RemoteError::DirtyForRebase => err("dirty_worktree", e.message),
        RemoteError::NonFastForward | RemoteError::StaleLease => {
            err("rejected_non_fast_forward", e.message)
        }
        RemoteError::Protocol => err("protocol_blocked", e.message),
        RemoteError::Divergent | RemoteError::Other => e,
    }
}

/// Sorte d'opération et libellé de `kind`.
fn kind_of(kind: v1::GitRemoteKind, force: bool) -> Option<(&'static str, &'static str)> {
    use v1::GitRemoteKind as K;
    Some(match kind {
        K::Fetch => ("git-fetch", "Récupérer"),
        K::Pull => ("git-pull", "Tirer"),
        K::FastForward => ("git-fast-forward", "Avance rapide"),
        K::Push if force => ("git-push", "Forcer"),
        K::Push => ("git-push", "Pousser"),
        K::Publish => ("git-publish", "Publier"),
        K::Sync => ("git-sync", "Synchroniser"),
        K::Unspecified => return None,
    })
}

/// `GitRemoteOp` : refus immédiats (sorte, distant, approbation), puis l'opération dans sa propre tâche.
pub(crate) async fn remote_op(
    ctx: &OpCtx,
    req: v1::GitRemoteOp,
) -> Result<v1::response::Result, v1::Error> {
    let (kind, label) = kind_of(req.kind(), req.force)
        .ok_or_else(|| err("invalid_argument", "unknown remote operation"))?;
    if req.remote.starts_with('-') {
        return Err(err("invalid_argument", "invalid remote name"));
    }
    let ws_id = req.workspace_id.clone();
    let first = super::gesture_guard(ctx, &ws_id).await?;
    let (_, project_id) = super::undo::checkout_of(ctx, &first.checkout_id)?;
    let op = operations::start(
        &ctx.projects,
        v1::Operation {
            kind: kind.into(),
            project_id: project_id.clone(),
            workspace_id: ws_id.clone(),
            label: label.into(),
            ..Default::default()
        },
    )?;
    let started = v1::OperationStarted {
        op_id: op.op_id.clone(),
    };
    let ctx = ctx.clone();
    // Hors de la requête, qui tient la barrière d'écriture.
    tokio::spawn(async move {
        let outcome = ran(&ctx, &op, &req, first).await;
        if let Err(e) = &outcome {
            tracing::warn!(op = %op.op_id, code = %e.code, "{kind} : {}", e.message);
        }
        op.done(outcome.map(|()| v1::OperationResult {
            project_id,
            workspace_id: ws_id,
            ..Default::default()
        }));
    });
    Ok(v1::response::Result::OperationStarted(started))
}

/// Corps de `req` dans l'opération `op` (aussi après un commit, `GitThen`) ; `first` : geste d'avant.
pub(crate) async fn ran(
    ctx: &OpCtx,
    op: &OpHandle,
    req: &v1::GitRemoteOp,
    first: Gesture,
) -> Result<(), v1::Error> {
    use v1::GitRemoteKind as K;
    let ws_id = req.workspace_id.as_str();
    let done = match req.kind() {
        K::Fetch => fetch(op, &first, &req.remote).await,
        K::Pull => pull(ctx, op, ws_id, &first, req, false).await.map(drop),
        K::FastForward => pull(ctx, op, ws_id, &first, req, true).await.map(drop),
        K::Push | K::Publish => push(ctx, op, ws_id, &first, req).await,
        K::Sync => {
            let g = pull(ctx, op, ws_id, &first, req, false).await?;
            let push_req = v1::GitRemoteOp {
                kind: K::Push.into(),
                force: false,
                ..req.clone()
            };
            push(ctx, op, ws_id, &g, &push_req).await
        }
        K::Unspecified => Err(err("invalid_argument", "unknown remote operation")),
    };
    ctx.projects.scm.gesture_done(ws_id);
    done
}

/// Distant et branche d'un geste.
struct Target {
    remote: String,
    /// Branche extraite (`None` : HEAD détaché).
    branch: Option<String>,
    /// Amont de la branche (`branch.<b>.remote`, `branch.<b>.merge`), sur n'importe quel distant.
    upstream: Option<(String, String)>,
}

impl Target {
    /// Référence suivie sur `remote` (`branch.<b>.merge`), si l'amont est sur ce distant.
    fn merge_here(&self) -> Option<&str> {
        let (remote, merge) = self.upstream.as_ref()?;
        (*remote == self.remote).then_some(merge.as_str())
    }
}

/// `wanted`, sinon le distant de l'amont de la branche, sinon `origin`, sinon le seul distant. Toujours un
/// distant déclaré (`git remote`), jamais une URL venue du client ; et quelle que soit sa source (le nom
/// vient de la configuration du dépôt), ni vide, ni commençant par `-`, ni à caractère de contrôle : `pull`
/// passe son distant au `fetch` qu'il lance sans `--`, où `--upload-pack=…` deviendrait une option.
async fn target(ws: &Path, n: &Neutral, wanted: &str) -> Result<Target, v1::Error> {
    let branch = read(ws, &["symbolic-ref", "--short", "-q", "HEAD"], n)
        .await
        .ok()
        .filter(|b| !b.is_empty());
    let listed = read(ws, &["remote"], n).await?;
    let remotes: Vec<&str> = listed.lines().filter(|r| !r.is_empty()).collect();
    let config = |b: &str, key: &str| {
        let key = format!("branch.{b}.{key}");
        async move { read(ws, &["config", "--get", &key], n).await.ok() }
    };
    let (tracked, merge) = match &branch {
        Some(b) => (config(b, "remote").await, config(b, "merge").await),
        None => (None, None),
    };
    let tracked = tracked.filter(|r| remotes.contains(&r.as_str()));
    let remote = match wanted {
        "" => tracked
            .clone()
            .or_else(|| remotes.contains(&"origin").then(|| "origin".to_owned()))
            .or_else(|| (remotes.len() == 1).then(|| remotes[0].to_owned())),
        w => remotes.contains(&w).then(|| w.to_owned()),
    };
    let remote = remote.ok_or_else(|| err("invalid_argument", "no such remote"))?;
    if remote.starts_with('-') || remote.chars().any(char::is_control) {
        return Err(err(
            "invalid_argument",
            format!("invalid remote name {remote:?}"),
        ));
    }
    Ok(Target {
        remote,
        branch,
        upstream: tracked.zip(merge),
    })
}

/// Branche extraite de `t`, sûre à passer à git ; HEAD détaché : refus.
fn branch_of(t: &Target) -> Result<&str, v1::Error> {
    match t.branch.as_deref() {
        Some(b) if journal::ref_ok(&format!("refs/heads/{b}")) => Ok(b),
        Some(b) => Err(err("invalid_argument", format!("invalid branch {b:?}"))),
        None => Err(err("invalid_argument", "detached HEAD: no branch")),
    }
}

/// `fetch --prune` du distant, sans `write_lock` (seules les références distantes bougent).
async fn fetch(op: &OpHandle, g: &Gesture, wanted: &str) -> Result<(), v1::Error> {
    let n = g.writes();
    let t = target(&g.path, &n, wanted).await?;
    let args = ["fetch", "--prune", "--no-recurse-submodules"];
    let mut cmd = GitCmd::new(&g.path, Queue::Interactive, Kind::Net, &args);
    cmd.operands = vec![t.remote.into()];
    n.apply(&mut cmd);
    net(op, cmd, None, "Récupération").await.map(drop)
}

/// Le dossier de crochets que git résout pour `ws` est dans son arbre (`core.hooksPath=.githooks` suivi) :
/// un tirer y apporterait des crochets jamais approuvés.
async fn hooks_in_tree(ws: &Path, n: &Neutral) -> Result<bool, v1::Error> {
    let args = ["rev-parse", "--path-format=absolute", "--git-path", "hooks"];
    let dir = std::path::PathBuf::from(read(ws, &args, n).await?);
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let (tree, real_tree) = (ws.to_path_buf(), real(ws));
    Ok([dir.clone(), real(&dir)]
        .iter()
        .any(|d| d.starts_with(&tree) || d.starts_with(&real_tree)))
}

/// `pull` (`ff_only` : `--ff-only`) sous le `write_lock`, journalisé (`OP_PULL`) s'il a bougé HEAD. Honore
/// `pull.rebase` et `branch.<b>.rebase` ; divergent sans réglage : relancé une fois avec `--no-rebase`.
/// `--autostash` seulement demandé, sinon `--no-autostash` (un `rebase.autoStash` réglé ne remise rien en
/// silence). Crochets dans l'arbre : coupés (`hooks_off`), puis l'emplacement relevé à nouveau (un crochet
/// apporté change l'empreinte : à approuver de nouveau, montré par `Checkout.git_trust`). Rend le geste
/// relu sous le verrou.
async fn pull(
    ctx: &OpCtx,
    op: &OpHandle,
    ws_id: &str,
    first: &Gesture,
    req: &v1::GitRemoteOp,
    ff_only: bool,
) -> Result<Gesture, v1::Error> {
    let mut no_rebase = false;
    loop {
        let (g, lock) = super::lock_gesture(ctx, ws_id, first, Some(op)).await?;
        let mut n = g.writes();
        let t = target(&g.path, &n, &req.remote).await?;
        let branch = branch_of(&t)?.to_owned();
        let full = format!("refs/heads/{branch}");
        let in_tree = hooks_in_tree(&g.path, &n).await?;
        let pending = journal::begin(
            &g.path,
            ws_id,
            OP_PULL,
            journal::label(OP_PULL, ""),
            &[HEAD, &full],
            &n,
        )
        .await?;
        let mut args = vec!["pull", "--no-recurse-submodules"];
        args.push(match req.autostash {
            true => "--autostash",
            false => "--no-autostash",
        });
        if ff_only {
            args.push("--ff-only");
        }
        if no_rebase {
            args.push("--no-rebase");
        }
        let mut cmd = GitCmd::new(&g.path, Queue::Interactive, Kind::Net, &args);
        cmd.operands = vec![t.remote.clone().into()];
        // Sans amont sur ce distant : sa branche du même nom.
        if t.merge_here().is_none() {
            cmd.operands.push(full.clone().into());
        }
        if in_tree {
            n.config.extend(super::config::hooks_off(&g.classified));
        }
        n.apply(&mut cmd);
        // Décision 8 : conflits à trois versions.
        cmd.config
            .push(("merge.conflictStyle".into(), "diff3".into()));
        let pulled = net(op, cmd, Some(lock), "Tirage").await;
        if in_tree {
            reclassify(ctx, &g).await;
        }
        match pulled {
            Ok(_) => {}
            Err(e)
                if !ff_only
                    && !no_rebase
                    && e.code == "git_failed"
                    && classify_remote_error(&e.message) == RemoteError::Divergent =>
            {
                no_rebase = true;
                continue;
            }
            Err(e) => return Err(mapped(e)),
        }
        let head = read(&g.path, &["rev-parse", "-q", "--verify", "HEAD"], &n).await;
        if head.ok().as_deref() != pending.head_before() {
            // Verrou rendu à la fin de git : la barrière d'abord (comme `commit`).
            let _gate = ctx.writes.enter().await?;
            pending.finish(ctx).await?;
        }
        return Ok(g);
    }
}

/// Relève de nouveau l'espace de `g` et son checkout principal (`read_location` retient le relevé et
/// republie l'instantané s'il change).
async fn reclassify(ctx: &OpCtx, g: &Gesture) {
    let mut paths = vec![g.path.clone()];
    if let Ok((main, _)) = super::undo::checkout_of(ctx, &g.checkout_id) {
        paths.push(main);
    }
    for path in paths {
        let read = super::read_location(
            &ctx.projects,
            path,
            g.checkout_id.clone(),
            Queue::Interactive,
        );
        if let Err(e) = read.await {
            tracing::debug!(code = %e.code, "relevé après un tirer : {}", e.message);
        }
    }
}

/// `push` sous le `write_lock`, toujours avec une spécification explicite (`refs/heads/<b>:<merge>` vers
/// l'amont sur ce distant, sinon `refs/heads/<b>`) : ni `push.default`, ni `remote.<n>.push`, ni
/// `remote.<n>.mirror` du dépôt ne choisissent ce qui part. Sans amont du tout, ou publier :
/// `--set-upstream`. Forcer : `--force-with-lease --force-if-includes`, jamais `--force` (la récupération
/// d'arrière-plan rend le bail seul dangereux, décision 9).
async fn push(
    ctx: &OpCtx,
    op: &OpHandle,
    ws_id: &str,
    first: &Gesture,
    req: &v1::GitRemoteOp,
) -> Result<(), v1::Error> {
    let (g, lock) = super::lock_gesture(ctx, ws_id, first, Some(op)).await?;
    let n = g.writes();
    let t = target(&g.path, &n, &req.remote).await?;
    let full = format!("refs/heads/{}", branch_of(&t)?);
    let refspec = match t.merge_here() {
        Some(merge) if journal::ref_ok(merge) => format!("{full}:{merge}"),
        Some(merge) => {
            return Err(err(
                "invalid_argument",
                format!("invalid upstream {merge:?}"),
            ));
        }
        None => full,
    };
    let mut args = vec!["push", "--no-recurse-submodules"];
    if req.force {
        args.extend(["--force-with-lease", "--force-if-includes"]);
    }
    if req.kind() == v1::GitRemoteKind::Publish || t.upstream.is_none() {
        args.push("--set-upstream");
    }
    let mut cmd = GitCmd::new(&g.path, Queue::Interactive, Kind::Net, &args);
    cmd.operands = vec![t.remote.clone().into(), refspec.into()];
    n.apply(&mut cmd);
    // Après la neutralisation : la configuration du dépôt ne pousse jamais plus que la branche.
    cmd.config.extend([
        (format!("remote.{}.mirror", t.remote), "false".to_owned()),
        ("push.default".to_owned(), "nothing".to_owned()),
    ]);
    net(op, cmd, Some(lock), "Envoi")
        .await
        .map(drop)
        .map_err(mapped)
}

/// `cmd` (réseau) mené à sa fin, ses lignes en progression `phase`. Annulé : l'opération s'abandonne
/// (`OpHandle::abandon`), puis la tâche attend quand même la vraie fin de git, qui garde `lock` et son
/// créneau jusque-là, jette son issue et rend `cancelled`. Annulé avant le lancement : rien ne part.
async fn net(
    op: &OpHandle,
    mut cmd: GitCmd,
    lock: Option<OwnedMutexGuard<()>>,
    phase: &str,
) -> Result<Output, v1::Error> {
    op.check()?;
    cmd.abort = Some(op.cancel_watch());
    op.progress(phase, None, "");
    let mut ran = pin!(cmd.run(lock, |line| op.progress(phase, None, line)));
    tokio::select! {
        biased;
        out = &mut ran => out,
        () = op.cancelled() => {
            op.abandon();
            let _ = ran.await;
            Err(err("cancelled", "cancelled"))
        }
    }
}

/// Sortie d'une lecture, coupée.
async fn read(ws: &Path, args: &[&str], n: &Neutral) -> Result<String, v1::Error> {
    let mut cmd = GitCmd::new(ws, Queue::Interactive, Kind::Read(GIT_TIMEOUT), args);
    n.apply(&mut cmd);
    let out = cmd.run(None, |_| {}).await?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un stderr réel de git 2.54 par cas.
    #[test]
    fn remote_errors_classified() {
        use RemoteError as R;
        let to = "To file:///x/r.git\n";
        let fail = "error: failed to push some refs to 'file:///x/r.git'\n";
        let cases = [
            (
                "hint: You have divergent branches and need to specify how to reconcile them.\n\
                 fatal: Need to specify how to reconcile divergent branches.\n"
                    .to_owned(),
                R::Divergent,
            ),
            (
                "error: cannot pull with rebase: You have unstaged changes.\n\
                 error: Please commit or stash them.\n"
                    .to_owned(),
                R::DirtyForRebase,
            ),
            (
                "error: Your local changes to the following files would be overwritten by merge:\n\
                 \tsuivi.txt\nPlease commit your changes or stash them before you merge.\nAborting\n"
                    .to_owned(),
                R::DirtyForRebase,
            ),
            (
                format!(" {to} ! [rejected]        main -> main (fetch first)\n{fail}"),
                R::NonFastForward,
            ),
            (
                format!("{to} ! [rejected]        main -> main (non-fast-forward)\n{fail}"),
                R::NonFastForward,
            ),
            (
                "hint: Diverging branches can't be fast-forwarded, you need to either:\n\
                 fatal: Not possible to fast-forward, aborting.\n"
                    .to_owned(),
                R::NonFastForward,
            ),
            (
                format!("{to} ! [rejected]        main -> main (stale info)\n{fail}"),
                R::StaleLease,
            ),
            (
                format!(
                    "{to} ! [rejected]        main -> main (remote ref updated since checkout)\n{fail}"
                ),
                R::StaleLease,
            ),
            (
                "fatal: transport 'ext' not allowed\n".to_owned(),
                R::Protocol,
            ),
            (
                "fatal: Could not read from remote repository.\n".to_owned(),
                R::Other,
            ),
        ];
        for (stderr, want) in cases {
            assert_eq!(classify_remote_error(&stderr), want, "{stderr}");
        }
        let rejected = err("git_failed", "! [rejected] main -> main (fetch first)");
        assert_eq!(mapped(rejected).code, "rejected_non_fast_forward");
        let trust = err("git_trust_required", "! [rejected] x (fetch first)");
        assert_eq!(mapped(trust).code, "git_trust_required");
    }
}
