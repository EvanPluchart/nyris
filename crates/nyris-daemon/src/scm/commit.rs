//! Valider et modifier le dernier commit (spec §5.6) : opération longue `git-commit`, message sur l'entrée
//! de git (`commit -F -`, jamais en argument), sortie des crochets en direct, journalisée (`commit`,
//! `amend`).

use std::path::Path;

use nyris_protocol::v1;

use super::admission::Queue;
use super::config::Neutral;
use super::exec::{GitCmd, Kind};
use super::journal::{self, HEAD, OP_AMEND, OP_COMMIT};
use super::remote::read;
use crate::projects::err;
use crate::projects::git::GIT_TIMEOUT;
use crate::projects::operations::{self, OpCtx, OpHandle};

/// Sorte d'opération d'un commit (`ProjectSnapshot.operations`).
pub(crate) const GIT_COMMIT: &str = "git-commit";
/// Fin du stderr gardée dans le message d'erreur.
const MESSAGE_TAIL: usize = 4096;

/// Opération git en cours dans `ws` (`merge`, `rebase`, `am`…), lue sur le disque.
pub(super) async fn operation(ws: &Path) -> Result<Option<String>, v1::Error> {
    let Some(dir) = super::status::git_dir(ws) else {
        return Ok(None);
    };
    tokio::task::spawn_blocking(move || super::status::detect_operation(&dir).map(|o| o.kind))
        .await
        .map_err(|e| err("io", format!("operation probe: {e}")))
}

fn am_refused() -> v1::Error {
    err("conflicts", "git am in progress")
}

/// `GitCommit` : refus immédiats (approbation, `git am`, message vide), puis l'opération `git-commit` dans
/// sa propre tâche ; `then` (pousser, synchroniser) enchaîne dans la même opération (`remote::ran`).
pub(crate) async fn commit(
    ctx: &OpCtx,
    req: v1::GitCommit,
) -> Result<v1::response::Result, v1::Error> {
    let ws_id = req.workspace_id.clone();
    let first = super::gesture_guard(ctx, &ws_id).await?;
    let state = operation(&first.path).await?;
    if state.as_deref() == Some("am") {
        return Err(am_refused());
    }
    // Finir une fusion (`MERGE_MSG`) ou modifier sans changer le message : seuls cas sans message.
    if req.message.trim().is_empty() && !req.amend && state.as_deref() != Some("merge") {
        return Err(err("invalid_argument", "empty commit message"));
    }
    let (_, project_id) = super::undo::checkout_of(ctx, &first.checkout_id)?;
    let op = operations::start(
        &ctx.projects,
        v1::Operation {
            kind: GIT_COMMIT.into(),
            project_id: project_id.clone(),
            workspace_id: ws_id.clone(),
            label: match req.amend {
                true => journal::label(OP_AMEND, ""),
                false => journal::label(OP_COMMIT, subject(&req.message)),
            },
            ..Default::default()
        },
    )?;
    let started = v1::OperationStarted {
        op_id: op.op_id.clone(),
    };
    let ctx = ctx.clone();
    // Hors de la requête, qui tient la barrière d'écriture.
    tokio::spawn(async move {
        let mut op = op;
        let committed = committed(&ctx, &op, &req, first).await;
        let mut journaled = matches!(committed, Ok(true));
        let mut outcome = committed.map(drop);
        if outcome.is_ok() {
            op.committed();
        }
        let then = match req.then() {
            v1::GitThen::None => None,
            v1::GitThen::Push => Some(v1::GitRemoteKind::Push),
            v1::GitThen::Sync => Some(v1::GitRemoteKind::Sync),
        };
        if let (Ok(()), Some(kind)) = (&outcome, then) {
            let remote = v1::GitRemoteOp {
                workspace_id: ws_id.clone(),
                kind: kind.into(),
                ..Default::default()
            };
            outcome = match super::gesture_guard(&ctx, &ws_id).await {
                Ok(g) => super::remote::ran(&ctx, &op, &remote, g)
                    .await
                    .map(|j| journaled |= j),
                Err(e) => Err(e),
            };
        }
        if let Err(e) = &outcome {
            tracing::warn!(op = %op.op_id, code = %e.code, "commit : {}", e.message);
        }
        op.done(outcome.map(|()| v1::OperationResult {
            project_id,
            workspace_id: ws_id,
            journaled: Some(journaled),
            ..Default::default()
        }));
    });
    Ok(v1::response::Result::OperationStarted(started))
}

