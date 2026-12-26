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
    OP_REBASE, OP_RESET, OP_RESET_HARD, OP_RESET_MIXED, OP_REVERT, OP_STASH_APPLY, OP_STASH_DROP,
    OP_STASH_POP, OP_STASH_PUSH, OP_TAG_CREATE, OP_TAG_DELETE,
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

const STASH_REF: &str = "refs/stash";

/// `stash@{n}` du stash `sha` (sha complet), lu dans la liste ; absent : `stash_not_found`, rien touché.
async fn stash_of(ws: &Path, sha: &str, n: &Neutral) -> Result<String, v1::Error> {
    if !super::catfile::is_sha(sha) {
        return Err(bad("stash target must be a full sha"));
    }
    let list = read(ws, &["stash", "list", "--format=%H"], n).await?;
    match list.lines().position(|h| h == sha) {
        Some(rank) => Ok(format!("stash@{{{rank}}}")),
        None => Err(err(
            "stash_not_found",
            format!("stash {sha} is not in the stash list"),
        )),
    }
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
            (Some(_), Some(_)) => return Err(bad("name and target are exclusive")),
            (Some(n), None) => vec!["switch", "--no-overwrite-ignore", "--no-guess", "--", n],
            (None, Some(t)) => vec!["switch", "--no-overwrite-ignore", "--detach", "--", t],
            (None, None) => return Err(bad("missing name")),
        },
        K::BranchCreate => {
            let (n, t) = (name()?, target()?);
            match (req.checkout, t) {
                (true, None) => vec!["switch", "--no-overwrite-ignore", "-c", n],
                (true, Some(t)) => vec!["switch", "--no-overwrite-ignore", "-c", n, "--", t],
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
            // Restauration par sha (`target`) : le rang vient du démon (`stash_of`), n'importe lequel.
            // Une suppression reste à `stash@{0}` : ailleurs, `refs/stash` ne bouge pas, aucune ligne.
            let by_sha = kind == K::StashPop && !req.target.is_empty();
            if rank != 0 && verb != "apply" && !by_sha {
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
        K::Merge => vec![
            "merge",
            "--no-edit",
            "--no-overwrite-ignore",
            "--",
            needed()?,
        ],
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
        // Son propre chemin, sans geste ni journal (Ruling B1) : `graph::accelerate`.
        K::CommitGraphWrite => return Err(bad("commit-graph write is not a ref operation")),
    };
    Ok(args.into_iter().map(OsString::from).collect())
}

/// `refs/heads/<b>` → `<b>` ; tout autre nom (`refs/heads/` vide compris) : `invalid_argument`.
pub(crate) fn short_branch(full: &str) -> Result<&str, v1::Error> {
    match full.strip_prefix("refs/heads/") {
        Some(b) if journal::ref_ok(full) => Ok(b),
        _ => Err(err("invalid_argument", format!("invalid branch {full:?}"))),
    }
}

/// Noms complets du client (décision 8) ramenés aux noms courts que J5a sert, une fois, avant `ref_args`,
/// le libellé et le journal (sinon `refs/heads/refs/heads/x`) :
/// - extraire `refs/heads/b` : `b` ; `refs/tags/t` ou un sha : détachée sur cette cible ;
///   `refs/remotes/…` : `remote_only_branch` (le panneau crée une branche qui la suit, `BRANCH_CREATE`) ;
/// - renommer, supprimer une branche : `short_branch` ; supprimer un tag : `refs/tags/` retiré ;
/// - les cibles (fusion, rebase, réinitialisation…) restent telles quelles : git lit les noms complets.
///
/// Un nom court passe comme en J5a.
fn normalized(mut req: v1::GitRefOp) -> Result<v1::GitRefOp, v1::Error> {
    use v1::GitRefKind as K;
    let full = |n: &str| n.starts_with("refs/");
    let invalid = |n: &str| err("invalid_argument", format!("invalid ref name {n:?}"));
    match req.kind() {
        K::Checkout if full(&req.name) || super::catfile::is_sha(&req.name) => {
            if req.name.starts_with("refs/heads/") {
                req.name = short_branch(&req.name)?.to_owned();
            } else if let Some(r) = req.name.strip_prefix("refs/remotes/") {
                if !journal::ref_ok(&req.name) {
                    return Err(invalid(&req.name));
                }
                let message = format!("{r} exists only on the remote");
                return Err(err("remote_only_branch", message));
            } else if !req.target.is_empty() {
                return Err(bad("name and target are exclusive"));
            } else if req.name.starts_with("refs/tags/") && journal::ref_ok(&req.name)
                || !full(&req.name)
            {
                // Une étiquette ou un sha : détachée dessus, comme `git switch --detach`.
                req.target = std::mem::take(&mut req.name);
            } else {
                return Err(invalid(&req.name));
            }
        }
        K::BranchDelete | K::BranchRename => {
            if full(&req.name) {
                req.name = short_branch(&req.name)?.to_owned();
            }
            if full(&req.new_name) {
                req.new_name = short_branch(&req.new_name)?.to_owned();
            }
        }
        K::TagDelete if full(&req.name) => {
            let tag = req.name.strip_prefix("refs/tags/");
            match tag.filter(|_| journal::ref_ok(&req.name)) {
                Some(t) => req.name = t.to_owned(),
                None => return Err(invalid(&req.name)),
            }
        }
        _ => {}
    }
    Ok(req)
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
        K::ResetMixed => OP_RESET_MIXED,
        K::ResetSoft | K::ResetKeep => OP_RESET,
        K::Merge => OP_MERGE,
        K::Rebase => OP_REBASE,
        K::CherryPick => OP_CHERRY_PICK,
        K::Revert => OP_REVERT,
        K::Continue | K::Abort | K::Skip | K::Unspecified | K::CommitGraphWrite => return None,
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
        K::StashPush | K::StashPop | K::StashDrop => vec![STASH_REF.into()],
        K::StashApply => Vec::new(),
        _ => std::iter::once(head())
            .chain(branch.map(str::to_owned))
            .collect(),
    }
}

