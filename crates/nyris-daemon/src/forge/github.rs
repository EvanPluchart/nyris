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
use super::review::edited;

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

// --- Page de PR (tâche 5) ---

/// Plus long corps gardé (commentaire, description), coupé sur un caractère.
pub(crate) const BODY_MAX: usize = 64 * 1024;
/// Pages lues au plus par liste (fils, commentaires).
pub(crate) const PAGES_MAX: usize = 20;
/// Corps et métadonnées (identifiants, auteurs, liens, chemins) gardés au plus, toutes listes
/// confondues : au-delà, `truncated`.
const TOTAL_MAX: usize = 4 * 1024 * 1024;
/// Identifiant, login ou chemin venus de l'hébergeur : gardés s'ils tiennent.
const ID_MAX: usize = 256;
pub(crate) const PATH_MAX: usize = 4096;

/// Commentaires d'une PR, page `page` (1 d'abord).
pub(crate) fn comments_path(repo: &str, number: u32, page: usize) -> String {
    format!("repos/{repo}/issues/{number}/comments?per_page=100&page={page}")
}

/// Personnes assignables du dépôt, une page de 100.
pub(crate) fn assignees_path(repo: &str) -> String {
    format!("repos/{repo}/assignees?per_page=100")
}

/// Requête de la page : réglages de fusion du dépôt, droit du lecteur, vérifications et décision, revues,
/// participants, fils de revue (100 par page, `after` : curseur rendu par la page d'avant, vérifié).
pub(crate) fn review_query(repo: &str, number: u32, after: Option<&str>) -> Option<String> {
    let (owner, name) = repo.split_once('/')?;
    if !super::exec::repo_ok(super::exec::Cli::Gh, repo) || number == 0 {
        return None;
    }
    let after = match after {
        Some(c) if cursor_ok(c) => format!(", after: \"{c}\""),
        Some(_) => return None,
        None => String::new(),
    };
    Some(format!(
        "query {{ repository(owner: \"{owner}\", name: \"{name}\") {{ mergeCommitAllowed \
         squashMergeAllowed rebaseMergeAllowed viewerPermission pullRequest(number: {number}) {{ \
         reviewDecision commits(last: 1) {{ nodes {{ commit {{ statusCheckRollup {{ state }} }} }} }} \
         latestReviews(first: 100) {{ nodes {{ author {{ login }} state }} }} \
         participants(first: 100) {{ nodes {{ login }} }} \
         reviewThreads(first: 100{after}) {{ pageInfo {{ hasNextPage endCursor }} nodes {{ id path \
         line diffSide isOutdated isResolved comments(first: 100) {{ totalCount nodes {{ id author {{ login }} \
         body createdAt url }} }} }} }} }} }} }}"
    ))
}

/// Curseur GraphQL (base64) : seul texte rendu par l'hébergeur à entrer dans une requête.
fn cursor_ok(c: &str) -> bool {
    !c.is_empty()
        && c.len() <= ID_MAX
        && c.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b'_' | b'-'))
}

