//! Pousser, forcer, tirer, récupérer, publier, synchroniser (spec §5.2) : opérations longues `git-*`, tout
//! git réseau par `git::run_net`, jamais tué. Classement des erreurs d'après Orca (MIT, commit `aa011193`, `src/shared/git/remotes/git-remote-error.ts:219-237`),
//! code écrit pour Nyris.

use std::path::Path;
use std::pin::pin;
use std::process::Output;

use nyris_protocol::v1;
use tokio::sync::OwnedMutexGuard;

use super::Gesture;
use super::admission::Queue;
use super::config::{Classified, Neutral, walk_include};
use super::exec::{GitCmd, Kind};
use super::journal::{self, HEAD, OP_PULL};
use crate::projects::git::{self, GIT_TIMEOUT};
use crate::projects::operations::{self, OpCtx, OpHandle};
use crate::projects::{err, path_key};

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
    } else {
        RemoteError::Other
    }
}

/// Code stable d'un échec : seul `git_failed` est reclassé, tout autre code (`git_trust_required`,
/// `protocol_blocked` de `git::failure_code`, `dubious_ownership`…) reste.
fn mapped(e: v1::Error) -> v1::Error {
    if e.code != "git_failed" {
        return e;
    }
    match classify_remote_error(&e.message) {
        RemoteError::DirtyForRebase => err("dirty_worktree", e.message),
        RemoteError::NonFastForward | RemoteError::StaleLease => {
            err("rejected_non_fast_forward", e.message)
        }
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
        op.done(outcome.map(|journaled| v1::OperationResult {
            project_id,
            workspace_id: ws_id,
            journaled: Some(journaled),
            ..Default::default()
        }));
    });
    Ok(v1::response::Result::OperationStarted(started))
}

/// Corps de `req` dans l'opération `op` (aussi après un commit, `GitThen`) ; `first` : geste d'avant. Vrai si
/// un tirer a écrit une ligne au journal (`OperationResult.journaled`).
pub(crate) async fn ran(
    ctx: &OpCtx,
    op: &OpHandle,
    req: &v1::GitRemoteOp,
    first: Gesture,
) -> Result<bool, v1::Error> {
    use v1::GitRemoteKind as K;
    let ws_id = req.workspace_id.as_str();
    let done = match req.kind() {
        K::Fetch => fetch(op, &first, &req.remote).await.map(|()| false),
        K::Pull => pull(ctx, op, ws_id, &first, req, false)
            .await
            .map(|(_, j)| j),
        K::FastForward => pull(ctx, op, ws_id, &first, req, true)
            .await
            .map(|(_, j)| j),
        K::Push | K::Publish => push(ctx, op, ws_id, &first, req).await.map(|()| false),
        K::Sync => {
            // Avant de tirer : un amont d'un autre nom refuserait l'envoi après un tirer fait.
            let t = target(&first.path, &first.writes(), &req.remote).await?;
            same_name(&t, branch_of(&t)?)?;
            let (g, journaled) = pull(ctx, op, ws_id, &first, req, false).await?;
            let push_req = v1::GitRemoteOp {
                kind: K::Push.into(),
                force: false,
                ..req.clone()
            };
            push(ctx, op, ws_id, &g, &push_req)
                .await
                .map(|()| journaled)
        }
        K::Unspecified => Err(err("invalid_argument", "unknown remote operation")),
    };
    ctx.projects.scm.gesture_done(ws_id);
    // Envoi fait : la PR de la branche est relue 2,5 s plus tard (cadence des hébergeurs).
    if done.is_ok()
        && matches!(req.kind(), K::Push | K::Publish | K::Sync)
        && let Ok((_, project)) = super::undo::checkout_of(ctx, &first.checkout_id)
    {
        let forge = crate::forge::exec::forge();
        forge.after_push(&project, forge.now());
    }
    done
}

