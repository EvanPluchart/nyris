//! `WorkItemSearch` (bras 76, J5d T11) : PR, MR et issues du dépôt de l'hébergeur du projet, pour le
//! dialogue « Nouvel espace » (modes Smart, GitHub, GitLab).
//!
//! Le texte tapé n'entre jamais tel quel dans un chemin : encodé en pourcent (`cadence::encode`). `#123`,
//! `!45` ou l'URL d'une PR, d'une MR ou d'une issue **du dépôt du projet** (jamais d'un autre) lisent
//! l'objet directement. Titres, branches et logins bornés ici (`cadence::pr`, `issue`), gardés bruts :
//! l'app les échappe.
//!
//! Nommage « Smart » d'après Orca (MIT), `smart-workspace-name-field-model.ts`. Code écrit pour Nyris.

use nyris_protocol::v1;
use serde::Deserialize;
use serde_json::Value;

use super::budget::Bucket;
use super::cadence::{Pr, encode, https, issue};
use super::exec::Cli;
use super::poll::RepoKey;
use super::review::{Ctx, admitted, cli_of, read, ref_ok};
use super::{github, gitlab};
use crate::projects::err;

/// Résultats rendus au plus.
pub(crate) const RESULTS: usize = 12;
/// Texte de recherche gardé au plus, en caractères.
const QUERY_MAX: usize = 256;

/// Ce que vise un numéro direct.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// `!45`, URL de PR ou de MR.
    Review,
    /// URL d'issue.
    Issue,
    /// `#123` : sur GitHub, PR ou issue (même suite de numéros) ; sur GitLab, une issue.
    Hash,
}

/// Saisie du dialogue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Query {
    /// `at` : (hôte, dépôt) d'une URL collée, à comparer à ceux du projet.
    Direct {
        target: Target,
        number: u32,
        at: Option<(String, String)>,
    },
    Text(String),
}

/// `#123`, `!45`, URL de PR / MR / issue → `Direct` ; sinon `Text` (rogné). Pur.
pub(crate) fn parse_query(q: &str) -> Query {
    let q = q.trim();
    let number = |s: &str| {
        (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u32>().ok().filter(|n| *n > 0))
            .flatten()
    };
    let direct = |target, n: Option<u32>, at| n.map(|number| Query::Direct { target, number, at });
    let found = if let Some(n) = q.strip_prefix('#') {
        direct(Target::Hash, number(n), None)
    } else if let Some(n) = q.strip_prefix('!') {
        direct(Target::Review, number(n), None)
    } else {
        url(q).and_then(|(host, repo, target, n)| direct(target, number(n), Some((host, repo))))
    };
    found.unwrap_or_else(|| Query::Text(q.chars().take(QUERY_MAX).collect()))
}

/// (hôte, dépôt, cible, numéro) d'une URL https de PR / MR / issue : GitHub `/<o>/<r>/pull/<n>`,
/// `/<o>/<r>/issues/<n>` ; GitLab `/<chemin>/-/merge_requests/<n>`, `/<chemin>/-/issues/<n>`. Suite
/// (`/files`, `?…`, `#…`) ignorée.
fn url(q: &str) -> Option<(String, String, Target, &str)> {
    let rest = q.strip_prefix("https://")?;
    if q.chars().any(char::is_whitespace) {
        return None;
    }
    let rest = rest.split(['?', '#']).next()?;
    let (host, path) = rest.split_once('/')?;
    let parts: Vec<&str> = path.split('/').collect();
    if let Some(dash) = parts.iter().position(|p| *p == "-") {
        let target = match *parts.get(dash + 1)? {
            "merge_requests" => Target::Review,
            "issues" => Target::Issue,
            _ => return None,
        };
        let repo = parts[..dash].join("/");
        return (!repo.is_empty())
            .then(|| (host.to_ascii_lowercase(), repo, target, parts[dash + 2]))
            .filter(|_| parts.len() > dash + 2);
    }
    match parts.as_slice() {
        [o, r, kind, n, ..] if !o.is_empty() && !r.is_empty() => {
            let target = match *kind {
                "pull" => Target::Review,
                "issues" => Target::Issue,
                _ => return None,
            };
            Some((host.to_ascii_lowercase(), format!("{o}/{r}"), target, n))
        }
        _ => None,
    }
}

