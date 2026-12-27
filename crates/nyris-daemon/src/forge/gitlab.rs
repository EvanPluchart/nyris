//! Lectures GitLab de la cadence (`glab api`) : MR ouvertes du projet, MR une à une (pipeline de tête :
//! la liste ne le porte pas), approbations, MR fermées ou fusionnées d'une branche, issue liée.
//!
//! Mêmes règles que `github.rs` : JSON non fiable lu par types, bornes, URL https vers l'hôte seulement.
//! Le chemin du projet (sous-groupes compris) est encodé en un seul segment (`g%2Fsub%2Fp`). Une MR n'est
//! reliée par sa branche que si elle vient du projet lui-même (`source_project_id == target_project_id`) :
//! la liste ne dit pas le chemin d'un fork, qui n'est donc jamais pris (un lien explicite le corrige).

use nyris_protocol::v1;
use serde::Deserialize;
use serde_json::Value;

use super::cadence::{ITEMS_MAX, Pr, encode, issue, pr};
use super::github::{Full, PATH_MAX, Page, Write, api, short};
use super::review::edited;

fn project(repo: &str) -> String {
    format!("projects/{}", encode(repo))
}

/// MR ouvertes : 100 au plus (une page).
pub(crate) fn list_path(repo: &str) -> String {
    format!("{}/merge_requests?state=opened&per_page=100", project(repo))
}

pub(crate) fn mr_path(repo: &str, iid: u32) -> String {
    format!("{}/merge_requests/{iid}", project(repo))
}

pub(crate) fn approvals_path(repo: &str, iid: u32) -> String {
    format!("{}/merge_requests/{iid}/approvals", project(repo))
}

/// MR de la branche `branch`, tous états (la plus récente d'abord).
pub(crate) fn closed_path(repo: &str, branch: &str) -> String {
    format!(
        "{}/merge_requests?state=all&source_branch={}&per_page=5",
        project(repo),
        encode(branch)
    )
}