/// Distant et branche d'un geste (aussi pour créer la PR, `forge::create`).
pub(crate) struct Target {
    pub remote: String,
    /// Branche extraite (`None` : HEAD détaché).
    pub branch: Option<String>,
    /// Amont de la branche (`branch.<b>.remote`, `branch.<b>.merge`), sur n'importe quel distant.
    pub upstream: Option<(String, String)>,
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
/// passe son distant au `fetch` qu'il lance sans `--`, où `--upload-pack=…` deviendrait une option. Ni un
/// groupe (`remotes.<nom>`, toute portée) : `git fetch` le lit avant le distant du même nom et lance un
/// `git fetch` par membre, sans `--`.
pub(crate) async fn target(ws: &Path, n: &Neutral, wanted: &str) -> Result<Target, v1::Error> {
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
    // Toutes les clés, sortie 0 même sans groupe (`--get-all` sort en 1 : un échec de lecture passerait pour
    // « aucun groupe »). Nom de variable insensible à la casse ; une sous-section l'est moins : refus large.
    let group = format!("remotes.{remote}");
    let keys = read(ws, &["config", "-z", "--list", "--name-only"], n).await?;
    if keys
        .split('\0')
        .any(|k| k.trim().eq_ignore_ascii_case(&group))
    {
        return Err(err(
            "invalid_argument",
            format!("remote {remote} is a remote group"),
        ));
    }
    Ok(Target {
        remote,
        branch,
        upstream: tracked.zip(merge),
    })
}

/// Branche extraite de `t`, sûre à passer à git ; HEAD détaché : refus.
pub(crate) fn branch_of(t: &Target) -> Result<&str, v1::Error> {
    match t.branch.as_deref() {
        Some(b) if journal::ref_ok(&format!("refs/heads/{b}")) => Ok(b),
        Some(b) => Err(err("invalid_argument", format!("invalid branch {b:?}"))),
        None => Err(err("invalid_argument", "detached HEAD: no branch")),
    }
}

/// Branche `branch` de `t` suivie sous un autre nom sur ce distant (`branch.<b>.merge` ≠ `refs/heads/<b>`) :
/// refus. `--force-if-includes` lirait le reflog de la branche locale du nom de la destination, pas de
/// `branch` ; et pousser écrirait une branche d'un autre nom.
pub(crate) fn same_name(t: &Target, branch: &str) -> Result<(), v1::Error> {
    match t.merge_here() {
        Some(merge) if merge != format!("refs/heads/{branch}") => Err(err(
            "upstream_name_differs",
            format!("{branch} tracks {merge}: publish it under its own name"),
        )),
        _ => Ok(()),
    }
}

/// Une inclusion de configuration de l'emplacement `path` (`Classified::include_targets` : locale, de
/// worktree ou du dossier commun, imbriquées et à condition inactive comprises) se résout dans un arbre de
/// travail du checkout : `pull_include_in_tree`. Un tirer ne change alors jamais la configuration en
/// vigueur, ce qui ferme toute la famille des enfants de git qui la relisent après l'arbre changé (`stash
/// apply`, `am`, fusions recréées…) et la course entre worktrees (`status::status_lock`).
///
/// Arbres : `git::worktrees` du checkout principal `main` (git liste le dossier git à la place de l'arbre
/// principal d'un `--separate-git-dir` ou d'un sous-module, que `worktrees` rend à sa racine), plus `path` et
/// `main` ; la racine de `path` (`--show-toplevel`) doit en être, sinon refus. Chaque cible : `target_in_tree`.
pub(crate) async fn includes_in_tree(
    path: &Path,
    main: Option<&Path>,
    c: &Classified,
    n: &Neutral,
) -> Result<(), v1::Error> {
    if c.include_targets.is_empty() {
        return Ok(());
    }
    let (roots, git_dir) = tree_roots(path, main, n).await?;
    for target in &c.include_targets {
        target_in_tree(target, &roots, git_dir).map_err(|why| {
            let why = format!("config include {}: {why}: use a terminal", target.display());
            err("pull_include_in_tree", why)
        })?;
    }
    Ok(())
}

/// Identités des arbres de travail du checkout (`git::worktrees` de `main`, plus `path` et `main`) et du
/// dossier git commun ; la racine de `path` (`--show-toplevel`) doit en être, sinon refus.
async fn tree_roots(
    path: &Path,
    main: Option<&Path>,
    n: &Neutral,
) -> Result<(Vec<(u64, u64)>, (u64, u64)), v1::Error> {
    let refused = |why: String| err("pull_include_in_tree", format!("{why}: use a terminal"));
    let id = |p: &Path| identity(p).map_err(|e| refused(format!("{}: {e}", p.display())));
    let common = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let git_dir = id(Path::new(&read(path, &common, n).await?))?;
    let top = ["rev-parse", "--path-format=absolute", "--show-toplevel"];
    let top = id(Path::new(&read(path, &top, n).await?))?;
    let listed = git::worktrees(main.unwrap_or(path)).await?;
    let mut roots = Vec::new();
    let candidates = listed.iter().map(|w| w.path.as_path());
    for root in candidates.chain([path]).chain(main) {
        // Worktree parti (`prunable`) : rien n'y est lu.
        if let Ok(root) = identity(root) {
            roots.push(root);
        }
    }
    if !roots.contains(&top) {
        return Err(refused(format!(
            "{} is not a known worktree",
            path.display()
        )));
    }
    Ok((roots, git_dir))
}

/// `target` hors de tout arbre `roots` (identités `(dev, ino)`), ou dans le dossier git `git_dir` : par
/// identité, jamais par chaîne (casse et NFD d'APFS, firmlinks, montages liés). Suivi lien par lien
/// (`config::walk_include`, qui refuse `/proc`, `/dev/fd`, `..` sous un absent et plus de 40 liens) : le
/// dossier qui porte chaque lien rencontré, chaque dossier quitté par `..` (`left_judged`), puis le chemin
/// résolu, sont jugés. Un lien suivi dans
/// un arbre refuse même s'il mène dehors : un tirer pourrait le rediriger.
fn target_in_tree(target: &Path, roots: &[(u64, u64)], git_dir: (u64, u64)) -> Result<(), String> {
    let walk = walk_include(target)?;
    for holder in &walk.holders {
        judged(holder, false, roots, git_dir).map_err(|e| format!("symlink {e}"))?;
    }
    for dir in &walk.left {
        left_judged(dir, roots, git_dir).map_err(|e| format!("'..' {e}"))?;
    }
    judged(&walk.path, walk.missing, roots, git_dir)
}

/// Dossier `dir` quitté par un `..` : depuis lui-même, le dossier git le plus proche l'exempte, une racine
/// d'arbre elle-même passe (`.git/../../dehors`) mais ses ancêtres sont jugés à leur tour (un worktree lié
/// `arbre/lie` reste dans `arbre`), tout dossier strictement dans un arbre refuse (un tirer pourrait le
/// remplacer par un lien).
fn left_judged(dir: &Path, roots: &[(u64, u64)], git_dir: (u64, u64)) -> Result<(), String> {
    for (i, up) in dir.ancestors().enumerate() {
        let here = identity(up).map_err(|e| format!("{}: {e}", up.display()))?;
        if here == git_dir {
            return Ok(());
        }
        if i > 0 && roots.contains(&here) {
            return Err(format!(
                "leaves {} inside worktree {}",
                dir.display(),
                up.display()
            ));
        }
    }
    Ok(())
}

/// Ancêtres de `path` du plus proche au plus lointain : le dossier git d'abord atteint l'exempte, une racine
/// d'arbre le refuse. `missing` : la fin de `path` peut manquer (sautée jusqu'au premier existant).
fn judged(
    path: &Path,
    missing: bool,
    roots: &[(u64, u64)],
    git_dir: (u64, u64),
) -> Result<(), String> {
    for dir in path.ancestors() {
        let here = match identity(dir) {
            Ok(here) => here,
            Err(e) if missing && e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("{}: {e}", dir.display())),
        };
        if here == git_dir {
            return Ok(());
        }
        if roots.contains(&here) {
            return Err(format!("inside worktree {}", dir.display()));
        }
    }
    Ok(())
}

