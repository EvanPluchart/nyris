//! Nettoyage, côté écriture : le calendrier, le plan en attente, `CleanupRun`, la veille et les branches
//! gardées.
//!
//! - Le passage planifié (`FIRST_RUN` après le démarrage, puis toutes les `EVERY`, sur l'horloge tokio)
//!   dresse le plan, ferme les terminaux au repos des verdicts `sleep` (seule action sans question) et
//!   marque le plan en attente. Il ne supprime jamais rien.
//! - `CleanupRun`, envoyé par un client, est seul à supprimer. Chaque cible est réévaluée sur des preuves
//!   fraîches juste avant : un doute la saute, sa cause gardée dans le plan. Rien hors de la racine des
//!   espaces, ni un lien ; jamais `--force` ; jamais un espace où vit une opération, un terminal ou un
//!   processus à l'écoute.
//! - Branches gardées (J3 décision 13) : locales, sans worktree, ni la branche par défaut ni une base
//!   rangée, ancêtres de la branche par défaut (`proof: base`). Chaque suppression est journalisée avant
//!   `git branch -D`, sous l'espace principal de son emplacement : ⌘Z la rend.
//!
//! Arrêt du démon : `CleanupRun` est hors de `mutates()` ; chaque écriture locale prend `enter()`, chaque
//! attente (preuves, verrous, opération) cède à `closing()`, et le lot s'arrête entre deux cibles.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

use nyris_protocol::upkeep::{BRANCHES_MAX, CANDIDATES_MAX, TEXT_MAX};
use nyris_protocol::v1;
use serde_json::{Map, Value, json};
use tokio::sync::broadcast;
use tokio::time::{Instant, MissedTickBehavior};

use super::evidence::{self, Limits, Scope, Target};
use super::policy::Rules;
use super::rules::{self, CLASSIFIER_VERSION, KeepCause, Verdict};
use super::{DISMISSED_KEY, announce, candidate};
use crate::db::{CheckoutRow, Db, now_ms};
use crate::projects::delete::{self, mode_of};
use crate::projects::discovery::db_err;
use crate::projects::git::{self, Mode, parse_worktree_list};
use crate::projects::naming::{workspace_settings, workspaces_root};
use crate::projects::operations::OpCtx;
use crate::projects::orca_import::sha256_hex;
use crate::projects::{bases, config, err};
use crate::scm::admission::Queue;
use crate::scm::catfile::is_sha;
use crate::scm::config::Neutral;
use crate::scm::journal::{self, ref_ok};
use crate::scm::{Gesture, Reader, read_location};
use crate::terminals::home_dir;
use crate::upkeep::ports::identity;

/// Premier passage après le démarrage (décision 11 : un passage dû part là, sans rattrapage en rafale).
pub(crate) const FIRST_RUN: Duration = Duration::from_secs(120);
/// Cadence des passages.
pub(crate) const EVERY: Duration = Duration::from_secs(3600);
/// Fermeture d'un terminal mis en veille, au plus (un pty-host muet ne retient pas le passage).
const KILL_WAIT: Duration = Duration::from_secs(5);
/// Clé de `daemon_settings` : `{ last_run_at, snoozed }` (`snoozed` : `hash` du plan remis à plus tard).
const STATE_KEY: &str = "cleanup.state";

/// Plan qui attend la réponse d'un client.
pub(crate) struct Pending {
    targets: Vec<v1::CleanupTarget>,
    branches: Vec<v1::KeptBranch>,
    /// SHA-256 des paires (espace, empreinte) et des branches, triées.
    hash: String,
}

impl Pending {
    /// Ce que `plan` demande : ses verdicts `delete` non écartés ; ses branches gardées seulement sous une
    /// règle générale (sinon elles restent dans l'aperçu manuel).
    fn of(plan: &v1::CleanupPlan, general: bool) -> Pending {
        let mut targets: Vec<v1::CleanupTarget> = plan
            .items
            .iter()
            .filter(|c| c.action == "delete" && !c.dismissed)
            .map(|c| v1::CleanupTarget {
                workspace_id: c.workspace_id.clone(),
                fingerprint: c.fingerprint.clone(),
            })
            .collect();
        targets.sort_by(|a, b| {
            (&a.workspace_id, &a.fingerprint).cmp(&(&b.workspace_id, &b.fingerprint))
        });
        let mut branches = match general {
            true => plan.branches.clone(),
            false => Vec::new(),
        };
        branches.sort_by(|a, b| {
            (&a.project_id, &a.branch, &a.sha).cmp(&(&b.project_id, &b.branch, &b.sha))
        });
        let mut text = String::new();
        for t in &targets {
            text += &format!("w\0{}\0{}\n", t.workspace_id, t.fingerprint);
        }
        for b in &branches {
            text += &format!("b\0{}\0{}\0{}\n", b.project_id, b.branch, b.sha);
        }
        Pending {
            hash: sha256_hex(&text),
            targets,
            branches,
        }
    }

    fn is_empty(&self) -> bool {
        self.targets.is_empty() && self.branches.is_empty()
    }
}

fn shutting_down() -> v1::Error {
    err("db", "daemon shutting down")
}

/// `hash` du plan remis à plus tard.
fn snoozed(db: &Db) -> String {
    let state = db.setting_get(STATE_KEY).ok().flatten();
    let snoozed = state.as_ref().and_then(|s| s.get("snoozed")?.as_str());
    snoozed.unwrap_or_default().to_owned()
}

/// `cleanup.state` changé par `edit`, sous la barrière d'écriture (arrêt : `db`).
async fn put_state(
    ctx: &OpCtx,
    edit: impl FnOnce(&mut Map<String, Value>),
) -> Result<(), v1::Error> {
    let _gate = ctx.writes.enter().await?;
    let db = ctx.projects.db();
    let mut state = match db.setting_get(STATE_KEY) {
        Ok(Some(Value::Object(state))) => state,
        _ => Map::new(),
    };
    edit(&mut state);
    db.setting_put(STATE_KEY, &Value::Object(state))
        .map_err(db_err)
}

/// Calendrier : `pass` `FIRST_RUN` après le démarrage, puis toutes les `EVERY`. Un réveil après une veille
/// longue (horloge qui saute) donne un seul passage, jamais une rafale (`Delay`).
pub(crate) async fn schedule<F, Fut>(mut pass: F)
where
    F: FnMut() -> Fut,
    Fut: Future<Output = ()>,
{
    let mut every = tokio::time::interval_at(Instant::now() + FIRST_RUN, EVERY);
    every.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        every.tick().await;
        pass().await;
    }
}

