//! Vérifications d'une PR (GitHub) ou d'une MR (GitLab) : `ChecksGet` (bras 74), `CheckLogGet` (bras 75) et
//! les écritures de `RERUN_FAILED` (tâche 7).
//!
//! Noms, états et URL viennent de l'hébergeur : lus par types, bornés, gardés bruts (l'app échappe). Un
//! journal est pire : gros et plein de séquences de terminal. Il passe par un fichier temporaire du cœur
//! détaché (`LOG_DISK_MAX` au plus, effacé ensuite), seule sa fin est relue (`LOG_KEEP`), puis ses
//! séquences de terminal sont retirées et ses jetons masqués ici. Rien n'en est écrit en base.

use std::collections::HashSet;
use std::path::Path;

use nyris_protocol::v1;
use serde::Deserialize;
use serde_json::Value;

use super::budget::Bucket;
use super::cadence::{encode, https};
use super::exec::{Cli, LOG_KEEP};
use super::github::{Write, bytes_max, rfc3339_ms};
use super::poll::RepoKey;
use super::review::{self, Ctx};
use crate::projects::err;
use crate::projects::redact::redact;

/// Lignes de journal rendues par défaut et au plus.
const TAIL_LINES: u32 = 150;
/// Nom ou étape gardés, en octets.
const NAME_MAX: usize = 256;
/// Pages de 100 lues au plus par liste (check-runs, statuts, jobs) ; au-delà, `Checks.truncated`.
const CHECK_PAGES: u32 = 3;
/// Éléments gardés par liste.
const CHECKS_MAX: usize = 100 * CHECK_PAGES as usize;

