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
use crate::projects::err;
use crate::projects::git::{self, GIT_TIMEOUT};
use crate::projects::operations::{self, OpCtx};

/// Une étape d'annulation. Les écritures de références comparent l'ancienne valeur (`update-ref … <old>`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Step {
    /// HEAD revient au sha, index et disque gardés (les changements restent indexés).
    ResetSoft(String),
    /// Premier commit retiré : la branche `refs/heads/x` de la ligne redevient sans commit, l'index reste.
    DeleteHead(String),
    /// `reset --keep` : refuse plutôt que d'écraser un fichier modifié depuis.
    ResetKeep(String),
    /// `reset --mixed` : HEAD et index reviennent, disque gardé (annule une réinitialisation mixte).
    ResetMixed(String),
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

/// Branche de la ligne qui n'avait pas de commit avant : la référence créée sous `refs/heads/`, sinon la
/// cible symbolique de HEAD notée. Jamais la branche où HEAD pointe au moment d'annuler.
fn unborn_branch(row: &UndoRow) -> Option<String> {
    let (created, _) = created_deleted(row);
    let created = created
        .iter()
        .map(|r| &r.name)
        .find(|n| n.starts_with("refs/heads/"));
    let head = row
        .refs
        .iter()
        .find(|r| r.name == HEAD)
        .and_then(|r| r.after.as_ref());
    created
        .or(head.filter(|t| t.starts_with("refs/heads/")))
        .cloned()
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
/// ne vaut plus sa valeur d'après : `undo_stale` ; opération en cours : `conflicts`, sauf pour un abandon
/// (octets de l'arbre seuls, ni référence ni index) : garder un côté d'un conflit se fait pendant la fusion.
pub(crate) fn plan(row: &UndoRow, now: &RefsNow) -> Result<Vec<Step>, v1::Error> {
    if now.operation && row.op != OP_DISCARD {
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
    let unborn = || unborn_branch(row).map(Step::DeleteHead).ok_or_else(missing);
    let back = || match &row.head_before {
        Some(b) => Ok(Step::ResetKeep(b.clone())),
        None => unborn(),
    };
    let (created, deleted) = created_deleted(row);
    let steps = match row.op.as_str() {
        OP_COMMIT | OP_AMEND => vec![match &row.head_before {
            Some(b) => Step::ResetSoft(b.clone()),
            None => unborn()?,
        }],
        OP_PULL => vec![back()?],
        // Fichiers que la cible a écrasés (ignorés compris), pris en instantané avant : remis après.
        OP_MERGE | OP_REBASE | OP_CHERRY_PICK | OP_REVERT | OP_RESET => {
            let restore = (!row.snapshot.is_empty()).then_some(Step::Restore);
            std::iter::once(back()?).chain(restore).collect()
        }
        OP_RESET_HARD => vec![back()?, Step::Restore],
        // Puis l'index indexé d'avant (m3), pris en instantané.
        OP_RESET_MIXED => {
            let back = Step::ResetMixed(row.head_before.clone().ok_or_else(missing)?);
            let restore = (!row.snapshot.is_empty()).then_some(Step::Restore);
            std::iter::once(back).chain(restore).collect()
        }
        OP_CHECKOUT => {
            let before = of(HEAD).and_then(|r| r.before.clone());
            let before = before.or_else(|| row.head_before.clone());
            vec![Step::Checkout(before.ok_or_else(missing)?)]
        }
        // Créée et extraite (« Créer une branche ici ») : HEAD revient d'abord, jamais sur une branche retirée.
        OP_BRANCH_CREATE | OP_TAG_CREATE => {
            let moved = of(HEAD).filter(|h| h.before != h.after);
            let back = moved.map(|h| h.before.clone().map(Step::Checkout).ok_or_else(missing));
            let mut steps = back.into_iter().collect::<Result<Vec<_>, _>>()?;
            steps.extend(created.iter().map(|r| Step::DeleteRef(r.name.clone())));
            steps
        }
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
    if let Some(bad) = steps.iter().find(|s| !safe(s)) {
        return Err(err("invalid_argument", format!("unsafe undo step {bad:?}")));
    }
    Ok(steps)
}

/// Chaque argument d'une étape est un sha complet ou une référence sûre (`journal::ref_ok`) : rien qui
/// commence par `-` n'atteint git (`reset --keep <sha>` n'a pas de `--`).
fn safe(step: &Step) -> bool {
    let sha = |s: &str| super::catfile::is_sha(s);
    let branch = |n: &str| n.starts_with("refs/heads/") && journal::ref_ok(n);
    match step {
        Step::ResetSoft(s)
        | Step::ResetKeep(s)
        | Step::ResetMixed(s)
        | Step::StashPop(s)
        | Step::StashStore(s) => sha(s),
        Step::Checkout(t) => branch(t) || sha(t),
        Step::DeleteRef(n) => journal::ref_ok(n),
        Step::SetRef(n, s) => journal::ref_ok(n) && sha(s),
        Step::RenameBranch(a, b) => branch(a) && branch(b),
        Step::DeleteHead(b) => branch(b),
        Step::Restore => true,
    }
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
    // Chemins d'abord : la première annulation a laissé le disque d'avant, que `reset --keep` refuserait.
    let mut steps = Vec::new();
    if !row.snapshot.is_empty() {
        steps.push(Step::Restore);
    }
    let head = row
        .refs
        .iter()
        .find(|r| r.name == HEAD && r.before != r.after);
    if let Some(before) = head.and_then(|r| r.before.clone()) {
        steps.push(Step::Checkout(before));
    } else if row.head_before != row.head_after {
        steps.push(match (&row.head_before, &row.head_after) {
            (None, _) => match unborn_branch(row) {
                Some(b) => Step::DeleteHead(b),
                None => {
                    return Err(err(
                        "undo_unsupported",
                        "this undo does not name the branch to empty",
                    ));
                }
            },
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
    Ok(steps)
}

/// Texte d'une étape, montré par le plan (`dry_run`).
fn describe(step: &Step, row: &UndoRow) -> String {
    match step {
        Step::ResetSoft(sha) => {
            format!("Revenir à {} en gardant les changements indexés", sha7(sha))
        }
        Step::DeleteHead(_) => "Retirer le premier commit (les changements restent indexés)".into(),
        Step::ResetKeep(sha) => format!(
            "Revenir à {} (les fichiers modifiés sont gardés)",
            sha7(sha)
        ),
        Step::ResetMixed(sha) => format!(
            "Revenir à {} (l'index revient, les fichiers sont gardés)",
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

/// Recoupement par le reflog (HEAD déplacé) : une entrée plus récente que la ligne du journal qui mène
/// ailleurs que `head_after` dit que HEAD a bougé puis est revenu. Une entrée qui ne déplace rien
/// (`stash`, `reset --hard`, `checkout` de la même branche) ne compte pas. Reflog vide ou illisible : rien
/// à recouper.
async fn reflog_moved_since(ws: &Path, row: &UndoRow, neutral: &Neutral) -> bool {
    let args = [
        "reflog",
        "show",
        "-n",
        "50",
        "--date=unix",
        "--format=%H %gd",
        "HEAD",
    ];
    let Ok(out) = git_in(ws, Kind::Read(GIT_TIMEOUT), &args, neutral).await else {
        return false;
    };
    let after = row.head_after.as_deref().unwrap_or_default();
    String::from_utf8_lossy(&out).lines().any(|line| {
        let Some((sha, selector)) = line.split_once(' ') else {
            return false;
        };
        let when = selector
            .strip_prefix("HEAD@{")
            .and_then(|t| t.strip_suffix('}'))
            .and_then(|t| t.parse::<i64>().ok());
        // La ligne est écrite après l'opération : son entrée est au plus de la même seconde.
        when.is_some_and(|secs| secs > row.created_at / 1000) && sha != after
    })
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
        // La branche de la ligne, où HEAD doit encore pointer : jamais `-d HEAD` (HEAD détachée, git
        // effacerait `.git/HEAD`), jamais la branche extraite depuis (`switch -c` sur le même sha).
        Step::DeleteHead(branch) => {
            let read = Kind::Read(GIT_TIMEOUT);
            let now = git_in(ws, read, &["symbolic-ref", "-q", "HEAD"], neutral).await;
            let now = now.map(|o| String::from_utf8_lossy(&o).trim().to_owned());
            if now.ok().as_ref() != Some(branch) {
                return Err(err(
                    "undo_stale",
                    format!("HEAD no longer points to {branch}: cannot remove the first commit"),
                ));
            }
            let args = ["update-ref", "-m", message, "-d", branch, &head_after];
            write(ws, &args, neutral).await
        }
        Step::ResetKeep(sha) => write(ws, &["reset", "-q", "--keep", sha], neutral).await,
        Step::ResetMixed(sha) => write(ws, &["reset", "-q", "--mixed", sha], neutral).await,
        // Un fichier ignoré que la cible suit : refus, jamais écrasé.
        Step::Checkout(target) => {
            let switch = ["switch", "-q", "--no-overwrite-ignore"];
            let args = match target.strip_prefix("refs/heads/") {
                Some(branch) => [&switch[..], &["--no-guess", "--", branch]].concat(),
                None => [&switch[..], &["--detach", "--", target]].concat(),
            };
            write(ws, &args, neutral).await
        }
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
            write(ws, &["branch", "-m", "--", short(from), short(to)], neutral).await
        }
        // Appliqué par son sha, puis retiré à sa place : jamais un autre `stash@{0}` poussé entre-temps.
        Step::StashPop(sha) => {
            write(ws, &["stash", "apply", "-q", "--index", sha], neutral).await?;
            let read = Kind::Read(GIT_TIMEOUT);
            let list = git_in(ws, read, &["stash", "list", "--format=%H"], neutral).await?;
            let list = String::from_utf8_lossy(&list);
            match list.lines().position(|h| h == sha) {
                Some(n) => {
                    write(
                        ws,
                        &["stash", "drop", "-q", &format!("stash@{{{n}}}")],
                        neutral,
                    )
                    .await
                }
                None => {
                    tracing::warn!(stash = %sha, "stash applied by undo is no longer in the list");
                    Ok(())
                }
            }
        }
        Step::StashStore(sha) => {
            let args = ["log", "-1", "--format=%s", sha];
            let subject = git_in(ws, Kind::Read(GIT_TIMEOUT), &args, neutral).await?;
            let subject = String::from_utf8_lossy(&subject).trim().to_owned();
            write(ws, &["stash", "store", "-m", &subject, sha], neutral).await
        }
        Step::Restore => Ok(()),
    }
}

/// Checkout principal de l'espace (processus `cat-file` de l'emplacement) et son projet.
pub(super) fn checkout_of(ctx: &OpCtx, checkout_id: &str) -> Result<(PathBuf, String), v1::Error> {
    let checkouts = ctx.projects.db().checkouts().map_err(db_err)?;
    let c = checkouts.into_iter().find(|c| c.id == checkout_id);
    let c = c.ok_or_else(|| err("unknown_workspace", format!("no checkout {checkout_id}")))?;
    Ok((c.path.into(), c.project_id))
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
    let (checkout, project_id) = checkout_of(ctx, &g.checkout_id)?;
    // Inscrite avant l'attente du verrou (vérifié et inscrit d'un coup) : une création, une suppression ou
    // un clone de l'espace la refuse, et elle les refuse jusqu'à sa fin.
    let op = operations::start(
        &ctx.projects,
        v1::Operation {
            kind: GIT_UNDO.into(),
            project_id,
            workspace_id: ws_id.to_owned(),
            label: row.label.clone(),
            ..Default::default()
        },
    )?;
    let out = undo_registered(ctx, &req, row, g, &checkout, &op).await;
    // Le refus éventuel va à la requête : l'opération ne reste jamais en erreur dans la liste.
    op.done(Ok(Default::default()));
    out
}

/// Sorte d'opération de l'annulation (`ProjectSnapshot.operations`).
pub(crate) const GIT_UNDO: &str = "git-undo";

async fn undo_registered(
    ctx: &OpCtx,
    req: &v1::GitUndo,
    row: UndoRow,
    g: super::Gesture,
    checkout: &Path,
    op: &operations::OpHandle,
) -> Result<v1::UndoPlan, v1::Error> {
    let ws_id = req.workspace_id.as_str();
    let (g, lock) = super::lock_gesture(ctx, ws_id, &g, Some(op)).await?;
    let out = undo_locked(ctx, req, row, &g, checkout, op).await;
    // Quelle que soit l'issue, relevé refait avant de rendre le verrou (modèle du tirer).
    if !req.dry_run {
        super::remote::reclassify(ctx, &g).await;
    }
    drop(lock);
    if out.as_ref().is_ok_and(|p| p.done) {
        ctx.projects.scm.poke(ws_id);
    }
    out
}

/// Corps de l'annulation sous le `write_lock` de l'espace. HEAD et l'arbre reviennent sur un contenu qui a
/// pu venir d'un distant : modèle du tirer (`remote::tree_moving`, `refs::tree_gate`).
async fn undo_locked(
    ctx: &OpCtx,
    req: &v1::GitUndo,
    row: UndoRow,
    g: &super::Gesture,
    checkout: &Path,
    op: &operations::OpHandle,
) -> Result<v1::UndoPlan, v1::Error> {
    let ws_id = req.workspace_id.as_str();
    let ws = g.path.clone();
    let neutral = super::remote::tree_moving(g);
    // Branches, tags et `refs/stash` sont partagés par les worktrees : verrou du dossier commun pris avant
    // de lire les références, gardé jusqu'à la fin.
    // Attente annulable : l'arrêt annule l'opération (règle J5b–e : jamais d'attente sourde sous la barrière).
    let _common = op
        .or_cancelled(git::common_lock(&ws, &neutral.env()))
        .await??;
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
            Step::ResetSoft(_) | Step::ResetKeep(_) | Step::ResetMixed(_) | Step::DeleteHead(_)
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
    // Seules les étapes que git écrit dans l'arbre passent par la barrière (`refs::tree_gate`) ; `Restore`
    // écrit des octets, sans filtre.
    let moves = |s: &Step| {
        matches!(
            s,
            Step::ResetKeep(_) | Step::ResetMixed(_) | Step::Checkout(_) | Step::StashPop(_)
        )
    };
    if steps.iter().any(moves) {
        super::refs::tree_gate(ctx, g, &neutral).await?;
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
        contents = snapshot::fetch(checkout, &keep).await?;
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
        let x_main = |b: Option<&str>, a: Option<&str>| vec![mv("refs/heads/main", b, a)];
        for op in [OP_COMMIT, OP_AMEND] {
            assert_eq!(
                planned(&row(op, moved, main())),
                [ResetSoft(A.into())],
                "{op}"
            );
        }
        // La branche de la ligne, jamais celle de HEAD au moment d'annuler (n3).
        assert_eq!(
            planned(&row(OP_COMMIT, (None, Some(B)), x_main(None, Some(B)))),
            [DeleteHead("refs/heads/main".into())]
        );
        let on_main = vec![mv(HEAD, Some("refs/heads/main"), Some("refs/heads/main"))];
        assert_eq!(
            planned(&row(OP_COMMIT, (None, Some(B)), on_main)),
            [DeleteHead("refs/heads/main".into())]
        );
        assert_eq!(
            plan(
                &row(OP_COMMIT, (None, Some(B)), vec![]),
                &now_of(&row(OP_COMMIT, (None, Some(B)), vec![]))
            )
            .unwrap_err()
            .code,
            "invalid_argument"
        );
        assert_eq!(planned(&row(OP_PULL, moved, main())), [ResetKeep(A.into())]);
        for op in [OP_MERGE, OP_REBASE, OP_CHERRY_PICK, OP_REVERT, OP_RESET] {
            assert_eq!(
                planned(&row(op, moved, main())),
                [ResetKeep(A.into()), Restore],
                "{op}"
            );
            let bare = UndoRow {
                snapshot: Vec::new(),
                ..row(op, moved, main())
            };
            assert_eq!(planned(&bare), [ResetKeep(A.into())], "{op}");
        }
        assert_eq!(
            planned(&row(OP_RESET_MIXED, moved, main())),
            [ResetMixed(A.into()), Restore]
        );
        let unstaged = UndoRow {
            snapshot: Vec::new(),
            ..row(OP_RESET_MIXED, moved, main())
        };
        assert_eq!(planned(&unstaged), [ResetMixed(A.into())]);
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
        let here = vec![
            mv(HEAD, Some(A), Some("refs/heads/x")),
            mv("refs/heads/x", None, Some(A)),
        ];
        assert_eq!(
            planned(&row(OP_BRANCH_CREATE, still, here)),
            [Checkout(A.into()), DeleteRef("refs/heads/x".into())]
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
            [Restore, ResetKeep(B.into())]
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
                .env("HOME", self.dir.path())
                .env_remove("XDG_CONFIG_HOME")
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

    /// Ligne posée telle quelle dans le journal de `w`.
    fn push(b: &Bench, row: UndoRow) {
        let row = UndoRow {
            workspace_id: "w".into(),
            created_at: crate::db::now_ms(),
            ..row
        };
        b.ctx.projects.db().undo_push(&row).unwrap();
    }

    /// I1 : une branche du dépôt nommée `-Cmain` n'est jamais lue comme une option (`switch -Cmain`
    /// réinitialiserait `main` de force) : refusée, `main` intact.
    #[tokio::test]
    async fn dash_branch_never_becomes_an_option() {
        let b = bench();
        let main = b.out(&["rev-parse", "main"]);
        b.git(&["switch", "-q", "-c", "autre"]);
        b.git(&["commit", "-q", "--allow-empty", "-m", "autre"]);
        let head = b.out(&["rev-parse", "HEAD"]);
        b.git(&["update-ref", "refs/heads/-Cmain", &main]);
        push(
            &b,
            UndoRow {
                op: OP_CHECKOUT.into(),
                label: "x".into(),
                refs: vec![crate::db::RefMove {
                    name: HEAD.into(),
                    before: Some("refs/heads/-Cmain".into()),
                    after: Some("refs/heads/autre".into()),
                }],
                head_before: Some(head.clone()),
                head_after: Some(head.clone()),
                ..Default::default()
            },
        );
        let e = b.undo(false).await.unwrap_err();
        assert_eq!(e.code, "invalid_argument");
        assert_eq!(b.out(&["rev-parse", "main"]), main);
        assert_eq!(b.out(&["symbolic-ref", "HEAD"]), "refs/heads/autre");
    }

    /// I2 : un stash poussé entre-temps (worktree voisin, même `refs/stash`) n'est jamais celui réappliqué
    /// ni retiré : le stash de la ligne est appliqué par son sha, puis retiré à sa place.
    #[tokio::test]
    async fn stash_pop_targets_its_sha() {
        let b = bench();
        b.commit("base\n").await;
        std::fs::write(b.ws.join("f"), "le nôtre\n").unwrap();
        b.git(&["stash", "push", "-q"]);
        let ours = b.out(&["rev-parse", "refs/stash"]);
        let wt = b.dir.path().join("voisin");
        b.git(&["worktree", "add", "-q", wt.to_str().unwrap()]);
        std::fs::write(wt.join("f"), "le voisin\n").unwrap();
        sh_git(&wt, &["stash", "push", "-q"]);
        let theirs = b.out(&["rev-parse", "refs/stash"]);
        let row = UndoRow::default();
        let n = Neutral::default();
        run(&b.ws, &Step::StashPop(ours.clone()), &row, "m", &n)
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(b.ws.join("f")).unwrap(),
            "le nôtre\n"
        );
        assert_eq!(b.out(&["stash", "list", "--format=%H"]), theirs);
    }

    /// I3 : premier commit annulé alors que HEAD est détachée sur lui : refusé, `.git/HEAD` jamais effacé.
    #[tokio::test]
    async fn delete_head_never_removes_detached_head() {
        let b = bench_at(true);
        std::fs::write(b.ws.join("f"), "un\n").unwrap();
        b.git(&["add", "f"]);
        b.git(&["commit", "-q", "-m", "premier"]);
        let sha = b.out(&["rev-parse", "HEAD"]);
        b.git(&["switch", "-q", "--detach"]);
        let row = UndoRow {
            head_after: Some(sha.clone()),
            ..Default::default()
        };
        let step = Step::DeleteHead("refs/heads/main".into());
        let e = run(&b.ws, &step, &row, "m", &Neutral::default())
            .await
            .unwrap_err();
        assert_eq!(e.code, "undo_stale");
        assert!(b.ws.join(".git/HEAD").is_file());
        assert_eq!(b.out(&["rev-parse", "HEAD"]), sha);
    }

    /// I4 : l'annulation est une opération `git-undo` inscrite dès avant l'attente du verrou : une
    /// suppression qui démarre pendant elle est refusée ; une suppression en cours la refuse.
    #[tokio::test]
    async fn undo_and_delete_exclude_each_other() {
        let b = bench();
        b.commit("un\n").await;
        let delete = || v1::Operation {
            kind: "delete".into(),
            project_id: "p".into(),
            workspace_id: "w".into(),
            ..Default::default()
        };
        let running = crate::projects::operations::start(&b.ctx.projects, delete()).unwrap();
        assert_eq!(b.undo(false).await.unwrap_err().code, "conflict");
        running.done(Ok(Default::default()));
        let held = git::write_lock(&b.ws).await;
        let ctx = b.ctx.clone();
        let req = v1::GitUndo {
            workspace_id: "w".into(),
            dry_run: false,
        };
        let task = tokio::spawn(async move { undo(&ctx, req).await });
        let undoing = |b: &Bench| {
            let list = b.ctx.projects.operations.list();
            list.iter()
                .any(|o| o.kind == "git-undo" && o.workspace_id == "w")
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !undoing(&b) {
            assert!(
                std::time::Instant::now() < deadline,
                "git-undo jamais inscrite"
            );
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let refused = crate::projects::operations::start(&b.ctx.projects, delete());
        assert_eq!(refused.err().map(|e| e.code).as_deref(), Some("conflict"));
        drop(held);
        task.await.unwrap().unwrap();
        assert!(!undoing(&b), "opération retirée à la fin");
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
        // La première vérification passe (aucune commande) : l'annulation s'inscrit, puis attend le verrou.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !b
            .ctx
            .projects
            .operations
            .list()
            .iter()
            .any(|o| o.kind == GIT_UNDO)
        {
            assert!(
                std::time::Instant::now() < deadline,
                "git-undo jamais inscrite"
            );
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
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

    /// Une entrée du reflog qui ne déplace pas HEAD (`checkout` de la même branche) n'empêche pas d'annuler.
    #[tokio::test]
    async fn noop_reflog_entry_keeps_undo() {
        let b = bench();
        let (before, _) = b.commit("un\n").await;
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
        b.git(&["checkout", "-q", "main"]);
        b.git(&["reset", "-q", "--hard"]);
        b.undo(false).await.unwrap();
        assert_eq!(b.out(&["rev-parse", "HEAD"]), before);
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

    /// Arrêt pendant qu'un geste attend le `write_lock` (qu'un git abandonné peut garder) : il rend `db`
    /// aussitôt, sans attendre le verrou ; une annulation en attente est annulée par l'arrêt des opérations.
    #[tokio::test]
    async fn shutdown_during_gesture_wait_returns_within_budget() {
        let b = bench();
        b.commit("un\n").await;
        std::fs::write(b.ws.join("f"), "deux\n").unwrap();
        let held = git::write_lock(&b.ws).await;
        let ctx = b.ctx.clone();
        let req = v1::GitStage {
            workspace_id: "w".into(),
            paths: vec!["f".into()],
            ..Default::default()
        };
        let stage = tokio::spawn(async move { crate::scm::stage::stage(&ctx, req).await });
        let ctx = b.ctx.clone();
        let undo = tokio::spawn(async move {
            undo(
                &ctx,
                v1::GitUndo {
                    workspace_id: "w".into(),
                    dry_run: false,
                },
            )
            .await
        });
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        assert!(!stage.is_finished() && !undo.is_finished());
        let budget = std::time::Duration::from_secs(2);
        crate::projects::operations::shutdown(&b.ctx).await;
        let undone = tokio::time::timeout(budget, undo).await.unwrap().unwrap();
        assert_eq!(undone.unwrap_err().code, "cancelled");
        let close = tokio::spawn({
            let gate = b.ctx.writes.clone();
            async move { gate.close().await }
        });
        let staged = tokio::time::timeout(budget, stage).await.unwrap().unwrap();
        assert_eq!(staged.unwrap_err().code, "db");
        close.await.unwrap();
        drop(held);
        assert_eq!(b.out(&["diff", "--cached", "--name-only"]), "");
    }

    /// n3 : premier commit annulé après un `switch -c autre` sur le même sha (même seconde : le reflog ne
    /// dit rien) : refusé, jamais `autre` supprimée à la place de `main`.
    #[tokio::test]
    async fn delete_head_targets_the_journaled_branch() {
        let b = bench_at(true);
        std::fs::write(b.ws.join("f"), "un\n").unwrap();
        b.git(&["add", "f"]);
        b.journaled(OP_COMMIT, &["refs/heads/main"], &[], |b| {
            b.git(&["commit", "-q", "-m", "premier"])
        })
        .await;
        let sha = b.out(&["rev-parse", "HEAD"]);
        b.git(&["switch", "-q", "-c", "autre"]);
        assert_eq!(b.undo(false).await.unwrap_err().code, "undo_stale");
        assert_eq!(b.out(&["rev-parse", "refs/heads/autre"]), sha);
        assert_eq!(b.out(&["rev-parse", "refs/heads/main"]), sha);
    }

    /// n1 : les références sont lues sous le verrou du dossier commun. Une branche déplacée pendant
    /// l'attente de ce verrou (par un worktree voisin) : `undo_stale`, jamais renommée.
    #[tokio::test]
    async fn refs_read_under_the_common_lock() {
        let b = bench();
        let head = b.out(&["rev-parse", "HEAD"]);
        b.journaled(
            OP_BRANCH_RENAME,
            &["refs/heads/x", "refs/heads/y"],
            &[],
            |b| {
                b.git(&["branch", "x"]);
                b.git(&["branch", "-m", "x", "y"]);
            },
        )
        .await;
        // La ligne a été prise avant `x` : la refaire comme un vrai renommage.
        let mut row = b.ctx.projects.db().undo_last("w").unwrap().unwrap();
        row.refs[0].before = Some(head.clone());
        b.ctx.projects.db().undo_delete(row.id).unwrap();
        push(&b, row);
        let common = git::common_dir(&b.ws).await.unwrap();
        let held = git::write_lock(&common).await;
        let ctx = b.ctx.clone();
        let req = v1::GitUndo {
            workspace_id: "w".into(),
            dry_run: false,
        };
        let task = tokio::spawn(async move { undo(&ctx, req).await });
        // Inscrite, puis le temps d'arriver au verrou commun.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !b
            .ctx
            .projects
            .operations
            .list()
            .iter()
            .any(|o| o.kind == GIT_UNDO)
        {
            assert!(
                std::time::Instant::now() < deadline,
                "git-undo jamais inscrite"
            );
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
        // HEAD ne bouge pas : seule la garde de `y` peut refuser.
        let other = b.out(&["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "voisin"]);
        b.git(&["update-ref", "refs/heads/y", &other]);
        drop(held);
        assert_eq!(task.await.unwrap().unwrap_err().code, "undo_stale");
        assert!(
            b.out(&["rev-parse", "-q", "--verify", "refs/heads/x"])
                .is_empty()
        );
    }

    /// Final I1 : un geste glissé entre la fin de git et la ligne du journal (verrou rendu, barrière pas
    /// encore prise) ne fausse plus les valeurs d'après. Commit sur `main`, puis `feat` extraite dans
    /// l'intervalle : la ligne garde `main`, l'annulation refuse, `feat` reste sur son commit.
    #[tokio::test]
    async fn gesture_in_the_journal_gap_never_moves_another_branch() {
        use std::sync::Arc;
        use tokio::sync::Notify;
        let b = bench();
        b.git(&["switch", "-q", "-c", "feat"]);
        b.git(&["commit", "-q", "--allow-empty", "-m", "z"]);
        let z = b.out(&["rev-parse", "feat"]);
        b.git(&["switch", "-q", "main"]);
        std::fs::write(b.ws.join("f"), "y\n").unwrap();
        b.git(&["add", "f"]);
        let (reached, resume) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
        *b.ctx.projects.operations.before_journal.lock().unwrap() =
            Some((reached.clone(), resume.clone()));
        let req = v1::GitCommit {
            workspace_id: "w".into(),
            message: "y".into(),
            ..Default::default()
        };
        crate::scm::commit::commit(&b.ctx, req).await.unwrap();
        let wait = std::time::Duration::from_secs(15);
        tokio::time::timeout(wait, reached.notified())
            .await
            .unwrap();
        let y = b.out(&["rev-parse", "main"]);
        assert_ne!(y, z);
        b.git(&["switch", "-q", "feat"]);
        resume.notify_one();
        let deadline = std::time::Instant::now() + wait;
        let row = loop {
            let busy = !b.ctx.projects.operations.list().is_empty();
            if let Some(row) = b.ctx.projects.db().undo_last("w").unwrap()
                && !busy
            {
                break row;
            }
            assert!(std::time::Instant::now() < deadline, "ligne jamais écrite");
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        };
        assert_eq!(row.head_after.as_deref(), Some(y.as_str()));
        let e = b.undo(false).await.unwrap_err();
        assert_eq!(e.code, "undo_stale", "{}", e.message);
        assert_eq!(b.out(&["rev-parse", "feat"]), z, "feat déplacée");
        assert_eq!(b.out(&["rev-parse", "main"]), y);
    }
}