/// `(dev, ino)` de `p` (liens suivis).
#[cfg(unix)]
fn identity(p: &Path) -> std::io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::metadata(p)?;
    Ok((m.dev(), m.ino()))
}

/// ponytail: sans `(dev, ino)` stable hors Unix, toute inclusion refuse le tirer ; identité de fichier
/// Windows (`GetFileInformationByHandle`) si Nyris y tire un jour.
#[cfg(not(unix))]
fn identity(_: &Path) -> std::io::Result<(u64, u64)> {
    Err(std::io::Error::other("no file identity on this platform"))
}

/// `--rebase` ou `--no-rebase` explicite, d'après `branch.<b>.rebase`, sinon `pull.rebase` : `merges`,
/// `interactive` (ou toute autre valeur) deviennent un `--rebase` simple (une fusion recréée relancerait
/// `git merge`, qui relit la configuration) ; faux ou absent : `--no-rebase`.
async fn rebase_flag(ws: &Path, n: &Neutral, branch: &str) -> &'static str {
    let get = |key: String| async move { read(ws, &["config", "--get", &key], n).await.ok() };
    let value = match get(format!("branch.{branch}.rebase")).await {
        Some(v) => Some(v),
        None => get("pull.rebase".to_owned()).await,
    };
    match value.map(|v| v.to_ascii_lowercase()).as_deref() {
        None | Some("false" | "no" | "off" | "0") => "--no-rebase",
        Some(_) => "--rebase",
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
    net(op, cmd, None, "Récupération")
        .await
        .map(drop)
        .map_err(mapped)
}

