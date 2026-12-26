//! Opérations de références (spec §5.12) : extraire, branches, tags, stash, réinitialiser, fusionner,
//! rebaser, cherry-pick, revert, continuer, abandonner, passer. Opération longue `git-ref`, journalisée
//! (sauf continuer, abandonner, passer). HEAD ou l'arbre peuvent aller sur un contenu récupéré : modèle du
//! tirer (`remote::tree_moving`, `tree_gate`, relevé refait sous le verrou).

use std::ffi::OsString;
use std::path::Path;

use nyris_protocol::v1;

use super::Gesture;
use super::admission::Queue;
use super::config::Neutral;
use super::exec::{GitCmd, Kind};
use super::journal::{self, HEAD, Pending};
use super::journal::{
    OP_BRANCH_CREATE, OP_BRANCH_DELETE, OP_BRANCH_RENAME, OP_CHECKOUT, OP_CHERRY_PICK, OP_MERGE,
    OP_REBASE, OP_RESET, OP_RESET_HARD, OP_REVERT, OP_STASH_APPLY, OP_STASH_DROP, OP_STASH_POP,
    OP_STASH_PUSH, OP_TAG_CREATE, OP_TAG_DELETE,
};
use super::remote::read;
use crate::projects::err;
use crate::projects::git::{self, GIT_TIMEOUT};
use crate::projects::operations::{self, OpCtx, OpHandle};

/// Sorte d'opération (`ProjectSnapshot.operations`).
pub(crate) const GIT_REF: &str = "git-ref";

fn bad(message: &str) -> v1::Error {
    err("invalid_argument", message)
}

/// `value` venu du client (`field`), sûr à passer à git : vide → `None` ; `-` en tête (une option) ou
/// caractère de contrôle : refus.
fn optional<'a>(field: &str, value: &'a str) -> Result<Option<&'a str>, v1::Error> {
    if value.is_empty() {
        return Ok(None);
    }
    if value.starts_with('-') || value.chars().any(char::is_control) {
        return Err(err(
            "invalid_argument",
            format!("invalid {field} {value:?}"),
        ));
    }
    Ok(Some(value))
}

/// `optional`, exigé.
fn operand<'a>(field: &str, value: &'a str) -> Result<&'a str, v1::Error> {
    optional(field, value)?.ok_or_else(|| bad(&format!("missing {field}")))
}

/// Stash `name` (`stash@{n}`, vide : `stash@{0}`) et son rang ; rien d'autre (pas une révision libre).
fn stash_entry(name: &str) -> Result<(&str, u32), v1::Error> {
    if name.is_empty() {
        return Ok(("stash@{0}", 0));
    }
    let digits = name
        .strip_prefix("stash@{")
        .and_then(|r| r.strip_suffix('}'));
    let rank = digits
        .filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|d| d.parse().ok());
    match rank {
        Some(rank) => Ok((name, rank)),
        None => Err(err("invalid_argument", format!("invalid stash {name:?}"))),
    }
}