pub(crate) fn issue_path(repo: &str, iid: u32) -> String {
    format!("{}/issues/{iid}", project(repo))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Mr {
    iid: u64,
    title: String,
    state: String,
    draft: bool,
    work_in_progress: bool,
    source_branch: String,
    source_project_id: Option<u64>,
    target_project_id: Option<u64>,
    sha: String,
    web_url: String,
    head_pipeline: Option<Pipeline>,
    // Page de MR (tâche 6).
    description: Option<String>,
    target_branch: Option<String>,
    diff_refs: Option<DiffRefs>,
    author: Option<User>,
    reviewers: Option<Vec<Option<User>>>,
    merge_when_pipeline_succeeds: Option<bool>,
    detailed_merge_status: Option<String>,
    user: Option<Viewer>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Pipeline {
    id: u64,
    sha: String,
    #[serde(rename = "ref")]
    git_ref: String,
    status: String,
}

fn mr_of(v: Value, host: &str, repo: &str) -> Option<(Pr, Option<String>)> {
    summary_of(&serde_json::from_value(v).ok()?, host, repo)
}

fn summary_of(m: &Mr, host: &str, repo: &str) -> Option<(Pr, Option<String>)> {
    let state = match m.state.as_str() {
        "opened" if m.draft || m.work_in_progress => "draft",
        "opened" => "open",
        "merged" => "merged",
        "closed" | "locked" => "closed",
        _ => return None,
    };
    let same = m.source_project_id.is_some() && m.source_project_id == m.target_project_id;
    // Un pipeline d'une autre tête (périmé, ou nouvelle tête sans pipeline) ne dit rien de celle-ci :
    // seuls comptent le sha de la MR et ses refs de résultat fusionné (`checks::linked` vérifie en plus
    // les parents avant toute action).
    let merged_ref = |r: &str| {
        r == format!("refs/merge-requests/{}/merge", m.iid)
            || r == format!("refs/merge-requests/{}/train", m.iid)
    };
    let checks = m
        .head_pipeline
        .as_ref()
        .filter(|p| {
            !m.sha.is_empty() && (p.sha.eq_ignore_ascii_case(&m.sha) || merged_ref(&p.git_ref))
        })
        .map(|p| checks_of(&p.status).to_owned());
    let pr = pr(
        m.iid,
        &m.title,
        state,
        &m.source_branch,
        same.then(|| repo.to_owned()),
        &m.sha,
        &m.web_url,
        host,
    )?;
    Some((pr, checks))
}

/// État d'un pipeline : `none`, `pending`, `success` ou `failure`.
fn checks_of(status: &str) -> &'static str {
    match status {
        "success" => "success",
        "failed" | "canceled" => "failure",
        "created" | "waiting_for_resource" | "preparing" | "pending" | "running" | "scheduled" => {
            "pending"
        }
        _ => "none",
    }
}

/// Liste de MR ; `None` : pas une liste JSON.
pub(crate) fn parse_list(body: &[u8], host: &str, repo: &str) -> Option<Vec<Pr>> {
    let items: Vec<Value> = serde_json::from_slice(body).ok()?;
    Some(
        items
            .into_iter()
            .take(ITEMS_MAX)
            .filter_map(|v| Some(mr_of(v, host, repo)?.0))
            .collect(),
    )
}

/// Une MR (`merge_requests/:iid`) et l'état de son pipeline de tête (`none` sans pipeline).
pub(crate) fn parse_mr(body: &[u8], host: &str, repo: &str) -> Option<(Pr, String)> {
    let (pr, checks) = mr_of(serde_json::from_slice(body).ok()?, host, repo)?;
    Some((pr, checks.unwrap_or_else(|| "none".to_owned())))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Approvals {
    approved: bool,
    approvals_left: u64,
    approved_by: Vec<Option<ApprovedBy>>,
    user_has_approved: bool,
}

/// Décision de revue d'après `approvals` : `approved`, `review_required` (il en manque) ou vide.
pub(crate) fn parse_approvals(body: &[u8]) -> String {
    parse_approved(body).unwrap_or_default().decision
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Issue {
    iid: u64,
    title: String,
    state: String,
    web_url: String,
}

/// Une issue (`issues/:iid`) ; `opened` devient `open`.
pub(crate) fn parse_issue(body: &[u8], host: &str, fetched_at: i64) -> Option<v1::IssueSummary> {
    let i: Issue = serde_json::from_slice(body).ok()?;
    let state = if i.state == "opened" {
        "open"
    } else {
        &i.state
    };
    issue(
        "gitlab", i.iid, &i.title, state, &i.web_url, host, fetched_at,
    )
}

// --- Page de MR (tâche 6) ---

/// Discussions d'une MR, page `page` (1 d'abord).
pub(crate) fn discussions_path(repo: &str, iid: u32, page: usize) -> String {
    format!(
        "{}/merge_requests/{iid}/discussions?per_page=100&page={page}",
        project(repo)
    )
}

/// Membres du projet (hérités compris), une page de 100.
pub(crate) fn members_path(repo: &str) -> String {
    format!("{}/users?per_page=100", project(repo))
}

/// Compte GitLab de nom `login` (valeur encodée).
pub(crate) fn users_path(login: &str) -> String {
    format!("users?username={}", encode(login))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct User {
    id: u64,
    username: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct DiffRefs {
    base_sha: Option<String>,
    start_sha: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Viewer {
    can_merge: bool,
}

/// Une MR lue pour la page ou une action : `Full` (comme une PR GitHub), plus ce que GitLab demande.
#[derive(Debug, Clone, Default)]
pub(crate) struct Detail {
    pub full: Full,
    /// `diff_refs.start_sha` (commentaire de ligne).
    pub start_sha: String,
    /// Relecteurs actuels : (id, login), `ITEMS_MAX` au plus.
    pub reviewers: Vec<(u64, String)>,
    /// La liste lue en avait davantage : elle ne peut pas servir de base à un remplacement.
    pub reviewers_truncated: bool,
    pub can_merge: bool,
    /// Pipeline de tête : `none`, `pending`, `success` ou `failure`.
    pub checks: String,
    /// `detailed_merge_status` `need_rebase`.
    pub needs_rebase: bool,
    /// Pipeline de tête : (identifiant, sha, ref). Son sha peut être une autre tête (pipeline périmé) ou
    /// un commit de résultat fusionné : `checks::linked` le vérifie avant d'en lire les jobs.
    pub pipeline: Option<(u64, String, String)>,
}

fn hex(s: Option<String>) -> String {
    s.filter(|s| s.len() <= 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .unwrap_or_default()
}

/// `merge_requests/:iid` pour la page ; `None` : pas une MR lisible.
pub(crate) fn parse_detail(body: &[u8], host: &str, repo: &str) -> Option<Detail> {
    let m: Mr = serde_json::from_slice(body).ok()?;
    let (pr, checks) = summary_of(&m, host, repo)?;
    let refs = m.diff_refs.unwrap_or_default();
    let all: Vec<User> = m
        .reviewers
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .collect();
    let reviewers_truncated = all.len() > ITEMS_MAX;
    let reviewers: Vec<(u64, String)> = all
        .into_iter()
        .map(|u| (u.id, short(&u.username)))
        .filter(|(id, l)| *id > 0 && !l.is_empty())
        .take(ITEMS_MAX)
        .collect();
    let full = Full {
        pr,
        node_id: String::new(),
        // Borné par la sortie de l'appel ; coupé à `BODY_MAX` par la page.
        body: m.description.unwrap_or_default(),
        base: m
            .target_branch
            .filter(|b| b.len() <= 255)
            .unwrap_or_default(),
        base_sha: hex(refs.base_sha),
        author: short(&m.author.map(|a| a.username).unwrap_or_default()),
        mergeable: m.detailed_merge_status.as_deref() == Some("mergeable"),
        auto_merge: m.merge_when_pipeline_succeeds.unwrap_or(false),
        requested: reviewers.iter().map(|(_, l)| l.clone()).collect(),
    };
    Some(Detail {
        full,
        start_sha: hex(refs.start_sha),
        reviewers,
        reviewers_truncated,
        can_merge: m.user.is_some_and(|u| u.can_merge),
        checks: checks.unwrap_or_else(|| "none".to_owned()),
        needs_rebase: m.detailed_merge_status.as_deref() == Some("need_rebase"),
        pipeline: m
            .head_pipeline
            .as_ref()
            .filter(|p| p.id > 0)
            .map(|p| (p.id, hex(Some(p.sha.clone())), p.git_ref.clone())),
    })
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApprovedBy {
    user: Option<User>,
}

/// Approbations lues : décision, logins qui ont approuvé, l'utilisateur a approuvé.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Approved {
    pub decision: String,
    pub by: Vec<String>,
    pub mine: bool,
}

/// `None` : illisible (REQUEST_CHANGES ne conclut jamais « pas approuvé » d'une réponse illisible).
pub(crate) fn parse_approved(body: &[u8]) -> Option<Approved> {
    // Un objet seulement : serde lirait aussi `[]` en structure par défaut.
    let v = serde_json::from_slice::<Value>(body)
        .ok()
        .filter(Value::is_object)?;
    let a = serde_json::from_value::<Approvals>(v).ok()?;
    let decision = match (a.approved, a.approvals_left) {
        (true, _) => "approved",
        (false, n) if n > 0 => "review_required",
        _ => "",
    };
    Some(Approved {
        decision: decision.to_owned(),
        by: a
            .approved_by
            .into_iter()
            .flatten()
            .filter_map(|b| b.user.map(|u| short(&u.username)))
            .filter(|l| !l.is_empty())
            .take(ITEMS_MAX)
            .collect(),
        mine: a.user_has_approved,
    })
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Discussion {
    id: String,
    individual_note: bool,
    notes: Vec<Option<Note>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Note {
    id: u64,
    body: Option<String>,
    author: Option<User>,
    created_at: String,
    system: bool,
    resolvable: bool,
    resolved: bool,
    position: Option<Position>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Position {
    new_path: Option<String>,
    old_path: Option<String>,
    new_line: Option<u64>,
    old_line: Option<u64>,
    /// Tête sur laquelle la note a été posée.
    head_sha: Option<String>,
}

/// Une page de discussions dans `page` : note seule → commentaire ; fil → `ReviewThread` (`new_line` :
/// RIGHT, `old_line` seul : LEFT, sans position ou posé sur une autre tête que celle de la MR : périmé,
/// ligne 0). Notes système écartées. Vrai : page
/// pleine (il peut y en avoir une suite).
pub(crate) fn discussions(page: &mut Page, body: &[u8], mr_url: &str) -> bool {
    let Ok(items) = serde_json::from_slice::<Vec<Value>>(body) else {
        return false;
    };
    let full = items.len() >= ITEMS_MAX;
    for v in items.into_iter().take(ITEMS_MAX) {
        let Ok(d) = serde_json::from_value::<Discussion>(v) else {
            continue;
        };
        let notes: Vec<Note> = d
            .notes
            .into_iter()
            .flatten()
            .filter(|n| !n.system)
            .collect();
        page.review.truncated |= notes.len() > ITEMS_MAX;
        let Some(first) = notes.first() else {
            continue;
        };
        let comments: Vec<v1::ReviewComment> = notes
            .iter()
            .take(ITEMS_MAX)
            .filter_map(|n| {
                let author = n
                    .author
                    .as_ref()
                    .map(|a| a.username.as_str())
                    .unwrap_or_default();
                let url = format!("{mr_url}#note_{}", n.id);
                let body = n.body.as_deref().unwrap_or_default();
                page.comment(n.id.to_string(), author, body, &n.created_at, &url)
            })
            .collect();
        if d.individual_note {
            page.review.comments.extend(comments);
            continue;
        }
        let (path, line, side) = match &first.position {
            Some(p) => match (p.new_line, p.old_line) {
                (Some(l), _) => (p.new_path.clone(), l, "RIGHT"),
                (None, Some(l)) => (p.old_path.clone().or(p.new_path.clone()), l, "LEFT"),
                (None, None) => (p.new_path.clone(), 0, ""),
            },
            None => (None, 0, ""),
        };
        // Posé sur une tête passée : la ligne ne désigne plus rien dans le diff de la tête.
        let stale = first.position.as_ref().is_some_and(|p| {
            p.head_sha
                .as_deref()
                .is_some_and(|h| !h.eq_ignore_ascii_case(&page.review.head_sha))
        });
        let line = if stale { 0 } else { line };
        let resolvable: Vec<&Note> = notes.iter().filter(|n| n.resolvable).collect();
        page.review.threads.push(v1::ReviewThread {
            id: short(&d.id),
            // Coupé, un préfixe nommerait un autre fichier : écarté.
            path: path.filter(|p| p.len() <= PATH_MAX).unwrap_or_default(),
            line: u32::try_from(line).unwrap_or(0),
            side: side.into(),
            outdated: first.position.is_none() || stale,
            resolved: !resolvable.is_empty() && resolvable.iter().all(|n| n.resolved),
            comments,
        });
    }
    full
}

/// Identifiant du compte `login` dans une réponse `users?username=` (nom exact, casse ignorée).
pub(crate) fn user_id(body: &[u8], login: &str) -> Option<u64> {
    let users: Vec<Option<User>> = serde_json::from_slice(body).ok()?;
    users
        .into_iter()
        .flatten()
        .find(|u| u.id > 0 && u.username.eq_ignore_ascii_case(login))
        .map(|u| u.id)
}

/// Titre sans marques de brouillon (`Draft:`, `[Draft]`, `(Draft)`, casse ignorée, répétées comprises :
/// GitLab les retire toutes).
pub(crate) fn undraft(title: &str) -> String {
    let mut t = title.trim_start();
    'marks: loop {
        for mark in ["draft:", "[draft]", "(draft)"] {
            if t.len() >= mark.len()
                && t.is_char_boundary(mark.len())
                && t[..mark.len()].eq_ignore_ascii_case(mark)
            {
                t = t[mark.len()..].trim_start();
                continue 'marks;
            }
        }
        return t.to_owned();
    }
}

fn mr_cmd(args: Vec<String>) -> Write {
    Write {
        args,
        stdin: None,
        api: false,
    }
}

/// Les écritures de `a` (déjà vérifiée par `review::check`) sur la MR `d` de `repo`, dans l'ordre.
/// `reviewer_ids` : relecteurs voulus (REVIEWERS) ; `approved` : l'utilisateur a approuvé (REQUEST_CHANGES).
/// Corps sur stdin (`--input -`) ; tête vue (`expected_head`) pour approuver, fusionner, commenter une
/// ligne.
pub(crate) fn writes_of(
    repo: &str,
    a: &v1::ReviewAction,
    d: &Detail,
    reviewer_ids: &[u64],
    approved: bool,
) -> Option<Vec<Write>> {
    use serde_json::json;
    use v1::ReviewActionKind as K;
    let iid = d.full.pr.number;
    let mr = mr_path(repo, iid);
    let note = |body: &str| api(format!("{mr}/notes"), "POST", &json!({ "body": body }));
    let thread = format!("{mr}/discussions/{}", encode(&a.thread_id));
    let sha = format!("--sha={}", a.expected_head);
    // Une requête liée à la tête vue, jamais `glab mr merge` (qui rebase sans sha et relance sur 406).
    let merge = |auto: bool| {
        let mut put = json!({ "sha": a.expected_head, "squash": a.merge_method == "squash" });
        if auto {
            // `merge_when_pipeline_succeeds` est déprécié depuis GitLab 17.11 (`auto_merge`) ; une
            // ancienne instance ignore le champ qu'elle ne connaît pas.
            put["merge_when_pipeline_succeeds"] = json!(true);
            put["auto_merge"] = json!(true);
        }
        api(format!("{mr}/merge"), "PUT", &put)
    };
    Some(match a.kind() {
        K::Comment => vec![note(&a.body)],
        K::Reply => vec![api(
            format!("{thread}/notes"),
            "POST",
            &json!({ "body": a.body }),
        )],
        K::ResolveThread => vec![api(thread, "PUT", &json!({ "resolved": true }))],
        K::UnresolveThread => vec![api(thread, "PUT", &json!({ "resolved": false }))],
        K::Edit => {
            let mut put = json!({});
            if edited(a, "title") {
                put["title"] = json!(a.title);
            }
            if edited(a, "body") {
                put["description"] = json!(a.body);
            }
            vec![api(mr, "PUT", &put)]
        }
        K::Reviewers => vec![api(mr, "PUT", &json!({ "reviewer_ids": reviewer_ids }))],
        K::Ready => vec![api(
            mr,
            "PUT",
            &json!({ "title": undraft(&d.full.pr.title) }),
        )],
        // `--sha` : approuvé seulement si la tête est celle que l'utilisateur a vue.
        K::Approve => {
            let mut w = vec![mr_cmd(vec![
                "mr".into(),
                "approve".into(),
                iid.to_string(),
                sha.clone(),
            ])];
            if !a.body.trim().is_empty() {
                w.push(note(&a.body));
            }
            w
        }
        // Approbation retirée d'abord (jamais « approuvée » avec des changements demandés), puis la note.
        K::RequestChanges => {
            let mut w = Vec::new();
            if approved {
                w.push(Write {
                    args: vec![
                        "api".into(),
                        format!("{mr}/unapprove"),
                        "--method=POST".into(),
                    ],
                    stdin: None,
                    api: true,
                });
            }
            w.push(note(&a.body));
            w
        }
        K::Merge => vec![merge(false)],
        K::AutoMerge => vec![merge(true)],
        // `review::gitlab_writes` a vérifié que la MR le demande ; `act`, que la tête est celle vue. L'API n'a
        // pas de `sha` : la fenêtre entre cette relecture et le `PUT` ne se ferme pas. Asynchrone (202) : la
        // relecture qui suit voit encore l'ancienne tête (l'app dit « rebase en cours »).
        K::Rebase => vec![api(format!("{mr}/rebase"), "PUT", &json!({}))],
        K::Close => vec![api(mr, "PUT", &json!({ "state_event": "close" }))],
        K::Reopen => vec![api(mr, "PUT", &json!({ "state_event": "reopen" }))],
        K::LineComment => {
            let old_path = if a.old_path.is_empty() {
                &a.path
            } else {
                &a.old_path
            };
            let mut position = json!({ "position_type": "text", "base_sha": d.full.base_sha,
                "start_sha": d.start_sha, "head_sha": a.expected_head,
                "old_path": old_path, "new_path": a.path });
            match a.side.as_str() {
                "LEFT" => position["old_line"] = json!(a.line),
                _ => {
                    position["new_line"] = json!(a.line);
                    // Ligne de contexte : GitLab veut ses deux numéros.
                    if a.old_line > 0 {
                        position["old_line"] = json!(a.old_line);
                    }
                }
            }
            vec![api(
                format!("{mr}/discussions"),
                "POST",
                &json!({ "body": a.body, "position": position }),
            )]
        }
        K::Unspecified | K::RerunFailed => return None,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::forge::cadence::{Upstream, link};
    use nyris_protocol::v1;

    fn mr(iid: u64, branch: &str, source: u64) -> Value {
        json!({ "iid": iid, "title": format!("MR {iid}"), "state": "opened", "draft": false,
                "source_branch": branch, "source_project_id": source, "target_project_id": 1,
                "sha": "b".repeat(40), "web_url": format!("https://gitlab.corp/g/sub/p/-/merge_requests/{iid}") })
    }

    fn list(items: &[Value]) -> Vec<Pr> {
        parse_list(
            &serde_json::to_vec(items).unwrap(),
            "gitlab.corp",
            "g/sub/p",
        )
        .unwrap()
    }

    fn up(repo: &str, branch: &str) -> Upstream {
        Upstream::Known(Some((repo.into(), branch.into())))
    }

    #[test]
    fn link_by_branch_and_head_repo() {
        let prs = list(&[mr(4, "main", 1), mr(5, "feat", 1)]);
        assert_eq!(
            link(&prs, &up("g/sub/p", "feat"), None).map(|p| p.number),
            Some(5)
        );
        assert_eq!(
            link(&prs, &up("autre/p", "feat"), None),
            None,
            "autre projet"
        );
        assert_eq!(prs[1].url, "https://gitlab.corp/g/sub/p/-/merge_requests/5");
        assert_eq!(
            list_path("g/sub/p"),
            "projects/g%2Fsub%2Fp/merge_requests?state=opened&per_page=100"
        );
        assert_eq!(
            closed_path("g/p", "a&state=opened#"),
            "projects/g%2Fp/merge_requests?state=all&source_branch=a%26state%3Dopened%23&per_page=5"
        );
    }

    /// Une MR d'un fork (autre `source_project_id`) au même nom de branche n'est jamais prise.
    #[test]
    fn fork_same_branch_ignored() {
        let prs = list(&[mr(6, "feat", 99)]);
        assert_eq!(link(&prs, &up("g/sub/p", "feat"), None), None);
        assert!(prs[0].fork("g/sub/p"));
    }

    #[test]
    fn linked_review_wins() {
        let prs = list(&[mr(5, "feat", 1), mr(8, "x", 99)]);
        assert_eq!(
            link(&prs, &up("g/sub/p", "feat"), Some(8)).map(|p| p.number),
            Some(8)
        );
    }

    /// Réponses enregistrées → page de MR : chemin encodé en un segment (sous-groupes), MR (nuls tolérés,
    /// sha non hexadécimal écarté), approbations, discussions (fil `new_line` RIGHT, `old_line` seul LEFT,
    /// sans position : périmé ligne 0 ; note système écartée ; note seule : commentaire).
    #[test]
    fn mr_from_recorded() {
        let repo = "group/sub/proj";
        assert_eq!(
            mr_path(repo, 7),
            "projects/group%2Fsub%2Fproj/merge_requests/7"
        );
        assert_eq!(
            discussions_path(repo, 7, 2),
            "projects/group%2Fsub%2Fproj/merge_requests/7/discussions?per_page=100&page=2"
        );
        assert_eq!(users_path("a&b=c"), "users?username=a%26b%3Dc");
        let mr = json!({ "iid": 7, "title": "Draft: Ajoute X", "state": "opened", "draft": true,
            "source_branch": "feat", "target_branch": "main", "source_project_id": 3,
            "target_project_id": 3, "sha": "a".repeat(40), "description": null,
            "web_url": "https://gitlab.corp/group/sub/proj/-/merge_requests/7",
            "author": { "id": 1, "username": "ana" }, "head_pipeline": null,
            "reviewers": [{ "id": 5, "username": "bob" }, null],
            "diff_refs": { "base_sha": "b".repeat(40), "start_sha": "zz", "head_sha": "a".repeat(40) },
            "detailed_merge_status": "not_approved", "merge_when_pipeline_succeeds": true,
            "user": { "can_merge": false } });
        let d = parse_detail(mr.to_string().as_bytes(), "gitlab.corp", repo).unwrap();
        assert_eq!((d.full.pr.number, d.full.pr.state.as_str()), (7, "draft"));
        assert_eq!(d.full.pr.head_repo.as_deref(), Some(repo));
        assert_eq!((d.full.base.as_str(), d.full.body.as_str()), ("main", ""));
        assert_eq!(
            (d.full.base_sha.clone(), d.start_sha.as_str()),
            ("b".repeat(40), "")
        );
        assert!(d.full.auto_merge && !d.full.mergeable && !d.can_merge);
        assert_eq!(d.reviewers, [(5, "bob".to_owned())]);
        assert_eq!(d.full.requested, ["bob"]);
        assert_eq!(d.checks, "none");
        assert_eq!(undraft(&d.full.pr.title), "Ajoute X");
        assert_eq!(undraft("[DRAFT]  Y"), "Y");
        assert_eq!(undraft("Draft: [Draft] (draft) Z"), "Z", "marques répétées");
        let a = parse_approved(
            br#"{"approved":true,"user_has_approved":true,"approved_by":[{"user":{"username":"carol"}},{"user":null}]}"#,
        )
        .unwrap();
        assert_eq!(
            (a.decision.as_str(), a.by.as_slice(), a.mine),
            ("approved", &["carol".to_owned()][..], true)
        );
        assert_eq!(
            user_id(
                br#"[{"id":42,"username":"Alice"},{"id":43,"username":"alice2"}]"#,
                "alice"
            ),
            Some(42)
        );
        assert_eq!(
            user_id(br#"[{"id":43,"username":"alice2"}]"#, "alice"),
            None
        );
        let note = |id: u64, position: Value, system: bool| {
            json!({ "id": id, "body": format!("n{id}"), "author": { "username": "bob" },
                    "created_at": "2026-01-02T03:04:05.000Z", "system": system,
                    "resolvable": true, "resolved": id != 3, "position": position })
        };
        let page_json = json!([
            { "id": "d1", "individual_note": false, "notes": [
                note(1, json!({ "new_path": "a.rs", "old_path": "a.rs", "new_line": 4, "old_line": null }), false),
                note(2, Value::Null, true)] },
            { "id": "d2", "individual_note": false, "notes": [
                note(3, json!({ "new_path": "b.rs", "old_path": "old.rs", "new_line": null, "old_line": 9 }), false)] },
            { "id": "d3", "individual_note": false, "notes": [note(4, Value::Null, false)] },
            { "id": "d4", "individual_note": true, "notes": [note(5, Value::Null, false)] },
            { "id": "d5", "individual_note": true, "notes": [note(6, Value::Null, true)] },
            // Posé sur une tête passée : périmé, sans ligne (comme GitHub).
            { "id": "d6", "individual_note": false, "notes": [
                note(7, json!({ "new_path": "a.rs", "new_line": 4, "head_sha": "f".repeat(40) }), false)] },
            { "id": "d7", "individual_note": false, "notes": [
                note(8, json!({ "new_path": "a.rs", "new_line": 5,
                                "head_sha": d.full.pr.head_sha.to_ascii_uppercase() }), false)] },
            "pas une discussion"
        ]);
        let summary = v1::ReviewSummary::default();
        let mut page = Page::new(&d.full, "gitlab.corp", summary);
        let more = discussions(&mut page, page_json.to_string().as_bytes(), &d.full.pr.url);
        assert!(!more, "page incomplète : fin");
        let r = page.review;
        let threads: Vec<_> = r
            .threads
            .iter()
            .map(|t| {
                (
                    t.id.as_str(),
                    t.path.as_str(),
                    t.line,
                    t.side.as_str(),
                    t.outdated,
                    t.resolved,
                    t.comments.len(),
                )
            })
            .collect();
        assert_eq!(
            threads,
            [
                ("d1", "a.rs", 4, "RIGHT", false, true, 1),
                ("d2", "old.rs", 9, "LEFT", false, false, 1),
                ("d3", "", 0, "", true, true, 1),
                ("d6", "a.rs", 0, "RIGHT", true, true, 1),
                ("d7", "a.rs", 5, "RIGHT", false, true, 1),
            ]
        );
        let c = &r.threads[0].comments[0];
        assert_eq!(
            (
                c.id.as_str(),
                c.author.as_str(),
                c.url.as_str(),
                c.created_at
            ),
            (
                "1",
                "bob",
                "https://gitlab.corp/group/sub/proj/-/merge_requests/7#note_1",
                1_767_323_045_000
            )
        );
        assert_eq!(r.comments.len(), 1);
        assert_eq!(r.comments[0].body, "n5");
    }

    /// Pipeline de tête, approbations, états de MR ; JSON hostile sans panique.
    #[test]
    fn mr_detail_and_approvals() {
        let mut one = mr(5, "feat", 1);
        let sha = one["sha"].clone();
        one["head_pipeline"] = json!({ "status": "running", "sha": sha });
        let (p, checks) =
            parse_mr(&serde_json::to_vec(&one).unwrap(), "gitlab.corp", "g/sub/p").unwrap();
        assert_eq!((p.number, checks.as_str()), (5, "pending"));
        // Pipeline d'une autre tête (périmé) : rien de connu pour celle-ci ; ref de résultat fusionné de
        // cette MR : compté.
        one["head_pipeline"] = json!({ "status": "failed", "sha": "0".repeat(40) });
        let (_, checks) =
            parse_mr(&serde_json::to_vec(&one).unwrap(), "gitlab.corp", "g/sub/p").unwrap();
        assert_eq!(checks, "none");
        one["head_pipeline"] = json!({ "status": "failed", "sha": "0".repeat(40), "ref": "refs/merge-requests/5/merge" });
        let (_, checks) =
            parse_mr(&serde_json::to_vec(&one).unwrap(), "gitlab.corp", "g/sub/p").unwrap();
        assert_eq!(checks, "failure");
        one["head_pipeline"] = json!(null);
        one["state"] = json!("merged");
        let (p, checks) =
            parse_mr(&serde_json::to_vec(&one).unwrap(), "gitlab.corp", "g/sub/p").unwrap();
        assert_eq!((p.state.as_str(), checks.as_str()), ("merged", "none"));
        assert_eq!(parse_approvals(br#"{"approved":true}"#), "approved");
        assert_eq!(
            parse_approvals(br#"{"approved":false,"approvals_left":2}"#),
            "review_required"
        );
        assert_eq!(parse_approvals(b"[]"), "");
        // Nuls tolérés (la MR reste dans le résumé) ; approbations illisibles : `None`, jamais « pas
        // approuvé ».
        for k in ["target_branch", "reviewers", "merge_when_pipeline_succeeds"] {
            let mut m = mr(5, "feat", 1);
            m[k] = json!(null);
            let body = serde_json::to_vec(&m).unwrap();
            assert!(parse_mr(&body, "gitlab.corp", "g/p").is_some(), "{k}");
            assert!(parse_detail(&body, "gitlab.corp", "g/p").is_some(), "{k}");
        }
        assert_eq!(parse_approved(b"[]"), None);
        assert_eq!(parse_mr(b"\"x\"", "gitlab.corp", "g/p"), None);
        let i = parse_issue(br#"{"iid":3,"title":"T","state":"opened","web_url":"https://gitlab.corp/g/p/-/issues/3"}"#, "gitlab.corp", 1).unwrap();
        assert_eq!((i.number, i.state.as_str()), (3, "open"));
    }
}