/// Non approuvé : rien d'indexé, sous-modules ignorés, par rapport à HEAD (au parent de HEAD pour une
/// modification ; arbre vide pour un premier commit modifié). Évite le chemin « nothing to commit » de
/// `git commit`, qui lance `status` et peut entrer dans un sous-module. La modification d'une fusion,
/// toujours permise par git, n'est pas vérifiée.
async fn nothing_staged(ws: &Path, amend: bool, n: &Neutral) -> Result<bool, v1::Error> {
    let mut base = None;
    if amend {
        if read(ws, &["rev-parse", "--verify", "-q", "HEAD^2"], n)
            .await
            .is_ok()
        {
            return Ok(false);
        }
        base = Some(
            match read(ws, &["rev-parse", "--verify", "-q", "HEAD^"], n).await {
                Ok(parent) => parent,
                Err(_) => {
                    let args = ["hash-object", "-t", "tree", "--stdin"];
                    let mut cmd =
                        GitCmd::new(ws, Queue::Interactive, Kind::Read(GIT_TIMEOUT), &args);
                    cmd.stdin = Some(Vec::new());
                    n.apply(&mut cmd);
                    String::from_utf8_lossy(&cmd.run(None, |_| {}).await?.stdout)
                        .trim()
                        .to_owned()
                }
            },
        );
    }
    let mut args = vec![
        "diff",
        "--cached",
        "--name-only",
        "-z",
        "--ignore-submodules=all",
    ];
    args.extend(base.as_deref());
    let mut cmd = GitCmd::new(ws, Queue::Interactive, Kind::Read(GIT_TIMEOUT), &args);
    n.apply(&mut cmd);
    Ok(cmd.run(None, |_| {}).await?.stdout.is_empty())
}

/// Première ligne non vide du message.
fn subject(message: &str) -> &str {
    message
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
}

/// Commit sous le verrou de l'espace ; vrai s'il a écrit une ligne au journal.
async fn committed(
    ctx: &OpCtx,
    op: &OpHandle,
    req: &v1::GitCommit,
    first: super::Gesture,
) -> Result<bool, v1::Error> {
    let ws_id = req.workspace_id.as_str();
    let (g, lock) = super::lock_gesture(ctx, ws_id, &first, Some(op)).await?;
    let (ws, n) = (g.path.clone(), g.writes());
    // Relu sous le verrou.
    let state = operation(&ws).await?;
    if state.as_deref() == Some("am") {
        return Err(am_refused());
    }
    let merging = state.as_deref() == Some("merge");
    if !g.approved && !merging && nothing_staged(&ws, req.amend, &n).await? {
        return Err(err("git_failed", "nothing to commit"));
    }
    // HEAD et sa branche : la branche d'un premier commit est celle que l'annulation videra.
    let symbolic = read(&ws, &["symbolic-ref", "-q", "HEAD"], &n).await.ok();
    let mut refs = vec![HEAD];
    refs.extend(symbolic.as_deref().filter(|b| !b.is_empty()));
    let (kind, label) = match req.amend {
        true => (OP_AMEND, journal::label(OP_AMEND, "")),
        false => {
            let mut detail = subject(&req.message).to_owned();
            if detail.is_empty() {
                detail = merge_subject(&ws).await;
            }
            (OP_COMMIT, journal::label(OP_COMMIT, &detail))
        }
    };
    let pending = journal::begin(&ws, ws_id, kind, label, &refs, &n).await?;
    let mut args = vec!["commit"];
    if req.amend {
        args.push("--amend");
    }
    let empty = req.message.trim().is_empty();
    match empty {
        true => args.push("--no-edit"),
        false => args.extend(["-F", "-"]),
    }
    if merging {
        args.push("--cleanup=strip");
    }
    let mut cmd = GitCmd::new(&ws, Queue::Interactive, Kind::Long, &args);
    cmd.stdin = (!empty).then(|| req.message.clone().into_bytes());
    n.apply(&mut cmd);
    op.progress("Validation", None, "");
    // Annulé : git (et ses crochets) tués, le verrou rendu à leur mort. Sorti : le verrou revient ici.
    let mut lock = Some(lock);
    let ran = cmd.run_keeping(&mut lock, |line| op.progress("Validation", None, line));
    if let Err(e) = op.or_cancelled(ran).await? {
        return Err(failure(&ws, &n, e).await);
    }
    // Valeurs d'après sous le verrou ; puis la barrière, verrou rendu : la barrière d'abord, puis un
    // verrou, partout (un verrou tenu en attendant la barrière bloquerait l'arrêt).
    let row = pending.close().await?;
    drop(lock);
    let _gate = ctx.writes.enter().await?;
    let journaled = journal::push(ctx, row).await?;
    ctx.projects.scm.gesture_done(ws_id);
    Ok(journaled)
}