/// Le calendrier du démon.
pub(crate) async fn scheduled(ctx: OpCtx) {
    schedule(|| pass(&ctx)).await;
}

/// Passage planifié : le plan dressé (`preview`, branches seulement sous une règle générale), la veille
/// faite, le plan marqué en attente. Un échec (l'arrêt compris) attend le passage suivant.
async fn pass(ctx: &OpCtx) {
    let general = Rules::load(&ctx.projects.db()).has_enabled_general();
    match super::preview_with(ctx, true, &Limits::default(), general).await {
        Ok(plan) => settle(ctx, &plan, general).await,
        Err(e) => tracing::info!(code = %e.code, "nettoyage : passage sauté"),
    }
}

/// Suite du passage : veille, puis le plan en attente s'il demande quelque chose qui n'a pas été remis à
/// plus tard (`UpkeepChanged{cleanup}` s'il change), puis `last_run_at`.
async fn settle(ctx: &OpCtx, plan: &v1::CleanupPlan, general: bool) {
    sleep_idle(ctx, plan).await;
    let pending = Pending::of(plan, general);
    let asks = !pending.is_empty() && pending.hash != snoozed(&ctx.projects.db());
    let changed = {
        let mut kept = ctx.projects.upkeep.cleanup.pending();
        let before = kept.as_ref().map(|p| p.hash.clone());
        *kept = asks.then_some(pending);
        before != kept.as_ref().map(|p| p.hash.clone())
    };
    if changed {
        announce(ctx);
    }
    let ran = put_state(ctx, |s| {
        s.insert("last_run_at".into(), json!(now_ms()));
    });
    if let Err(e) = ran.await {
        tracing::info!(code = %e.code, "nettoyage : dernier passage non rangé");
    }
}

/// Verdicts `sleep` : chaque terminal au repos de l'espace est fermé ; jamais dans un espace montré (règle
/// de J3d, relue avant chaque terminal). Un terminal occupé bloque déjà (`running-terminal`).
async fn sleep_idle(ctx: &OpCtx, plan: &v1::CleanupPlan) {
    for c in plan.items.iter().filter(|c| c.action == "sleep") {
        for id in ctx.terminals.live_in(&c.workspace_id) {
            if crate::upkeep::shown(&ctx.projects).contains(&c.workspace_id) {
                break;
            }
            if !matches!(ctx.terminals.probe(&id).await, Ok(v1::ProbeState::Idle)) {
                continue;
            }
            let kill = v1::TerminalKill {
                terminal_id: id,
                only_if_exited: false,
            };
            match tokio::time::timeout(KILL_WAIT, ctx.terminals.kill(kill)).await {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    tracing::info!(code = %e.code, "nettoyage : veille, terminal non fermé")
                }
                Err(_) => tracing::info!("nettoyage : veille, pty-host muet"),
            }
        }
    }
}

/// `CleanupRun` : plafonds de `CleanupPlan` vérifiés (`invalid_argument`), arrêt commencé refusé (`db`),
/// puis le lot dans sa propre tâche ; rend son identifiant dès la prise en compte.
pub(crate) async fn run(ctx: &OpCtx, req: v1::CleanupRun) -> Result<String, v1::Error> {
    limits(&req)?;
    drop(ctx.writes.enter().await?);
    let id = uuid::Uuid::now_v7().to_string();
    let ctx = ctx.clone();
    let batch_id = id.clone();
    tokio::spawn(async move { batch(&ctx, req, batch_id).await });
    Ok(id)
}

fn limits(req: &v1::CleanupRun) -> Result<(), v1::Error> {
    let long = |s: &String| s.len() > TEXT_MAX;
    let target = |t: &v1::CleanupTarget| long(&t.workspace_id) || long(&t.fingerprint);
    let branch = |b: &v1::KeptBranch| {
        [&b.project_id, &b.branch, &b.sha, &b.proof]
            .into_iter()
            .any(long)
    };
    let over = req.delete.len() > CANDIDATES_MAX
        || req.dismiss.len() > CANDIDATES_MAX
        || req.branches.len() > BRANCHES_MAX
        || req.delete.iter().chain(&req.dismiss).any(target)
        || req.branches.iter().any(branch);
    match over {
        true => Err(err(
            "invalid_argument",
            "cleanup run beyond the plan's limits",
        )),
        false => Ok(()),
    }
}

/// Le lot `id`, un à la fois : refus rangés, report, suppressions confirmées, branches gardées. Plus rien
/// n'attend ensuite, et `UpkeepChanged{cleanup}` part avec `id` et l'issue de chaque cible traitée. Un refus
/// `db` (arrêt) arrête le lot : les cibles suivantes n'ont pas d'issue.
async fn batch(ctx: &OpCtx, req: v1::CleanupRun, id: String) {
    let service = &ctx.projects.upkeep.cleanup;
    let _batch = tokio::select! {
        biased;
        () = ctx.writes.closing() => return,
        batch = service.batch.lock() => batch,
    };
    let mut done = Vec::new();
    let ran = async {
        if !req.dismiss.is_empty() {
            dismiss(ctx, &req.dismiss).await?;
        }
        if req.later {
            snooze(ctx).await?;
        }
        for t in &req.delete {
            done.push(delete_target(ctx, t).await?);
        }
        for b in &req.branches {
            done.push(delete_branch(ctx, b).await?);
        }
        Ok::<_, v1::Error>(())
    };
    if let Err(e) = ran.await {
        tracing::info!(code = %e.code, "nettoyage : lot arrêté");
    }
    *service.pending() = None;
    ctx.projects
        .publish(v1::event::Kind::UpkeepChanged(v1::UpkeepChanged {
            kinds: vec!["cleanup".into()],
            batch_id: id,
            done,
            ..Default::default()
        }));
}