/// argv de `req` (pur) : noms et cibles après `--` (la cible de `reset` avant un `--` final : après, ce
/// serait un chemin) ; vides quand exigés, ou commençant par `-` : `invalid_argument`. `operation` :
/// opération en cours (`status::detect_operation`), que continuer, abandonner et passer mènent.
// ponytail: `stash pop`/`drop` du seul `stash@{0}` : le journal note `refs/stash`, la tête ; noter le sha
// du stash retiré pour en permettre un autre.
pub(crate) fn ref_args(
    req: &v1::GitRefOp,
    operation: Option<&str>,
) -> Result<Vec<OsString>, v1::Error> {
    use v1::GitRefKind as K;
    let name = || operand("name", &req.name);
    let target = || optional("target", &req.target);
    let needed = || operand("target", &req.target);
    let message = (!req.message.is_empty()).then_some(req.message.as_str());
    let args: Vec<&str> = match req.kind() {
        K::Checkout => match (optional("name", &req.name)?, target()?) {
            (Some(n), _) => vec!["switch", "--no-guess", "--", n],
            (None, Some(t)) => vec!["switch", "--detach", "--", t],
            (None, None) => return Err(bad("missing name")),
        },
        K::BranchCreate => {
            let (n, t) = (name()?, target()?);
            match (req.checkout, t) {
                (true, None) => vec!["switch", "-c", n],
                (true, Some(t)) => vec!["switch", "-c", n, "--", t],
                (false, t) => [&["branch", "--", n][..], t.as_slice()].concat(),
            }
        }
        K::BranchRename => {
            let new = operand("new_name", &req.new_name)?;
            vec!["branch", "-m", "--", name()?, new]
        }
        K::BranchDelete => {
            let flag = if req.force { "-D" } else { "-d" };
            vec!["branch", flag, "--", name()?]
        }
        K::TagCreate => {
            let (n, t) = (name()?, target()?);
            let mut args = vec!["tag"];
            if let Some(m) = message {
                args.extend(["-a", "-m", m]);
            }
            args.extend(["--", n]);
            args.extend(t);
            args
        }
        K::TagDelete => vec!["tag", "-d", "--", name()?],
        K::StashPush => {
            let mut args = vec!["stash", "push"];
            if let Some(m) = message {
                args.extend(["-m", m]);
            }
            args
        }
        kind @ (K::StashApply | K::StashPop | K::StashDrop) => {
            let (entry, rank) = stash_entry(&req.name)?;
            let verb = match kind {
                K::StashApply => "apply",
                K::StashPop => "pop",
                _ => "drop",
            };
            if rank != 0 && verb != "apply" {
                return Err(bad(
                    "only the latest stash (stash@{0}) can be popped or dropped",
                ));
            }
            vec!["stash", verb, "--", entry]
        }
        kind @ (K::ResetSoft | K::ResetMixed | K::ResetHard | K::ResetKeep) => {
            let mode = match kind {
                K::ResetSoft => "--soft",
                K::ResetMixed => "--mixed",
                K::ResetHard => "--hard",
                _ => "--keep",
            };
            vec!["reset", mode, target()?.unwrap_or("HEAD"), "--"]
        }
        K::Merge => vec!["merge", "--no-edit", "--", needed()?],
        K::Rebase => vec!["rebase", "--", needed()?],
        K::CherryPick => vec!["cherry-pick", "--no-edit", "--", needed()?],
        K::Revert => vec!["revert", "--no-edit", "--", needed()?],
        kind @ (K::Continue | K::Abort | K::Skip) => {
            let program = match operation {
                Some("merge") => "merge",
                Some("rebase") => "rebase",
                Some("cherry_pick") => "cherry-pick",
                Some("revert") => "revert",
                Some(other) => {
                    return Err(err(
                        "invalid_argument",
                        format!("{other} in progress: use a terminal"),
                    ));
                }
                None => return Err(bad("no operation in progress")),
            };
            match (kind, program) {
                (K::Continue, "merge") => vec!["commit", "--no-edit"],
                (K::Continue, p) => vec![p, "--continue"],
                (K::Skip, "merge") => return Err(bad("a merge cannot be skipped")),
                (K::Skip, p) => vec![p, "--skip"],
                (_, p) => vec![p, "--abort"],
            }
        }
        K::Unspecified => return Err(bad("unknown ref operation")),
    };
    Ok(args.into_iter().map(OsString::from).collect())
}

