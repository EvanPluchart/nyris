//! Lectures GitHub de la cadence (`gh api`) : PR ouvertes du dépôt, PR une à une, PR fermées d'une branche,
//! vérifications agrégées et décision de revue (une requête GraphQL par dépôt, un alias par PR), issue liée.
//!
//! La sortie de `gh` n'est pas fiable : JSON lu par types (`serde`), champ manquant ou en trop sans
//! panique, un élément mal formé ne retire que lui, listes et textes bornés (`cadence::pr`), URL en https
//! vers l'hôte du dépôt seulement. Chemins : dépôt validé (`repo_ok`), numéros entiers, nom de branche
//! encodé en pourcent.

use std::collections::HashMap;

use nyris_protocol::v1;
use serde::Deserialize;
use serde_json::Value;

use super::cadence::{ITEMS_MAX, Pr, encode, issue, pr};

/// PR ouvertes : 100 au plus (une page).
pub(crate) fn list_path(repo: &str) -> String {
    format!("repos/{repo}/pulls?state=open&per_page=100")
}

pub(crate) fn pull_path(repo: &str, number: u32) -> String {
    format!("repos/{repo}/pulls/{number}")
}

/// PR fermées ou fusionnées dont la tête est `<owner>:<branche>` (la plus récente d'abord).
pub(crate) fn closed_path(repo: &str, head_owner: &str, branch: &str) -> String {
    let head = encode(&format!("{head_owner}:{branch}"));
    format!("repos/{repo}/pulls?state=closed&head={head}&per_page=5")
}