/// `dismiss` : chaque (espace, empreinte) rangé avec `CLASSIFIER_VERSION` ; ceux d'un espace oublié retirés.
async fn dismiss(ctx: &OpCtx, asked: &[v1::CleanupTarget]) -> Result<(), v1::Error> {
    {
        let _gate = ctx.writes.enter().await?;
        let db = ctx.projects.db();
        let live: HashSet<String> = super::targets(&db)?.into_iter().map(|t| t.ws.id).collect();
        let mut map = match db.setting_get(DISMISSED_KEY) {
            Ok(Some(Value::Object(map))) => map,
            _ => Map::new(),
        };
        map.retain(|ws, _| live.contains(ws));
        for t in asked.iter().filter(|t| live.contains(&t.workspace_id)) {
            let d = json!({"fingerprint": t.fingerprint, "classifier_version": CLASSIFIER_VERSION});
            map.insert(t.workspace_id.clone(), d);
        }
        db.setting_put(DISMISSED_KEY, &Value::Object(map))
            .map_err(db_err)?;
    }
    let mut plan = ctx.projects.upkeep.cleanup.plan();
    for c in &mut plan.items {
        let same = |t: &v1::CleanupTarget| {
            t.workspace_id == c.workspace_id && t.fingerprint == c.fingerprint
        };
        c.dismissed |= asked.iter().any(same);
    }
    Ok(())
}

/// `later` : le `hash` du plan en attente rangé ; le même plan n'est plus reproposé.
async fn snooze(ctx: &OpCtx) -> Result<(), v1::Error> {
    let hash = ctx
        .projects
        .upkeep
        .cleanup
        .pending()
        .as_ref()
        .map(|p| p.hash.clone());
    let Some(hash) = hash else {
        return Ok(());
    };
    put_state(ctx, |s| {
        s.insert("snoozed".into(), json!(hash));
    })
    .await
}

/// Une opération vit sur l'espace `ws` (`git-*` abandonnée comprise, J5a la garde jusqu'à la fin de git), ou
/// une création ou une suppression sur son projet `project` : elle tiendrait le `serial` de l'emplacement, et
/// la suppression attendrait sur une preuve qui se périme.
fn busy(ctx: &OpCtx, ws: &str, project: &str) -> bool {
    let running = |o: &v1::Operation| {
        o.error.is_none()
            && (o.workspace_id == ws
                || (!project.is_empty()
                    && o.project_id == project
                    && matches!(o.kind.as_str(), "create" | "delete")))
    };
    ctx.projects.operations.list().iter().any(running)
}

/// Relu juste avant `delete::start_guarded` : depuis l'aperçu, l'espace est montré, un terminal s'y est
/// ouvert, ou une opération vit sur lui ou sur son projet (N3).
fn taken(ctx: &OpCtx, ws: &str, project: &str) -> bool {
    crate::upkeep::shown(&ctx.projects).contains(ws)
        || !ctx.terminals.live_in(ws).is_empty()
        || busy(ctx, ws, project)
}

/// Le dossier de `t` est un vrai dossier (ni lien ni jonction : jamais suivi), sous la racine des espaces
/// de son emplacement (`naming::workspaces_root`), les deux chemins résolus, et n'est pas la racine.
fn inside_root(ctx: &OpCtx, t: &Target) -> bool {
    let Some(checkout) = &t.checkout else {
        return false;
    };
    let home = home_dir();
    let root = workspaces_root(
        &workspace_settings(&ctx.settings),
        checkout,
        Path::new(&home),
    );
    let path = Path::new(&t.ws.path);
    let plain = path
        .symlink_metadata()
        .is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink());
    if home.is_empty() || !root.is_absolute() || !path.is_absolute() || !plain {
        return false;
    }
    match (dunce::canonicalize(&root), dunce::canonicalize(path)) {
        (Ok(root), Ok(real)) => real.starts_with(&root) && real != root,
        _ => false,
    }
}

/// Issue d'un espace du lot.
fn ws_done(ws: &str, outcome: &str, cause: Option<KeepCause>) -> v1::CleanupDone {
    v1::CleanupDone {
        workspace_id: ws.into(),
        outcome: outcome.into(),
        keep_cause: cause.map(|c| c.id().into()).unwrap_or_default(),
        ..Default::default()
    }
}