/// Sorte du journal de `kind` ; continuer, abandonner, passer : aucune.
fn journal_of(kind: v1::GitRefKind) -> Option<&'static str> {
    use v1::GitRefKind as K;
    Some(match kind {
        K::Checkout => OP_CHECKOUT,
        K::BranchCreate => OP_BRANCH_CREATE,
        K::BranchRename => OP_BRANCH_RENAME,
        K::BranchDelete => OP_BRANCH_DELETE,
        K::TagCreate => OP_TAG_CREATE,
        K::TagDelete => OP_TAG_DELETE,
        K::StashPush => OP_STASH_PUSH,
        K::StashApply => OP_STASH_APPLY,
        K::StashPop => OP_STASH_POP,
        K::StashDrop => OP_STASH_DROP,
        K::ResetHard => OP_RESET_HARD,
        K::ResetSoft | K::ResetMixed | K::ResetKeep => OP_RESET,
        K::Merge => OP_MERGE,
        K::Rebase => OP_REBASE,
        K::CherryPick => OP_CHERRY_PICK,
        K::Revert => OP_REVERT,
        K::Continue | K::Abort | K::Skip | K::Unspecified => return None,
    })
}

/// Libellé de l'opération (français, comme le journal) ; cherry-pick et revert : sha de la cible.
async fn label_of(req: &v1::GitRefOp, g: &Gesture) -> String {
    use v1::GitRefKind as K;
    let kind = req.kind();
    let Some(op) = journal_of(kind) else {
        return match kind {
            K::Continue => "Continuer",
            K::Abort => "Abandonner",
            _ => "Passer",
        }
        .into();
    };
    let detail = match kind {
        K::Checkout if req.name.is_empty() => req.target.clone(),
        K::ResetSoft => "soft".into(),
        K::ResetMixed => "mixed".into(),
        K::ResetKeep => "keep".into(),
        K::Merge | K::Rebase => req.target.clone(),
        K::CherryPick | K::Revert => {
            let commit = format!("{}^{{commit}}", req.target);
            let args = ["rev-parse", "--verify", "-q", "--end-of-options", &commit];
            let sha = read(&g.path, &args, &g.writes()).await;
            sha.unwrap_or_else(|_| req.target.clone())
        }
        _ => req.name.clone(),
    };
    journal::label(op, &detail)
}

/// Références que `req` déplace (`HEAD` : son nom symbolique) ; `branch` : branche extraite.
fn refs_of(req: &v1::GitRefOp, branch: Option<&str>) -> Vec<String> {
    use v1::GitRefKind as K;
    let head = || HEAD.to_owned();
    let heads = |n: &str| format!("refs/heads/{n}");
    match req.kind() {
        K::Checkout => vec![head()],
        K::BranchCreate if req.checkout => vec![heads(&req.name), head()],
        K::BranchCreate | K::BranchDelete => vec![heads(&req.name)],
        K::BranchRename => vec![heads(&req.name), heads(&req.new_name)],
        K::TagCreate | K::TagDelete => vec![format!("refs/tags/{}", req.name)],
        K::StashPush | K::StashPop | K::StashDrop => vec!["refs/stash".into()],
        K::StashApply => Vec::new(),
        _ => std::iter::once(head())
            .chain(branch.map(str::to_owned))
            .collect(),
    }
}

/// Chemins de `ws` listés par `args` (`-z`) ; un nom non UTF-8 refuse (jamais un chemin approché).
async fn names(ws: &Path, args: &[&str], n: &Neutral) -> Result<Vec<String>, v1::Error> {
    let mut cmd = GitCmd::new(ws, Queue::Interactive, Kind::Read(GIT_TIMEOUT), args);
    n.apply(&mut cmd);
    let out = cmd.run(None, |_| {}).await?.stdout;
    out.split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| {
            String::from_utf8(p.to_vec()).map_err(|_| err("io", "non-UTF-8 path in the snapshot"))
        })
        .collect()
}

