//! Nettoyage automatique : politique (`policy`), règles d'Orca (`rules`), fichiers ignorés à risque
//! (`at_risk`), preuves d'un espace (`evidence`), l'aperçu (`CleanupPreview`), gardé en mémoire, et le côté
//! écriture (`plan` : calendrier, plan en attente, `CleanupRun`, branches gardées). Rien n'est supprimé
//! sans `CleanupRun`, envoyé par un client.

pub(crate) mod at_risk;
pub(crate) mod evidence;
pub(crate) mod plan;
pub(crate) mod policy;
pub(crate) mod rules;

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};

use nyris_protocol::upkeep::{BLOCKERS_MAX, CANDIDATES_MAX, IGNORED_SHOWN, TEXT_MAX};
use nyris_protocol::v1;
use serde_json::Value;

use self::evidence::{Candidate, Limits, Scope, Target};
use self::policy::Rules;
use self::rules::{Blocker, Dismissal, Verdict};
use crate::db::Db;
use crate::projects::discovery::db_err;
use crate::projects::err;
use crate::projects::operations::OpCtx;
use crate::upkeep::ports::scan::cut;

/// Clé de `daemon_settings` des refus (`CleanupRun.dismiss`, tâche 5) : `{ espace: { fingerprint,
/// classifier_version } }`.
pub(crate) const DISMISSED_KEY: &str = "cleanup.dismissed";

/// Dernier plan, en mémoire (vide après un redémarrage : `evaluated_at = 0`).
#[derive(Default)]
pub(crate) struct CleanupService {
    plan: Mutex<v1::CleanupPlan>,
    /// Une évaluation à la fois.
    turn: tokio::sync::Mutex<()>,
    /// Plan qui attend la réponse d'un client (`CleanupPlan.pending`).
    pending: Mutex<Option<plan::Pending>>,
    /// Un lot de `CleanupRun` à la fois.
    batch: tokio::sync::Mutex<()>,
}

impl CleanupService {
    fn plan(&self) -> MutexGuard<'_, v1::CleanupPlan> {
        self.plan.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn pending(&self) -> MutexGuard<'_, Option<plan::Pending>> {
        self.pending.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Plan périmé par une nouvelle politique : vidé jusqu'à la prochaine évaluation, plus rien n'attend.
    pub(crate) fn forget(&self) {
        *self.plan() = v1::CleanupPlan::default();
        *self.pending() = None;
    }

    /// Le plan gardé, `pending` à jour.
    fn kept(&self) -> v1::CleanupPlan {
        let mut plan = self.plan().clone();
        plan.pending = self.pending().is_some();
        plan
    }
}

/// Espaces vivants, avec leurs lignes d'emplacement et de projet.
fn targets(db: &Db) -> Result<Vec<Target>, v1::Error> {
    let checkouts = db.checkouts().map_err(db_err)?;
    let projects = db.projects().map_err(db_err)?;
    let rows = db.workspaces().map_err(db_err)?;
    Ok(rows
        .into_iter()
        .filter(|w| w.gone_at.is_none())
        .map(|ws| {
            let checkout = checkouts
                .iter()
                .find(|c| Some(&c.id) == ws.checkout_id.as_ref())
                .cloned();
            let project = checkout
                .as_ref()
                .and_then(|c| projects.iter().find(|p| p.id == c.project_id))
                .cloned();
            Target {
                ws,
                checkout,
                project,
            }
        })
        .collect())
}

/// Refus rangés ; illisibles : aucun (rien n'est alors masqué, tout reste montré).
fn dismissed(db: &Db) -> HashMap<String, Dismissal> {
    let Ok(Some(Value::Object(map))) = db.setting_get(DISMISSED_KEY) else {
        return HashMap::new();
    };
    map.into_iter()
        .filter_map(|(ws, d)| {
            let fingerprint = d.get("fingerprint")?.as_str()?.to_owned();
            let version = u32::try_from(d.get("classifier_version")?.as_u64()?).ok()?;
            Some((
                ws,
                Dismissal {
                    fingerprint,
                    classifier_version: version,
                },
            ))
        })
        .collect()
}