/// Une cible confirmée : réévaluée sur des preuves fraîches (hors de la barrière), puis supprimée par
/// `delete::start` seulement si tout le permet encore ; sinon sautée, sa cause gardée dans le plan. Rend
/// son issue ; `Err` : arrêt du démon, le lot s'arrête.
async fn delete_target(ctx: &OpCtx, t: &v1::CleanupTarget) -> Result<v1::CleanupDone, v1::Error> {
    let ws = t.workspace_id.as_str();
    let (target, rules, dismissed) = {
        let db = ctx.projects.db();
        let found = super::targets(&db)?.into_iter().find(|x| x.ws.id == ws);
        (found, Rules::load(&db), super::dismissed(&db))
    };
    let Some(target) = target else {
        tracing::info!(workspace = ws, "nettoyage : cible partie");
        forget_item(ctx, ws);
        return Ok(ws_done(ws, "gone", None));
    };
    let project = target.checkout.as_ref().map(|c| c.project_id.as_str());
    let project = project.unwrap_or_default();
    if busy(ctx, ws, project) {
        return skip(ctx, t, None, KeepCause::Busy);
    }
    if !inside_root(ctx, &target) {
        return skip(ctx, t, None, KeepCause::NotRemovable);
    }
    let shown = crate::upkeep::shown(&ctx.projects);
    let limits = Limits::default();
    let scope = Scope {
        rules: &rules,
        shown: &shown,
        dismissed: &dismissed,
        limits: &limits,
    };
    let c = tokio::select! {
        biased;
        () = ctx.writes.closing() => return Err(shutting_down()),
        c = evidence::collect(ctx, &target, &scope) => c,
    };
    let verdict = rules::evaluate(&c.input, &rules, now_ms());
    let fresh = candidate(&c, &verdict, None);
    match verdict {
        Verdict::Keep { cause, .. } => return skip(ctx, t, Some(fresh), cause),
        Verdict::Delete(_) if fresh.fingerprint == t.fingerprint => {}
        _ => return skip(ctx, t, Some(fresh), KeepCause::Changed),
    }
    if fresh.dismissed {
        return skip(ctx, t, Some(fresh), KeepCause::Dismissed);
    }
    // ponytail: seuls les processus à l'écoute (table des ports) sont vus ; un agent muet hors des terminaux
    // de Nyris ne l'est pas.
    if ctx
        .projects
        .upkeep
        .ports
        .procs_of(ws)
        .into_iter()
        .any(identity::alive)
    {
        return skip(ctx, t, Some(fresh), KeepCause::TerminalRunning);
    }
    // Après confirmation seulement, comme une suppression manuelle (décision 13).
    let asked = v1::WorkspaceDeleteCheck {
        workspace_id: ws.into(),
    };
    let check = tokio::select! {
        biased;
        () = ctx.writes.closing() => return Err(shutting_down()),
        check = delete::check(ctx, asked) => check,
    };
    let check = match check {
        Ok(v1::response::Result::DeleteCheck(check)) => check,
        Ok(_) => return skip(ctx, t, Some(fresh), KeepCause::GitUnknown),
        Err(e) => return refused(ctx, t, fresh, e).await,
    };
    // `delete` fermerait aussi les terminaux au repos : un terminal vivant garde l'espace.
    let cause = if check.live_terminals > 0 {
        Some(KeepCause::TerminalRunning)
    } else if check.dirty {
        Some(KeepCause::UncommittedChanges)
    } else if !check.archive_script.is_empty() && !check.archive_trusted {
        // Orca : il ne se supprime alors que par la vue de l'espace et son dialogue.
        Some(KeepCause::ArchiveScript)
    } else {
        None
    };
    if let Some(cause) = cause {
        return skip(ctx, t, Some(fresh), cause);
    }
    // Jamais `force` : `git worktree remove --force` effacerait les commits locaux d'un sous-module.
    let req = v1::WorkspaceDelete {
        workspace_id: ws.into(),
        force: false,
        ignore_archive_failure: false,
        approved_archive_hash: check.archive_hash,
    };
    if taken(ctx, ws, project) {
        return skip(ctx, t, Some(fresh), KeepCause::Busy);
    }
    tracing::info!(workspace = ws, "nettoyage : suppression confirmée");
    let mut events = ctx.projects.events();
    // Sous la barrière, `start` seul : sa tâche prend `enter()` à chaque écriture, l'attendre ici en la tenant
    // interbloquerait l'arrêt. Gardée : un terminal vivant arrête la suppression (`conflict`), jamais tué.
    let started = {
        let _gate = ctx.writes.enter().await?;
        delete::start_guarded(ctx, req, true).await
    };
    let op = match started {
        Ok(v1::response::Result::OperationStarted(s)) => s.op_id,
        Ok(_) => return skip(ctx, t, Some(fresh), KeepCause::GitUnknown),
        Err(e) => return refused(ctx, t, fresh, e).await,
    };
    let outcome = tokio::select! {
        biased;
        () = ctx.writes.closing() => return Err(shutting_down()),
        outcome = finished(ctx, &mut events, &op) => outcome,
    };
    match outcome {
        Some(Ok(r)) => {
            forget_item(ctx, ws);
            Ok(v1::CleanupDone {
                branch_deleted: !r.branch_kept && r.saved_branch.is_empty(),
                ..ws_done(ws, "deleted", None)
            })
        }
        Some(Err(e)) => refused(ctx, t, fresh, e).await,
        // Issue perdue, mais l'espace est parti : sa ligne aussi (sa branche : inconnue, dite gardée).
        None if matches!(ctx.projects.db().workspace(ws), Ok(None)) => {
            forget_item(ctx, ws);
            Ok(ws_done(ws, "deleted", None))
        }
        None => skip(ctx, t, Some(fresh), KeepCause::GitUnknown),
    }
}

/// Refus de `delete::check`, de `delete::start` ou de l'opération : la cible est sautée avec sa cause
/// (`conflict` : `busy`), issue `failed` ; `db` (arrêt) arrête le lot. Un refus durable (`submodule_refused`,
/// `dirty_worktree`…) est rangé comme un refus de l'utilisateur : plus proposé tant que les preuves ne changent
/// pas (m7). Un refus passager (`conflict`, `git_timeout`, `cancelled`, `git_failed` : verrou, disque…) ne
/// l'est pas : la cible revient au passage suivant, ses preuves relues.
async fn refused(
    ctx: &OpCtx,
    t: &v1::CleanupTarget,
    fresh: v1::CleanupCandidate,
    e: v1::Error,
) -> Result<v1::CleanupDone, v1::Error> {
    if e.code == "db" {
        return Err(e);
    }
    // Le message porte des chemins ou la sortie d'un script : jamais journalisé.
    tracing::info!(workspace = %t.workspace_id, code = %e.code, "nettoyage : suppression refusée");
    let cause = match e.code.as_str() {
        "conflict" => KeepCause::Busy,
        "dirty_worktree" => KeepCause::UncommittedChanges,
        "invalid_argument" | "unknown_workspace" | "not_found" | "shared_link_left" => {
            KeepCause::NotRemovable
        }
        "archive_hook_failed" => KeepCause::ArchiveScript,
        _ => KeepCause::GitUnknown,
    };
    let mut done = skip(ctx, t, Some(fresh), cause)?;
    if !matches!(
        e.code.as_str(),
        "conflict" | "git_timeout" | "cancelled" | "git_failed"
    ) {
        dismiss(ctx, std::slice::from_ref(t)).await?;
    }
    done.outcome = "failed".into();
    Ok(done)
}

/// Issue de l'opération `op`, d'après son `OperationDone`. `None` : évènements perdus et opération finie, ou
/// flux fermé ; issue inconnue.
async fn finished(
    ctx: &OpCtx,
    events: &mut broadcast::Receiver<v1::Event>,
    op: &str,
) -> Option<Result<v1::OperationResult, v1::Error>> {
    let running = |o: &v1::Operation| o.op_id == op && o.error.is_none();
    loop {
        match events.recv().await {
            Ok(e) => {
                if let Some(v1::event::Kind::OperationDone(d)) = e.kind
                    && d.op_id == op
                {
                    return Some(match d.outcome {
                        Some(v1::operation_done::Outcome::Error(e)) => Err(e),
                        Some(v1::operation_done::Outcome::Result(r)) => Ok(r),
                        None => Ok(v1::OperationResult::default()),
                    });
                }
            }
            Err(broadcast::error::RecvError::Lagged(_))
                if ctx.projects.operations.list().iter().any(running) => {}
            Err(_) => return None,
        }
    }
}