/// Chemins à prendre en instantané avant `req` (réinitialisation dure, application ou restauration d'un
/// stash) : fichiers suivis modifiés (index ou disque), plus ceux que l'écriture apporte : non suivis
/// qu'une réinitialisation dure écrase sans rien dire (ajoutés par la cible), chemins du stash.
async fn snapshot_paths(
    req: &v1::GitRefOp,
    ws: &Path,
    n: &Neutral,
) -> Result<Vec<String>, v1::Error> {
    use v1::GitRefKind as K;
    let diff = [
        "diff",
        "--name-only",
        "-z",
        "--no-renames",
        "--ignore-submodules=all",
    ];
    let more = match req.kind() {
        K::ResetHard => {
            let target = req.target.as_str();
            let target = if target.is_empty() { "HEAD" } else { target };
            let args = [&diff[..], &["--diff-filter=A", "HEAD", target, "--"]].concat();
            let added = names(ws, &args, n).await?;
            added
                .into_iter()
                .filter(|p| std::fs::symlink_metadata(ws.join(p)).is_ok())
                .collect()
        }
        K::StashApply | K::StashPop => {
            let (entry, _) = stash_entry(&req.name)?;
            let args = [
                "stash",
                "show",
                "--include-untracked",
                "--name-only",
                "-z",
                "--no-renames",
                entry,
            ];
            names(ws, &args, n).await?
        }
        _ => return Ok(Vec::new()),
    };
    let mut paths = names(ws, &[&diff[..], &["HEAD", "--"]].concat(), n).await?;
    for p in more {
        if !paths.contains(&p) {
            paths.push(p);
        }
    }
    Ok(paths)
}

/// Une entrée d'index en conflit (`ls-files -u`).
async fn unmerged(ws: &Path, n: &Neutral) -> Result<bool, v1::Error> {
    Ok(!read(ws, &["ls-files", "-u", "-z"], n).await?.is_empty())
}

/// Refus avant tout git qui met HEAD ou l'arbre sur un contenu venu d'ailleurs (opération de références,
/// annulation) : une inclusion de configuration résolue dans un arbre (`remote::includes_in_tree`) →
/// `include_in_tree` ; un programme de la configuration dans un arbre → `use_terminal`.
pub(crate) async fn tree_gate(ctx: &OpCtx, g: &Gesture, n: &Neutral) -> Result<(), v1::Error> {
    let main = super::undo::checkout_of(ctx, &g.checkout_id)
        .ok()
        .map(|(m, _)| m);
    let checked = super::remote::includes_in_tree(&g.path, main.as_deref(), &g.classified, n, true);
    checked.await.map_err(|e| match e.code.as_str() {
        "pull_include_in_tree" => err("include_in_tree", e.message),
        _ => e,
    })
}

/// Plafond d'un fichier d'état lu par `todo_gate`.
const STATE_MAX: u64 = 1 << 20;

/// Fichier d'état de git (`path`), lu sans suivre de lien ni attendre une FIFO, fichier ordinaire en UTF-8,
/// `STATE_MAX` octets au plus. `Ok(None)` : absent.
fn state_file(path: &Path) -> Result<Option<String>, String> {
    use std::io::Read;
    let failed = |why: String| format!("{}: {why}", path.display());
    let mut open = std::fs::OpenOptions::new();
    open.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        open.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    let file = match open.open(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(failed(e.to_string())),
        Ok(file) => file,
    };
    if !file
        .metadata()
        .map_err(|e| failed(e.to_string()))?
        .is_file()
    {
        return Err(failed("not a regular file".into()));
    }
    let mut buf = Vec::new();
    let read = file.take(STATE_MAX + 1).read_to_end(&mut buf);
    read.map_err(|e| failed(e.to_string()))?;
    if buf.len() as u64 > STATE_MAX {
        return Err(failed("too large".into()));
    }
    String::from_utf8(buf)
        .map(Some)
        .map_err(|_| failed("not UTF-8".into()))
}