/// Sujet de `MERGE_MSG` (fin de fusion sans message).
async fn merge_subject(ws: &Path) -> String {
    let Some(dir) = super::status::git_dir(ws) else {
        return String::new();
    };
    let text = tokio::task::spawn_blocking(move || {
        super::status::read_small(&dir.join("MERGE_MSG"), 4096).unwrap_or_default()
    })
    .await
    .unwrap_or_default();
    subject(&String::from_utf8_lossy(&text)).to_owned()
}

/// Un crochet `pre-commit` ou `commit-msg` tourne pour ce commit : fichier à `--git-path hooks/<nom>`
/// (`core.hooksPath` compris, neutralisé ou non), ou crochet par configuration (`hook.<n>.event`).
async fn hook_present(ws: &Path, n: &Neutral) -> bool {
    for name in ["pre-commit", "commit-msg"] {
        let args = ["rev-parse", "--git-path", &format!("hooks/{name}")];
        if let Ok(path) = read(ws, &args, n).await
            && ws.join(path).is_file()
        {
            return true;
        }
    }
    let args = ["config", "--get-regexp", r"^hook\..*\.event$"];
    let events = read(ws, &args, n).await.unwrap_or_default();
    events.lines().any(|l| {
        let event = l.rsplit(' ').next().unwrap_or("");
        matches!(event, "pre-commit" | "commit-msg")
    })
}

/// Code d'un échec de `git commit` : `signing_failed` (signature refusée), `git_identity_missing`,
/// `hook_failed` (crochet présent, aucun autre motif reconnu), sinon tel quel ; message : fin masquée du
/// stderr.
async fn failure(ws: &Path, n: &Neutral, e: v1::Error) -> v1::Error {
    let cut = e.message.len().saturating_sub(MESSAGE_TAIL);
    let message = e.message[e.message.ceil_char_boundary(cut)..].to_owned();
    if e.code != "git_failed" {
        return v1::Error { message, ..e };
    }
    let m = e.message.as_str();
    let signing = || async {
        read(ws, &["config", "--type=bool", "--get", "commit.gpgsign"], n)
            .await
            .is_ok_and(|v| v == "true")
    };
    if m.contains("gpg failed to sign")
        || m.contains("error: Couldn't load public key")
        || (m.contains("failed to write commit object") && signing().await)
    {
        return err("signing_failed", message);
    }
    if [
        "Please tell me who you are",
        "identity unknown",
        "empty ident name",
    ]
    .iter()
    .any(|s| m.contains(s))
    {
        return err("git_identity_missing", message);
    }
    let known = m
        .lines()
        .any(|l| l.starts_with("fatal: ") || l.starts_with("error: "))
        || [
            "nothing to commit",
            "nothing added to commit",
            "no changes added to commit",
        ]
        .iter()
        .any(|s| m.contains(s));
    if !known && hook_present(ws, n).await {
        return err("hook_failed", message);
    }
    err("git_failed", message)
}