/// Cible sautée : sa ligne du plan gardé (la fraîche si elle a été relue) passe à `keep`, cause `cause`,
/// visible dans l'aperçu jusqu'au passage suivant ; issue `skipped`.
fn skip(
    ctx: &OpCtx,
    t: &v1::CleanupTarget,
    fresh: Option<v1::CleanupCandidate>,
    cause: KeepCause,
) -> Result<v1::CleanupDone, v1::Error> {
    tracing::info!(workspace = %t.workspace_id, cause = cause.id(), "nettoyage : cible sautée");
    let mut plan = ctx.projects.upkeep.cleanup.plan();
    let at = plan
        .items
        .iter()
        .position(|c| c.workspace_id == t.workspace_id);
    let old = at.map(|i| plan.items[i].clone());
    let mut row = fresh
        .or_else(|| old.clone())
        .unwrap_or_else(|| v1::CleanupCandidate {
            workspace_id: t.workspace_id.clone(),
            fingerprint: t.fingerprint.clone(),
            ..Default::default()
        });
    (row.reclaimable_bytes, row.reclaimable_known) =
        old.map_or((0, false), |o| (o.reclaimable_bytes, o.reclaimable_known));
    row.action = "keep".into();
    row.keep_cause = cause.id().into();
    match at {
        Some(i) => plan.items[i] = row,
        None if plan.items.len() < CANDIDATES_MAX => plan.items.push(row),
        None => {}
    }
    Ok(ws_done(&t.workspace_id, "skipped", Some(cause)))
}

/// L'espace `ws` est parti : retiré du plan gardé.
fn forget_item(ctx: &OpCtx, ws: &str) {
    ctx.projects
        .upkeep
        .cleanup
        .plan()
        .items
        .retain(|c| c.workspace_id != ws);
}

/// Faits d'un emplacement pour ses branches gardées.
struct Repo {
    r: Reader,
    /// SHA de la branche par défaut.
    base: String,
    /// Jamais proposées : la branche par défaut, les bases rangées (emplacement, espaces), avec et sans leur
    /// distant.
    protected: HashSet<String>,
    /// Extraites dans un worktree (`refs/heads/…`).
    checked_out: HashSet<String>,
}

impl Repo {
    /// `full` (`refs/heads/…`, au sha `sha`) peut être proposée : nom sûr (aucun composant en `-`) d'au plus
    /// `TEXT_MAX` octets, ni extraite ni gardée.
    fn kept(&self, full: &str, sha: &str) -> bool {
        let Some(name) = full.strip_prefix("refs/heads/") else {
            return false;
        };
        ref_ok(full)
            && name.len() <= TEXT_MAX
            && is_sha(sha)
            && !self.checked_out.contains(full)
            && !self.protected.contains(name)
    }
}

/// Relevé de l'emplacement `checkout` (`read_location`, file `Background`), sa branche par défaut
/// (`bases::detect` puis `pin`) et ses worktrees. `None` : rien de sûr à dire (git en échec, base
/// introuvable), ou dépôt qui lance des commandes sans être approuvé (comme un geste : Nyris n'y écrit pas).
async fn repo(ctx: &OpCtx, checkout: &CheckoutRow) -> Option<Repo> {
    let path = PathBuf::from(&checkout.path);
    let r = read_location(
        &ctx.projects,
        path.clone(),
        checkout.id.clone(),
        Queue::Background,
    )
    .await
    .ok()?;
    if r.unapproved_commands() {
        return None;
    }
    let read = Limits::default().read;
    let detected = bases::detect(&path).await;
    if detected.is_empty() {
        return None;
    }
    let base = bases::pin(&path, &detected).await.ok()?;
    let sha = evidence::commit(&r, read, &base.rev).await?;
    let default = base.remote.as_ref().map_or(&base.name, |(_, b)| b).clone();
    let args = ["worktree", "list", "--porcelain", "-z"];
    let list = evidence::read_capped(&r, read, &args, 1 << 20).await?;
    let checked_out = parse_worktree_list(list.as_bytes())
        .into_iter()
        .filter_map(|e| e.branch)
        .collect();
    // Une base illisible : impossible de dire quelle branche elle protège, aucune n'est proposée.
    let protected = bases::protected(&ctx.projects.db(), checkout, &default, None)?;
    Some(Repo {
        r,
        base: sha,
        protected,
        checked_out,
    })
}

/// Branches locales fusionnées dans la base de `repo` et proposables : (nom, sha). Sortie hors plafond :
/// `None`.
async fn merged(repo: &Repo) -> Option<Vec<(String, String)>> {
    let merged = format!("--merged={}", repo.base);
    let args = [
        "for-each-ref",
        "--format=%(refname)%00%(objectname)",
        &merged,
        "refs/heads/",
    ];
    let out = evidence::read_capped(&repo.r, Limits::default().read, &args, 4 << 20).await?;
    let lines = out.lines().filter_map(|l| l.split_once('\0'));
    let kept = lines.filter(|(full, sha)| repo.kept(full, sha));
    Some(
        kept.map(|(full, sha)| (full["refs/heads/".len()..].to_owned(), sha.to_owned()))
            .collect(),
    )
}

/// `sha` est un ancêtre de la base de `repo` (`merge-base --is-ancestor`). Échec, échéance : non.
async fn ancestor(repo: &Repo, sha: &str) -> bool {
    let args = [
        "merge-base",
        "--is-ancestor",
        "--end-of-options",
        sha,
        &repo.base,
    ];
    let read = Limits::default().read;
    evidence::cmd(&repo.r, read, &args)
        .run_capped(4096)
        .await
        .is_ok()
}

/// Branches gardées de tous les emplacements (`CleanupPlan.branches`) ; vrai : plafond atteint.
pub(super) async fn kept_branches(ctx: &OpCtx) -> (Vec<v1::KeptBranch>, bool) {
    let Ok(projects) = ctx.projects.db().projects() else {
        return (Vec::new(), false);
    };
    let mut out = Vec::new();
    for p in projects.iter().filter(|p| p.kind != "folder") {
        let found = config::checkout_kind(&ctx.projects.db(), &p.id);
        let Ok((checkout, false)) = found else {
            continue;
        };
        let Some(repo) = repo(ctx, &checkout).await else {
            continue;
        };
        for (branch, sha) in merged(&repo).await.unwrap_or_default() {
            if out.len() == BRANCHES_MAX {
                return (out, true);
            }
            out.push(v1::KeptBranch {
                project_id: p.id.clone(),
                branch,
                sha,
                proof: "base".into(),
            });
        }
    }
    (out, false)
}

/// Neutralisation d'une écriture dans le dépôt de `r` : celle d'un geste (`Gesture::writes`), crochets
/// coupés (passage de fond, SPEC BOUNDARY ; T11 tour 3).
fn writes(r: &Reader) -> Neutral {
    Gesture {
        path: r.path.clone(),
        checkout_id: r.checkout_id.clone(),
        classified: r.classified.clone(),
        approved: r.approved,
        neutral: r.neutral.clone(),
        hooks_off: true,
    }
    .writes()
}