/// `CleanupPolicySet` : vérifiée, rangée ; le plan gardé est vidé et les clients prévenus.
pub(crate) fn policy_set(ctx: &OpCtx, req: v1::CleanupPolicySet) -> Result<(), v1::Error> {
    let p = req
        .policy
        .ok_or_else(|| err("invalid_argument", "cleanup policy missing"))?;
    let rules = Rules::from_proto(&p)?;
    rules.store(&ctx.projects.db()).map_err(db_err)?;
    ctx.projects.upkeep.cleanup.forget();
    announce(ctx);
    Ok(())
}

fn announce(ctx: &OpCtx) {
    ctx.projects
        .publish(v1::event::Kind::UpkeepChanged(v1::UpkeepChanged {
            kinds: vec!["cleanup".into()],
            workspace_ids: Vec::new(),
            ..Default::default()
        }));
}

/// `CleanupPreview`. `refresh` faux : le dernier plan, sans lancer git. Vrai : chaque espace évalué, un
/// à un, et les branches gardées listées quelle que soit la politique ; le plan est gardé. Aucune règle
/// générale et aucun espace de bot : aucun espace n'est évalué. Arrêt du démon pendant l'évaluation : `db`.
pub(crate) async fn preview(ctx: &OpCtx, refresh: bool) -> Result<v1::CleanupPlan, v1::Error> {
    if refresh {
        refresh_forges(ctx);
    }
    preview_with(ctx, refresh, &Limits::default(), true).await
}

/// Geste d'un client (J5d) : l'hébergeur de chaque projet des espaces évaluables est relu dans la tâche de la
/// cadence, en lecture de fond (plafond des lectures et planchers du budget), jamais attendu ; cet aperçu lit
/// le cache, le suivant voit les PR à jour. Le passage planifié ne relit rien.
fn refresh_forges(ctx: &OpCtx) {
    let db = ctx.projects.db();
    if !Rules::load(&db).has_enabled_general() {
        return;
    }
    let Ok(targets) = targets(&db) else { return };
    drop(db);
    let ids: HashSet<&str> = targets
        .iter()
        .filter_map(|t| t.project.as_ref())
        .map(|p| p.id.as_str())
        .collect();
    for id in ids {
        if ctx.projects.forge_of(id).is_some() {
            crate::forge::exec::forge().refresh_soon(id);
        }
    }
}

/// `preview` ; `branches` : liste aussi les branches gardées (le passage planifié ne le fait que sous une
/// règle générale).
async fn preview_with(
    ctx: &OpCtx,
    refresh: bool,
    limits: &Limits,
    branches: bool,
) -> Result<v1::CleanupPlan, v1::Error> {
    let service = &ctx.projects.upkeep.cleanup;
    let rules = Rules::load(&ctx.projects.db());
    if !refresh {
        let mut plan = service.kept();
        plan.policy = Some(rules.to_proto());
        return Ok(plan);
    }
    let shutdown = || err("db", "daemon shutting down");
    let _turn = tokio::select! {
        biased;
        () = ctx.writes.closing() => return Err(shutdown()),
        turn = service.turn.lock() => turn,
    };
    let mut plan = v1::CleanupPlan {
        policy: Some(rules.to_proto()),
        evaluated_at: crate::db::now_ms(),
        ..Default::default()
    };
    // Aucun espace n'est d'un bot avant J13.
    if rules.has_enabled_general() {
        let (targets, dismissed, reclaimable) = {
            let db = ctx.projects.db();
            (targets(&db)?, dismissed(&db), reclaimable(ctx, &db)?)
        };
        let shown = crate::upkeep::shown(&ctx.projects);
        let scope = Scope {
            rules: &rules,
            shown: &shown,
            dismissed: &dismissed,
            limits,
        };
        for t in &targets {
            if plan.items.len() == CANDIDATES_MAX {
                plan.items_truncated = true;
                break;
            }
            let c = tokio::select! {
                biased;
                () = ctx.writes.closing() => return Err(shutdown()),
                c = evidence::collect(ctx, t, &scope) => c,
            };
            let verdict = rules::evaluate(&c.input, &rules, crate::db::now_ms());
            let bytes = reclaimable.get(&t.ws.id).copied();
            plan.items.push(candidate(&c, &verdict, bytes));
        }
    }
    if branches {
        (plan.branches, plan.branches_truncated) = tokio::select! {
            biased;
            () = ctx.writes.closing() => return Err(shutdown()),
            b = plan::kept_branches(ctx) => b,
        };
    }
    if keep(ctx, &rules, plan.clone()) {
        announce(ctx);
    }
    plan.pending = service.pending().is_some();
    Ok(plan)
}