/// `WorkItemSearch` : lecture de geste (emplacement approuvé, CLI présent). URL d'un autre dépôt : aucun
/// résultat.
pub(crate) async fn search(ctx: &Ctx, req: v1::WorkItemSearch) -> Result<v1::WorkItems, v1::Error> {
    if req.kinds.iter().any(|k| k != "pr" && k != "issue") {
        return Err(err("invalid_argument", "unknown work item kind"));
    }
    let (key, bin) = admitted(ctx, &req.project_id).await?;
    let want = |k: &str| req.kinds.is_empty() || req.kinds.iter().any(|x| x == k);
    let mut items = match parse_query(&req.query) {
        Query::Text(t) if t.is_empty() => Vec::new(),
        Query::Text(t) => {
            let mut found = Vec::new();
            for path in text_paths(&key, &t, want("pr"), want("issue")) {
                let bucket = match cli_of(&key) {
                    Cli::Gh => Bucket::Search,
                    Cli::Glab => Bucket::Core,
                };
                let out = read(ctx, &bin, &key, vec!["api".into(), path], bucket).await?;
                found.extend(parse_results(&key, &out.body));
            }
            found
        }
        Query::Direct {
            at: Some((host, repo)),
            ..
        } if !host.eq_ignore_ascii_case(&key.host) || !repo.eq_ignore_ascii_case(&key.repo) => {
            Vec::new()
        }
        Query::Direct { target, number, .. } => direct(ctx, &bin, &key, target, number)
            .await?
            .into_iter()
            .collect(),
    };
    items.retain(|i| want(&i.kind));
    items.truncate(RESULTS);
    Ok(v1::WorkItems { items })
}