/// Avant `--continue` ou `--skip` : git mènerait la liste restante (`rebase-merge/git-rebase-todo`,
/// `sequencer/todo`) que Nyris n'a jamais montrée. Seuls les verbes qui ne lancent rien passent (`exec`,
/// `merge`, `label`, `reset`, `update-ref` refusés, comme toute ligne inconnue), et aucune stratégie de
/// fusion choisie hors de Nyris (un `git-merge-<nom>`). Sinon `use_terminal`. `operation` : celle en cours.
fn todo_gate(ws: &Path, operation: Option<&str>) -> Result<(), v1::Error> {
    const REBASE: &[&str] = &[
        "pick", "p", "reword", "r", "edit", "e", "squash", "s", "fixup", "f", "drop", "d", "noop",
        "break", "b",
    ];
    const SEQUENCER: &[&str] = &["pick", "p", "revert"];
    const STRATEGIES: &[&str] = &["ort", "recursive"];
    let Some(git_dir) = super::status::git_dir(ws) else {
        return Ok(());
    };
    let (dir, todo, verbs) = match operation {
        Some("rebase") => (git_dir.join("rebase-merge"), "git-rebase-todo", REBASE),
        Some("cherry_pick" | "revert") => (git_dir.join("sequencer"), "todo", SEQUENCER),
        _ => return Ok(()),
    };
    let refused = |why: String| {
        err(
            "use_terminal",
            format!("operation started outside Nyris: {why}"),
        )
    };
    match std::fs::symlink_metadata(&dir) {
        // `rebase --apply` (aucune commande), un seul commit choisi ou inversé.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(refused(format!("{}: {e}", dir.display()))),
        Ok(m) if !m.is_dir() => {
            return Err(refused(format!("{} is not a directory", dir.display())));
        }
        Ok(_) => {}
    }
    let text = |name: &str| state_file(&dir.join(name)).map_err(refused);
    for line in text(todo)?.unwrap_or_default().lines() {
        let line = line.trim();
        let verb = line.split_ascii_whitespace().next().unwrap_or_default();
        if !line.is_empty() && !line.starts_with('#') && !verbs.contains(&verb) {
            return Err(refused(format!("'{verb}' in the todo list")));
        }
    }
    let custom = |s: &str| !STRATEGIES.contains(&s.trim());
    if let Some(s) = text("strategy")?.filter(|s| custom(s)) {
        return Err(refused(format!("merge strategy '{}'", s.trim())));
    }
    if text("strategy_opts")?.is_some_and(|s| !s.trim().is_empty()) {
        return Err(refused("merge strategy options".into()));
    }
    // `sequencer/opts`, format de configuration : `strategy = <nom>`.
    for line in text("opts")?.unwrap_or_default().lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("strategy") && custom(value) {
            return Err(refused(format!("merge strategy '{}'", value.trim())));
        }
    }
    Ok(())
}

/// `GitRefOp` : refus immédiats (sorte, noms, approbation), puis l'opération `git-ref` dans sa propre
/// tâche ; `OperationStarted`.
pub(crate) async fn ref_op(
    ctx: &OpCtx,
    req: v1::GitRefOp,
) -> Result<v1::response::Result, v1::Error> {
    use v1::GitRefKind as K;
    match req.kind() {
        K::Unspecified => return Err(bad("unknown ref operation")),
        K::Continue | K::Abort | K::Skip => {}
        _ => drop(ref_args(&req, None)?),
    }
    let ws_id = req.workspace_id.clone();
    let first = super::gesture_guard(ctx, &ws_id).await?;
    let (_, project_id) = super::undo::checkout_of(ctx, &first.checkout_id)?;
    let label = label_of(&req, &first).await;
    let op = operations::start(
        &ctx.projects,
        v1::Operation {
            kind: GIT_REF.into(),
            project_id: project_id.clone(),
            workspace_id: ws_id.clone(),
            label: label.clone(),
            ..Default::default()
        },
    )?;
    let started = v1::OperationStarted {
        op_id: op.op_id.clone(),
    };
    let ctx = ctx.clone();
    // Hors de la requête, qui tient la barrière d'écriture.
    tokio::spawn(async move {
        let outcome = ran(&ctx, &op, &req, first, label).await;
        ctx.projects.scm.gesture_done(&ws_id);
        if let Err(e) = &outcome {
            tracing::warn!(op = %op.op_id, code = %e.code, "git-ref : {}", e.message);
        }
        op.done(outcome.map(|()| v1::OperationResult {
            project_id,
            workspace_id: ws_id,
            ..Default::default()
        }));
    });
    Ok(v1::response::Result::OperationStarted(started))
}