/// `pull` (`ff_only` : `--ff-only --no-rebase`) sous le `write_lock`, journalisé (`OP_PULL`) s'il a bougé
/// HEAD (rendu avec le geste relu). Refusé avant tout réseau si une inclusion de configuration est dans un
/// arbre (`includes_in_tree`).
/// `--rebase` ou `--no-rebase` toujours explicite (`rebase_flag`) : divergent sans réglage, une fusion.
/// Un tirer apporte des fichiers suivis (crochets, inclusions de configuration) jamais approuvés, donc :
/// - toujours `--no-autostash`, `rebase.autoStash` et `merge.autoStash` à `false` (`req.autostash` ignoré) :
///   le `git stash apply` lancé après la mise à jour de l'arbre relirait la configuration apportée ; un arbre
///   sale qui bloque rend `dirty_worktree` ;
/// - `rebase.backend=merge` (le moteur `apply` relirait la configuration dans son `git am`), ni `gc`, ni
///   maintenance, ni `fsmonitor` (`tree_moving`) ; approuvé, les crochets tournent comme au terminal ;
/// - quelle que soit l'issue, l'emplacement relevé à nouveau **avant** de rendre le verrou : une empreinte
///   changée le rend à approuver (`Checkout.git_trust`), et aucune relecture de fond ne lit la nouvelle
///   configuration sous l'ancien relevé.
///
/// Rend le geste relu sous le verrou.
async fn pull(
    ctx: &OpCtx,
    op: &OpHandle,
    ws_id: &str,
    first: &Gesture,
    req: &v1::GitRemoteOp,
    ff_only: bool,
) -> Result<(Gesture, bool), v1::Error> {
    // Seul le `write_lock` de l'espace, même pour un worktree lié qui écrit dans le dossier commun
    // (`refs/remotes/*`, la branche tirée) : limite admise, le verrou commun tenu pendant le réseau
    // bloquerait toute annulation des autres worktrees. Les verrous de référence de git gardent chaque
    // écriture atomique, et annuler compare au sha attendu.
    let (g, lock) = super::lock_gesture(ctx, ws_id, first, Some(op)).await?;
    let n = tree_moving(&g);
    let main = super::undo::checkout_of(ctx, &g.checkout_id)
        .ok()
        .map(|(m, _)| m);
    includes_in_tree(&g.path, main.as_deref(), &g.classified, &n).await?;
    let t = target(&g.path, &n, &req.remote).await?;
    let branch = branch_of(&t)?.to_owned();
    let full = format!("refs/heads/{branch}");
    let rebase = match ff_only {
        true => "--no-rebase",
        false => rebase_flag(&g.path, &n, &branch).await,
    };
    let pending = journal::begin(
        &g.path,
        ws_id,
        OP_PULL,
        journal::label(OP_PULL, ""),
        &[HEAD, &full],
        &n,
    )
    .await?;
    let mut args = vec!["pull", "--no-recurse-submodules", "--no-autostash", rebase];
    if ff_only {
        args.push("--ff-only");
    }
    let mut cmd = GitCmd::new(&g.path, Queue::Interactive, Kind::Net, &args);
    cmd.operands = vec![t.remote.clone().into()];
    // Sans amont sur ce distant : sa branche du même nom.
    if t.merge_here().is_none() {
        cmd.operands.push(full.clone().into());
    }
    n.apply(&mut cmd);
    // Verrou gardé ici, pas rendu à la fin de git : la tâche n'est jamais lâchée avant (`net` attend git
    // même annulé).
    let pulled = net(op, cmd, None, "Tirage").await;
    // Valeurs d'après sous le verrou (`Pending::close`), le tirer réussi seulement.
    let row = match &pulled {
        Ok(_) => pending.close().await,
        Err(_) => Ok(None),
    };
    reclassify(ctx, &g).await;
    drop(lock);
    pulled.map_err(mapped)?;
    let row = row?;
    let journaled = match row {
        Some(_) => {
            // Verrou rendu : la barrière d'abord (comme `commit`).
            let _gate = ctx.writes.enter().await?;
            journal::push(ctx, row).await?
        }
        None => false,
    };
    Ok((g, journaled))
}

