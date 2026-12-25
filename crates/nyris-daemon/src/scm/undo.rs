//! « Annuler la dernière opération git » (spec §5.12) : plan pur depuis la ligne du journal et l'état
//! relu, puis exécution sous `write_lock` ; l'annulation est journalisée à son tour.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use nyris_protocol::v1;

use super::admission::Queue;
use super::config::Neutral;
use super::exec::{GitCmd, Kind};
use super::journal::{self, *};
use super::snapshot::{self, PathSnap};
use crate::db::UndoRow;
use crate::projects::discovery::db_err;
use crate::projects::git::{self, GIT_TIMEOUT};
use crate::projects::operations::OpCtx;
use crate::projects::{err, path_key};

/// Une étape d'annulation. Les écritures de références comparent l'ancienne valeur (`update-ref … <old>`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Step {
    /// HEAD revient au sha, index et disque gardés (les changements restent indexés).
    ResetSoft(String),
    /// Premier commit retiré : la branche redevient sans commit, l'index reste.
    DeleteHead,
    /// `reset --keep` : refuse plutôt que d'écraser un fichier modifié depuis.
    ResetKeep(String),
    /// Extraire `refs/heads/x`, ou détacher sur un sha.
    Checkout(String),
    DeleteRef(String),
    /// Recréer la référence (absente) sur le sha.
    SetRef(String, String),
    /// Renommer la branche `refs/heads/a` en `refs/heads/b`.
    RenameBranch(String, String),
    StashPop(String),
    StashStore(String),
    Restore,
}

/// État relu juste avant l'annulation : chaque référence de la ligne (`HEAD` : nom symbolique), HEAD,
/// opération en cours.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RefsNow {
    pub refs: HashMap<String, Option<String>>,
    pub head: Option<String>,
    pub operation: bool,
}

const STASH: &str = "refs/stash";

fn stale() -> v1::Error {
    err(
        "undo_stale",
        "The history moved since: commit made in the terminal?",
    )
}

fn short(name: &str) -> &str {
    name.strip_prefix("refs/heads/")
        .or_else(|| name.strip_prefix("refs/tags/"))
        .unwrap_or(name)
}