/// Identifiant de job (GitHub Actions ou GitLab) venu du client : il va dans un chemin REST.
pub(crate) fn id_ok(id: &str) -> bool {
    (1..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

/// Une vérification lue ; `actions` : un check-run de l'app GitHub Actions (seul relançable, son run relu
/// par `actions/jobs/<id>`, jamais d'après une URL qu'une autre app écrit).
#[derive(Debug, PartialEq)]
pub(crate) struct Found {
    pub check: v1::Check,
    pub actions: bool,
    /// `check_suite` d'un check-run GitHub (un run d'Actions) ; 0 sinon.
    pub suite: u64,
}

/// En échec au sens des relances (celui d'Orca, `isBrokenCheck`).
fn failed(check: &v1::Check) -> bool {
    matches!(check.state.as_str(), "failure" | "cancelled" | "timed_out")
}

/// `ChecksGet` : vérifications de la tête actuelle de la PR ou MR `number`.
pub(crate) async fn get(ctx: &Ctx, req: v1::ChecksGet) -> Result<v1::Checks, v1::Error> {
    let ctx = &Ctx {
        gesture: !req.refresh,
        ..ctx.clone()
    };
    if req.number == 0 {
        return Err(err("invalid_argument", "number required"));
    }
    let (key, bin) = review::admitted(ctx, &req.project_id).await?;
    let (head, pipeline) = match review::cli_of(&key) {
        Cli::Gh => (
            review::pull(ctx, &bin, &key, req.number).await?.pr.head_sha,
            None,
        ),
        Cli::Glab => {
            let d = review::mr(ctx, &bin, &key, req.number).await?;
            (d.full.pr.head_sha, d.pipeline)
        }
    };
    let (found, truncated) = of_head(ctx, &bin, &key, &head, (req.number, pipeline)).await?;
    Ok(v1::Checks {
        checks: found.into_iter().map(|f| f.check).collect(),
        head_sha: head,
        truncated,
    })
}

/// Vérifications de la tête `head` : GitHub, check-runs et statuts ; GitLab, jobs du pipeline de tête
/// `pipeline` de la MR `iid` s'il est bien celui de `head` (`linked`) ; sinon rien. Vrai : une liste
/// dépassait `CHECK_PAGES` pages.
async fn of_head(
    ctx: &Ctx,
    bin: &Path,
    key: &RepoKey,
    head: &str,
    (iid, pipeline): (u32, Option<(u64, String, String)>),
) -> Result<(Vec<Found>, bool), v1::Error> {
    if !review::sha_ok(head) {
        return Err(err("forge_failed", "pull request without a readable head"));
    }
    match review::cli_of(key) {
        Cli::Gh => {
            let base = format!("repos/{}/commits/{head}", key.repo);
            let runs_of = |b: &[u8]| object::<CheckRuns>(b).check_runs;
            let path = format!("{base}/check-runs?filter=latest&per_page=100");
            let (runs, cut_runs) = pages(ctx, bin, key, &path, runs_of).await?;
            // Tous les statuts, le plus récent d'abord, avec leur auteur (`creator`) ; la vue combinée
            // `/status` n'en garde qu'un par contexte, quel qu'en soit l'auteur.
            let list = |b: &[u8]| serde_json::from_slice::<Vec<Value>>(b).unwrap_or_default();
            let path = format!("{base}/statuses?per_page=100");
            let (statuses, cut_statuses) = pages(ctx, bin, key, &path, list).await?;
            Ok((merge(runs, statuses, key), cut_runs || cut_statuses))
        }
        Cli::Glab => match linked(ctx, bin, key, head, iid, pipeline).await? {
            None => Ok((Vec::new(), false)),
            Some(id) => {
                let path = format!(
                    "projects/{}/pipelines/{id}/jobs?per_page=100",
                    encode(&key.repo)
                );
                let list = |b: &[u8]| serde_json::from_slice::<Vec<Value>>(b).unwrap_or_default();
                let (list, cut) = pages(ctx, bin, key, &path, list).await?;
                Ok((jobs(list, &key.host), cut))
            }
        },
    }
}

/// `path` lu page par page (`&page=N`, 100 éléments chacune) jusqu'à une page incomplète ou
/// `CHECK_PAGES` ; `list` tire les éléments d'une réponse. Vrai : la dernière page lue était pleine (la
/// suite manque peut-être).
async fn pages(
    ctx: &Ctx,
    bin: &Path,
    key: &RepoKey,
    path: &str,
    list: impl Fn(&[u8]) -> Vec<Value>,
) -> Result<(Vec<Value>, bool), v1::Error> {
    let mut all = Vec::new();
    for page in 1..=CHECK_PAGES {
        let at = format!("{path}&page={page}");
        let out = review::read(ctx, bin, key, vec!["api".into(), at], Bucket::Core).await?;
        let got = list(&out.body);
        let full = got.len() >= 100;
        all.extend(got);
        if !full {
            return Ok((all, false));
        }
    }
    Ok((all, true))
}

/// Le pipeline de tête GitLab `pipeline` (id, sha, ref) de la MR `iid`, s'il est celui de `head` : même
/// sha, ou pipeline de résultat fusionné de cette MR (ref `refs/merge-requests/<iid>/merge` ou `/train`)
/// dont le commit, relu par `repository/commits/<sha>`, a exactement deux parents, `head` en second (un
/// simple descendant de `head` ne compte pas). Sinon (pipeline périmé, sha illisible) : aucun.
pub(super) async fn linked(
    ctx: &Ctx,
    bin: &Path,
    key: &RepoKey,
    head: &str,
    iid: u32,
    pipeline: Option<(u64, String, String)>,
) -> Result<Option<u64>, v1::Error> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Commit {
        parent_ids: Vec<Value>,
    }
    let Some((id, sha, git_ref)) = pipeline else {
        return Ok(None);
    };
    if sha.eq_ignore_ascii_case(head) {
        return Ok(Some(id));
    }
    let merged_ref = [
        format!("refs/merge-requests/{iid}/merge"),
        format!("refs/merge-requests/{iid}/train"),
    ];
    if !review::sha_ok(&sha) || !merged_ref.contains(&git_ref) {
        return Ok(None);
    }
    let path = format!("projects/{}/repository/commits/{sha}", encode(&key.repo));
    let out = review::read(ctx, bin, key, vec!["api".into(), path], Bucket::Core).await?;
    let parents = object::<Commit>(&out.body).parent_ids;
    let merged = match parents.as_slice() {
        [_, second] => second
            .as_str()
            .is_some_and(|p| p.eq_ignore_ascii_case(head)),
        _ => false,
    };
    Ok(merged.then_some(id))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CheckRuns {
    check_runs: Vec<Value>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CheckRun {
    id: u64,
    name: Option<String>,
    status: Option<String>,
    conclusion: Option<String>,
    started_at: Option<String>,
    completed_at: Option<String>,
    html_url: Option<String>,
    app: Option<App>,
    check_suite: Option<Id>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct App {
    id: u64,
    slug: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Id {
    id: u64,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Status {
    context: Option<String>,
    state: Option<String>,
    target_url: Option<String>,
    created_at: Option<String>,
    updated_at: Option<String>,
    creator: Option<Creator>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Creator {
    id: u64,
    login: Option<String>,
}

fn time(s: &Option<String>) -> i64 {
    s.as_deref().map_or(0, rfc3339_ms)
}

/// Objet JSON lu par types ; autre chose (liste, texte) : rien.
fn object<T: for<'de> Deserialize<'de> + Default>(body: &[u8]) -> T {
    serde_json::from_slice::<Value>(body)
        .ok()
        .filter(Value::is_object)
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

/// Éléments lisibles d'une liste (un élément mal formé ne retire que lui), `CHECKS_MAX` au plus.
fn items<T: for<'de> Deserialize<'de>>(list: Vec<Value>) -> impl Iterator<Item = T> {
    list.into_iter()
        .filter_map(|v| serde_json::from_value(v).ok())
        .take(CHECKS_MAX)
}

/// Check-runs (`commits/<tête>/check-runs`) puis statuts (`commits/<tête>/statuses`, le plus récent
/// d'abord). Doublons écartés par provenance, jamais par nom seul (une autre app ou un autre auteur
/// cacherait un échec sous un succès du même nom) : check-runs par (app, suite, nom), statuts par (auteur,
/// contexte), le plus récent gardé dans chaque groupe. Un check-run ne cache jamais un statut. Aucun état
/// n'est fusionné ici : chaque groupe est rendu, l'app prend le pire.
fn merge(runs: Vec<Value>, statuses: Vec<Value>, key: &RepoKey) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    let mut seen = HashSet::new();
    for r in items::<CheckRun>(runs) {
        let name = bytes_max(r.name.as_deref().unwrap_or_default(), NAME_MAX);
        let app = r.app.unwrap_or_default();
        let suite = r.check_suite.map_or(0, |s| s.id);
        if name.is_empty() || !seen.insert(("run", app.id, suite, name.clone())) {
            continue;
        }
        let state = match (r.status.as_deref(), r.conclusion.as_deref()) {
            (Some("completed"), Some("success" | "neutral")) => "success",
            (Some("completed"), Some("skipped" | "stale")) => "skipped",
            (Some("completed"), Some("cancelled")) => "cancelled",
            (Some("completed"), Some("timed_out")) => "timed_out",
            (Some("completed"), _) => "failure",
            (Some("in_progress"), _) => "running",
            _ => "queued",
        };
        out.push(Found {
            actions: app.slug.as_deref() == Some("github-actions") && r.id > 0,
            suite,
            check: v1::Check {
                id: match r.id {
                    0 => String::new(),
                    id => id.to_string(),
                },
                name,
                state: state.into(),
                stage: String::new(),
                started_at: time(&r.started_at),
                finished_at: time(&r.completed_at),
                url: https(r.html_url.as_deref().unwrap_or_default(), &key.host),
            },
        });
    }
    let mut seen_status = HashSet::new();
    for st in items::<Status>(statuses) {
        let name = bytes_max(st.context.as_deref().unwrap_or_default(), NAME_MAX);
        // Auteur : son identifiant, sinon son login ; sans l'un ni l'autre, un groupe à part.
        let creator = st.creator.map_or_else(
            || "?".to_owned(),
            |c| match c.id {
                0 => format!("login:{}", c.login.unwrap_or_default()),
                id => id.to_string(),
            },
        );
        if name.is_empty() || !seen_status.insert((creator, name.clone())) {
            continue;
        }
        let state = match st.state.as_deref() {
            Some("success") => "success",
            Some("failure" | "error") => "failure",
            Some("pending") => "running",
            _ => "queued",
        };
        out.push(Found {
            actions: false,
            suite: 0,
            check: v1::Check {
                id: String::new(),
                name,
                state: state.into(),
                stage: String::new(),
                started_at: time(&st.created_at),
                finished_at: time(&st.updated_at),
                url: https(st.target_url.as_deref().unwrap_or_default(), &key.host),
            },
        });
    }
    out
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Job {
    id: u64,
    name: Option<String>,
    stage: Option<String>,
    status: Option<String>,
    failure_reason: Option<String>,
    started_at: Option<String>,
    finished_at: Option<String>,
    web_url: Option<String>,
}

/// Jobs d'un pipeline GitLab (`pipelines/:id/jobs`), étape (`stage`) gardée.
fn jobs(list: Vec<Value>, host: &str) -> Vec<Found> {
    list.into_iter()
        .filter_map(|v| serde_json::from_value::<Job>(v).ok())
        .filter(|j| j.id > 0)
        .take(CHECKS_MAX)
        .map(|j| {
            let state = match (j.status.as_deref(), j.failure_reason.as_deref()) {
                (Some("success"), _) => "success",
                (Some("failed"), Some("job_execution_timeout")) => "timed_out",
                (Some("failed"), _) => "failure",
                (Some("canceled" | "canceling"), _) => "cancelled",
                (Some("skipped"), _) => "skipped",
                (Some("running"), _) => "running",
                _ => "queued",
            };
            Found {
                actions: false,
                suite: 0,
                check: v1::Check {
                    id: j.id.to_string(),
                    name: bytes_max(j.name.as_deref().unwrap_or_default(), NAME_MAX),
                    state: state.into(),
                    stage: bytes_max(j.stage.as_deref().unwrap_or_default(), NAME_MAX),
                    started_at: time(&j.started_at),
                    finished_at: time(&j.finished_at),
                    url: https(j.web_url.as_deref().unwrap_or_default(), host),
                },
            }
        })
        .collect()
}

/// Écritures de `RERUN_FAILED` (tête déjà vérifiée = `expected_head` par `review::act`) : vérifications de
/// cette tête relues ; parmi les `check_ids` vus, celles encore en échec. GitHub : seuls les check-runs de
/// GitHub Actions, chacun relu (`actions/jobs/<id>` : même tête, encore en échec), puis `gh run rerun
/// <run_id de cette réponse> --failed`, une fois par run ; GitLab : `POST …/jobs/<id>/retry` par job du
/// pipeline de cette tête. Aucune : `invalid_argument`.
pub(crate) async fn rerun_writes(
    ctx: &Ctx,
    bin: &Path,
    key: &RepoKey,
    req: &v1::ReviewAction,
    pipeline: Option<(u64, String, String)>,
) -> Result<Vec<Write>, v1::Error> {
    let (found, _) = of_head(ctx, bin, key, &req.expected_head, (req.number, pipeline)).await?;
    let wanted = found
        .iter()
        .filter(|f| failed(&f.check) && req.check_ids.contains(&f.check.id));
    let mut writes: Vec<Write> = Vec::new();
    // Runs déjà relancés : `--failed` reprend tous leurs jobs en échec, inutile d'en relire d'autres.
    let mut suites = HashSet::new();
    for f in wanted {
        if f.suite != 0 && suites.contains(&f.suite) {
            continue;
        }
        let w = match review::cli_of(key) {
            Cli::Gh if f.actions => match actions_run(ctx, bin, key, &f.check.id, req).await? {
                Some(run) => {
                    suites.insert(f.suite);
                    Write {
                        args: ["run", "rerun", &run.to_string(), "--failed"]
                            .map(String::from)
                            .to_vec(),
                        stdin: None,
                        api: false,
                    }
                }
                None => continue,
            },
            Cli::Gh => continue,
            Cli::Glab => Write {
                args: vec![
                    "api".into(),
                    format!("projects/{}/jobs/{}/retry", encode(&key.repo), f.check.id),
                    "--method=POST".into(),
                ],
                stdin: None,
                api: true,
            },
        };
        if !writes.contains(&w) {
            writes.push(w);
        }
    }
    match writes.is_empty() {
        true => Err(err(
            "forge_nothing_to_rerun",
            "no failed check to rerun: reload",
        )),
        false => Ok(writes),
    }
}

/// Run du job GitHub Actions `id`, relu par `actions/jobs/<id>` : seulement s'il est sur la tête vue et
/// encore en échec.
async fn actions_run(
    ctx: &Ctx,
    bin: &Path,
    key: &RepoKey,
    id: &str,
    req: &v1::ReviewAction,
) -> Result<Option<u64>, v1::Error> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct ActionsJob {
        run_id: u64,
        head_sha: String,
        conclusion: Option<String>,
    }
    let path = format!("repos/{}/actions/jobs/{id}", key.repo);
    let out = review::read(ctx, bin, key, vec!["api".into(), path], Bucket::Core).await?;
    let job = object::<ActionsJob>(&out.body);
    let ok = job.run_id > 0
        && job.head_sha.eq_ignore_ascii_case(&req.expected_head)
        && matches!(
            job.conclusion.as_deref(),
            Some("failure" | "cancelled" | "timed_out")
        );
    Ok(ok.then_some(job.run_id))
}

/// `CheckLogGet` : fin du journal du job `check_id`.
pub(crate) async fn log(ctx: &Ctx, req: v1::CheckLogGet) -> Result<v1::CheckLog, v1::Error> {
    if !id_ok(&req.check_id) {
        return Err(err("invalid_argument", "check_id: 1 to 20 digits"));
    }
    let (key, bin) = review::admitted(ctx, &req.project_id).await?;
    let path = match review::cli_of(&key) {
        Cli::Gh => format!("repos/{}/actions/jobs/{}/logs", key.repo, req.check_id),
        Cli::Glab => format!("projects/{}/jobs/{}/trace", encode(&key.repo), req.check_id),
    };
    let call = super::exec::ForgeCall {
        include: false,
        log: true,
        ..review::forge_call(&bin, &key, vec!["api".into(), path], Bucket::Core)
    };
    let out = ctx.forge.run(call).await?;
    let lines = match req.tail_lines {
        0 => TAIL_LINES,
        n => n.min(TAIL_LINES),
    };
    let (text, truncated) = tail(&out.body, lines);
    Ok(v1::CheckLog {
        check_id: req.check_id,
        text,
        truncated,
    })
}

/// Fin d'un journal (au plus `LOG_KEEP + 1` octets : un de plus dit que le début manque) : sa première ligne
/// coupée retirée (un jeton coupé échapperait à `redact`), séquences de terminal retirées, CRLF en LF, les
/// `lines` dernières lignes, jetons masqués. Vrai : quelque chose manque.
fn tail(body: &[u8], lines: u32) -> (String, bool) {
    let keep = usize::try_from(LOG_KEEP).unwrap_or(usize::MAX);
    let mut truncated = body.len() > keep;
    let mut bytes = &body[body.len().saturating_sub(keep)..];
    if truncated {
        let at = bytes
            .iter()
            .position(|b| *b == b'\n')
            .map_or(bytes.len(), |i| i + 1);
        bytes = &bytes[at..];
    }
    let text =
        nyris_runtime::hidden::strip_ansi(&String::from_utf8_lossy(bytes)).replace("\r\n", "\n");
    let text = text.strip_suffix('\n').unwrap_or(&text);
    let n = usize::try_from(lines.max(1)).unwrap_or(usize::MAX);
    let start = text.rmatch_indices('\n').nth(n - 1).map(|(i, _)| i + 1);
    truncated |= start.is_some();
    (redact(&text[start.unwrap_or(0)..], None), truncated)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn key() -> RepoKey {
        RepoKey {
            provider: "github".into(),
            host: "github.com".into(),
            repo: "o/r".into(),
        }
    }

    /// Check-runs dédoublés par (app, suite, nom), statuts par (auteur, contexte), le plus récent gardé ;
    /// un check-run ne cache jamais un statut ; états, run Actions (même dépôt seulement), URL https vers
    /// l'hôte ; éléments illisibles écartés.
    #[test]
    fn merge_check_runs_and_statuses() {
        let job = |run: u64, id: u64| format!("https://github.com/o/r/actions/runs/{run}/job/{id}");
        let actions = json!({ "id": 15368, "slug": "github-actions" });
        let evil = json!({ "id": 666, "slug": "evil-app" });
        let runs = json!([
            { "id": 1, "name": "test", "status": "completed", "conclusion": "failure",
              "started_at": "2026-01-02T03:04:05Z", "completed_at": "2026-01-02T03:05:05Z",
              "html_url": job(900, 1), "details_url": job(900, 1), "app": actions,
              "check_suite": { "id": 70 } },
            // Une autre app : même nom, succès, URL d'un job Actions. Elle ne cache pas l'échec, et n'est
            // jamais un job Actions (relance).
            { "id": 2, "name": "test", "status": "completed", "conclusion": "success",
              "html_url": "https://evil.example/x", "details_url": job(900, 1), "app": evil,
              "check_suite": { "id": 71 } },
            { "id": 3, "name": "ci", "status": "in_progress", "conclusion": null, "app": actions,
              "check_suite": { "id": 70 } },
            { "id": 5, "name": "ci", "status": "completed", "conclusion": "neutral", "app": actions,
              "check_suite": { "id": 70 } },
            null, "texte", { "id": 4, "name": "", "status": "queued" } ]);
        // `commits/<tête>/statuses` : le plus récent d'abord, chacun avec son auteur. Un statut n'est jamais
        // caché par un check-run du même nom ; dédoublé par (auteur, contexte), le plus récent gagne.
        let statuses = json!([
            { "context": "ci", "state": "failure", "creator": { "id": 9, "login": "ci-bot" } },
            { "context": "ci", "state": "success", "creator": { "id": 9, "login": "ci-bot" } },
            { "context": "ci", "state": "success", "creator": { "id": 10, "login": "autre" } },
            { "context": "deploy", "state": "pending", "target_url": "https://github.com/o/r/d",
              "created_at": "2026-01-02T03:04:05Z", "creator": { "id": 9, "login": "ci-bot" } } ]);
        let list = |v: Value| v.as_array().cloned().unwrap();
        let got = merge(list(runs), list(statuses), &key());
        let rows: Vec<(&str, &str, &str, bool)> = got
            .iter()
            .map(|f| {
                (
                    f.check.id.as_str(),
                    f.check.name.as_str(),
                    f.check.state.as_str(),
                    f.actions,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("1", "test", "failure", true),
                ("2", "test", "success", false),
                ("3", "ci", "running", true),
                ("", "ci", "failure", false),
                ("", "ci", "success", false),
                ("", "deploy", "running", false),
            ]
        );
        assert_eq!(got[0].check.url, job(900, 1));
        assert_eq!(got[0].check.finished_at - got[0].check.started_at, 60_000);
        assert_eq!(got[1].check.url, "");
        assert_eq!(got[5].check.url, "https://github.com/o/r/d");
        assert!(merge(Vec::new(), vec![json!("x")], &key()).is_empty());
    }

    /// Les 150 dernières lignes des 256 derniers Kio, première ligne coupée retirée ; un petit journal
    /// tel quel ; couleurs retirées, CRLF en LF, jetons masqués.
    #[test]
    fn tail_150_of_256k() {
        let mut log = String::new();
        let mut i = 0;
        while log.len() < 400 * 1024 {
            log.push_str(&format!("ligne {i:06}\r\n"));
            i += 1;
        }
        let (text, truncated) = tail(&log.as_bytes()[log.len() - LOG_KEEP as usize - 1..], 150);
        assert!(truncated);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 150);
        assert_eq!(lines[149], format!("ligne {:06}", i - 1));
        assert_eq!(lines[0], format!("ligne {:06}", i - 150));
        // Plus de lignes demandées que les 256 Kio n'en ont : la première, coupée, part quand même.
        let (all, _) = tail(
            &log.as_bytes()[log.len() - LOG_KEEP as usize - 1..],
            u32::MAX,
        );
        assert!(all.starts_with("ligne "), "{}", &all[..20]);
        assert!(all.lines().count() > 150);
        let small =
            "\u{1b}[31mrouge\u{1b}[0m\r\njeton ghp_a1B2a1B2a1B2a1B2a1B2a1B2a1B2a1B2a1B2\nfin\n";
        assert_eq!(
            tail(small.as_bytes(), 150),
            ("rouge\njeton ***\nfin".to_owned(), false)
        );
        assert_eq!(tail(small.as_bytes(), 1), ("fin".to_owned(), true));
        assert_eq!(tail(b"", 150), (String::new(), false));
    }

    /// GitLab : jobs du pipeline, étape gardée, délai dépassé distingué ; liste illisible : rien.
    #[test]
    fn gitlab_jobs() {
        let body = json!([
            { "id": 11, "name": "test", "stage": "test", "status": "failed",
              "web_url": "https://gitlab.example.com/g/p/-/jobs/11" },
            { "id": 12, "name": "long", "stage": "test", "status": "failed",
              "failure_reason": "job_execution_timeout" },
            { "id": 13, "name": "deploy", "stage": "deploy", "status": "manual" },
            { "id": 0, "name": "x" }, "texte" ]);
        let got = jobs(body.as_array().cloned().unwrap(), "gitlab.example.com");
        let rows: Vec<(&str, &str, &str)> = got
            .iter()
            .map(|f| {
                (
                    f.check.id.as_str(),
                    f.check.state.as_str(),
                    f.check.stage.as_str(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("11", "failure", "test"),
                ("12", "timed_out", "test"),
                ("13", "queued", "deploy")
            ]
        );
        assert_eq!(got[0].check.url, "https://gitlab.example.com/g/p/-/jobs/11");
        assert!(jobs(vec![json!({})], "h").is_empty());
    }

    /// Un `check_id` va dans un chemin REST : chiffres seulement (1 à 20).
    #[test]
    fn check_id_path_refused() {
        for bad in [
            "",
            "../../user/keys",
            "1/../2",
            "12a",
            "-1",
            "123456789012345678901",
            "１",
        ] {
            assert!(!id_ok(bad), "{bad}");
        }
        assert!(id_ok("4242") && id_ok("12345678901234567890"));
    }
}