/// Une branche gardée confirmée. Barrière prise d'abord, puis le `write_lock` de l'emplacement et le verrou
/// commun, chaque attente lâchée dès que l'arrêt commence ; sous eux, tout est relu (même sha, toujours ni
/// extraite ni gardée, fusion toujours prouvée). Puis la ligne du journal commencée sous l'espace principal,
/// `git branch -D`, la ligne finie : la barrière tenue jusque-là, l'arrêt n'interrompt jamais une suppression
/// commencée, et ⌘Z la rend. Un doute saute la branche. Rend son issue (`journaled` : ligne écrite) ;
/// `Err` : arrêt, le lot s'arrête.
async fn delete_branch(ctx: &OpCtx, b: &v1::KeptBranch) -> Result<v1::CleanupDone, v1::Error> {
    let done = |outcome: &str, journaled: bool| v1::CleanupDone {
        project_id: b.project_id.clone(),
        branch: b.branch.clone(),
        outcome: outcome.into(),
        journaled,
        ..Default::default()
    };
    let skip = |why: &str| {
        tracing::info!(why, "nettoyage : branche sautée");
        Ok(done("skipped", false))
    };
    let full = format!("refs/heads/{}", b.branch);
    if b.proof != "base" || !ref_ok(&full) || !is_sha(&b.sha) {
        return skip("refusée");
    }
    let (checkout, rows) = {
        let db = ctx.projects.db();
        (
            config::checkout_kind(&db, &b.project_id),
            super::targets(&db)?,
        )
    };
    let Ok((checkout, false)) = checkout else {
        return skip("emplacement");
    };
    let main = rows.into_iter().find(|t| {
        t.checkout.as_ref().is_some_and(|c| c.id == checkout.id)
            && mode_of(&t.ws, t.checkout.as_ref(), t.project.as_ref()) == "main"
    });
    let Some(main) = main else {
        return skip("aucun espace principal");
    };
    let path = PathBuf::from(&checkout.path);
    let _gate = ctx.writes.enter().await?;
    #[cfg(test)]
    if let Some(reached) = ctx.projects.operations.before_lock.lock().unwrap().take() {
        reached.notify_one();
    }
    let lock = tokio::select! {
        biased;
        () = ctx.writes.closing() => return Err(shutting_down()),
        lock = git::write_lock(&path) => lock,
    };
    let fresh = tokio::select! {
        biased;
        () = ctx.writes.closing() => return Err(shutting_down()),
        repo = repo(ctx, &checkout) => repo,
    };
    let Some(repo) = fresh else {
        return skip("relecture");
    };
    let n = writes(&repo.r);
    let env = n.env();
    let common = tokio::select! {
        biased;
        () = ctx.writes.closing() => return Err(shutting_down()),
        common = git::common_lock(&path, &env) => common,
    };
    let Ok(_common) = common else {
        return skip("verrou commun");
    };
    let still = async {
        let read = Limits::default().read;
        evidence::commit(&repo.r, read, &full).await.as_deref() == Some(b.sha.as_str())
            && repo.kept(&full, &b.sha)
            && ancestor(&repo, &b.sha).await
    };
    let still = tokio::select! {
        biased;
        () = ctx.writes.closing() => return Err(shutting_down()),
        still = still => still,
    };
    if !still {
        return skip("changée");
    }
    let label = journal::label(journal::OP_BRANCH_DELETE, &b.branch);
    let main_path = Path::new(&main.ws.path);
    let op = journal::OP_BRANCH_DELETE;
    let Ok(pending) = journal::begin(main_path, &main.ws.id, op, label, &[&full], &n).await else {
        return skip("journal");
    };
    let operands = [OsStr::new(&b.branch)];
    let deleted =
        git::git_locked(None, &path, &["branch", "-D"], &operands, Mode::Write, &env).await;
    // Refusée par git, rien n'a bougé : aucune ligne.
    let journaled = match pending.written(ctx).await {
        Ok(written) => written,
        Err(e) => {
            // Le sha (vérifié) permet de rendre la branche à la main.
            tracing::warn!(code = %e.code, sha = %b.sha, "nettoyage : ligne du journal non écrite");
            false
        }
    };
    drop(lock);
    if let Err(e) = deleted {
        tracing::info!(code = %e.code, "nettoyage : git branch -D refusé");
        return Ok(done("failed", false));
    }
    let mut plan = ctx.projects.upkeep.cleanup.plan();
    plan.branches
        .retain(|k| (&k.project_id, &k.branch) != (&b.project_id, &b.branch));
    Ok(done("deleted", journaled))
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::db::WorkspaceRow;
    use crate::projects::create::tests::{ctx, project};
    use crate::upkeep::cleanup::rules::CLASSIFIER_VERSION;
    use crate::upkeep::cleanup::{DISMISSED_KEY, preview};

    /// Laisse tourner les tâches réveillées par l'horloge.
    async fn settled() {
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn schedule_2min_then_hourly() {
        let runs = Arc::new(AtomicUsize::new(0));
        let counted = runs.clone();
        let task = tokio::spawn(schedule(move || {
            let counted = counted.clone();
            async move {
                counted.fetch_add(1, Ordering::SeqCst);
            }
        }));
        let at = |d: Duration| {
            let runs = runs.clone();
            async move {
                tokio::time::advance(d).await;
                settled().await;
                runs.load(Ordering::SeqCst)
            }
        };
        let second = Duration::from_secs(1);
        settled().await;
        assert_eq!(at(FIRST_RUN - second).await, 0);
        assert_eq!(at(second).await, 1, "2 min après le démarrage");
        assert_eq!(at(EVERY - second).await, 1);
        assert_eq!(at(second).await, 2, "puis toutes les heures");
        // Veille de 5 h (l'horloge saute) : un seul passage, jamais une rafale de passages en retard.
        assert_eq!(at(5 * EVERY).await, 3);
        assert_eq!(at(EVERY - second).await, 3);
        assert_eq!(at(second).await, 4);
        task.abort();
    }

    /// Projet `p` (emplacement `c`, dépôt `<dir>/repo`) et les espaces worktree `ids`, dossiers sous la
    /// racine des espaces `<dir>/espaces`, sans git.
    fn seeded(dir: &Path, ids: &[&str]) -> OpCtx {
        let repo = dir.join("repo");
        let root = dir.join("espaces");
        std::fs::create_dir_all(&repo).unwrap();
        let projects = project(dir, "git", &repo);
        let db = projects.db();
        let mut checkout = db.checkouts().unwrap().remove(0);
        checkout.worktree_root = Some(root.display().to_string());
        db.checkout_upsert(&checkout).unwrap();
        for id in ids {
            let path = root.join(id);
            std::fs::create_dir_all(&path).unwrap();
            db.workspace_upsert(&WorkspaceRow {
                id: (*id).into(),
                checkout_id: Some("c".into()),
                path: path.display().to_string(),
                kind: "worktree".into(),
                instance_id: (*id).into(),
                origin: "nyris".into(),
                ..Default::default()
            })
            .unwrap();
        }
        drop(db);
        ctx(&projects, dir)
    }

    fn item(ws: &str, action: &str, fingerprint: &str) -> v1::CleanupCandidate {
        v1::CleanupCandidate {
            workspace_id: ws.into(),
            action: action.into(),
            fingerprint: fingerprint.into(),
            ..Default::default()
        }
    }

    fn plan(items: Vec<v1::CleanupCandidate>) -> v1::CleanupPlan {
        v1::CleanupPlan {
            items,
            evaluated_at: 1,
            ..Default::default()
        }
    }

    async fn pending(ctx: &OpCtx) -> bool {
        preview(ctx, false).await.unwrap().pending
    }

    /// Une création ou une suppression en cours sur le projet de l'espace le rend occupé (elle tiendrait
    /// le `serial`) ; une opération git d'un autre espace, ou une création d'un autre projet, non.
    #[tokio::test]
    async fn busy_counts_project_creates_and_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = seeded(dir.path(), &["w", "v"]);
        let start = |kind: &str, project: &str, ws: &str| {
            crate::projects::operations::start(
                &ctx.projects,
                v1::Operation {
                    kind: kind.into(),
                    project_id: project.into(),
                    workspace_id: ws.into(),
                    ..Default::default()
                },
            )
            .unwrap()
        };
        assert!(!busy(&ctx, "w", "p"));
        let other = start("create", "autre", "");
        let git = start("git-commit", "p", "v");
        assert!(!busy(&ctx, "w", "p"), "autre projet, autre espace");
        let create = start("create", "p", "");
        assert!(busy(&ctx, "w", "p"), "création sur le projet");
        create.done(Ok(v1::OperationResult::default()));
        assert!(!busy(&ctx, "w", "p"));
        let delete = start("delete", "p", "x");
        assert!(busy(&ctx, "w", "p"), "suppression sur le projet");
        delete.done(Ok(v1::OperationResult::default()));
        drop((other, git));
    }

    /// Relecture d'avant `start_guarded` (N3, N4) : un espace montré, un terminal ouvert, une création
    /// lancée sur le projet depuis l'aperçu le gardent ; rien de cela : libre.
    #[tokio::test]
    async fn taken_rereads_shown_terminals_and_busy() {
        use crate::terminals::tests::{add_in_phase, bare};
        let dir = tempfile::tempdir().unwrap();
        let base = seeded(dir.path(), &["w", "v"]);
        let ctx = OpCtx {
            terminals: Arc::new(bare().0),
            ..base
        };
        assert!(!taken(&ctx, "w", "p"), "libre");
        let create = crate::projects::operations::start(
            &ctx.projects,
            v1::Operation {
                kind: "create".into(),
                project_id: "p".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(taken(&ctx, "w", "p"), "création sur le projet");
        create.done(Ok(v1::OperationResult::default()));
        assert!(!taken(&ctx, "w", "p"));
        ctx.projects.active.lock().unwrap().insert(1, "w".into());
        assert!(taken(&ctx, "w", "p"), "montré");
        assert!(!taken(&ctx, "v", "p"));
        add_in_phase(&ctx.terminals, "t", "v", None);
        assert!(taken(&ctx, "v", "p"), "terminal ouvert");
    }

    /// Verdict `delete` : le plan attend une réponse ; rien n'est supprimé, aucune opération lancée.
    #[tokio::test]
    async fn schedule_never_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = seeded(dir.path(), &["w"]);
        let mut events = ctx.projects.events();
        settle(&ctx, &plan(vec![item("w", "delete", "f1")]), true).await;
        assert!(pending(&ctx).await, "plan en attente");
        assert!(matches!(
            events.try_recv().map(|e| e.kind),
            Ok(Some(v1::event::Kind::UpkeepChanged(u))) if u.kinds == ["cleanup"]
        ));
        assert!(
            ctx.projects.operations.list().is_empty(),
            "aucune suppression"
        );
        assert!(ctx.projects.db().workspace("w").unwrap().is_some());
        assert!(dir.path().join("espaces/w").is_dir());
    }

    /// « Plus tard » : le même plan n'est plus proposé ; une empreinte changée l'est.
    #[tokio::test]
    async fn later_snoozes_same_plan() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = seeded(dir.path(), &["w"]);
        let first = plan(vec![item("w", "delete", "f1")]);
        settle(&ctx, &first, true).await;
        assert!(pending(&ctx).await);
        let later = v1::CleanupRun {
            later: true,
            ..Default::default()
        };
        batch(&ctx, later, "l".into()).await;
        assert!(!pending(&ctx).await, "plus d'attente");
        settle(&ctx, &first, true).await;
        assert!(!pending(&ctx).await, "même plan : pas reproposé");
        settle(&ctx, &plan(vec![item("w", "delete", "f2")]), true).await;
        assert!(pending(&ctx).await, "empreinte changée : reproposé");
        // Branches seules, sans règle générale : rien n'est demandé.
        let mut branches = plan(Vec::new());
        branches.branches.push(v1::KeptBranch {
            project_id: "p".into(),
            branch: "x".into(),
            sha: "a".repeat(40),
            proof: "base".into(),
        });
        settle(&ctx, &branches, false).await;
        assert!(!pending(&ctx).await, "branches seules hors règle générale");
        settle(&ctx, &branches, true).await;
        assert!(pending(&ctx).await, "branches sous une règle générale");
    }

    /// Verdict `sleep` : chaque terminal au repos de l'espace est fermé sans question ; l'espace montré
    /// jamais.
    #[tokio::test]
    async fn sleep_runs_without_asking() {
        use crate::terminals::tests::{add_in_phase, add_live_in, bare, kill_requested};
        let dir = tempfile::tempdir().unwrap();
        let base = seeded(dir.path(), &["w", "montre"]);
        let (terminals, host) = bare();
        add_live_in(&terminals, &host, "hote", "ailleurs");
        let idle = Some(v1::CommandPhase::Prompt);
        for (id, ws) in [("t1", "w"), ("t2", "w"), ("t3", "montre")] {
            add_in_phase(&terminals, id, ws, idle);
        }
        add_in_phase(&terminals, "t4", "w", Some(v1::CommandPhase::Running));
        let ctx = OpCtx {
            terminals: Arc::new(terminals),
            ..base
        };
        ctx.projects
            .active
            .lock()
            .unwrap()
            .insert(1, "montre".into());
        let sleeping = plan(vec![item("w", "sleep", "f"), item("montre", "sleep", "g")]);
        settle(&ctx, &sleeping, true).await;
        let closed = ["t1", "t2", "t3", "t4"].map(|id| kill_requested(&ctx.terminals, id));
        assert_eq!(closed, [true, true, false, false]);
        assert!(!pending(&ctx).await, "la veille ne demande rien");
    }

    /// Refus passagers (`conflict`, `git_timeout`, `cancelled`, `git_failed`) : jamais rangés, la cible revient
    /// au passage suivant ; un refus durable (`dirty_worktree`, `submodule_refused`) l'est (m7).
    #[tokio::test]
    async fn transient_refusals_not_dismissed() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = seeded(dir.path(), &["w"]);
        let t = v1::CleanupTarget {
            workspace_id: "w".into(),
            fingerprint: "f1".into(),
        };
        let stored = |ctx: &OpCtx| ctx.projects.db().setting_get(DISMISSED_KEY).unwrap();
        for code in ["conflict", "git_timeout", "cancelled", "git_failed"] {
            let fresh = item("w", "delete", "f1");
            let done = refused(&ctx, &t, fresh, err(code, "x")).await.unwrap();
            assert_eq!(done.outcome, "failed");
            assert_eq!(stored(&ctx), None, "{code} rangé");
        }
        for code in ["dirty_worktree", "submodule_refused"] {
            let none = serde_json::json!({});
            ctx.projects.db().setting_put(DISMISSED_KEY, &none).unwrap();
            let fresh = item("w", "delete", "f1");
            refused(&ctx, &t, fresh, err(code, "x")).await.unwrap();
            let kept = stored(&ctx).is_some_and(|v| v.get("w").is_some());
            assert!(kept, "{code} : refus durable rangé");
        }
    }

    /// T11 tour 3 : la suppression d'une branche gardée part d'un passage de fond : crochets coupés, dépôt
    /// approuvé compris (SPEC BOUNDARY).
    #[test]
    fn kept_branch_delete_runs_without_hooks() {
        let r = Reader {
            path: "/r".into(),
            checkout_id: "c".into(),
            classified: Default::default(),
            approved: true,
            neutral: Neutral::default(),
        };
        let n = writes(&r);
        assert!(
            n.config.iter().any(|(k, _)| k == "core.hooksPath"),
            "{:?}",
            n.config
        );
    }

    /// Un espace écarté (`dismiss`) ne fait pas attendre ; son refus est rangé avec la version du classement,
    /// celui d'un espace oublié retiré.
    #[tokio::test]
    async fn dismissed_leaves_pending() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = seeded(dir.path(), &["w"]);
        let old = serde_json::json!({"oublie": {"fingerprint": "z", "classifier_version": 2}});
        ctx.projects.db().setting_put(DISMISSED_KEY, &old).unwrap();
        settle(&ctx, &plan(vec![item("w", "delete", "f1")]), true).await;
        assert!(pending(&ctx).await);
        let dismiss = v1::CleanupRun {
            dismiss: vec![v1::CleanupTarget {
                workspace_id: "w".into(),
                fingerprint: "f1".into(),
            }],
            ..Default::default()
        };
        batch(&ctx, dismiss, "d".into()).await;
        let stored = ctx.projects.db().setting_get(DISMISSED_KEY).unwrap();
        let want = serde_json::json!({"w": {"fingerprint": "f1", "classifier_version": CLASSIFIER_VERSION}});
        assert_eq!(stored, Some(want));
        assert!(!pending(&ctx).await);
        let mut masked = item("w", "delete", "f1");
        masked.dismissed = true;
        settle(&ctx, &plan(vec![masked]), true).await;
        assert!(!pending(&ctx).await, "écarté : pas demandé");
    }

    /// Au-delà des plafonds de `CleanupPlan` : `invalid_argument`.
    #[tokio::test]
    async fn run_beyond_caps_refused() {
        use nyris_protocol::upkeep::{BRANCHES_MAX, CANDIDATES_MAX, TEXT_MAX};
        let dir = tempfile::tempdir().unwrap();
        let ctx = seeded(dir.path(), &[]);
        let many = v1::CleanupRun {
            delete: vec![v1::CleanupTarget::default(); CANDIDATES_MAX + 1],
            ..Default::default()
        };
        let branches = v1::CleanupRun {
            branches: vec![v1::KeptBranch::default(); BRANCHES_MAX + 1],
            ..Default::default()
        };
        let long = v1::CleanupRun {
            dismiss: vec![v1::CleanupTarget {
                workspace_id: "w".into(),
                fingerprint: "x".repeat(TEXT_MAX + 1),
            }],
            ..Default::default()
        };
        for req in [many, branches, long] {
            let refused = run(&ctx, req).await.unwrap_err();
            assert_eq!(refused.code, "invalid_argument");
        }
    }

    /// Hors de la racine des espaces, la racine elle-même, un lien (même vers dedans) ou absent : jamais.
    #[cfg(unix)]
    #[test]
    fn root_refuses_links_and_outside() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = seeded(dir.path(), &["w"]);
        let target = |path: &Path| {
            let mut t = super::super::targets(&ctx.projects.db()).unwrap().remove(0);
            t.ws.path = path.display().to_string();
            t
        };
        let root = dir.path().join("espaces");
        assert!(inside_root(&ctx, &target(&root.join("w"))));
        let outside = dir.path().join("dehors");
        std::fs::create_dir(&outside).unwrap();
        assert!(!inside_root(&ctx, &target(&outside)), "hors de la racine");
        assert!(!inside_root(&ctx, &target(&root)), "la racine elle-même");
        std::os::unix::fs::symlink(&outside, root.join("lien")).unwrap();
        assert!(
            !inside_root(&ctx, &target(&root.join("lien"))),
            "lien vers dehors"
        );
        std::os::unix::fs::symlink(root.join("w"), root.join("lien2")).unwrap();
        assert!(
            !inside_root(&ctx, &target(&root.join("lien2"))),
            "lien vers dedans"
        );
        assert!(!inside_root(&ctx, &target(&root.join("absent"))), "absent");
    }
}