pub(crate) fn issue_path(repo: &str, number: u32) -> String {
    format!("repos/{repo}/issues/{number}")
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Pull {
    number: u64,
    title: String,
    state: String,
    draft: bool,
    merged_at: Option<String>,
    html_url: String,
    head: Head,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Head {
    #[serde(rename = "ref")]
    branch: String,
    sha: String,
    repo: Option<HeadRepo>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct HeadRepo {
    full_name: String,
}

fn pull_of(v: Value, host: &str) -> Option<Pr> {
    let p: Pull = serde_json::from_value(v).ok()?;
    let state = match (p.state.as_str(), p.draft, p.merged_at.is_some()) {
        ("open", true, _) => "draft",
        ("open", false, _) => "open",
        ("closed", _, true) => "merged",
        ("closed", _, false) => "closed",
        _ => return None,
    };
    pr(
        p.number,
        &p.title,
        state,
        &p.head.branch,
        p.head.repo.map(|r| r.full_name),
        &p.head.sha,
        &p.html_url,
        host,
    )
}

/// Liste de PR (`pulls?…`) ; `None` : pas une liste JSON.
pub(crate) fn parse_list(body: &[u8], host: &str) -> Option<Vec<Pr>> {
    let items: Vec<Value> = serde_json::from_slice(body).ok()?;
    Some(
        items
            .into_iter()
            .take(ITEMS_MAX)
            .filter_map(|v| pull_of(v, host))
            .collect(),
    )
}

/// Une PR (`pulls/N`).
pub(crate) fn parse_pull(body: &[u8], host: &str) -> Option<Pr> {
    pull_of(serde_json::from_slice(body).ok()?, host)
}

/// Requête GraphQL d'un dépôt : un alias `p<N>` par PR (au plus `ALIASES_MAX`), vérifications agrégées du
/// dernier commit et décision de revue. Propriétaire et nom viennent d'un dépôt validé (`repo_ok`), les
/// numéros sont des entiers : rien d'autre n'entre dans le texte.
pub(crate) fn graphql_query(repo: &str, numbers: &[u32]) -> Option<String> {
    let (owner, name) = repo.split_once('/')?;
    if numbers.is_empty() || !super::exec::repo_ok(super::exec::Cli::Gh, repo) {
        return None;
    }
    let fields =
        "reviewDecision commits(last: 1) { nodes { commit { statusCheckRollup { state } } } }";
    let aliases: String = numbers
        .iter()
        .take(ALIASES_MAX)
        .map(|n| format!(" p{n}: pullRequest(number: {n}) {{ {fields} }}"))
        .collect();
    Some(format!(
        "query {{ repository(owner: \"{owner}\", name: \"{name}\") {{{aliases} }} }}"
    ))
}

/// PR par requête GraphQL au plus.
pub(crate) const ALIASES_MAX: usize = 50;

#[derive(Deserialize, Default)]
#[serde(default)]
struct Gql {
    data: Option<GqlData>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct GqlData {
    repository: Option<HashMap<String, Option<GqlPull>>>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct GqlPull {
    review_decision: Option<String>,
    commits: Option<GqlCommits>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct GqlCommits {
    nodes: Vec<Option<GqlNode>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct GqlNode {
    commit: Option<GqlCommit>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct GqlCommit {
    status_check_rollup: Option<GqlRollup>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct GqlRollup {
    state: String,
}

/// Réponse GraphQL : `numéro → (vérifications, décision)` des alias de `numbers` présents.
pub(crate) fn parse_graphql(body: &[u8], numbers: &[u32]) -> HashMap<u32, (String, String)> {
    let Ok(Gql {
        data: Some(GqlData {
            repository: Some(mut prs),
        }),
    }) = serde_json::from_slice::<Gql>(body)
    else {
        return HashMap::new();
    };
    numbers
        .iter()
        .filter_map(|n| {
            let p = prs.remove(&format!("p{n}"))??;
            let rollup = p
                .commits
                .and_then(|c| c.nodes.into_iter().flatten().next())
                .and_then(|n| n.commit?.status_check_rollup);
            let checks = match rollup.as_ref().map(|r| r.state.as_str()) {
                Some("SUCCESS") => "success",
                Some("FAILURE" | "ERROR") => "failure",
                Some("PENDING" | "EXPECTED") => "pending",
                _ => "none",
            };
            let decision = match p.review_decision.as_deref() {
                Some("APPROVED") => "approved",
                Some("CHANGES_REQUESTED") => "changes_requested",
                Some("REVIEW_REQUIRED") => "review_required",
                _ => "",
            };
            Some((*n, (checks.to_owned(), decision.to_owned())))
        })
        .collect()
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Issue {
    number: u64,
    title: String,
    state: String,
    html_url: String,
}

/// Une issue (`issues/N`).
pub(crate) fn parse_issue(body: &[u8], host: &str, fetched_at: i64) -> Option<v1::IssueSummary> {
    let i: Issue = serde_json::from_slice(body).ok()?;
    issue(
        "github",
        i.number,
        &i.title,
        &i.state,
        &i.html_url,
        host,
        fetched_at,
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::forge::cadence::{Upstream, link, needs_graphql};

    fn pull(n: u64, branch: &str, head_repo: &str) -> Value {
        json!({ "number": n, "title": format!("PR {n}"), "state": "open", "draft": false,
                "html_url": format!("https://github.com/o/r/pull/{n}"),
                "head": { "ref": branch, "sha": "a".repeat(40), "repo": { "full_name": head_repo } },
                "extra": { "ignored": true } })
    }

    fn list(items: &[Value]) -> Vec<Pr> {
        parse_list(&serde_json::to_vec(items).unwrap(), "github.com").unwrap()
    }

    fn up(repo: &str, branch: &str) -> Upstream {
        Upstream::Known(Some((repo.into(), branch.into())))
    }

    /// La PR d'une branche : même nom de tête **et** dépôt de tête = dépôt de l'amont de la branche.
    #[test]
    fn link_by_branch_and_head_repo() {
        let prs = list(&[
            pull(1, "main", "o/r"),
            pull(2, "feat", "o/r"),
            pull(3, "x", "O/R"),
        ]);
        assert_eq!(
            link(&prs, &up("o/r", "feat"), None).map(|p| p.number),
            Some(2)
        );
        assert_eq!(
            link(&prs, &up("o/r", "x"), None).map(|p| p.number),
            Some(3),
            "casse"
        );
        assert_eq!(link(&prs, &up("o/r", "absent"), None), None);
        assert_eq!(link(&prs, &Upstream::Known(None), None), None, "sans amont");
        let p = &prs[1];
        assert_eq!((p.state.as_str(), p.head_branch.as_str()), ("open", "feat"));
        assert_eq!(p.url, "https://github.com/o/r/pull/2");
        assert!(!p.fork("o/r"));
    }

    /// Une PR de fork au même nom de branche n'est jamais prise ; la sienne (depuis le fork) l'est.
    #[test]
    fn fork_same_branch_ignored() {
        let prs = list(&[pull(5, "feat", "pirate/r"), pull(6, "feat", "moi/r")]);
        assert_eq!(link(&prs, &up("o/r", "feat"), None), None);
        let mine = link(&prs, &up("moi/r", "feat"), None).unwrap();
        assert_eq!(mine.number, 6);
        assert!(mine.fork("o/r"));
        let no_repo =
            json!({ "number": 7, "state": "open", "head": { "ref": "feat", "repo": null } });
        assert_eq!(
            link(&list(&[no_repo]), &up("o/r", "feat"), None),
            None,
            "dépôt supprimé"
        );
    }

    /// Une PR liée (`linked_review`) a autorité sur la recherche par branche.
    #[test]
    fn linked_review_wins() {
        let prs = list(&[pull(1, "feat", "o/r"), pull(9, "autre", "o/r")]);
        assert_eq!(
            link(&prs, &up("o/r", "feat"), Some(9)).map(|p| p.number),
            Some(9)
        );
        assert_eq!(
            link(&prs, &up("o/r", "feat"), Some(4)),
            None,
            "hors liste : lue à part"
        );
    }

    /// GraphQL seulement si la liste a changé, si une PR liée a des vérifications en cours, ou s'il était dû.
    #[test]
    fn graphql_only_when_changed_or_pending() {
        let done = ["success".to_owned(), "failure".to_owned()];
        assert!(!needs_graphql(false, false, done.iter()));
        assert!(needs_graphql(true, false, done.iter()));
        assert!(needs_graphql(false, true, done.iter()), "dû");
        let pending = ["success".to_owned(), "pending".to_owned()];
        assert!(needs_graphql(false, false, pending.iter()));
        let q = graphql_query("o/r", &[412, 7]).unwrap();
        assert!(q.contains("p412: pullRequest(number: 412)") && q.contains("owner: \"o\""));
        assert_eq!(graphql_query("o/r", &[]), None);
        assert_eq!(graphql_query("o\"x/r", &[1]), None, "dépôt invalide");
        let body = json!({ "data": { "repository": {
            "p412": { "reviewDecision": "APPROVED",
                      "commits": { "nodes": [{ "commit": { "statusCheckRollup": { "state": "PENDING" } } }] } },
            "p7": { "reviewDecision": null, "commits": { "nodes": [] } },
            "p99": { "reviewDecision": "APPROVED" } } } });
        let got = parse_graphql(&serde_json::to_vec(&body).unwrap(), &[412, 7]);
        assert_eq!(got[&412], ("pending".to_owned(), "approved".to_owned()));
        assert_eq!(got[&7], ("none".to_owned(), String::new()));
        assert_eq!(got.len(), 2, "alias inconnu ignoré");
        assert!(parse_graphql(b"[1]", &[1]).is_empty());
    }

    /// Sortie hostile : élément mal formé retiré seul, textes bornés, URL hors https ou hors hôte vidée,
    /// 100 éléments au plus, numéro hors `u32` refusé.
    #[test]
    fn hostile_list_bounded() {
        let mut items = vec![
            json!({ "number": "1", "state": "open" }),
            json!({ "number": 4_294_967_296_u64, "state": "open" }),
            json!({ "number": 2, "state": "open", "title": "t".repeat(1000),
                    "html_url": "javascript:alert(1)", "head": { "ref": "b".repeat(300), "sha": "zz" } }),
            json!({ "number": 3, "state": "open", "html_url": "https://evil.example/o/r/pull/3" }),
            json!({ "number": 4, "state": "weird" }),
        ];
        for n in 10..200 {
            items.push(pull(n, "x", "o/r"));
        }
        let prs = list(&items);
        assert_eq!(prs.len(), ITEMS_MAX - 3);
        let two = &prs[0];
        assert_eq!((two.number, two.title.chars().count()), (2, 256));
        assert!(two.head_branch.len() <= 255 && two.url.is_empty() && two.head_sha.is_empty());
        assert_eq!(prs[1].url, "", "autre hôte");
        assert_eq!(parse_list(b"{}", "github.com"), None);
        let i = parse_issue(
            br#"{"number":5,"title":"Bug","state":"open","html_url":"https://github.com/o/r/issues/5"}"#,
            "github.com",
            9,
        )
        .unwrap();
        assert_eq!((i.number, i.state.as_str(), i.fetched_at), (5, "open", 9));
        assert_eq!(
            closed_path("o/r", "moi", "a&b#c"),
            "repos/o/r/pulls?state=closed&head=moi%3Aa%26b%23c&per_page=5"
        );
    }
}