/// Octets récupérables de chaque espace mesuré ; une mesure incomplète ou en échec ne donne aucune taille.
fn reclaimable(ctx: &OpCtx, db: &Db) -> Result<HashMap<String, u64>, v1::Error> {
    let incomplete = ctx.projects.upkeep.space.incomplete().clone();
    let space = db.space_all().map_err(db_err)?;
    Ok(space
        .into_iter()
        .filter(|(ws, ..)| !incomplete.contains(ws))
        .map(|(ws, _, r, _)| (ws, r))
        .collect())
}

/// Garde `plan`, dressé sous `rules`, si la politique rangée l'est toujours : un `CleanupPolicySet` arrivé
/// pendant l'évaluation l'a périmé (il range, puis vide le plan ; relu sous le verrou du plan, jamais
/// l'inverse).
fn keep(ctx: &OpCtx, rules: &Rules, plan: v1::CleanupPlan) -> bool {
    let mut kept = ctx.projects.upkeep.cleanup.plan();
    if Rules::load(&ctx.projects.db()) != *rules {
        return false;
    }
    *kept = plan;
    true
}

/// Ligne de l'aperçu, chaque liste et chaque texte plafonnés. `reclaimable` : `None`, taille inconnue.
fn candidate(c: &Candidate, v: &Verdict, reclaimable: Option<u64>) -> v1::CleanupCandidate {
    let (action, reason, cause, waiting) = match v {
        Verdict::Delete(r) => ("delete", Some(*r), None, None),
        Verdict::Sleep(r) => ("sleep", Some(*r), None, None),
        Verdict::Keep {
            cause,
            reason,
            waiting,
        } => ("keep", *reason, Some(*cause), *waiting),
    };
    let blockers = &c.input.blockers;
    let (elapsed, after) = waiting.unwrap_or_default();
    let mut out = v1::CleanupCandidate {
        workspace_id: c.workspace_id.clone(),
        action: action.into(),
        reason: reason.map(|r| r.id().into()).unwrap_or_default(),
        keep_cause: cause.map(|k| k.id().into()).unwrap_or_default(),
        blockers: blockers
            .iter()
            .take(BLOCKERS_MAX)
            .map(|b| b.id().into())
            .collect(),
        blockers_truncated: blockers.len() > BLOCKERS_MAX,
        fingerprint: cut(&c.fingerprint, TEXT_MAX),
        waiting_elapsed_days: elapsed,
        waiting_after_days: after,
        dismissed: blockers.contains(&Blocker::Dismissed),
        reclaimable_bytes: reclaimable.unwrap_or(0),
        reclaimable_known: reclaimable.is_some(),
        ..Default::default()
    };
    if let Some(a) = &c.at_risk {
        out.ignored_paths = a
            .paths
            .iter()
            .take(IGNORED_SHOWN)
            .map(|p| cut(p, TEXT_MAX))
            .collect();
        out.ignored_count = a.count;
        out.ignored_complete = a.complete;
        out.ignored_truncated = a.count as usize > out.ignored_paths.len();
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::projects::create::tests::{ctx, project};
    use crate::projects::git::set_env;
    use crate::projects::test_git::{isolated_env, repo};

    /// Faux `git` en tête du `PATH` de ce fil : note chaque appel dans `<bin>/calls`, puis lance le vrai.
    #[cfg(unix)]
    fn counting_git(dir: &Path) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let out = std::process::Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap();
        let real = String::from_utf8(out.stdout).unwrap();
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let calls = bin.join("calls");
        let script = format!(
            "#!/bin/sh\necho x >> '{}'\nexec '{}' \"$@\"\n",
            calls.display(),
            real.trim()
        );
        std::fs::write(bin.join("git"), script).unwrap();
        std::fs::set_permissions(bin.join("git"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut env = isolated_env(dir);
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        env.push(("PATH".into(), path));
        set_env(env);
        calls
    }

    #[cfg(unix)]
    fn calls(file: &Path) -> usize {
        std::fs::read_to_string(file).map_or(0, |s| s.lines().count())
    }

    /// Espace worktree `w` du projet `p`, dans un dossier hors dépôt : son statut ne se lit pas.
    fn seeded(dir: &Path) -> OpCtx {
        let main = repo(dir);
        std::fs::create_dir(dir.join("ailleurs")).unwrap();
        let projects = project(dir, "git", &main);
        projects
            .db()
            .workspace_upsert(&crate::db::WorkspaceRow {
                id: "w".into(),
                checkout_id: Some("c".into()),
                path: dir.join("ailleurs").display().to_string(),
                kind: "worktree".into(),
                instance_id: "w".into(),
                origin: "nyris".into(),
                ..Default::default()
            })
            .unwrap();
        ctx(&projects, dir)
    }

    fn enable_merged(ctx: &OpCtx) {
        Rules {
            merged: true,
            ..Rules::default()
        }
        .store(&ctx.projects.db())
        .unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn no_git_when_rules_off() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = seeded(dir.path());
        let calls_file = counting_git(dir.path());
        // Le passage planifié, sans règle générale : ni espace ni branche, aucun git.
        let plan = preview_with(&ctx, true, &Limits::default(), false)
            .await
            .unwrap();
        assert!(plan.items.is_empty() && plan.evaluated_at > 0, "{plan:?}");
        assert_eq!(calls(&calls_file), 0, "aucun git, politique par défaut");
        // L'aperçu d'un client liste les branches gardées (git), jamais un espace.
        let plan = preview(&ctx, true).await.unwrap();
        assert!(plan.items.is_empty(), "{plan:?}");
        // Une règle générale active : évalué (le compteur voit les git).
        enable_merged(&ctx);
        let plan = preview(&ctx, true).await.unwrap();
        assert_eq!(plan.items.len(), 1);
        assert!(calls(&calls_file) > 0, "le faux git compte bien");
    }

    /// J5d : l'aperçu d'un client fait relire l'hébergeur des projets évalués, sans l'attendre, en lecture
    /// de fond (sous le plafond des lectures, pas un geste) ; le passage planifié, jamais (il lit le cache
    /// seul). Projet d'identifiant propre : la relecture demandée est globale.
    #[tokio::test]
    async fn user_preview_refreshes_the_forge() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = seeded(dir.path());
        set_env(isolated_env(dir.path()));
        enable_merged(&ctx);
        {
            let db = ctx.projects.db();
            let mut row = db.projects().unwrap().remove(0);
            row.id = "p-cleanup-forge".into();
            db.project_upsert(&row).unwrap();
            let mut checkout = db.checkouts().unwrap().remove(0);
            checkout.project_id = "p-cleanup-forge".into();
            db.checkout_upsert(&checkout).unwrap();
        }
        let forge = v1::ForgeRef {
            provider: "github".into(),
            host: "github.com".into(),
            repo: "o/r".into(),
            state: "ok".into(),
            ..Default::default()
        };
        ctx.projects.set_forge("p-cleanup-forge", Some(forge));
        let forge = crate::forge::exec::forge();
        let asked = || forge.peek_soon("p-cleanup-forge");
        preview_with(&ctx, true, &Limits::default(), false)
            .await
            .unwrap();
        assert!(!asked(), "passage planifié : rien demandé");
        preview(&ctx, false).await.unwrap();
        assert!(!asked(), "plan gardé : rien demandé");
        preview(&ctx, true).await.unwrap();
        assert!(asked(), "aperçu du client : hébergeur relu");
        assert!(!forge.peek_refresh("p-cleanup-forge"), "pas un geste");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn preview_cached_without_git() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = seeded(dir.path());
        let empty = preview(&ctx, false).await.unwrap();
        assert_eq!(empty.evaluated_at, 0, "rien avant la première évaluation");
        assert_eq!(empty.policy, Some(Rules::default().to_proto()));
        enable_merged(&ctx);
        let fresh = preview(&ctx, true).await.unwrap();
        let calls_file = counting_git(dir.path());
        let once = preview(&ctx, false).await.unwrap();
        let twice = preview(&ctx, false).await.unwrap();
        assert_eq!((&once, &twice), (&fresh, &fresh));
        assert_eq!(calls(&calls_file), 0);
    }

    /// Dossier hors dépôt : statut illisible, `git-status-error`, jamais supprimable.
    #[tokio::test]
    async fn unreadable_workspace_kept() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = seeded(dir.path());
        set_env(isolated_env(dir.path()));
        enable_merged(&ctx);
        let plan = preview(&ctx, true).await.unwrap();
        let c = &plan.items[0];
        assert_eq!(
            (c.action.as_str(), c.keep_cause.as_str()),
            ("keep", "no-rule-matched")
        );
        assert_eq!(c.blockers, ["git-status-error"]);
    }

    /// Mesure incomplète ou en échec : aucune taille récupérable montrée comme vraie.
    #[tokio::test]
    async fn incomplete_measure_not_reclaimable() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = seeded(dir.path());
        set_env(isolated_env(dir.path()));
        enable_merged(&ctx);
        let m = crate::upkeep::space::Measure {
            bytes: 9,
            reclaimable: 7,
            incomplete: false,
        };
        ctx.projects.db().space_put("w", &m, 1).unwrap();
        let plan = preview(&ctx, true).await.unwrap();
        assert_eq!(plan.items[0].reclaimable_bytes, 7);
        ctx.projects.upkeep.space.incomplete().insert("w".into());
        let plan = preview(&ctx, true).await.unwrap();
        assert_eq!(plan.items[0].reclaimable_bytes, 0);
    }

    #[test]
    fn candidate_caps_lists_and_texts() {
        let long = "é".repeat(TEXT_MAX);
        let c = Candidate {
            workspace_id: "w".into(),
            input: rules::Input {
                blockers: vec![Blocker::DirtyFiles; BLOCKERS_MAX + 2],
                ..Default::default()
            },
            fingerprint: long.clone(),
            at_risk: Some(at_risk::AtRisk {
                count: 50,
                sample: Vec::new(),
                paths: vec![long; 50],
                complete: true,
            }),
        };
        let v = Verdict::Keep {
            cause: rules::KeepCause::Waiting,
            reason: None,
            waiting: Some((3, 5)),
        };
        let out = candidate(&c, &v, Some(7));
        assert_eq!(out.blockers.len(), BLOCKERS_MAX);
        assert!(out.blockers_truncated && out.ignored_truncated);
        assert_eq!(
            (out.ignored_paths.len(), out.ignored_count),
            (IGNORED_SHOWN, 50)
        );
        assert!(out.ignored_paths.iter().all(|p| p.len() <= TEXT_MAX));
        assert!(out.fingerprint.len() <= TEXT_MAX);
        assert_eq!((out.waiting_elapsed_days, out.waiting_after_days), (3, 5));
        assert_eq!(
            (out.action.as_str(), out.keep_cause.as_str()),
            ("keep", "waiting")
        );
    }

    /// Politique changée pendant une évaluation : son plan, dressé sous l'ancienne, n'est pas gardé.
    #[tokio::test]
    async fn stale_plan_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = seeded(dir.path());
        let old = Rules::load(&ctx.projects.db());
        enable_merged(&ctx);
        let stale = v1::CleanupPlan {
            evaluated_at: 7,
            ..Default::default()
        };
        assert!(!keep(&ctx, &old, stale));
        assert_eq!(preview(&ctx, false).await.unwrap().evaluated_at, 0);
        let now = Rules::load(&ctx.projects.db());
        let fresh = v1::CleanupPlan {
            evaluated_at: 8,
            ..Default::default()
        };
        assert!(keep(&ctx, &now, fresh));
        assert_eq!(preview(&ctx, false).await.unwrap().evaluated_at, 8);
    }

    /// Nouvelle politique : le plan gardé, évalué sous l'ancienne, est vidé ; `UpkeepChanged{cleanup}`.
    #[tokio::test]
    async fn policy_set_forgets_plan() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = seeded(dir.path());
        set_env(isolated_env(dir.path()));
        enable_merged(&ctx);
        preview(&ctx, true).await.unwrap();
        let mut events = ctx.projects.events();
        let mut p = Rules::default().to_proto();
        p.inactive.as_mut().unwrap().enabled = true;
        policy_set(
            &ctx,
            v1::CleanupPolicySet {
                policy: Some(p.clone()),
            },
        )
        .unwrap();
        let plan = preview(&ctx, false).await.unwrap();
        assert_eq!((plan.evaluated_at, plan.items.len()), (0, 0));
        assert_eq!(plan.policy, Some(p));
        assert!(matches!(
            events.recv().await.unwrap().kind,
            Some(v1::event::Kind::UpkeepChanged(u)) if u.kinds == ["cleanup"]
        ));
        let bad = v1::CleanupPolicySet { policy: None };
        assert_eq!(policy_set(&ctx, bad).unwrap_err().code, "invalid_argument");
    }
}