/// Chemins de `ws` listés par `args` (`-z`) ; un nom non UTF-8 refuse (jamais un chemin approché).
pub(crate) async fn names(ws: &Path, args: &[&str], n: &Neutral) -> Result<Vec<String>, v1::Error> {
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

const DIFF: [&str; 5] = [
    "diff",
    "--name-only",
    "-z",
    "--no-renames",
    "--ignore-submodules=all",
];

/// Cible de `req`, `HEAD` si vide.
fn target_of(req: &v1::GitRefOp) -> &str {
    match req.target.as_str() {
        "" => "HEAD",
        t => t,
    }
}

/// Sha du commit `rev` (après `--end-of-options` : jamais une option).
async fn commit_sha(ws: &Path, rev: &str, n: &Neutral) -> Result<String, v1::Error> {
    let commit = format!("{rev}^{{commit}}");
    let sha = read(
        ws,
        &["rev-parse", "--verify", "-q", "--end-of-options", &commit],
        n,
    )
    .await;
    sha.map_err(|_| err("invalid_argument", format!("{rev} is not a commit")))
}

/// Chemins que le commit `sha` change par rapport à son parent (`--root` : tous, s'il n'en a pas) ; `filter` :
/// `--diff-filter`.
async fn changed_by(
    ws: &Path,
    sha: &str,
    filter: &str,
    n: &Neutral,
) -> Result<Vec<String>, v1::Error> {
    let tree = [
        "diff-tree",
        "-r",
        "-z",
        "--name-only",
        "--no-renames",
        "--no-commit-id",
        "--root",
    ];
    names(ws, &[&tree[..], &[filter, sha]].concat(), n).await
}

/// Chemins à prendre en instantané avant `req` : fichiers suivis modifiés (index ou disque) d'une
/// réinitialisation dure ou d'un stash appliqué, indexés d'une réinitialisation mixte, plus ce que l'écriture apporte par-dessus un fichier non suivi
/// ou ignoré qui existe (git les écrase sans rien dire) : ajoutés par la cible (réinitialisation dure ou
/// `--keep`, fusion, rebase), par le commit choisi, rendus par le commit inversé, chemins du stash.
async fn snapshot_paths(
    req: &v1::GitRefOp,
    ws: &Path,
    n: &Neutral,
) -> Result<Vec<String>, v1::Error> {
    use v1::GitRefKind as K;
    let dirty = || async move { names(ws, &[&DIFF[..], &["HEAD", "--"]].concat(), n).await };
    let added = |target: String| async move {
        let args = [&DIFF[..], &["--diff-filter=A", "HEAD", &target, "--"]].concat();
        names(ws, &args, n).await
    };
    let (mut paths, more) = match req.kind() {
        K::ResetHard => (dirty().await?, added(target_of(req).to_owned()).await?),
        // m3 : l'index indexé (chemins où il diffère de HEAD) ; l'annulation le remet par l'instantané.
        K::ResetMixed => {
            let staged = [&DIFF[..], &["--cached", "HEAD", "--"]].concat();
            (names(ws, &staged, n).await?, Vec::new())
        }
        // `merge --no-overwrite-ignore` ne protège que l'avance rapide (la stratégie `ort` écrase).
        K::ResetKeep | K::Rebase | K::Merge => {
            (Vec::new(), added(target_of(req).to_owned()).await?)
        }
        K::CherryPick => {
            let sha = commit_sha(ws, &req.target, n).await?;
            (
                Vec::new(),
                changed_by(ws, &sha, "--diff-filter=A", n).await?,
            )
        }
        K::Revert => {
            let sha = commit_sha(ws, &req.target, n).await?;
            (
                Vec::new(),
                changed_by(ws, &sha, "--diff-filter=D", n).await?,
            )
        }
        K::StashApply | K::StashPop => {
            let (entry, _) = stash_entry(&req.name)?;
            (dirty().await?, stash_paths(ws, entry, n).await?)
        }
        _ => return Ok(Vec::new()),
    };
    // Apportés : seulement ceux qu'un fichier occupe déjà (sinon rien à perdre), ou dont un dossier parent est
    // un fichier ou un lien (RR1 : git l'efface pour y mettre le dossier).
    let stash = matches!(req.kind(), K::StashApply | K::StashPop);
    for p in more {
        let hit = if stash { Some(p) } else { occupied(ws, &p) };
        if let Some(p) = hit.filter(|p| !paths.contains(p)) {
            paths.push(p);
        }
    }
    Ok(paths)
}

/// Ce que le disque porte déjà là où un geste écrit `rel` : `rel` lui-même (fichier, lien, ou dossier, que
/// l'instantané déplie), ou le premier de ses dossiers parents qui n'est pas un dossier. `None` : rien.
fn occupied(ws: &Path, rel: &str) -> Option<String> {
    let mut at = String::new();
    for part in rel.split('/') {
        if !at.is_empty() {
            at.push('/');
        }
        at.push_str(part);
        let meta = std::fs::symlink_metadata(ws.join(&at)).ok()?;
        if !meta.is_dir() || at.len() == rel.len() {
            return Some(at);
        }
    }
    None
}

/// Chemins du stash `entry`, non suivis compris.
async fn stash_paths(ws: &Path, entry: &str, n: &Neutral) -> Result<Vec<String>, v1::Error> {
    let show = [
        "stash",
        "show",
        "--include-untracked",
        "--name-only",
        "-z",
        "--no-renames",
    ];
    names(ws, &[&show[..], &[entry]].concat(), n).await
}

/// `req` écrit l'arbre (barrière `tree_gate`) ; branches et tags sans extraction : non.
fn moves_tree(req: &v1::GitRefOp) -> bool {
    use v1::GitRefKind as K;
    match req.kind() {
        K::BranchCreate => req.checkout,
        K::BranchDelete | K::BranchRename | K::TagCreate | K::TagDelete | K::StashDrop => false,
        _ => true,
    }
}

/// Extraire un nom qui n'est une branche que sur un distant : `remote_only_branch` (le panneau propose d'en
/// créer une qui le suit) ; `--no-guess` ne la crée jamais seul.
async fn remote_only(ws: &Path, name: &str, n: &Neutral) -> Result<(), v1::Error> {
    let local = format!("refs/heads/{name}");
    if read(
        ws,
        &["rev-parse", "--verify", "-q", "--end-of-options", &local],
        n,
    )
    .await
    .is_ok()
    {
        return Ok(());
    }
    let pattern = format!("refs/remotes/*/{name}");
    let remote = read(
        ws,
        &[
            "for-each-ref",
            "--count=1",
            "--format=%(refname:short)",
            &pattern,
        ],
        n,
    )
    .await?;
    match remote.is_empty() {
        true => Ok(()),
        false => Err(err(
            "remote_only_branch",
            format!("{remote} exists only on the remote"),
        )),
    }
}

/// Une entrée d'index en conflit (`ls-files -u`).
async fn unmerged(ws: &Path, n: &Neutral) -> Result<bool, v1::Error> {
    Ok(!read(ws, &["ls-files", "-u", "-z"], n).await?.is_empty())
}

/// Refus avant tout git qui met HEAD ou l'arbre sur un contenu venu d'ailleurs (opération de références,
/// annulation, indexation qui écrit l'arbre) : une inclusion de configuration résolue dans un arbre
/// (`remote::includes_in_tree`) → `include_in_tree` : une cible suivie changée par le geste ajouterait une
/// clé exécutable en route, avant le relevé refait. Les commandes approuvées tournent, comme au terminal.
pub(crate) async fn tree_gate(ctx: &OpCtx, g: &Gesture, n: &Neutral) -> Result<(), v1::Error> {
    let main = super::undo::checkout_of(ctx, &g.checkout_id)
        .ok()
        .map(|(m, _)| m);
    let checked = super::remote::includes_in_tree(&g.path, main.as_deref(), &g.classified, n);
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
/// `sequencer/todo`) et l'état laissé par qui a commencé l'opération, que Nyris n'a jamais montrés. Refus
/// (`use_terminal`) :
/// - un verbe qui lance quelque chose (`exec`, `merge`, `label`, `reset`, `update-ref`) ou inconnu ;
/// - rebase : un fichier d'état hors de `REBASE_FILES`, un `update-refs` (branches hors du journal) ou un
///   `autostash` non vides, une stratégie hors de `STRATEGIES` (un `git-merge-<nom>` du `PATH`) ;
/// - séquenceur : `opts` que git ne lit pas (`config --file -`, sans `--includes`), une clé hors de `OPTS`,
///   une stratégie hors de `STRATEGIES`.
async fn todo_gate(ws: &Path, operation: Option<&str>, n: &Neutral) -> Result<(), v1::Error> {
    const REBASE: &[&str] = &[
        "pick", "p", "reword", "r", "edit", "e", "squash", "s", "fixup", "f", "drop", "d", "noop",
        "break", "b",
    ];
    const SEQUENCER: &[&str] = &["pick", "p", "revert"];
    const STRATEGIES: &[&str] = &["ort", "recursive", "resolve", "octopus", "ours", "subtree"];
    // Relevés sur des arrêts réels (git 2.54 : options de `rebase`, `-i`, `edit`, `fixup`, `--exec`).
    const REBASE_FILES: &[&str] = &[
        "allow_rerere_autoupdate",
        "amend",
        "author-script",
        "autostash",
        "cdate_is_adate",
        "current-fixups",
        "done",
        "drop_redundant_commits",
        "end",
        "git-rebase-todo",
        "git-rebase-todo.backup",
        "gpg_sign_opt",
        "head-name",
        "ignore_date",
        "interactive",
        "keep_redundant_commits",
        "message",
        "message-fixup",
        "message-squash",
        "msgnum",
        "no-reschedule-failed-exec",
        "onto",
        "orig-head",
        "patch",
        "quiet",
        "reschedule-failed-exec",
        "rewritten-list",
        "rewritten-pending",
        "signoff",
        "squash-onto",
        "stopped-sha",
        "strategy",
        "strategy_opts",
        "update-refs",
        "verbose",
    ];
    // Relevées de `cherry-pick` et `revert` (`-x`, `-s`, `-X`, `-e`, `-n`, `--ff`, `--gpg-sign`…).
    const OPTS: &[&str] = &[
        "record-origin",
        "signoff",
        "allow-empty",
        "allow-empty-message",
        "keep-redundant-commits",
        "drop-redundant-commits",
        "strategy",
        "strategy-option",
        "allow-rerere-auto",
        "default-msg-cleanup",
        "edit",
        "allow-ff",
        "no-commit",
        "gpg-sign",
        "mainline",
    ];
    let Some(git_dir) = super::status::git_dir(ws) else {
        return Ok(());
    };
    let rebase = operation == Some("rebase");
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
    if rebase {
        let entries = std::fs::read_dir(&dir).map_err(|e| refused(e.to_string()))?;
        for entry in entries {
            let name = entry.map_err(|e| refused(e.to_string()))?.file_name();
            let known = name.to_str().is_some_and(|n| REBASE_FILES.contains(&n));
            if !known {
                return Err(refused(format!("state file {name:?}")));
            }
        }
        for name in ["update-refs", "autostash"] {
            if text(name)?.is_some_and(|s| !s.trim().is_empty()) {
                return Err(refused(format!("rebase {name}")));
            }
        }
        if let Some(s) = text("strategy")?.filter(|s| custom(s)) {
            return Err(refused(format!("merge strategy '{}'", s.trim())));
        }
        return Ok(());
    }
    let Some(opts) = text("opts")? else {
        return Ok(());
    };
    let list = ["config", "--file", "-", "--null", "--list"];
    let mut cmd = GitCmd::new(ws, Queue::Interactive, Kind::Read(GIT_TIMEOUT), &list);
    n.apply(&mut cmd);
    cmd.stdin = Some(opts.into_bytes());
    let out = cmd.run(None, |_| {}).await;
    let out = out.map_err(|e| refused(format!("sequencer options: {}", e.message)))?;
    for entry in out.stdout.split(|b| *b == 0).filter(|e| !e.is_empty()) {
        let entry = String::from_utf8_lossy(entry);
        let (key, value) = entry.split_once('\n').unwrap_or((&entry, ""));
        match key.strip_prefix("options.").filter(|k| OPTS.contains(k)) {
            None => return Err(refused(format!("sequencer option '{key}'"))),
            Some("strategy") if custom(value) => {
                return Err(refused(format!("merge strategy '{value}'")));
            }
            Some(_) => {}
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
    if req.kind() == K::CommitGraphWrite {
        return super::graph::accelerate(ctx, req).await;
    }
    let req = normalized(req)?;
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
    let checkout_id = first.checkout_id.clone();
    // Hors de la requête, qui tient la barrière d'écriture.
    tokio::spawn(async move {
        let outcome = ran(&ctx, &op, &req, first, label).await;
        ctx.projects.scm.gesture_done(&ws_id);
        // Restaurer ou supprimer un stash sous la tête laisse `refs/stash` à sa valeur : la veille ne le
        // voit que si git réécrit le fichier (pas d'une table `reftable`, qu'elle ne lit pas). Les graphes
        // relisent leur portée, sans flux neuf si son empreinte (liste des stashes comprise) n'a pas bougé.
        if matches!(req.kind(), K::StashPop | K::StashDrop) {
            ctx.projects
                .scm
                .graphs
                .refs_changed(&ctx.projects, &checkout_id);
        }
        if let Err(e) = &outcome {
            tracing::warn!(op = %op.op_id, code = %e.code, "git-ref : {}", e.message);
        }
        op.done(outcome.map(|(stash, journaled)| v1::OperationResult {
            project_id,
            workspace_id: ws_id,
            stash,
            journaled: Some(journaled),
            ..Default::default()
        }));
    });
    Ok(v1::response::Result::OperationStarted(started))
}

/// `req` sous le `write_lock` de l'espace ; relevé refait avant de le rendre, quelle que soit l'issue ;
/// puis la ligne du journal, sous la barrière d'écriture (verrou rendu d'abord, comme `commit`). Git lancé :
/// la ligne est écrite même s'il échoue ou est annulé (`seal` relève l'état réel ; rien n'a bougé : aucune
/// ligne), son instantané gardé. Rend le sha d'un remisage et si une ligne a été écrite.
async fn ran(
    ctx: &OpCtx,
    op: &OpHandle,
    req: &v1::GitRefOp,
    first: Gesture,
    label: String,
) -> Result<(Option<String>, bool), v1::Error> {
    let (g, lock) = super::lock_gesture(ctx, &req.workspace_id, &first, Some(op)).await?;
    let out = async {
        // Verrou du dossier commun (branches, tags, `refs/stash` partagés) tenu jusqu'aux valeurs d'après
        // (`Pending::close`) : un geste d'un worktree lié n'y passe pas (sinon le sha d'un remisage serait
        // celui de son stash).
        let n = super::remote::tree_moving(&g);
        let _common = op
            .or_cancelled(git::common_lock(&g.path, &n.env()))
            .await??;
        let (pending, outcome) = locked(op, ctx, req, &g, label).await?;
        let row = match pending {
            Some(p) => p.close().await?,
            None => None,
        };
        Ok::<_, v1::Error>((row, outcome))
    }
    .await;
    super::remote::reclassify(ctx, &g).await;
    drop(lock);
    let (row, outcome) = out?;
    // Remiser : le sha du stash créé, vide si rien n'a bougé (rien à remiser).
    let stash = (req.kind() == v1::GitRefKind::StashPush).then(|| {
        let made = row
            .iter()
            .flat_map(|r| &r.refs)
            .find(|m| m.name == STASH_REF);
        made.and_then(|m| m.after.clone()).unwrap_or_default()
    });
    let journaled = match row {
        Some(_) => {
            let _gate = ctx.writes.enter().await?;
            journal::push(ctx, row).await?
        }
        None => false,
    };
    outcome.map(|()| (stash, journaled))
}

/// Sous le verrou et le verrou du dossier commun (`ran`) : opération en cours
/// (seuls continuer, abandonner, passer la mènent), nom seulement distant, barrière de l'arbre (`tree_gate`,
/// gestes qui l'écrivent), état d'une opération étrangère (`todo_gate`), journal et instantané, puis git
/// (`Kind::Long`, sans éditeur). Un conflit laissé (entrées `-u` apparues ; pour passer, toujours là) :
/// succès, le statut relu montre le bandeau ; seuls l'application et la restauration d'un stash sont alors
/// journalisées (la restauration en conflit garde son stash : une application). Rend la ligne à finir et
/// l'issue de git ; `Err` : refusé avant git.
async fn locked(
    op: &OpHandle,
    ctx: &OpCtx,
    req: &v1::GitRefOp,
    g: &Gesture,
    label: String,
) -> Result<(Option<Pending>, Result<(), v1::Error>), v1::Error> {
    use v1::GitRefKind as K;
    let (kind, ws) = (req.kind(), g.path.as_path());
    let n = super::remote::tree_moving(g);
    let state = super::commit::operation(ws).await?;
    let step = matches!(kind, K::Continue | K::Abort | K::Skip);
    if !step && state.is_some() {
        return Err(err(
            "conflicts",
            "an operation is in progress: continue or abort it first",
        ));
    }
    // Restaurer, appliquer ou supprimer un stash par son sha : son rang lu sous le verrou commun, qui garde
    // `refs/stash`. Une suppression reste à `stash@{0}` (`ref_args`) : un autre en tête, refusée.
    let resolved;
    let req = match kind {
        K::StashPop | K::StashApply | K::StashDrop if !req.target.is_empty() => {
            resolved = v1::GitRefOp {
                name: stash_of(ws, &req.target, &n).await?,
                ..req.clone()
            };
            &resolved
        }
        _ => req,
    };
    let args = ref_args(req, state.as_deref())?;
    if kind == K::Checkout && !req.name.is_empty() {
        remote_only(ws, &req.name, &n).await?;
    }
    if moves_tree(req) {
        tree_gate(ctx, g, &n).await?;
    }
    if matches!(kind, K::Continue | K::Skip) {
        todo_gate(ws, state.as_deref(), &n).await?;
    }
    let conflicted = unmerged(ws, &n).await?;
    let mut pending = None;
    if let Some(j) = journal_of(kind) {
        let branch = read(ws, &["symbolic-ref", "-q", "HEAD"], &n).await.ok();
        let refs = refs_of(req, branch.as_deref().filter(|b| !b.is_empty()));
        let refs: Vec<&str> = refs.iter().map(String::as_str).collect();
        let mut p = journal::begin(ws, &req.workspace_id, j, label.clone(), &refs, &n).await?;
        if kind == K::StashPop && !req.target.is_empty() {
            // Pas forcément en tête : l'annulation remet celui-là (`StashStore`).
            p = p.with_before(STASH_REF, &req.target);
        }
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
    // jamais les verrous ; le relevé est refait par `ran` avant de les rendre. Git fini en même temps que
    // l'annulation : son issue l'emporte (`biased`, git d'abord).
    let mut run = std::pin::pin!(cmd.run(None, |line| op.progress(&label, None, line)));
    let outcome = tokio::select! {
        biased;
        out = &mut run => out.map(drop),
        () = op.cancelled() => Err(err("cancelled", "cancelled")),
    };
    let Err(e) = outcome else {
        return Ok((pending, Ok(())));
    };
    let left = e.code != "cancelled"
        && unmerged(ws, &n).await.unwrap_or(false)
        && (!conflicted || kind == K::Skip);
    if !left {
        return Ok((pending, Err(e)));
    }
    let pending = match kind {
        K::StashApply => pending,
        K::StashPop => {
            pending.map(|p| p.journaled_as(OP_STASH_APPLY, journal::label(OP_STASH_APPLY, "")))
        }
        _ => None,
    };
    Ok((pending, Ok(())))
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

    /// Noms complets ramenés avant `ref_args` et le journal (`refs_of`) ; `refs/heads/` vide, un nom complet
    /// d'une autre sorte : refusés ; une branche distante n'est jamais extraite (`remote_only_branch`).
    #[test]
    fn full_ref_names_normalized() {
        let with = |mut r: v1::GitRefOp, new: &str| {
            r.new_name = new.into();
            r
        };
        let sha = "a".repeat(40);
        let detached = ["switch", "--no-overwrite-ignore", "--detach", "--", &sha];
        let cases: Vec<(v1::GitRefOp, &[&str], &[&str])> = vec![
            (
                req(K::Checkout, "refs/heads/x", ""),
                &["switch", "--no-overwrite-ignore", "--no-guess", "--", "x"],
                &["HEAD"],
            ),
            (
                req(K::Checkout, "refs/tags/v1", ""),
                &[
                    "switch",
                    "--no-overwrite-ignore",
                    "--detach",
                    "--",
                    "refs/tags/v1",
                ],
                &["HEAD"],
            ),
            (req(K::Checkout, &sha, ""), &detached, &["HEAD"]),
            (
                req(K::BranchDelete, "refs/heads/x", ""),
                &["branch", "-d", "--", "x"],
                &["refs/heads/x"],
            ),
            (
                with(req(K::BranchRename, "refs/heads/a", ""), "refs/heads/b"),
                &["branch", "-m", "--", "a", "b"],
                &["refs/heads/a", "refs/heads/b"],
            ),
            (
                req(K::TagDelete, "refs/tags/v1", ""),
                &["tag", "-d", "--", "v1"],
                &["refs/tags/v1"],
            ),
            // Noms courts : comme en J5a ; cibles : telles quelles.
            (
                req(K::BranchDelete, "x", ""),
                &["branch", "-d", "--", "x"],
                &["refs/heads/x"],
            ),
            (
                req(K::Merge, "", "refs/remotes/origin/x"),
                &[
                    "merge",
                    "--no-edit",
                    "--no-overwrite-ignore",
                    "--",
                    "refs/remotes/origin/x",
                ],
                &["HEAD"],
            ),
        ];
        for (r, want, refs) in &cases {
            let n = normalized(r.clone()).unwrap_or_else(|e| panic!("{r:?} : {e:?}"));
            assert_eq!(argv(&n, None), *want, "{r:?}");
            assert_eq!(refs_of(&n, None), *refs, "{r:?}");
        }
        let e = normalized(req(K::Checkout, "refs/remotes/origin/x", "")).unwrap_err();
        assert_eq!(e.code, "remote_only_branch");
        for r in [
            req(K::Checkout, "refs/heads/", ""),
            req(K::BranchDelete, "refs/heads/", ""),
            req(K::BranchDelete, "refs/tags/x", ""),
            with(req(K::BranchRename, "a", ""), "refs/heads/"),
            req(K::TagDelete, "refs/heads/x", ""),
            req(K::Checkout, "refs/stash", ""),
            req(K::Checkout, "refs/tags/v1", "main"),
        ] {
            let e = normalized(r.clone()).unwrap_err();
            assert_eq!(e.code, "invalid_argument", "{r:?}");
        }
        assert_eq!(short_branch("refs/heads/a/b").unwrap(), "a/b");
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
                &[
                    "switch",
                    "--no-overwrite-ignore",
                    "--no-guess",
                    "--",
                    "feat",
                ],
            ),
            (
                req(K::Checkout, "", "a1b2c3"),
                None,
                &[
                    "switch",
                    "--no-overwrite-ignore",
                    "--detach",
                    "--",
                    "a1b2c3",
                ],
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
                &["switch", "--no-overwrite-ignore", "-c", "x"],
            ),
            (
                with(req(K::BranchCreate, "x", "main"), |r| r.checkout = true),
                None,
                &["switch", "--no-overwrite-ignore", "-c", "x", "--", "main"],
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
                &["merge", "--no-edit", "--no-overwrite-ignore", "--", "b"],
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
            req(K::Checkout, "feat", "main"),
            req(K::StashApply, "main", ""),
            req(K::StashApply, "stash@{x}", ""),
            req(K::StashPop, "stash@{1}", ""),
            req(K::StashDrop, "stash@{1}", ""),
            // Seule une restauration par sha passe outre le rang (`stash_of`) ; jamais une suppression.
            req(K::StashDrop, "stash@{1}", &"5".repeat(40)),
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