/// `req` sous le `write_lock` de l'espace ; relevé refait avant de le rendre, quelle que soit l'issue ;
/// puis la ligne du journal, sous la barrière d'écriture (verrou rendu d'abord, comme `commit`).
async fn ran(
    ctx: &OpCtx,
    op: &OpHandle,
    req: &v1::GitRefOp,
    first: Gesture,
    label: String,
) -> Result<(), v1::Error> {
    let (g, lock) = super::lock_gesture(ctx, &req.workspace_id, &first, Some(op)).await?;
    let out = locked(op, ctx, req, &g, label).await;
    super::remote::reclassify(ctx, &g).await;
    drop(lock);
    if let Some(pending) = out? {
        let _gate = ctx.writes.enter().await?;
        pending.finish(ctx).await?;
    }
    Ok(())
}

/// Sous le verrou : verrou du dossier commun (branches, tags, `refs/stash` partagés), `tree_gate`,
/// opération en cours (seuls continuer, abandonner, passer la mènent), journal et instantané, puis git
/// (`Kind::Long`, sans éditeur, mené à sa fin : ni réseau ni crochet). Un conflit laissé (entrées `-u`
/// apparues ; pour passer, toujours là) : succès, le statut relu montre le bandeau ; seuls l'application et
/// la restauration d'un stash sont alors journalisées (la restauration en conflit garde son stash : une
/// application). Rend la ligne à finir.
async fn locked(
    op: &OpHandle,
    ctx: &OpCtx,
    req: &v1::GitRefOp,
    g: &Gesture,
    label: String,
) -> Result<Option<Pending>, v1::Error> {
    use v1::GitRefKind as K;
    let (kind, ws) = (req.kind(), g.path.as_path());
    let n = super::remote::tree_moving(g);
    let _common = op.or_cancelled(git::common_lock(ws, &n.env())).await??;
    tree_gate(ctx, g, &n).await?;
    let state = super::commit::operation(ws).await?;
    let step = matches!(kind, K::Continue | K::Abort | K::Skip);
    if !step && state.is_some() {
        return Err(err(
            "conflicts",
            "an operation is in progress: continue or abort it first",
        ));
    }
    let args = ref_args(req, state.as_deref())?;
    if matches!(kind, K::Continue | K::Skip) {
        todo_gate(ws, state.as_deref())?;
    }
    let conflicted = unmerged(ws, &n).await?;
    let mut pending = None;
    if let Some(j) = journal_of(kind) {
        let branch = read(ws, &["symbolic-ref", "-q", "HEAD"], &n).await.ok();
        let refs = refs_of(req, branch.as_deref().filter(|b| !b.is_empty()));
        let refs: Vec<&str> = refs.iter().map(String::as_str).collect();
        let mut p = journal::begin(ws, &req.workspace_id, j, label.clone(), &refs, &n).await?;
        let paths = snapshot_paths(req, ws, &n).await?;
        if !paths.is_empty() {
            p = p.with_snapshot(super::snapshot::take(ws, &paths, &n).await?);
        }
        pending = Some(p);
    }
    let mut cmd = GitCmd::new(ws, Queue::Interactive, Kind::Long, &[]);
    cmd.args = args;
    // Continuer ouvrirait l'éditeur du message ; aucun autre git d'ici n'en a besoin.
    cmd.env.push(("GIT_EDITOR".into(), "true".into()));
    n.apply(&mut cmd);
    op.check()?;
    op.progress(&label, None, "");
    // Annuler tue git (`Kind::Long`) : un git bloqué (signature attendant sa phrase secrète) ne garde
    // jamais les verrous ; le relevé est refait par `ran` avant de les rendre.
    let run = cmd.run(None, |line| op.progress(&label, None, line));
    let Err(e) = op.or_cancelled(run).await? else {
        return Ok(pending);
    };
    let left = unmerged(ws, &n).await.unwrap_or(false) && (!conflicted || kind == K::Skip);
    if !left {
        return Err(e);
    }
    Ok(match kind {
        K::StashApply => pending,
        K::StashPop => {
            pending.map(|p| p.journaled_as(OP_STASH_APPLY, journal::label(OP_STASH_APPLY, "")))
        }
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use v1::GitRefKind as K;

    fn req(kind: K, name: &str, target: &str) -> v1::GitRefOp {
        v1::GitRefOp {
            kind: kind.into(),
            name: name.into(),
            target: target.into(),
            ..Default::default()
        }
    }

    fn argv(req: &v1::GitRefOp, operation: Option<&str>) -> Vec<String> {
        let args = ref_args(req, operation).unwrap_or_else(|e| panic!("{req:?} : {e:?}"));
        args.iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    fn refused(req: &v1::GitRefOp, operation: Option<&str>) {
        let e = ref_args(req, operation).unwrap_err();
        assert_eq!(e.code, "invalid_argument", "{req:?} : {e:?}");
    }

    /// Un argv par sorte ; noms après `--` (cible de `reset` avant un `--` final : après, ce serait un
    /// chemin) ; un nom ou une cible en `-` refusés.
    #[test]
    fn args_per_kind() {
        let with = |r: v1::GitRefOp, f: fn(&mut v1::GitRefOp)| {
            let mut r = r;
            f(&mut r);
            r
        };
        let cases: Vec<(v1::GitRefOp, Option<&str>, &[&str])> = vec![
            (
                req(K::Checkout, "feat", ""),
                None,
                &["switch", "--no-guess", "--", "feat"],
            ),
            (
                req(K::Checkout, "", "a1b2c3"),
                None,
                &["switch", "--detach", "--", "a1b2c3"],
            ),
            (req(K::BranchCreate, "x", ""), None, &["branch", "--", "x"]),
            (
                req(K::BranchCreate, "x", "main"),
                None,
                &["branch", "--", "x", "main"],
            ),
            (
                with(req(K::BranchCreate, "x", ""), |r| r.checkout = true),
                None,
                &["switch", "-c", "x"],
            ),
            (
                with(req(K::BranchCreate, "x", "main"), |r| r.checkout = true),
                None,
                &["switch", "-c", "x", "--", "main"],
            ),
            (
                with(req(K::BranchRename, "a", ""), |r| r.new_name = "b".into()),
                None,
                &["branch", "-m", "--", "a", "b"],
            ),
            (
                req(K::BranchDelete, "x", ""),
                None,
                &["branch", "-d", "--", "x"],
            ),
            (
                with(req(K::BranchDelete, "x", ""), |r| r.force = true),
                None,
                &["branch", "-D", "--", "x"],
            ),
            (req(K::TagCreate, "v1", ""), None, &["tag", "--", "v1"]),
            (
                with(req(K::TagCreate, "v1", "main"), |r| {
                    r.message = "-version".into()
                }),
                None,
                &["tag", "-a", "-m", "-version", "--", "v1", "main"],
            ),
            (
                req(K::TagDelete, "v1", ""),
                None,
                &["tag", "-d", "--", "v1"],
            ),
            (req(K::StashPush, "", ""), None, &["stash", "push"]),
            (
                with(req(K::StashPush, "", ""), |r| r.message = "wip".into()),
                None,
                &["stash", "push", "-m", "wip"],
            ),
            (
                req(K::StashApply, "", ""),
                None,
                &["stash", "apply", "--", "stash@{0}"],
            ),
            (
                req(K::StashApply, "stash@{2}", ""),
                None,
                &["stash", "apply", "--", "stash@{2}"],
            ),
            (
                req(K::StashPop, "", ""),
                None,
                &["stash", "pop", "--", "stash@{0}"],
            ),
            (
                req(K::StashDrop, "stash@{0}", ""),
                None,
                &["stash", "drop", "--", "stash@{0}"],
            ),
            (
                req(K::ResetSoft, "", "HEAD~1"),
                None,
                &["reset", "--soft", "HEAD~1", "--"],
            ),
            (
                req(K::ResetMixed, "", ""),
                None,
                &["reset", "--mixed", "HEAD", "--"],
            ),
            (
                req(K::ResetHard, "", "main"),
                None,
                &["reset", "--hard", "main", "--"],
            ),
            (
                req(K::ResetKeep, "", "main"),
                None,
                &["reset", "--keep", "main", "--"],
            ),
            (
                req(K::Merge, "", "b"),
                None,
                &["merge", "--no-edit", "--", "b"],
            ),
            (req(K::Rebase, "", "b"), None, &["rebase", "--", "b"]),
            (
                req(K::CherryPick, "", "a1b2c3"),
                None,
                &["cherry-pick", "--no-edit", "--", "a1b2c3"],
            ),
            (
                req(K::Revert, "", "a1b2c3"),
                None,
                &["revert", "--no-edit", "--", "a1b2c3"],
            ),
            (
                req(K::Continue, "", ""),
                Some("rebase"),
                &["rebase", "--continue"],
            ),
            (
                req(K::Continue, "", ""),
                Some("cherry_pick"),
                &["cherry-pick", "--continue"],
            ),
            (
                req(K::Continue, "", ""),
                Some("revert"),
                &["revert", "--continue"],
            ),
            (
                req(K::Continue, "", ""),
                Some("merge"),
                &["commit", "--no-edit"],
            ),
            (req(K::Abort, "", ""), Some("merge"), &["merge", "--abort"]),
            (
                req(K::Abort, "", ""),
                Some("rebase"),
                &["rebase", "--abort"],
            ),
            (
                req(K::Abort, "", ""),
                Some("cherry_pick"),
                &["cherry-pick", "--abort"],
            ),
            (
                req(K::Abort, "", ""),
                Some("revert"),
                &["revert", "--abort"],
            ),
            (req(K::Skip, "", ""), Some("rebase"), &["rebase", "--skip"]),
            (
                req(K::Skip, "", ""),
                Some("cherry_pick"),
                &["cherry-pick", "--skip"],
            ),
            (req(K::Skip, "", ""), Some("revert"), &["revert", "--skip"]),
        ];
        for (r, operation, want) in &cases {
            assert_eq!(argv(r, *operation), *want, "{r:?}");
        }
        for r in [
            req(K::Unspecified, "x", ""),
            req(K::Checkout, "-x", ""),
            req(K::Checkout, "", ""),
            req(K::Checkout, "", "--orphan"),
            req(K::BranchCreate, "", ""),
            req(K::BranchCreate, "-x", ""),
            req(K::BranchCreate, "x", "-x"),
            with(req(K::BranchRename, "a", ""), |r| r.new_name = "-b".into()),
            req(K::BranchRename, "a", ""),
            req(K::BranchDelete, "-x", ""),
            req(K::TagCreate, "-x", ""),
            req(K::TagDelete, "", ""),
            req(K::StashApply, "main", ""),
            req(K::StashApply, "stash@{x}", ""),
            req(K::StashPop, "stash@{1}", ""),
            req(K::StashDrop, "stash@{1}", ""),
            req(K::ResetHard, "", "-p"),
            req(K::ResetHard, "", "a\nb"),
            req(K::Merge, "", ""),
            req(K::Merge, "", "-s"),
            req(K::Rebase, "", "--exec=x"),
            req(K::CherryPick, "", "-n"),
            req(K::Revert, "", ""),
        ] {
            refused(&r, None);
        }
        // Continuer, abandonner, passer : une opération en cours, et que git sait mener.
        refused(&req(K::Continue, "", ""), None);
        refused(&req(K::Continue, "", ""), Some("am"));
        refused(&req(K::Abort, "", ""), None);
        refused(&req(K::Skip, "", ""), Some("merge"));
    }
}