/// Neutralisation d'un git qui met HEAD ou l'arbre sur un contenu qui peut venir d'un distant (tirer,
/// opérations de références, annuler) : celle du geste (`Gesture::writes` : aucune approuvé, les crochets
/// tournent comme au terminal, spec §5.2 ; sinon neutralisé, crochets coupés), puis aucun remisage
/// automatique, moteur `merge` du rebase sans fusion recréée ni autre branche déplacée, ni `gc`, ni
/// maintenance, ni `fsmonitor`.
pub(crate) fn tree_moving(g: &Gesture) -> Neutral {
    let mut n = g.writes();
    n.config.extend(tree_set());
    n
}

/// Réglages de tout git qui change l'arbre, crochets à part (`tree_moving`).
pub(crate) fn tree_set() -> Vec<(String, String)> {
    let set = [
        // Décision 8 : conflits à trois versions.
        ("merge.conflictStyle", "diff3"),
        ("rebase.autoStash", "false"),
        ("merge.autoStash", "false"),
        // Le moteur `apply` lance un `git am` enfant, qui relit la configuration après l'arbre changé.
        ("rebase.backend", "merge"),
        // Une fusion recréée lance `git merge`, qui la relit aussi.
        ("rebase.rebaseMerges", "false"),
        // Jamais une branche hors du journal déplacée par un rebase.
        ("rebase.updateRefs", "false"),
        // Un sous-module n'est jamais extrait, réinitialisé ni récupéré par le geste du parent : ses
        // fichiers modifiés restent (un `submodule.recurse=true` de l'utilisateur les écraserait).
        ("submodule.recurse", "false"),
        ("fetch.recurseSubmodules", "false"),
        ("gc.auto", "0"),
        ("maintenance.auto", "false"),
        ("core.fsmonitor", "false"),
    ];
    set.map(|(k, v)| (k.to_owned(), v.to_owned())).to_vec()
}

/// Relève de nouveau l'espace de `g` et son checkout principal (le relevé du principal est retenu et
/// l'instantané republié s'il change). Un worktree lié resté à approuver est montré aussitôt
/// (`Scm::pulled`), pas au geste suivant.
pub(crate) async fn reclassify(ctx: &OpCtx, g: &Gesture) {
    let main = super::undo::checkout_of(ctx, &g.checkout_id)
        .ok()
        .map(|(m, _)| m);
    let main = main.filter(|m| path_key(m) != path_key(&g.path));
    let linked = main.is_some();
    let paths = std::iter::once(g.path.clone()).chain(main);
    for (i, path) in paths.enumerate() {
        let read = super::located(
            &ctx.projects,
            path,
            g.checkout_id.clone(),
            Queue::Interactive,
        );
        match read.await {
            Ok(r) if i == 0 && linked => ctx.projects.scm.pulled(&ctx.projects, &r),
            Ok(_) => {}
            Err(e) => tracing::debug!(code = %e.code, "relevé après un tirer : {}", e.message),
        }
    }
}

/// `push` sous le `write_lock`, toujours `refs/heads/<b>` vers le même nom, `--no-follow-tags` : ni
/// `push.default`, ni `remote.<n>.push`, ni `remote.<n>.mirror`, ni `push.followTags` du dépôt ne
/// choisissent ce qui part. Amont d'un autre nom sur ce distant : refus (`same_name`), sauf publier, qui
/// pousse sous le même nom. Sans amont du tout, ou publier : `--set-upstream`. Forcer :
/// `--force-with-lease --force-if-includes`, jamais `--force` (la récupération d'arrière-plan rend le bail
/// seul dangereux, décision 9).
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
    let branch = branch_of(&t)?;
    let publish = req.kind() == v1::GitRemoteKind::Publish;
    if !publish {
        same_name(&t, branch)?;
    }
    let full = format!("refs/heads/{branch}");
    let refspec = format!("{full}:{full}");
    let mut args = vec!["push", "--no-recurse-submodules", "--no-follow-tags"];
    if req.force {
        args.extend(["--force-with-lease", "--force-if-includes"]);
    }
    if publish || t.upstream.is_none() {
        args.push("--set-upstream");
    }
    let cmd = push_cmd(&g.path, &n, &t.remote, refspec, &args);
    net(op, cmd, Some(lock), "Envoi")
        .await
        .map(drop)
        .map_err(mapped)
}