fn sha7(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

/// Références créées (avant absente) et supprimées (après absente) de `row`, `HEAD` à part.
fn created_deleted(row: &UndoRow) -> (Vec<&crate::db::RefMove>, Vec<&crate::db::RefMove>) {
    let refs = row.refs.iter().filter(|r| r.name != HEAD);
    let created = refs
        .clone()
        .filter(|r| r.before.is_none() && r.after.is_some())
        .collect();
    let deleted = refs
        .filter(|r| r.before.is_some() && r.after.is_none())
        .collect();
    (created, deleted)
}

/// Étapes qui annulent `row`, d'après `now` (pur ; tableau de la spec §5.12). Une référence ou HEAD qui
/// ne vaut plus sa valeur d'après : `undo_stale` ; opération en cours : `conflicts`.
pub(crate) fn plan(row: &UndoRow, now: &RefsNow) -> Result<Vec<Step>, v1::Error> {
    if now.operation {
        return Err(err("conflicts", "abort the operation in progress first"));
    }
    if now.head != row.head_after {
        return Err(stale());
    }
    for r in &row.refs {
        if now.refs.get(&r.name).cloned().flatten() != r.after {
            return Err(stale());
        }
    }
    let of = |name: &str| row.refs.iter().find(|r| r.name == name);
    let missing = || {
        err(
            "invalid_argument",
            format!("journal entry {} is incomplete", row.id),
        )
    };
    let back = || match &row.head_before {
        Some(b) => Step::ResetKeep(b.clone()),
        None => Step::DeleteHead,
    };
    let (created, deleted) = created_deleted(row);
    let steps = match row.op.as_str() {
        OP_COMMIT | OP_AMEND => vec![match &row.head_before {
            Some(b) => Step::ResetSoft(b.clone()),
            None => Step::DeleteHead,
        }],
        OP_MERGE | OP_REBASE | OP_CHERRY_PICK | OP_REVERT | OP_PULL | OP_RESET => vec![back()],
        OP_RESET_HARD => vec![back(), Step::Restore],
        OP_CHECKOUT => {
            let before = of(HEAD).and_then(|r| r.before.clone());
            let before = before.or_else(|| row.head_before.clone());
            vec![Step::Checkout(before.ok_or_else(missing)?)]
        }
        OP_BRANCH_CREATE | OP_TAG_CREATE => created
            .iter()
            .map(|r| Step::DeleteRef(r.name.clone()))
            .collect(),
        OP_BRANCH_DELETE | OP_TAG_DELETE => deleted
            .iter()
            .map(|r| Step::SetRef(r.name.clone(), r.before.clone().unwrap_or_default()))
            .collect(),
        OP_BRANCH_RENAME => {
            let (new, old) = (created.first(), deleted.first());
            let (new, old) = new.zip(old).ok_or_else(missing)?;
            vec![Step::RenameBranch(new.name.clone(), old.name.clone())]
        }
        OP_STASH_PUSH => {
            let made = of(STASH).and_then(|r| r.after.clone());
            vec![Step::StashPop(made.ok_or_else(missing)?)]
        }
        OP_STASH_APPLY | OP_DISCARD => vec![Step::Restore],
        OP_STASH_POP => {
            let gone = of(STASH).and_then(|r| r.before.clone());
            vec![Step::Restore, Step::StashStore(gone.ok_or_else(missing)?)]
        }
        OP_STASH_DROP => {
            let gone = of(STASH).and_then(|r| r.before.clone());
            vec![Step::StashStore(gone.ok_or_else(missing)?)]
        }
        OP_UNDO => inverse(row)?,
        _ => {
            return Err(err(
                "invalid_argument",
                format!("unknown operation {}", row.op),
            ));
        }
    };
    Ok(steps)
}

/// Annulation d'une annulation : HEAD et références remis à leur valeur d'avant, chemins remis.
// ponytail: HEAD déplacé (deux shas) toujours par `reset --keep`, qui ne perd rien ; un troisième ⌘Z après
// un commit laisse ses changements dans le commit (reflog), plus indexés. Noter l'étape annulée si besoin.
fn inverse(row: &UndoRow) -> Result<Vec<Step>, v1::Error> {
    if row.refs.iter().any(|r| r.name == STASH) {
        return Err(err(
            "undo_unsupported",
            "undoing the undo of a stash operation is not supported",
        ));
    }
    let mut steps = Vec::new();
    let head = row
        .refs
        .iter()
        .find(|r| r.name == HEAD && r.before != r.after);
    if let Some(before) = head.and_then(|r| r.before.clone()) {
        steps.push(Step::Checkout(before));
    } else if row.head_before != row.head_after {
        steps.push(match (&row.head_before, &row.head_after) {
            (None, _) => Step::DeleteHead,
            (Some(b), None) => Step::ResetSoft(b.clone()),
            (Some(b), Some(_)) => Step::ResetKeep(b.clone()),
        });
    }
    let (created, deleted) = created_deleted(row);
    let branch = |n: &str| n.starts_with("refs/heads/");
    if let ([new], [old]) = (&created[..], &deleted[..])
        && branch(&new.name)
        && branch(&old.name)
    {
        steps.push(Step::RenameBranch(new.name.clone(), old.name.clone()));
    } else {
        steps.extend(created.iter().map(|r| Step::DeleteRef(r.name.clone())));
        steps.extend(
            deleted
                .iter()
                .map(|r| Step::SetRef(r.name.clone(), r.before.clone().unwrap_or_default())),
        );
    }
    if !row.snapshot.is_empty() {
        steps.push(Step::Restore);
    }
    Ok(steps)
}

/// Texte d'une étape, montré par le plan (`dry_run`).
fn describe(step: &Step, row: &UndoRow) -> String {
    match step {
        Step::ResetSoft(sha) => {
            format!("Revenir à {} en gardant les changements indexés", sha7(sha))
        }
        Step::DeleteHead => "Retirer le premier commit (les changements restent indexés)".into(),
        Step::ResetKeep(sha) => format!(
            "Revenir à {} (les fichiers modifiés sont gardés)",
            sha7(sha)
        ),
        Step::Checkout(t) if t.starts_with("refs/heads/") => format!("Extraire {}", short(t)),
        Step::Checkout(t) => format!("Extraire {} (HEAD détachée)", sha7(t)),
        Step::DeleteRef(n) => format!("Supprimer {}", short(n)),
        Step::SetRef(n, sha) => format!("Recréer {} sur {}", short(n), sha7(sha)),
        Step::RenameBranch(a, b) => format!("Renommer {} en {}", short(a), short(b)),
        Step::StashPop(sha) => format!("Réappliquer et retirer le stash {}", sha7(sha)),
        Step::StashStore(sha) => format!("Remettre le stash {}", sha7(sha)),
        Step::Restore => match row.snapshot.len() {
            1 => "Remettre 1 fichier".into(),
            n => format!("Remettre {n} fichiers"),
        },
    }
}

/// `git <args>` dans `ws`, neutralisé ; stdout si git réussit.
async fn git_in(
    ws: &Path,
    kind: Kind,
    args: &[&str],
    neutral: &Neutral,
) -> Result<Vec<u8>, v1::Error> {
    let mut cmd = GitCmd::new(ws, Queue::Interactive, kind, args);
    neutral.apply(&mut cmd);
    Ok(cmd.run(None, |_| {}).await?.stdout)
}

async fn write(ws: &Path, args: &[&str], neutral: &Neutral) -> Result<(), v1::Error> {
    git_in(ws, Kind::Write, args, neutral).await.map(drop)
}

/// Recoupement par le reflog (HEAD déplacé) : sa dernière entrée ne doit pas être plus récente que la
/// ligne du journal, sinon HEAD a bougé puis est revenu. Reflog vide ou illisible : rien à recouper.
async fn reflog_moved_since(ws: &Path, row: &UndoRow, neutral: &Neutral) -> bool {
    let args = [
        "reflog",
        "show",
        "-1",
        "--date=unix",
        "--format=%gd",
        "HEAD",
    ];
    let Ok(out) = git_in(ws, Kind::Read(GIT_TIMEOUT), &args, neutral).await else {
        return false;
    };
    let text = String::from_utf8_lossy(&out);
    let when = text
        .trim()
        .strip_prefix("HEAD@{")
        .and_then(|t| t.strip_suffix('}'))
        .and_then(|t| t.parse::<i64>().ok());
    // La ligne est écrite après l'opération : son entrée est au plus de la même seconde.
    when.is_some_and(|secs| secs > row.created_at / 1000)
}

/// Exécute `step` (sauf `Restore`, fait par l'appelant), sous le `write_lock` déjà pris de `ws`.
async fn run(
    ws: &Path,
    step: &Step,
    row: &UndoRow,
    message: &str,
    neutral: &Neutral,
) -> Result<(), v1::Error> {
    let head_after = row.head_after.clone().unwrap_or_default();
    match step {
        Step::ResetSoft(sha) => {
            let args = ["update-ref", "-m", message, "HEAD", sha, &head_after];
            write(ws, &args, neutral).await
        }
        Step::DeleteHead => {
            let args = ["update-ref", "-m", message, "-d", "HEAD", &head_after];
            write(ws, &args, neutral).await
        }
        Step::ResetKeep(sha) => write(ws, &["reset", "-q", "--keep", sha], neutral).await,
        Step::Checkout(target) => match target.strip_prefix("refs/heads/") {
            Some(branch) => write(ws, &["switch", "-q", "--no-guess", branch], neutral).await,
            None => write(ws, &["switch", "-q", "--detach", target], neutral).await,
        },
        Step::DeleteRef(name) => {
            let old = row.refs.iter().find(|r| &r.name == name);
            let old = old.and_then(|r| r.after.clone()).ok_or_else(stale)?;
            let args = ["update-ref", "-m", message, "-d", name, &old];
            write(ws, &args, neutral).await
        }
        Step::SetRef(name, sha) => {
            // Ancienne valeur vide : la référence doit être absente.
            let args = ["update-ref", "-m", message, name, sha, ""];
            write(ws, &args, neutral).await
        }
        Step::RenameBranch(from, to) => {
            write(ws, &["branch", "-m", short(from), short(to)], neutral).await
        }
        // `refs/stash` vaut ce stash (garde du plan, sous le `write_lock`).
        Step::StashPop(_) => write(ws, &["stash", "pop", "-q", "--index"], neutral).await,
        Step::StashStore(sha) => {
            let args = ["log", "-1", "--format=%s", sha];
            let subject = git_in(ws, Kind::Read(GIT_TIMEOUT), &args, neutral).await?;
            let subject = String::from_utf8_lossy(&subject).trim().to_owned();
            write(ws, &["stash", "store", "-m", &subject, sha], neutral).await
        }
        Step::Restore => Ok(()),
    }
}

/// Chemin du checkout principal de l'espace (processus `cat-file` de l'emplacement).
fn checkout_path(ctx: &OpCtx, checkout_id: &str, ws: &Path) -> PathBuf {
    let checkouts = ctx.projects.db().checkouts().unwrap_or_default();
    checkouts
        .into_iter()
        .find(|c| c.id == checkout_id)
        .map_or_else(|| ws.to_path_buf(), |c| c.path.into())
}

/// `GitUndo` : journal vide → `nothing_to_undo` ; geste (`gesture_guard`) ; état relu sous `write_lock` ;
/// plan ; `already_pushed` si le sha d'après est dans l'amont ; `dry_run` → le plan seul. Sinon exécute,
/// retire la ligne annulée et journalise l'annulation (`OP_UNDO`, références et instantané des chemins
/// qu'elle réécrit). `refused_paths` : chemins modifiés depuis, jamais écrasés.
pub(crate) async fn undo(ctx: &OpCtx, req: v1::GitUndo) -> Result<v1::UndoPlan, v1::Error> {
    let ws_id = req.workspace_id.as_str();
    let row = ctx.projects.db().undo_last(ws_id).map_err(db_err)?;
    let Some(row) = row else {
        return Err(err("nothing_to_undo", "nothing to undo in this workspace"));
    };
    let g = super::gesture_guard(ctx, ws_id).await?;
    // Création, suppression ou clone en cours sur cet espace : pas d'annulation (les `git-*` passent).
    let busy = ctx
        .projects
        .operations
        .list()
        .into_iter()
        .any(|o| o.workspace_id == ws_id && o.error.is_none() && !o.kind.starts_with("git-"));
    if busy {
        return Err(err(
            "conflict",
            format!("workspace {ws_id} is being changed"),
        ));
    }
    // Le relevé d'avant le verrou peut avoir changé pendant l'attente : refait sous lui, seul celui-là sert.
    let locked = g.path.clone();
    let lock = git::write_lock(&locked).await;
    let g = super::gesture_guard(ctx, ws_id).await?;
    if path_key(&g.path) != path_key(&locked) {
        return Err(err("conflict", format!("workspace {ws_id} moved")));
    }
    let ws = g.path.clone();
    let neutral = g.writes();
    let names: Vec<String> = row.refs.iter().map(|r| r.name.clone()).collect();
    let (head, refs) = journal::values(&ws, &names, &neutral).await?;
    let operation = match super::status::git_dir(&ws) {
        Some(dir) => tokio::task::spawn_blocking(move || super::status::detect_operation(&dir))
            .await
            .map_err(|e| err("io", format!("operation probe: {e}")))?
            .is_some(),
        None => false,
    };
    let now = RefsNow {
        refs,
        head,
        operation,
    };
    let steps = plan(&row, &now)?;
    let moved = row.head_before != row.head_after;
    if moved && reflog_moved_since(&ws, &row, &neutral).await {
        return Err(stale());
    }
    let rewrites = steps.iter().any(|s| {
        matches!(
            s,
            Step::ResetSoft(_) | Step::ResetKeep(_) | Step::DeleteHead
        )
    });
    let already_pushed = match &row.head_after {
        Some(after) if moved && rewrites => {
            let args = ["merge-base", "--is-ancestor", after.as_str(), "@{u}"];
            git_in(&ws, Kind::Read(GIT_TIMEOUT), &args, &neutral)
                .await
                .is_ok()
        }
        _ => false,
    };
    let mut plan = v1::UndoPlan {
        label: row.label.clone(),
        steps: steps.iter().map(|s| describe(s, &row)).collect(),
        already_pushed,
        ..Default::default()
    };
    if req.dry_run {
        return Ok(plan);
    }
    // Chemins modifiés depuis : refusés d'abord ; contenus des autres lus avant toute étape (un blob élagué
    // refuse tout sans rien avoir touché).
    let restore = steps.contains(&Step::Restore);
    let mut keep: Vec<PathSnap> = Vec::new();
    let mut contents = Vec::new();
    if restore {
        let (root, list) = (ws.clone(), row.snapshot.clone());
        let refused = tokio::task::spawn_blocking(move || snapshot::changed_since(&root, &list))
            .await
            .map_err(|e| err("io", format!("snapshot probe: {e}")))?;
        keep = row
            .snapshot
            .iter()
            .filter(|s| !refused.contains(&s.path))
            .cloned()
            .collect();
        contents = snapshot::fetch(&checkout_path(ctx, &g.checkout_id, &ws), &keep).await?;
        plan.refused_paths = refused;
    }
    let mut ref_names: Vec<&str> = names.iter().map(String::as_str).collect();
    if steps.iter().any(|s| matches!(s, Step::Checkout(_))) && !ref_names.contains(&HEAD) {
        ref_names.push(HEAD);
    }
    let label = journal::label(OP_UNDO, "");
    let mut pending = journal::begin(&ws, ws_id, OP_UNDO, label, &ref_names, &neutral).await?;
    if restore {
        let paths: Vec<String> = keep.iter().map(|s| s.path.clone()).collect();
        pending = pending.with_snapshot(snapshot::take(&ws, &paths, &neutral).await?);
    }
    let message = format!("nyris: undo {}", row.label);
    for step in &steps {
        if *step == Step::Restore {
            let contents = std::mem::take(&mut contents);
            let more = snapshot::write_back(&ws, &keep, contents, &neutral).await?;
            plan.refused_paths.extend(more);
        } else {
            run(&ws, step, &row, &message, &neutral).await?;
        }
    }
    pending.finish(ctx).await?;
    ctx.projects.db().undo_delete(row.id).map_err(db_err)?;
    drop(lock);
    ctx.projects.scm.poke(ws_id);
    plan.done = true;
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::RefMove;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const S: &str = "5555555555555555555555555555555555555555";

    fn mv(name: &str, before: Option<&str>, after: Option<&str>) -> RefMove {
        RefMove {
            name: name.into(),
            before: before.map(Into::into),
            after: after.map(Into::into),
        }
    }

    /// Ligne `op` : HEAD de `A` à `B` (ou comme dit), références `refs`.
    fn row(op: &str, head: (Option<&str>, Option<&str>), refs: Vec<RefMove>) -> UndoRow {
        UndoRow {
            op: op.into(),
            head_before: head.0.map(Into::into),
            head_after: head.1.map(Into::into),
            refs,
            snapshot: vec![PathSnap::default(); 2],
            ..Default::default()
        }
    }

    /// État actuel conforme à la ligne : chaque référence et HEAD valent leur valeur d'après.
    fn now_of(r: &UndoRow) -> RefsNow {
        RefsNow {
            refs: r
                .refs
                .iter()
                .map(|m| (m.name.clone(), m.after.clone()))
                .collect(),
            head: r.head_after.clone(),
            operation: false,
        }
    }

    fn planned(r: &UndoRow) -> Vec<Step> {
        plan(r, &now_of(r)).unwrap()
    }

    #[test]
    fn plan_per_operation() {
        use Step::*;
        let moved = (Some(A), Some(B));
        let still = (Some(A), Some(A));
        let main = || vec![mv("refs/heads/main", Some(A), Some(B))];
        for op in [OP_COMMIT, OP_AMEND] {
            assert_eq!(
                planned(&row(op, moved, main())),
                [ResetSoft(A.into())],
                "{op}"
            );
        }
        assert_eq!(
            planned(&row(OP_COMMIT, (None, Some(B)), vec![])),
            [DeleteHead]
        );
        for op in [
            OP_MERGE,
            OP_REBASE,
            OP_CHERRY_PICK,
            OP_REVERT,
            OP_PULL,
            OP_RESET,
        ] {
            assert_eq!(
                planned(&row(op, moved, main())),
                [ResetKeep(A.into())],
                "{op}"
            );
        }
        assert_eq!(
            planned(&row(OP_RESET_HARD, moved, main())),
            [ResetKeep(A.into()), Restore]
        );
        let head = vec![mv(HEAD, Some("refs/heads/main"), Some("refs/heads/x"))];
        assert_eq!(
            planned(&row(OP_CHECKOUT, moved, head)),
            [Checkout("refs/heads/main".into())]
        );
        let x = |b: Option<&str>, a: Option<&str>| vec![mv("refs/heads/x", b, a)];
        assert_eq!(
            planned(&row(OP_BRANCH_CREATE, still, x(None, Some(A)))),
            [DeleteRef("refs/heads/x".into())]
        );
        assert_eq!(
            planned(&row(OP_BRANCH_DELETE, still, x(Some(A), None))),
            [SetRef("refs/heads/x".into(), A.into())]
        );
        let renamed = vec![
            mv("refs/heads/x", Some(A), None),
            mv("refs/heads/y", None, Some(A)),
        ];
        assert_eq!(
            planned(&row(OP_BRANCH_RENAME, still, renamed)),
            [RenameBranch("refs/heads/y".into(), "refs/heads/x".into())]
        );
        let t = |b: Option<&str>, a: Option<&str>| vec![mv("refs/tags/v1", b, a)];
        assert_eq!(
            planned(&row(OP_TAG_CREATE, still, t(None, Some(B)))),
            [DeleteRef("refs/tags/v1".into())]
        );
        assert_eq!(
            planned(&row(OP_TAG_DELETE, still, t(Some(B), None))),
            [SetRef("refs/tags/v1".into(), B.into())]
        );
        let stash = |b: Option<&str>, a: Option<&str>| vec![mv(STASH, b, a)];
        assert_eq!(
            planned(&row(OP_STASH_PUSH, still, stash(None, Some(S)))),
            [StashPop(S.into())]
        );
        assert_eq!(planned(&row(OP_STASH_APPLY, still, vec![])), [Restore]);
        assert_eq!(
            planned(&row(OP_STASH_POP, still, stash(Some(S), None))),
            [Restore, StashStore(S.into())]
        );
        assert_eq!(
            planned(&row(OP_STASH_DROP, still, stash(Some(S), Some(B)))),
            [StashStore(S.into())]
        );
        assert_eq!(planned(&row(OP_DISCARD, still, vec![])), [Restore]);
        // Annulation d'une annulation de commit : HEAD revient en avant.
        assert_eq!(
            planned(&row(OP_UNDO, (Some(B), Some(A)), vec![])),
            [ResetKeep(B.into()), Restore]
        );
        assert_eq!(
            plan(
                &row("inconnue", still, vec![]),
                &now_of(&row("inconnue", still, vec![]))
            )
            .unwrap_err()
            .code,
            "invalid_argument"
        );
    }

    #[test]
    fn stale_when_ref_moved() {
        let r = row(
            OP_BRANCH_CREATE,
            (Some(A), Some(A)),
            vec![mv("refs/heads/x", None, Some(A))],
        );
        let mut now = now_of(&r);
        now.refs.insert("refs/heads/x".into(), Some(B.into()));
        assert_eq!(plan(&r, &now).unwrap_err().code, "undo_stale");
        let mut now = now_of(&r);
        now.head = Some(B.into());
        let e = plan(&r, &now).unwrap_err();
        assert_eq!(e.code, "undo_stale");
        assert!(e.message.contains("terminal"), "{}", e.message);
    }

    #[test]
    fn refused_during_operation() {
        let r = row(OP_PULL, (Some(A), Some(B)), vec![]);
        let mut now = now_of(&r);
        now.operation = true;
        let e = plan(&r, &now).unwrap_err();
        assert_eq!(e.code, "conflicts");
        assert!(e.message.contains("abort"), "{}", e.message);
    }
}

/// Bout en bout sur un vrai git : opérations faites par `sh_git` entre `journal::begin` et `finish`, puis
/// `undo` comme `GitUndo`.
#[cfg(all(test, unix))]
mod git_tests {
    use std::process::Command;

    use super::*;
    use crate::db::WorkspaceRow;
    use crate::projects::create::tests::{ctx, project};
    use crate::projects::git::set_env;
    use crate::projects::test_git::{isolated_env, repo, sh_git};

    struct Bench {
        dir: tempfile::TempDir,
        ws: PathBuf,
        ctx: OpCtx,
    }

    /// Espace `w` (principal) du dépôt `ws` ; `ws` sans commit si `unborn`.
    fn bench_at(unborn: bool) -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let ws = if unborn {
            isolated_env(dir.path());
            let ws = dir.path().join("repo");
            std::fs::create_dir(&ws).unwrap();
            sh_git(&ws, &["init", "-q", "-b", "main"]);
            ws
        } else {
            repo(dir.path())
        };
        set_env(isolated_env(dir.path()));
        let projects = project(dir.path(), "git", &ws);
        projects
            .db()
            .workspace_upsert(&WorkspaceRow {
                id: "w".into(),
                checkout_id: Some("c".into()),
                path: ws.display().to_string(),
                kind: "main".into(),
                instance_id: "w".into(),
                origin: "nyris".into(),
                ..Default::default()
            })
            .unwrap();
        let ctx = ctx(&projects, dir.path());
        Bench { dir, ws, ctx }
    }

    fn bench() -> Bench {
        bench_at(false)
    }

    impl Bench {
        /// `git <args>` ; sa sortie, coupée.
        fn out(&self, args: &[&str]) -> String {
            let out = Command::new("git")
                .args(args)
                .current_dir(&self.ws)
                .envs(isolated_env(self.dir.path()))
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_owned()
        }

        fn git(&self, args: &[&str]) {
            sh_git(&self.ws, args);
        }

        /// `f` journalisé comme `op` (références `refs`, instantané de `paths`).
        async fn journaled(&self, op: &str, refs: &[&str], paths: &[&str], f: impl FnOnce(&Self)) {
            let n = Neutral::default();
            let mut p = journal::begin(&self.ws, "w", op, journal::label(op, "x"), refs, &n)
                .await
                .unwrap();
            if !paths.is_empty() {
                let paths: Vec<String> = paths.iter().map(|p| (*p).to_owned()).collect();
                p = p.with_snapshot(snapshot::take(&self.ws, &paths, &n).await.unwrap());
            }
            f(self);
            p.finish(&self.ctx).await.unwrap();
        }

        async fn undo(&self, dry_run: bool) -> Result<v1::UndoPlan, v1::Error> {
            let req = v1::GitUndo {
                workspace_id: "w".into(),
                dry_run,
            };
            undo(&self.ctx, req).await
        }

        /// Commit journalisé de `f` (contenu `text`) ; rend HEAD d'avant et d'après.
        async fn commit(&self, text: &str) -> (String, String) {
            std::fs::write(self.ws.join("f"), text).unwrap();
            self.git(&["add", "f"]);
            let before = self.out(&["rev-parse", "HEAD"]);
            self.journaled(OP_COMMIT, &["refs/heads/main"], &[], |b| {
                b.git(&["commit", "-q", "-m", "x"])
            })
            .await;
            (before, self.out(&["rev-parse", "HEAD"]))
        }
    }

    /// L'emplacement se met à lancer une commande pendant que l'annulation attend le `write_lock` : le geste
    /// est revérifié sous le verrou, l'annulation refusée, rien ne bouge.
    #[tokio::test]
    async fn approval_rechecked_under_the_lock() {
        let b = bench();
        let (_, commit) = b.commit("un\n").await;
        let held = git::write_lock(&b.ws).await;
        let ctx = b.ctx.clone();
        let req = v1::GitUndo {
            workspace_id: "w".into(),
            dry_run: false,
        };
        let task = tokio::spawn(async move { undo(&ctx, req).await });
        // La première vérification passe (aucune commande), puis l'annulation attend le verrou.
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        b.git(&["config", "core.fsmonitor", "/bin/echo"]);
        drop(held);
        let e = task.await.unwrap().unwrap_err();
        assert_eq!(e.code, "git_trust_required");
        assert_eq!(b.out(&["rev-parse", "HEAD"]), commit);
    }

    #[tokio::test]
    async fn undo_commit_keeps_staged() {
        let b = bench();
        let (before, _) = b.commit("un\n").await;
        let plan = b.undo(false).await.unwrap();
        assert!(plan.done && plan.refused_paths.is_empty());
        assert_eq!(b.out(&["rev-parse", "HEAD"]), before);
        assert_eq!(b.out(&["diff", "--cached", "--name-only"]), "f");
        // L'annulation est journalisée à son tour.
        let last = b.ctx.projects.db().undo_last("w").unwrap().unwrap();
        assert_eq!(
            (last.op.as_str(), last.label.as_str()),
            (OP_UNDO, "Annulation")
        );
    }

    #[tokio::test]
    async fn undo_first_commit_unborn() {
        let b = bench_at(true);
        std::fs::write(b.ws.join("f"), "un\n").unwrap();
        b.git(&["add", "f"]);
        b.journaled(OP_COMMIT, &["refs/heads/main"], &[], |b| {
            b.git(&["commit", "-q", "-m", "premier"])
        })
        .await;
        assert_eq!(b.undo(true).await.unwrap().steps.len(), 1);
        b.undo(false).await.unwrap();
        assert_eq!(b.out(&["rev-parse", "--verify", "-q", "HEAD"]), "");
        assert_eq!(b.out(&["symbolic-ref", "HEAD"]), "refs/heads/main");
        assert_eq!(b.out(&["ls-files"]), "f");
    }

    #[tokio::test]
    async fn undo_tag_deleted_restores_annotated() {
        let b = bench();
        b.git(&["tag", "-a", "v1", "-m", "version 1"]);
        let object = b.out(&["rev-parse", "refs/tags/v1"]);
        assert_ne!(object, b.out(&["rev-parse", "HEAD"]));
        b.journaled(OP_TAG_DELETE, &["refs/tags/v1"], &[], |b| {
            b.git(&["tag", "-d", "v1"])
        })
        .await;
        b.undo(false).await.unwrap();
        assert_eq!(b.out(&["rev-parse", "refs/tags/v1"]), object);
        assert_eq!(b.out(&["cat-file", "-t", "v1"]), "tag");
    }

    #[tokio::test]
    async fn undo_stash_push_guarded() {
        let b = bench();
        b.commit("base\n").await;
        std::fs::write(b.ws.join("f"), "remisé\n").unwrap();
        b.journaled(OP_STASH_PUSH, &["refs/stash"], &[], |b| {
            b.git(&["stash", "push", "-q"])
        })
        .await;
        // `stash@{0}` remplacé dans le terminal : refusé.
        b.git(&["stash", "pop", "-q"]);
        std::fs::write(b.ws.join("f"), "autre\n").unwrap();
        b.git(&["stash", "push", "-q"]);
        assert_eq!(b.undo(false).await.unwrap_err().code, "undo_stale");
        // Le stash créé est encore en tête : réappliqué.
        b.git(&["stash", "drop", "-q"]);
        std::fs::write(b.ws.join("f"), "remisé\n").unwrap();
        b.journaled(OP_STASH_PUSH, &["refs/stash"], &[], |b| {
            b.git(&["stash", "push", "-q"])
        })
        .await;
        b.undo(false).await.unwrap();
        assert_eq!(std::fs::read_to_string(b.ws.join("f")).unwrap(), "remisé\n");
        assert_eq!(b.out(&["stash", "list"]), "");
    }

    #[tokio::test]
    async fn undo_stale_after_terminal_commit() {
        let b = bench();
        b.commit("un\n").await;
        b.git(&["commit", "-q", "--allow-empty", "-m", "terminal"]);
        let e = b.undo(false).await.unwrap_err();
        assert_eq!(e.code, "undo_stale");
        assert!(e.message.contains("terminal"), "{}", e.message);
    }

    /// HEAD a bougé puis est revenu (commit puis `reset --soft` dans le terminal) : le reflog le trahit.
    #[tokio::test]
    async fn undo_stale_when_head_came_back() {
        let b = bench();
        b.commit("un\n").await;
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
        b.git(&["commit", "-q", "--allow-empty", "-m", "terminal"]);
        b.git(&["reset", "-q", "--soft", "HEAD~1"]);
        assert_eq!(b.undo(false).await.unwrap_err().code, "undo_stale");
    }

    #[tokio::test]
    async fn undo_dry_run_lists_steps_and_pushed() {
        let b = bench();
        let remote = b.dir.path().join("distant.git");
        sh_git(
            b.dir.path(),
            &["init", "-q", "--bare", remote.to_str().unwrap()],
        );
        b.git(&["remote", "add", "origin", remote.to_str().unwrap()]);
        b.git(&["push", "-q", "-u", "origin", "main"]);
        let (_, after) = b.commit("un\n").await;
        let plan = b.undo(true).await.unwrap();
        assert!(!plan.done && !plan.already_pushed);
        assert_eq!(plan.label, "Commit « x »");
        assert!(plan.steps[0].starts_with("Revenir à"), "{:?}", plan.steps);
        b.git(&["push", "-q"]);
        let plan = b.undo(true).await.unwrap();
        assert!(plan.already_pushed);
        // Rien n'a bougé, la ligne est encore là.
        assert_eq!(b.out(&["rev-parse", "HEAD"]), after);
        assert_eq!(
            b.ctx.projects.db().undo_last("w").unwrap().unwrap().op,
            OP_COMMIT
        );
    }

    #[tokio::test]
    async fn undo_of_undo() {
        let b = bench();
        let (_, commit) = b.commit("un\n").await;
        b.undo(false).await.unwrap();
        b.undo(false).await.unwrap();
        assert_eq!(b.out(&["rev-parse", "HEAD"]), commit);
        assert_eq!(b.out(&["status", "--porcelain"]), "");
    }

    #[tokio::test]
    async fn pruned_blob_fails_clearly() {
        let b = bench();
        std::fs::write(b.ws.join("neuf"), "jamais suivi\n").unwrap();
        b.journaled(OP_DISCARD, &[], &["neuf"], |b| {
            std::fs::remove_file(b.ws.join("neuf")).unwrap()
        })
        .await;
        b.git(&["prune", "--expire=now"]);
        let e = b.undo(false).await.unwrap_err();
        assert_eq!(e.code, "undo_stale");
        assert!(e.message.contains("pruned"), "{}", e.message);
        assert!(!b.ws.join("neuf").exists());
        // Rien n'a été journalisé ni retiré.
        assert_eq!(
            b.ctx.projects.db().undo_last("w").unwrap().unwrap().op,
            OP_DISCARD
        );
    }
}