/// Une PR lue pour la page (`pulls/N`).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Full {
    pub pr: Pr,
    /// Identifiant GraphQL (`enablePullRequestAutoMerge`).
    pub node_id: String,
    pub body: String,
    pub base: String,
    pub base_sha: String,
    pub author: String,
    pub mergeable: bool,
    pub auto_merge: bool,
    pub requested: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PullPage {
    node_id: String,
    body: Option<String>,
    user: Option<Login>,
    base: Base,
    mergeable: Option<bool>,
    auto_merge: Option<Value>,
    requested_reviewers: Vec<Option<Login>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Base {
    #[serde(rename = "ref")]
    branch: String,
    sha: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Login {
    login: String,
}

/// `pulls/N` pour la page ; `None` : pas une PR lisible.
pub(crate) fn parse_full(body: &[u8], host: &str) -> Option<Full> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let page: PullPage = serde_json::from_value(v.clone()).ok()?;
    let pr = pull_of(v, host)?;
    let sha_ok = |s: &str| s.len() <= 64 && s.bytes().all(|b| b.is_ascii_hexdigit());
    Some(Full {
        pr,
        node_id: short(&page.node_id),
        // Borné par la sortie de l'appel ; coupé à `BODY_MAX` par la page (`take`).
        body: page.body.unwrap_or_default(),
        // Écartée, jamais coupée : un préfixe nommerait une autre branche.
        base: Some(page.base.branch)
            .filter(|b| b.len() <= 255)
            .unwrap_or_default(),
        base_sha: Some(page.base.sha)
            .filter(|s| sha_ok(s))
            .unwrap_or_default(),
        author: short(&page.user.map(|u| u.login).unwrap_or_default()),
        mergeable: page.mergeable.unwrap_or(false),
        auto_merge: page.auto_merge.is_some_and(|a| !a.is_null()),
        requested: page
            .requested_reviewers
            .into_iter()
            .flatten()
            .map(|l| short(&l.login))
            .filter(|l| !l.is_empty())
            .take(ITEMS_MAX)
            .collect(),
    })
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PageGql {
    data: Option<PageData>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PageData {
    repository: Option<PageRepo>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct PageRepo {
    merge_commit_allowed: bool,
    squash_merge_allowed: bool,
    rebase_merge_allowed: bool,
    viewer_permission: Option<String>,
    pull_request: Option<PagePull>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct PagePull {
    review_decision: Option<String>,
    commits: Option<GqlCommits>,
    latest_reviews: Nodes<GqlReview>,
    participants: Nodes<Login>,
    review_threads: Threads,
}

#[derive(Deserialize)]
#[serde(default)]
struct Nodes<T> {
    nodes: Vec<Option<T>>,
    /// Demandé pour les commentaires d'un fil seulement (`comments(first: 100)` ne dit pas la suite).
    #[serde(rename = "totalCount")]
    total_count: usize,
}

impl<T> Default for Nodes<T> {
    fn default() -> Self {
        Nodes {
            nodes: Vec::new(),
            total_count: 0,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct GqlReview {
    author: Option<Login>,
    state: String,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Threads {
    page_info: PageInfo,
    nodes: Vec<Option<GqlThread>>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct PageInfo {
    has_next_page: bool,
    end_cursor: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct GqlThread {
    id: String,
    path: String,
    line: Option<u64>,
    diff_side: String,
    is_outdated: bool,
    is_resolved: bool,
    comments: Nodes<GqlComment>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct GqlComment {
    id: String,
    author: Option<Login>,
    body: String,
    created_at: String,
    url: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RestComment {
    id: u64,
    user: Option<Login>,
    body: Option<String>,
    created_at: String,
    html_url: String,
}

/// La page en construction : corps comptés contre `TOTAL_MAX`.
pub(crate) struct Page {
    pub review: v1::Review,
    pub host: String,
    spent: usize,
}

impl Page {
    pub(crate) fn new(full: &Full, host: &str, summary: v1::ReviewSummary) -> Page {
        let mut page = Page {
            review: v1::Review {
                summary: Some(summary),
                base: full.base.clone(),
                head: full.pr.head_branch.clone(),
                base_sha: full.base_sha.clone(),
                head_sha: full.pr.head_sha.clone(),
                author: full.author.clone(),
                mergeable: full.mergeable,
                auto_merge: full.auto_merge,
                reviewers: full
                    .requested
                    .iter()
                    .map(|l| v1::Reviewer {
                        login: l.clone(),
                        state: "requested".into(),
                    })
                    .collect(),
                ..Default::default()
            },
            host: host.to_owned(),
            spent: 0,
        };
        page.review.body = page.take(&full.body);
        page
    }

    /// `text` coupé à `BODY_MAX` s'il reste de la place, sinon vide ; coupé ou vidé : `truncated`.
    fn take(&mut self, text: &str) -> String {
        self.review.truncated |= text.len() > BODY_MAX;
        let text = capped(text);
        if self.spent + text.len() > TOTAL_MAX {
            self.review.truncated = true;
            return String::new();
        }
        self.spent += text.len();
        text
    }

    /// Métadonnées de `n` octets comptées dans `TOTAL_MAX` ; faux (et `truncated`) si elles n'y tiennent
    /// plus : l'élément n'est pas gardé.
    fn room(&mut self, n: usize) -> bool {
        if self.spent + n > TOTAL_MAX {
            self.review.truncated = true;
            return false;
        }
        self.spent += n;
        true
    }

    /// Un commentaire, ou rien quand la page est pleine.
    pub(crate) fn comment(
        &mut self,
        id: String,
        author: &str,
        body: &str,
        at: &str,
        url: &str,
    ) -> Option<v1::ReviewComment> {
        let (id, author) = (short(&id), short(author));
        let url = super::cadence::https(url, &self.host);
        if !self.room(id.len() + author.len() + url.len()) {
            return None;
        }
        Some(v1::ReviewComment {
            id,
            author,
            body: self.take(body),
            created_at: rfc3339_ms(at),
            url,
        })
    }

    /// Une page GraphQL : réglages et revues (première page), fils. Rend le curseur de la suite.
    /// Une page illisible : `truncated`, rien de plus (la PR reste).
    pub(crate) fn graphql(&mut self, body: &[u8], first: bool) -> Option<String> {
        let mut repo = serde_json::from_slice::<PageGql>(body)
            .ok()
            .and_then(|p| p.data?.repository);
        let Some(pull) = repo.as_mut().and_then(|r| r.pull_request.take()) else {
            self.review.truncated = true;
            return None;
        };
        let repo = repo.unwrap_or_default();
        if first {
            let r = &mut self.review;
            for (on, m) in [
                (repo.merge_commit_allowed, "merge"),
                (repo.squash_merge_allowed, "squash"),
                (repo.rebase_merge_allowed, "rebase"),
            ] {
                if on {
                    r.merge_methods.push(m.into());
                }
            }
            r.can_merge = matches!(
                repo.viewer_permission.as_deref(),
                Some("ADMIN" | "MAINTAIN" | "WRITE")
            );
            if let Some(s) = r.summary.as_mut() {
                let (checks, decision) = rollup(pull.commits, pull.review_decision);
                s.checks = checks;
                s.decision = decision;
            }
            for rv in pull
                .latest_reviews
                .nodes
                .into_iter()
                .flatten()
                .take(ITEMS_MAX)
            {
                let login = short(&rv.author.map(|a| a.login).unwrap_or_default());
                if login.is_empty() {
                    continue;
                }
                let state = match rv.state.as_str() {
                    "APPROVED" | "CHANGES_REQUESTED" | "COMMENTED" | "DISMISSED" | "PENDING" => {
                        rv.state.to_ascii_lowercase()
                    }
                    _ => String::new(),
                };
                r.reviewers.retain(|x| x.login != login);
                r.reviewers.push(v1::Reviewer { login, state });
            }
            r.participants = pull
                .participants
                .nodes
                .into_iter()
                .flatten()
                .map(|l| short(&l.login))
                .filter(|l| !l.is_empty())
                .take(ITEMS_MAX)
                .collect();
        }
        for t in pull.review_threads.nodes.into_iter().flatten() {
            let side = match t.diff_side.as_str() {
                "LEFT" | "RIGHT" => t.diff_side.clone(),
                _ => String::new(),
            };
            self.review.truncated |= t.comments.total_count > ITEMS_MAX;
            let comments = t
                .comments
                .nodes
                .into_iter()
                .flatten()
                .take(ITEMS_MAX)
                .filter_map(|c| {
                    let author = c.author.map(|a| a.login).unwrap_or_default();
                    self.comment(c.id, &author, &c.body, &c.created_at, &c.url)
                })
                .collect();
            // Coupé, un préfixe nommerait un autre fichier : écarté.
            let path = Some(t.path)
                .filter(|p| p.len() <= PATH_MAX)
                .unwrap_or_default();
            if !self.room(t.id.len() + path.len()) {
                break;
            }
            // Fil périmé : gardé, sans ligne (`line` nul chez GitHub).
            let line = match t.is_outdated {
                true => 0,
                false => t.line.and_then(|l| u32::try_from(l).ok()).unwrap_or(0),
            };
            self.review.threads.push(v1::ReviewThread {
                id: short(&t.id),
                path,
                line,
                side,
                outdated: t.is_outdated,
                resolved: t.is_resolved,
                comments,
            });
        }
        let info = pull.review_threads.page_info;
        info.has_next_page.then_some(info.end_cursor).flatten()
    }

    /// Une page de commentaires ; vrai : page pleine (il peut y en avoir une suite).
    pub(crate) fn comments(&mut self, body: &[u8]) -> bool {
        let Ok(items) = serde_json::from_slice::<Vec<Value>>(body) else {
            return false;
        };
        let full = items.len() >= ITEMS_MAX;
        for v in items.into_iter().take(ITEMS_MAX) {
            let Ok(c) = serde_json::from_value::<RestComment>(v) else {
                continue;
            };
            let author = c.user.map(|u| u.login).unwrap_or_default();
            let body = c.body.unwrap_or_default();
            let comment =
                self.comment(c.id.to_string(), &author, &body, &c.created_at, &c.html_url);
            self.review.comments.extend(comment);
        }
        full
    }
}

/// Vérifications agrégées et décision, comme la cadence.
fn rollup(commits: Option<GqlCommits>, decision: Option<String>) -> (String, String) {
    let state = commits
        .and_then(|c| c.nodes.into_iter().flatten().next())
        .and_then(|n| n.commit?.status_check_rollup)
        .map(|r| r.state);
    let checks = match state.as_deref() {
        Some("SUCCESS") => "success",
        Some("FAILURE" | "ERROR") => "failure",
        Some("PENDING" | "EXPECTED") => "pending",
        _ => "none",
    };
    let decision = match decision.as_deref() {
        Some("APPROVED") => "approved",
        Some("CHANGES_REQUESTED") => "changes_requested",
        Some("REVIEW_REQUIRED") => "review_required",
        _ => "",
    };
    (checks.to_owned(), decision.to_owned())
}

/// `2026-01-02T03:04:05Z` en ms depuis l'époque ; illisible : 0.
pub(crate) fn rfc3339_ms(s: &str) -> i64 {
    s.parse::<jiff::Timestamp>()
        .map_or(0, |t| t.as_millisecond())
}

/// Corps coupé à `BODY_MAX` octets, sur un caractère.
pub(crate) fn capped(s: &str) -> String {
    bytes_max(s, BODY_MAX)
}

/// Identifiant ou login : gardé s'il tient dans `ID_MAX` octets, sinon vide.
pub(crate) fn short(s: &str) -> String {
    if s.len() <= ID_MAX {
        s.to_owned()
    } else {
        String::new()
    }
}

pub(crate) fn bytes_max(s: &str, max: usize) -> String {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_owned()
}

const REPLY: &str = "mutation($id: ID!, $body: String!) { addPullRequestReviewThreadReply(input: \
    { pullRequestReviewThreadId: $id, body: $body }) { comment { id } } }";
const RESOLVE: &str =
    "mutation($id: ID!) { resolveReviewThread(input: { threadId: $id }) { thread { id } } }";
const UNRESOLVE: &str =
    "mutation($id: ID!) { unresolveReviewThread(input: { threadId: $id }) { thread { id } } }";
const AUTO_MERGE: &str = "mutation($id: ID!, $method: PullRequestMergeMethod!, $oid: GitObjectID!) \
    { enablePullRequestAutoMerge(input: { pullRequestId: $id, mergeMethod: $method, \
    expectedHeadOid: $oid }) { clientMutationId } }";

/// Écriture d'une action : argv sans aucun texte du client hors identifiants vérifiés, corps sur stdin.
/// `api` : appel `gh api` (`--include` permis).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Write {
    pub args: Vec<String>,
    pub stdin: Option<Vec<u8>>,
    pub api: bool,
}

pub(crate) fn api(path: String, method: &str, body: &Value) -> Write {
    Write {
        args: vec![
            "api".into(),
            path,
            format!("--method={method}"),
            "--input".into(),
            "-".into(),
        ],
        stdin: Some(body.to_string().into_bytes()),
        api: true,
    }
}

fn graphql(query: &str, variables: Value) -> Write {
    let body = serde_json::json!({ "query": query, "variables": variables });
    Write {
        args: vec!["api".into(), "graphql".into(), "--input".into(), "-".into()],
        stdin: Some(body.to_string().into_bytes()),
        api: true,
    }
}

fn pr_cmd(args: &[&str]) -> Write {
    Write {
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        stdin: None,
        api: false,
    }
}

/// L'écriture de `a` (déjà vérifiée par `review::check`) sur la PR `full` du dépôt `repo`.
pub(crate) fn write_of(repo: &str, a: &v1::ReviewAction, full: &Full) -> Option<Write> {
    use serde_json::json;
    use v1::ReviewActionKind as K;
    let n = full.pr.number;
    let num = n.to_string();
    let pulls = format!("repos/{repo}/pulls/{n}");
    Some(match a.kind() {
        K::Comment => api(
            format!("repos/{repo}/issues/{n}/comments"),
            "POST",
            &json!({ "body": a.body }),
        ),
        K::Reply => graphql(REPLY, json!({ "id": a.thread_id, "body": a.body })),
        K::ResolveThread => graphql(RESOLVE, json!({ "id": a.thread_id })),
        K::UnresolveThread => graphql(UNRESOLVE, json!({ "id": a.thread_id })),
        // Seuls les champs changés par l'utilisateur (jamais une description coupée : `review::act` refuse
        // d'abord une description trop longue changée).
        K::Edit => {
            let mut patch = json!({});
            if edited(a, "title") {
                patch["title"] = json!(a.title);
            }
            if edited(a, "body") {
                patch["body"] = json!(a.body);
            }
            api(pulls, "PATCH", &patch)
        }
        K::Reviewers => {
            let mut args = vec!["pr".to_owned(), "edit".into(), num];
            if !a.add_reviewers.is_empty() {
                args.push(format!("--add-reviewer={}", a.add_reviewers.join(",")));
            }
            if !a.remove_reviewers.is_empty() {
                args.push(format!(
                    "--remove-reviewer={}",
                    a.remove_reviewers.join(",")
                ));
            }
            Write {
                args,
                stdin: None,
                api: false,
            }
        }
        K::Ready => pr_cmd(&["pr", "ready", &num]),
        // Lié au commit que l'utilisateur a vu : une poussée entre-temps ne reçoit jamais cet avis.
        K::Approve | K::RequestChanges => {
            let event = match a.kind() {
                K::Approve => "APPROVE",
                _ => "REQUEST_CHANGES",
            };
            let mut review = json!({ "commit_id": a.expected_head, "event": event });
            if !a.body.is_empty() {
                review["body"] = json!(a.body);
            }
            api(format!("{pulls}/reviews"), "POST", &review)
        }
        K::Merge => api(
            format!("{pulls}/merge"),
            "PUT",
            &json!({ "merge_method": a.merge_method, "sha": a.expected_head }),
        ),
        K::AutoMerge => graphql(
            AUTO_MERGE,
            json!({ "id": full.node_id, "method": a.merge_method.to_ascii_uppercase(),
                    "oid": a.expected_head }),
        ),
        K::Close => api(pulls, "PATCH", &json!({ "state": "closed" })),
        K::Reopen => api(pulls, "PATCH", &json!({ "state": "open" })),
        K::LineComment => api(
            format!("{pulls}/comments"),
            "POST",
            // La tête que l'utilisateur a vue (exigée), jamais celle relue juste avant.
            &json!({ "body": a.body, "commit_id": a.expected_head, "path": a.path,
                     "line": a.line, "side": a.side }),
        ),
        K::Unspecified | K::RerunFailed | K::Rebase => return None,
    })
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
        items[2]["head"]["ref"] = json!("b".repeat(255));
        let prs = list(&items);
        assert_eq!(prs.len(), ITEMS_MAX - 3);
        let two = &prs[0];
        assert_eq!((two.number, two.title.chars().count()), (2, 256));
        assert!(two.head_branch.len() == 255 && two.url.is_empty() && two.head_sha.is_empty());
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

    fn full_json(body: &str) -> Value {
        json!({ "number": 7, "title": "Ajoute X", "state": "open", "draft": false, "node_id": "PR_kwDO7",
                "html_url": "https://github.com/o/r/pull/7", "body": body,
                "user": { "login": "octo" }, "mergeable": true, "auto_merge": null,
                "requested_reviewers": [{ "login": "rev" }],
                "base": { "ref": "main", "sha": "c".repeat(40) },
                "head": { "ref": "feat", "sha": "a".repeat(40), "repo": { "full_name": "o/r" } } })
    }

    fn page_of(full: &Full) -> Page {
        let summary = v1::ReviewSummary {
            number: full.pr.number,
            ..Default::default()
        };
        Page::new(full, "github.com", summary)
    }

    /// Réponses enregistrées → `Review` : réglages de fusion, revues, participants, fils (un périmé gardé,
    /// `outdated`, ligne 0), commentaires, deux pages de fils.
    #[test]
    fn review_from_recorded() {
        let full = parse_full(full_json("Corps").to_string().as_bytes(), "github.com").unwrap();
        assert_eq!(
            (full.node_id.as_str(), full.base.as_str()),
            ("PR_kwDO7", "main")
        );
        let mut page = page_of(&full);
        let thread = |id: &str, line: Value, outdated: bool| {
            json!({ "id": id, "path": "src/a.rs", "line": line, "diffSide": "RIGHT",
                    "isOutdated": outdated, "isResolved": false,
                    "comments": { "nodes": [{ "id": format!("c-{id}"), "author": { "login": "ana" },
                        "body": "Ici", "createdAt": "2026-01-02T03:04:05Z",
                        "url": "https://github.com/o/r/pull/7#discussion_r1" }] } })
        };
        let first = json!({ "data": { "repository": {
            "mergeCommitAllowed": true, "squashMergeAllowed": true, "rebaseMergeAllowed": false,
            "viewerPermission": "WRITE",
            "pullRequest": {
                "reviewDecision": "CHANGES_REQUESTED",
                "commits": { "nodes": [{ "commit": { "statusCheckRollup": { "state": "PENDING" } } }] },
                "latestReviews": { "nodes": [{ "author": { "login": "rev" }, "state": "CHANGES_REQUESTED" },
                                             { "author": { "login": "x" }, "state": "\u{202e}WEIRD" }] },
                "participants": { "nodes": [{ "login": "octo" }, { "login": "rev" }] },
                "reviewThreads": { "pageInfo": { "hasNextPage": true, "endCursor": "Y3Vyc29y" },
                    "nodes": [thread("T1", json!(12), false), thread("T2", json!(9), true)] } } } } });
        let next = page.graphql(first.to_string().as_bytes(), true);
        assert_eq!(next.as_deref(), Some("Y3Vyc29y"));
        let q = review_query("o/r", 7, next.as_deref()).unwrap();
        assert!(q.contains("after: \"Y3Vyc29y\""), "{q}");
        assert_eq!(
            review_query("o/r", 7, Some("a\" } evil")),
            None,
            "curseur refusé"
        );
        let second = json!({ "data": { "repository": { "pullRequest": {
            "reviewThreads": { "pageInfo": { "hasNextPage": false, "endCursor": null },
                "nodes": [thread("T3", json!(4), false)] } } } } });
        assert_eq!(page.graphql(second.to_string().as_bytes(), false), None);
        let comments = json!([{ "id": 99, "user": { "login": "ana" }, "body": "Merci",
            "created_at": "2026-01-02T03:04:05Z", "html_url": "https://evil.example/x" }]);
        assert!(
            !page.comments(comments.to_string().as_bytes()),
            "page incomplète : fin"
        );
        let r = page.review;
        assert_eq!(r.merge_methods, ["merge", "squash"]);
        assert!(r.can_merge && r.mergeable && !r.auto_merge && !r.truncated);
        assert_eq!((r.body.as_str(), r.author.as_str()), ("Corps", "octo"));
        let s = r.summary.unwrap();
        assert_eq!(
            (s.checks.as_str(), s.decision.as_str()),
            ("pending", "changes_requested")
        );
        let reviewers: Vec<_> = r
            .reviewers
            .iter()
            .map(|x| (x.login.as_str(), x.state.as_str()))
            .collect();
        assert_eq!(reviewers, [("rev", "changes_requested"), ("x", "")]);
        assert_eq!(r.participants, ["octo", "rev"]);
        assert_eq!(r.threads.len(), 3);
        let t2 = &r.threads[1];
        assert_eq!((t2.outdated, t2.line, t2.side.as_str()), (true, 0, "RIGHT"));
        assert_eq!((r.threads[0].line, r.threads[0].outdated), (12, false));
        let c = &r.threads[0].comments[0];
        assert_eq!(
            (c.author.as_str(), c.created_at),
            ("ana", 1_767_323_045_000)
        );
        assert_eq!(r.comments[0].id, "99");
        assert_eq!(r.comments[0].url, "", "lien vers un autre hôte");
        // Base trop longue : écartée, jamais coupée (un préfixe nommerait une autre branche).
        let mut long = full_json("");
        long["base"]["ref"] = json!("b".repeat(256));
        let long = parse_full(long.to_string().as_bytes(), "github.com").unwrap();
        assert_eq!(long.base, "");
    }

    /// Fils bornés : chemin trop long écarté (jamais coupé), plus de 100 commentaires dans un fil ou une
    /// page illisible → `truncated` ; métadonnées comptées dans les 4 Mio (au-delà, plus de commentaires).
    #[test]
    fn threads_bounded() {
        let full = parse_full(full_json("").to_string().as_bytes(), "github.com").unwrap();
        let comment = |i: usize| {
            json!({ "id": format!("c{i}"), "author": { "login": "ana" }, "body": "", "createdAt": "",
                    "url": format!("https://github.com/o/r/pull/7#discussion_r{i}") })
        };
        let page_with = |path: String, total: usize, n: usize| {
            json!({ "data": { "repository": { "pullRequest": { "reviewThreads": {
                "pageInfo": { "hasNextPage": false },
                "nodes": [{ "id": "T1", "path": path, "line": 1, "diffSide": "RIGHT",
                    "comments": { "totalCount": total, "nodes": (0..n).map(comment).collect::<Vec<_>>() } }] } } } } })
            .to_string()
        };
        let mut page = page_of(&full);
        page.graphql(page_with("a".repeat(PATH_MAX + 1), 1, 1).as_bytes(), false);
        assert_eq!(page.review.threads[0].path, "", "chemin écarté");
        assert!(!page.review.truncated);
        page.graphql(page_with("a.rs".into(), 101, 100).as_bytes(), false);
        assert!(page.review.truncated, "101 commentaires dans un fil");
        let mut page = page_of(&full);
        assert_eq!(page.graphql(b"{ \"data\": 3 }", true), None);
        assert!(page.review.truncated, "page illisible");
        let mut page = page_of(&full);
        let long = "a".repeat(PATH_MAX);
        for _ in 0..2_000 {
            page.graphql(page_with(long.clone(), 100, 100).as_bytes(), false);
        }
        let kept: usize = page.review.threads.iter().map(|t| t.comments.len()).sum();
        assert!(page.review.truncated && kept < 200_000, "{kept}");
    }

    /// Corps coupés à 64 Kio (sur un caractère), 4 Mio au plus en tout : au-delà, `truncated`.
    #[test]
    fn review_bounded() {
        let big = "é".repeat(BODY_MAX);
        let full = parse_full(full_json(&big).to_string().as_bytes(), "github.com").unwrap();
        let page = page_of(&full);
        let body = &page.review.body;
        assert!(
            body.len() <= BODY_MAX && body.len() > BODY_MAX - 4 && body.chars().all(|c| c == 'é')
        );
        assert!(page.review.truncated, "corps coupé");
        let three = parse_full(
            full_json(&"€".repeat(BODY_MAX / 3 + 1))
                .to_string()
                .as_bytes(),
            "github.com",
        );
        assert!(
            page_of(&three.unwrap()).review.truncated,
            "coupé sur un caractère de 3 octets"
        );
        let mut page2 =
            page_of(&parse_full(full_json("x").to_string().as_bytes(), "github.com").unwrap());
        assert!(!page2.review.truncated);
        let item =
            |i: u64| json!({ "id": i, "user": { "login": "a" }, "body": "x".repeat(BODY_MAX - 1) });
        let items: Vec<Value> = (0..100).map(item).collect();
        assert!(
            page2.comments(serde_json::to_vec(&items).unwrap().as_slice()),
            "page pleine"
        );
        let kept = page2
            .review
            .comments
            .iter()
            .filter(|c| !c.body.is_empty())
            .count();
        assert!((60..100).contains(&kept), "{kept}");
        assert!(page2.review.truncated, "plafond total");
        let total: usize = page2.review.comments.iter().map(|c| c.body.len()).sum();
        assert!(total <= 4 * 1024 * 1024);
    }
}