/// `git <args> -- <remote> <refspec>`, neutralisé par `n`, puis (après la neutralisation : la configuration
/// du dépôt ne pousse jamais plus que la branche) `mirror`, `push.default` et `push.followTags` forcés.
/// Seule construction d'un envoi : `push` et `push_pinned` ne peuvent pas diverger.
fn push_cmd(ws: &Path, n: &Neutral, remote: &str, refspec: String, args: &[&str]) -> GitCmd {
    let mut cmd = GitCmd::new(ws, Queue::Interactive, Kind::Net, args);
    cmd.operands = vec![remote.to_owned().into(), refspec.into()];
    n.apply(&mut cmd);
    cmd.config.extend([
        (format!("remote.{remote}.mirror"), "false".to_owned()),
        ("push.default".to_owned(), "nothing".to_owned()),
        ("push.followTags".to_owned(), "false".to_owned()),
    ]);
    cmd
}

/// URL d'envoi de `remote` telles que git les utiliserait (`pushurl`, plusieurs `url`, `insteadOf` et
/// `pushInsteadOf` appliqués), configuration neutralisée par `n`.
pub(crate) async fn push_urls(
    ws: &Path,
    n: &Neutral,
    remote: &str,
) -> Result<Vec<String>, v1::Error> {
    if remote.starts_with('-') {
        return Err(err("invalid_argument", "remote refused"));
    }
    let out = read(ws, &["remote", "get-url", "--push", "--all", remote], n).await?;
    Ok(out.lines().map(str::to_owned).collect())
}

/// Envoi d'un commit confirmé (`forge::create`) : `sha` sur `refs/heads/<branch>` de `remote`.
pub(crate) struct Pinned<'a> {
    pub workspace_id: &'a str,
    pub remote: &'a str,
    pub branch: &'a str,
    pub sha: &'a str,
    /// Seule URL d'envoi de `remote` confirmée (`push_urls`) : relue sous le verrou, un écart est
    /// `forge_moved`.
    pub push_url: &'a str,
    /// Sans amont : `branch.<b>.remote` et `branch.<b>.merge` posés après l'envoi.
    pub set_upstream: bool,
}

/// Pousse exactement `pin.sha` vers `refs/heads/<pin.branch>` dans l'opération `op` (ouverte par
/// l'appelant). Sous le verrou d'écriture, juste avant l'envoi : branche extraite et HEAD revérifiés, un
/// écart est `forge_moved` (rien envoyé). Même configuration neutralisée que `push`, jamais forcé.
pub(crate) async fn push_pinned(
    ctx: &OpCtx,
    op: &OpHandle,
    pin: &Pinned<'_>,
    first: Gesture,
) -> Result<(), v1::Error> {
    let done = async {
        let (g, lock) = super::lock_gesture(ctx, pin.workspace_id, &first, Some(op)).await?;
        let n = g.writes();
        let t = target(&g.path, &n, pin.remote).await?;
        let head = read(&g.path, &["rev-parse", "--verify", "HEAD^{commit}"], &n).await?;
        if branch_of(&t)? != pin.branch || !head.eq_ignore_ascii_case(pin.sha) {
            return Err(err(
                "forge_moved",
                "branch or commit changed before the push",
            ));
        }
        same_name(&t, pin.branch)?;
        // Destination relue sous le verrou : un `remote set-url` (ou `pushurl`, `insteadOf`) depuis la
        // confirmation enverrait ailleurs.
        if push_urls(&g.path, &n, &t.remote).await? != [pin.push_url] {
            return Err(err(
                "forge_moved",
                "push destination changed before the push",
            ));
        }
        let refspec = format!("{}:refs/heads/{}", pin.sha, pin.branch);
        let args = ["push", "--no-recurse-submodules", "--no-follow-tags"];
        let cmd = push_cmd(&g.path, &n, &t.remote, refspec, &args);
        // Annulée avant le lancement : rien n'est parti, `cancelled` tel quel (pas « incertain »). Aucun
        // point d'attente jusqu'à celui de `net` : la fenêtre restante est celle d'un autre fil.
        op.check()?;
        match net(op, cmd, Some(lock), "Envoi").await {
            Ok(_) => {}
            // Annulé pendant git, attendu jusqu'à sa fin : l'envoi a pu aboutir.
            Err(e) if e.code == "cancelled" => {
                return Err(err(
                    "forge_uncertain",
                    "push interrupted: the branch may have reached the remote",
                ));
            }
            Err(e) => return Err(mapped(e)),
        }
        if pin.set_upstream {
            // Un sha source ne pose pas d'amont (`--set-upstream`) : posé ici, sous le verrou repris.
            // L'envoi a eu lieu : un échec ici est noté, jamais celui de l'opération.
            if let Err(e) = set_upstream(ctx, op, &g.path, &n, &t.remote, pin.branch).await {
                tracing::warn!(code = %e.code, "amont non posé après l'envoi : {}", e.message);
            }
        }
        Ok(())
    }
    .await;
    ctx.projects.scm.gesture_done(pin.workspace_id);
    if done.is_ok()
        && let Ok((_, project)) = super::undo::checkout_of(ctx, &first.checkout_id)
    {
        let forge = crate::forge::exec::forge();
        forge.after_push(&project, forge.now());
    }
    done
}