/// Chemins d'une recherche de texte : GitHub `search/issues` (dépôt du projet, `is:pr` / `is:issue` si une
/// seule sorte) ; GitLab MR et issues ouvertes d'abord.
fn text_paths(key: &RepoKey, text: &str, prs: bool, issues: bool) -> Vec<String> {
    let n = RESULTS;
    match cli_of(key) {
        Cli::Gh => {
            let kind = match (prs, issues) {
                (true, false) => " is:pr",
                (false, true) => " is:issue",
                _ => "",
            };
            let q = encode(&format!("repo:{}{kind} {text}", key.repo));
            vec![format!("search/issues?q={q}&per_page={n}")]
        }
        Cli::Glab => {
            let project = format!("projects/{}", encode(&key.repo));
            let s = encode(text);
            let mut paths = Vec::new();
            if prs {
                paths.push(format!(
                    "{project}/merge_requests?search={s}&state=opened&per_page={n}"
                ));
            }
            if issues {
                paths.push(format!(
                    "{project}/issues?search={s}&state=opened&per_page={n}"
                ));
            }
            paths
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct User {
    login: String,
    username: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Hit {
    number: u64,
    iid: u64,
    title: String,
    state: String,
    draft: bool,
    html_url: String,
    web_url: String,
    pull_request: Option<Value>,
    user: Option<User>,
    author: Option<User>,
    source_branch: String,
    source_project_id: Option<u64>,
    target_project_id: Option<u64>,
    merged_at: Option<String>,
}

/// Résultats d'une page de recherche (GitHub `{items: […]}`, GitLab `[…]`), bornés.
fn parse_results(key: &RepoKey, body: &[u8]) -> Vec<v1::WorkItem> {
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    let list = match v {
        Value::Array(list) => list,
        Value::Object(mut o) => match o.remove("items") {
            Some(Value::Array(list)) => list,
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    list.into_iter()
        .take(RESULTS)
        .filter_map(|v| hit(key, serde_json::from_value(v).ok()?))
        .collect()
}

fn hit(key: &RepoKey, h: Hit) -> Option<v1::WorkItem> {
    let gitlab = cli_of(key) == Cli::Glab;
    let review = h.pull_request.is_some() || (gitlab && !h.source_branch.is_empty());
    let state = match (h.state.as_str(), h.draft, h.merged_at.is_some()) {
        ("open" | "opened", true, _) if review => "draft",
        ("open" | "opened", _, _) => "open",
        ("closed", _, true) | ("merged", _, _) => "merged",
        ("closed" | "locked", _, _) => "closed",
        _ => "",
    };
    let author = h.user.or(h.author).unwrap_or_default();
    let login = if author.login.is_empty() {
        author.username
    } else {
        author.login
    };
    let url = if gitlab { &h.web_url } else { &h.html_url };
    let base = issue(
        &key.provider,
        if gitlab { h.iid } else { h.number },
        &h.title,
        "open",
        url,
        &key.host,
        0,
    )?;
    let fork = gitlab && review && h.source_project_id != h.target_project_id;
    Some(v1::WorkItem {
        provider: key.provider.clone(),
        kind: if review { "pr" } else { "issue" }.into(),
        number: base.number,
        title: base.title,
        state: state.into(),
        url: base.url,
        head_branch: if h.source_branch.len() <= 255 {
            h.source_branch
        } else {
            String::new()
        },
        fork,
        author: github::short(&login),
    })
}

/// L'objet `number` lu directement : PR (`pulls/N`), MR (`merge_requests/N`) ou issue. `#N` sur GitHub :
/// `issues/N`, puis `pulls/N` si c'est une PR. Introuvable : l'erreur de l'hébergeur (`forge_failed`).
async fn direct(
    ctx: &Ctx,
    bin: &std::path::Path,
    key: &RepoKey,
    target: Target,
    number: u32,
) -> Result<Option<v1::WorkItem>, v1::Error> {
    let gitlab = cli_of(key) == Cli::Glab;
    let review = match (target, gitlab) {
        (Target::Review, _) => true,
        (Target::Issue, _) | (Target::Hash, true) => false,
        (Target::Hash, false) => {
            let path = github::issue_path(&key.repo, number);
            let out = read(ctx, bin, key, vec!["api".into(), path], Bucket::Core).await?;
            let v: Value = serde_json::from_slice(&out.body).unwrap_or_default();
            if v.get("pull_request").is_none() {
                return Ok(parse_results(key, &[b"[", &out.body[..], b"]"].concat()).pop());
            }
            true
        }
    };
    let path = match (review, gitlab) {
        (true, false) => github::pull_path(&key.repo, number),
        (true, true) => gitlab::mr_path(&key.repo, number),
        (false, false) => github::issue_path(&key.repo, number),
        (false, true) => gitlab::issue_path(&key.repo, number),
    };
    let out = read(ctx, bin, key, vec!["api".into(), path], Bucket::Core).await?;
    if !review {
        return Ok(parse_results(key, &[b"[", &out.body[..], b"]"].concat()).pop());
    }
    let pr = match gitlab {
        false => github::parse_pull(&out.body, &key.host),
        true => gitlab::parse_mr(&out.body, &key.host, &key.repo).map(|(p, _)| p),
    };
    Ok(pr.filter(|p| p.number == number).map(|p| of_pr(key, p)))
}

fn of_pr(key: &RepoKey, p: Pr) -> v1::WorkItem {
    v1::WorkItem {
        provider: key.provider.clone(),
        kind: "pr".into(),
        number: p.number,
        fork: p.fork(&key.repo),
        title: p.title,
        state: p.state,
        url: https(&p.url, &key.host),
        head_branch: p.head_branch,
        author: String::new(),
    }
}

/// D'où part un espace créé depuis une PR ou une MR (`WorkspaceCreate.from_review`), tête vérifiée.
#[derive(Debug, Clone)]
pub(crate) struct ReviewStart {
    /// `github:412`, posé dans les liens de l'espace.
    pub link: String,
    pub number: u32,
    /// Titre borné, brut (l'app l'échappe) : nom de l'espace.
    pub title: String,
    /// Branche de tête chez l'hébergeur (`ref_ok`).
    pub head: String,
    /// Commit de tête, récupéré dans `fetched`.
    pub sha: String,
    /// Branche de base de la PR (`ref_ok`), sinon vide.
    pub base: String,
    /// Distant de l'hébergeur du projet.
    pub remote: String,
    /// La tête vit dans un autre dépôt.
    pub fork: bool,
    /// https de la PR chez l'hôte du projet (`{{artifact_url}}`), sinon vide.
    pub url: String,
    pub host: String,
}

/// Issue d'où part un espace (`WorkspaceCreate.from_issue`).
#[derive(Debug, Clone)]
pub(crate) struct IssueStart {
    pub link: String,
    pub number: u32,
    pub title: String,
    /// `https` de l'hôte du projet, sinon vide.
    pub url: String,
    pub host: String,
}

/// `github:412` → 412, si le fournisseur est celui du projet.
pub(crate) fn item_number(value: &str, provider: &str) -> Result<u32, v1::Error> {
    value
        .split_once(':')
        .filter(|(p, _)| *p == provider)
        .and_then(|(_, n)| n.parse::<u32>().ok())
        .filter(|n| *n > 0 && value.len() <= 64)
        .ok_or_else(|| err("invalid_argument", "work item refused"))
}

/// PR ou MR `from` du dépôt du projet, lue (geste) puis sa tête récupérée dans `root` : même dépôt,
/// `+refs/heads/<tête>:refs/remotes/<distant>/<tête>` ; fork, `+refs/<pull|merge-requests>/<n>/head` vers
/// `refs/nyris/…` (jamais l'URL du fork en distant). La tête récupérée doit être le commit lu
/// (`forge_moved`). Lecture et `fetch` menés à leur fin même annulés (`guarded`) ; aucun réseau permis :
/// `git_trust_required`.
pub(crate) async fn review_start(
    ctx: &Ctx,
    op: &crate::projects::operations::OpHandle,
    project_id: &str,
    place: (&std::path::Path, &str),
    from: &str,
) -> Result<(ReviewStart, String), v1::Error> {
    use super::create::guarded;
    use super::review::{fetch, ref_names, ref_ns, reread, sha_ok};
    let (key, bin) = admitted(ctx, project_id).await?;
    let (_, remote) = super::review::repo_of(&ctx.projects, project_id)?;
    let number = item_number(from, &key.provider)?;
    let full = guarded(op, reread(ctx, &bin, &key, number)).await?;
    op.check()?;
    let pr = &full.pr;
    if !ref_ok(&pr.head_branch) || !sha_ok(&pr.head_sha) || remote.contains('/') || !ref_ok(&remote)
    {
        return Err(err("forge_failed", "review head refused"));
    }
    let fork = pr.fork(&key.repo);
    let (fetched, spec) = if fork {
        let (head, _, specs) = ref_names(ref_ns(&key), &remote, number, "")
            .ok_or_else(|| err("forge_failed", "review head refused"))?;
        (head, specs[0].clone())
    } else {
        let tracking = format!("refs/remotes/{remote}/{}", pr.head_branch);
        let spec = format!("+refs/heads/{}:{tracking}", pr.head_branch);
        (tracking, spec)
    };
    let (root, checkout) = place;
    let fetching = fetch(
        &ctx.projects,
        root.to_path_buf(),
        checkout.to_owned(),
        vec![remote.clone(), spec],
    );
    if !guarded(op, fetching).await? {
        return Err(super::review::trust_required());
    }
    op.check()?;
    let args = ["rev-parse", "--verify", "-q", &fetched];
    let got = crate::projects::git::git(root, &args, &[], crate::projects::git::Mode::Read)
        .await
        .unwrap_or_default();
    if !got.trim().eq_ignore_ascii_case(&pr.head_sha) {
        return Err(err("forge_moved", "fetched head is not the review head"));
    }
    let start = ReviewStart {
        link: format!("{}:{number}", key.provider),
        number,
        title: pr.title.clone(),
        head: pr.head_branch.clone(),
        sha: pr.head_sha.to_ascii_lowercase(),
        base: if ref_ok(&full.base) {
            full.base.clone()
        } else {
            String::new()
        },
        remote,
        fork,
        url: pr.url.clone(),
        host: key.host.clone(),
    };
    Ok((start, fetched))
}

/// Issue `from` du dépôt du projet, lue (geste).
pub(crate) async fn issue_start(
    ctx: &Ctx,
    op: &crate::projects::operations::OpHandle,
    project_id: &str,
    from: &str,
) -> Result<IssueStart, v1::Error> {
    let (key, bin) = admitted(ctx, project_id).await?;
    let number = item_number(from, &key.provider)?;
    let item = super::create::guarded(op, direct(ctx, &bin, &key, Target::Issue, number)).await?;
    let item = item
        .filter(|i| i.kind == "issue" && i.number == number)
        .ok_or_else(|| err("forge_failed", "unreadable issue"))?;
    Ok(IssueStart {
        link: format!("{}:{number}", key.provider),
        number,
        title: item.title,
        url: item.url,
        host: key.host,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn direct(target: Target, number: u32, at: Option<(&str, &str)>) -> Query {
        Query::Direct {
            target,
            number,
            at: at.map(|(h, r)| (h.into(), r.into())),
        }
    }

    #[test]
    fn parse_query_cases() {
        assert_eq!(parse_query("#123"), direct(Target::Hash, 123, None));
        assert_eq!(parse_query("  !45 "), direct(Target::Review, 45, None));
        assert_eq!(
            parse_query("https://github.com/o/r/pull/412/files?x=1#y"),
            direct(Target::Review, 412, Some(("github.com", "o/r")))
        );
        assert_eq!(
            parse_query("https://GitHub.com/o/r/issues/7"),
            direct(Target::Issue, 7, Some(("github.com", "o/r")))
        );
        assert_eq!(
            parse_query("https://gitlab.example.com/g/sub/p/-/merge_requests/9"),
            direct(Target::Review, 9, Some(("gitlab.example.com", "g/sub/p")))
        );
        assert_eq!(
            parse_query("https://gitlab.com/g/p/-/issues/3#note_1"),
            direct(Target::Issue, 3, Some(("gitlab.com", "g/p")))
        );
        // Texte : rien d'un numéro direct.
        for text in [
            "#",
            "#12a",
            "#0",
            "!4294967296",
            "fix login",
            "123",
            "http://github.com/o/r/pull/1",
            "https://github.com/o/r/tree/main",
            "https://github.com/o/r/pull/x",
            "https://gitlab.com/-/issues/3",
        ] {
            assert_eq!(parse_query(text), Query::Text(text.into()), "{text}");
        }
        let long = "é".repeat(QUERY_MAX + 10);
        assert_eq!(
            parse_query(&long),
            Query::Text("é".repeat(QUERY_MAX)),
            "texte borné"
        );
    }

    fn key(provider: &str) -> RepoKey {
        RepoKey {
            provider: provider.into(),
            host: format!("{provider}.com"),
            repo: "o/r".into(),
        }
    }

    /// Le texte tapé ne sort jamais du paramètre : encodé en pourcent.
    #[test]
    fn typed_text_is_encoded() {
        let gh = text_paths(&key("github"), "a&b #c", true, false);
        assert_eq!(
            gh,
            ["search/issues?q=repo%3Ao%2Fr%20is%3Apr%20a%26b%20%23c&per_page=12"]
        );
        let gl = text_paths(&key("gitlab"), "x/../y", true, true);
        assert_eq!(gl.len(), 2);
        assert!(gl[0].starts_with("projects/o%2Fr/merge_requests?search=x%2F..%2Fy&"));
        assert!(gl[1].starts_with("projects/o%2Fr/issues?search=x%2F..%2Fy&"));
    }

    #[test]
    fn results_bounded_and_sorted_by_kind() {
        let title = "t".repeat(400);
        let body = serde_json::json!({ "items": [
            { "number": 412, "title": title, "state": "open", "draft": true,
              "html_url": "https://github.com/o/r/pull/412", "pull_request": {},
              "user": { "login": "ana" } },
            { "number": 7, "title": "Bug", "state": "closed",
              "html_url": "https://evil.example/o/r/issues/7" },
            { "number": 0, "title": "zéro" },
        ]});
        let items = parse_results(&key("github"), body.to_string().as_bytes());
        assert_eq!(items.len(), 2);
        assert_eq!(
            (
                items[0].kind.as_str(),
                items[0].state.as_str(),
                items[0].author.as_str()
            ),
            ("pr", "draft", "ana")
        );
        assert_eq!(items[0].title.chars().count(), 256);
        assert_eq!(
            (items[1].kind.as_str(), items[1].url.as_str()),
            ("issue", "")
        );
        let gl = serde_json::json!([{ "iid": 9, "title": "MR", "state": "opened",
            "web_url": "https://gitlab.com/o/r/-/merge_requests/9", "source_branch": "feat",
            "source_project_id": 2, "target_project_id": 1, "author": { "username": "bob" } }]);
        let items = parse_results(&key("gitlab"), gl.to_string().as_bytes());
        assert_eq!(
            (
                items[0].kind.as_str(),
                items[0].fork,
                items[0].head_branch.as_str()
            ),
            ("pr", true, "feat")
        );
    }
}
