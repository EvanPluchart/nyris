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
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Pipeline {
    status: String,
}

fn mr_of(v: Value, host: &str, repo: &str) -> Option<(Pr, Option<String>)> {
    let m: Mr = serde_json::from_value(v).ok()?;
    let state = match m.state.as_str() {
        "opened" if m.draft || m.work_in_progress => "draft",
        "opened" => "open",
        "merged" => "merged",
        "closed" | "locked" => "closed",
        _ => return None,
    };
    let same = m.source_project_id.is_some() && m.source_project_id == m.target_project_id;
    let checks = m.head_pipeline.map(|p| checks_of(&p.status).to_owned());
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
}

/// Décision de revue d'après `approvals` : `approved`, `review_required` (il en manque) ou vide.
pub(crate) fn parse_approvals(body: &[u8]) -> String {
    match serde_json::from_slice::<Approvals>(body) {
        Ok(a) if a.approved => "approved",
        Ok(a) if a.approvals_left > 0 => "review_required",
        _ => "",
    }
    .to_owned()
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::forge::cadence::{Upstream, link};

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

    /// Pipeline de tête, approbations, états de MR ; JSON hostile sans panique.
    #[test]
    fn mr_detail_and_approvals() {
        let mut one = mr(5, "feat", 1);
        one["head_pipeline"] = json!({ "status": "running" });
        let (p, checks) =
            parse_mr(&serde_json::to_vec(&one).unwrap(), "gitlab.corp", "g/sub/p").unwrap();
        assert_eq!((p.number, checks.as_str()), (5, "pending"));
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
        assert_eq!(parse_mr(b"\"x\"", "gitlab.corp", "g/p"), None);
        let i = parse_issue(br#"{"iid":3,"title":"T","state":"opened","web_url":"https://gitlab.corp/g/p/-/issues/3"}"#, "gitlab.corp", 1).unwrap();
        assert_eq!((i.number, i.state.as_str()), (3, "open"));
    }
}