/// `branch.<b>.remote` / `.merge` de `branch`, sous le verrou d'écriture.
async fn set_upstream(
    ctx: &OpCtx,
    op: &OpHandle,
    ws: &Path,
    n: &Neutral,
    remote: &str,
    branch: &str,
) -> Result<(), v1::Error> {
    let lock = super::wait_write_lock(ctx, ws, Some(op)).await?;
    let merge = format!("refs/heads/{branch}");
    for (key, value) in [("remote", remote), ("merge", merge.as_str())] {
        let key = format!("branch.{branch}.{key}");
        let mut cmd = GitCmd::new(ws, Queue::Interactive, Kind::Write, &["config"]);
        cmd.operands = vec![key.into(), value.into()];
        n.apply(&mut cmd);
        cmd.run(None, |_| {}).await?;
    }
    drop(lock);
    Ok(())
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
pub(crate) async fn read(ws: &Path, args: &[&str], n: &Neutral) -> Result<String, v1::Error> {
    let mut cmd = GitCmd::new(ws, Queue::Interactive, Kind::Read(GIT_TIMEOUT), args);
    n.apply(&mut cmd);
    let out = cmd.run(None, |_| {}).await?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Inclusion jugée lien par lien (B1, B2) : arbre principal `arbre` (dossier git `arbre/.git`), arbre lié
    /// `lie`, `dehors` hors de tout arbre. Chaque lien rencontré est jugé au dossier qui le porte (le dossier
    /// git l'exempte, un arbre le refuse), puis la cible résolue.
    #[cfg(unix)]
    #[test]
    fn include_walk_judges_every_hop() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(dir.path()).unwrap();
        let (tree, lie, out) = (base.join("arbre"), base.join("lie"), base.join("dehors"));
        for d in [
            tree.join(".git"),
            tree.join("dir"),
            lie.join("sub"),
            out.join("d"),
        ] {
            std::fs::create_dir_all(d).unwrap();
        }
        for f in [
            out.join("real.cfg"),
            out.join("d/x.cfg"),
            tree.join("f.cfg"),
        ] {
            std::fs::write(f, "[core]\n\tabbrev = 12\n").unwrap();
        }
        let roots = [identity(&tree).unwrap(), identity(&lie).unwrap()];
        let git_dir = identity(&tree.join(".git")).unwrap();
        symlink(out.join("real.cfg"), tree.join("trk.cfg")).unwrap();
        symlink(out.join("d"), tree.join("trkdir")).unwrap();
        symlink(tree.join("trk.cfg"), out.join("hop")).unwrap();
        symlink("../arbre/trk.cfg", out.join("rel")).unwrap();
        symlink(out.join("real.cfg"), lie.join("lk")).unwrap();
        symlink(out.join("real.cfg"), tree.join(".git/l")).unwrap();
        symlink(tree.join("f.cfg"), tree.join(".git/g")).unwrap();
        for i in 0..41 {
            symlink(out.join(format!("c{}", i + 1)), out.join(format!("c{i}"))).unwrap();
        }
        symlink(out.join("real.cfg"), out.join("c41")).unwrap();
        symlink(out.join("x2"), out.join("x1")).unwrap();
        symlink(out.join("x1"), out.join("x2")).unwrap();
        symlink(out.join("b"), out.join("a")).unwrap();
        symlink(out.join("real.cfg"), out.join("b")).unwrap();
        symlink(tree.join("sub"), out.join("m")).unwrap();
        symlink("/dev/fd", out.join("fd")).unwrap();
        symlink(tree.join("dir"), out.join("L")).unwrap();
        let cases: [(&str, std::path::PathBuf, bool); 19] = [
            (
                "a lien de fichier dans l'arbre",
                tree.join("trk.cfg"),
                false,
            ),
            (
                "b lien de dossier dans l'arbre",
                tree.join("trkdir/x.cfg"),
                false,
            ),
            (
                "b' le même, fichier absent",
                tree.join("trkdir/absent.cfg"),
                false,
            ),
            ("c chaîne par l'arbre", out.join("hop"), false),
            ("d chaîne relative par l'arbre", out.join("rel"), false),
            ("e lien dans un arbre lié", lie.join("lk"), false),
            ("f lien dans .git vers dehors", tree.join(".git/l"), true),
            ("g lien dans .git vers l'arbre", tree.join(".git/g"), false),
            ("h chaîne de 41 liens", out.join("c0"), false),
            ("h' boucle", out.join("x1"), false),
            ("i chaîne hors des arbres", out.join("a"), true),
            ("j .. sous un saut absent", out.join("m/../x.cfg"), false),
            ("/dev/fd par un lien", out.join("fd/0"), false),
            ("fichier hors des arbres", out.join("real.cfg"), true),
            (
                "C1 .. quitte un dossier de l'arbre",
                tree.join("dir/../../dehors/real.cfg"),
                false,
            ),
            (
                "C1 .. quitte le dossier git",
                tree.join(".git/../../dehors/real.cfg"),
                true,
            ),
            (
                "C1 .. quitte la racine",
                tree.join("../dehors/real.cfg"),
                true,
            ),
            (
                "C1 .. quitte un dossier du lié",
                lie.join("sub/../../dehors/real.cfg"),
                false,
            ),
            (
                "C1 .. dans un lien développé",
                out.join("L/../../../dehors/real.cfg"),
                false,
            ),
        ];
        for (name, target, ok) in cases {
            let got = target_in_tree(&target, &roots, git_dir);
            assert_eq!(got.is_ok(), ok, "{name} : {got:?}");
        }
    }

    /// Racine d'arbre imbriquée dans une autre (worktree lié `arbre/lie`) : quitter `lie` par `..` reste
    /// dans `arbre`, refusé ; quitter `arbre` lui-même passe.
    #[cfg(unix)]
    #[test]
    fn nested_root_left_by_dotdot_refused() {
        let dir = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(dir.path()).unwrap();
        let (tree, out) = (base.join("arbre"), base.join("dehors"));
        let lie = tree.join("lie");
        for d in [tree.join(".git"), lie.clone(), out.clone()] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(out.join("real.cfg"), "[core]\n\tabbrev = 12\n").unwrap();
        let roots = [identity(&tree).unwrap(), identity(&lie).unwrap()];
        let git_dir = identity(&tree.join(".git")).unwrap();
        let nested = target_in_tree(&lie.join("../../dehors/real.cfg"), &roots, git_dir);
        assert!(nested.is_err(), "{nested:?}");
        let top = target_in_tree(&tree.join("../dehors/real.cfg"), &roots, git_dir);
        assert!(top.is_ok(), "{top:?}");
    }

    /// B2 : `/proc/self/cwd` par un lien, résolu par le démon dans son propre contexte : refusé.
    #[cfg(target_os = "linux")]
    #[test]
    fn include_walk_refuses_proc_hop() {
        let dir = tempfile::tempdir().unwrap();
        let out = std::fs::canonicalize(dir.path()).unwrap();
        std::os::unix::fs::symlink("/proc/self/cwd", out.join("l")).unwrap();
        let root = identity(&out).unwrap();
        let got = target_in_tree(&out.join("l/x.cfg"), &[], root);
        assert!(got.is_err(), "{got:?}");
    }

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
