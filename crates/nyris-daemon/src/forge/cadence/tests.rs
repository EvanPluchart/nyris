//! Cadence sur l'horloge du test (`Forge::advance`) et le faux `gh` / `glab` : le démon des tests e2e
//! est un autre processus, sans horloge de test.

use std::sync::Mutex as StdMutex;

use serde_json::{Value, json};

use super::*;
use crate::db::{CheckoutRow, ProjectRow, WorkspaceRow};
use crate::forge::exec::tests::Fake;
use crate::projects::test_git;

/// Un faux hébergeur, des projets, la cadence.
pub(crate) struct Env {
    pub(crate) fake: &'static Fake,
    pub(crate) projects: Arc<Projects>,
    poller: Poller,
    pub(crate) dir: tempfile::TempDir,
}

/// Projet `p<i>` : dépôt `<provider>` `g/p<i>` (GitHub : `o/r` pour `p0`), espace `w<i>` sur la branche
/// `feat` suivie de `origin/feat`.
pub(crate) fn env(provider: &str, n: usize, rules: Value) -> Env {
    let dir = tempfile::tempdir().unwrap();
    // Relevés de configuration (`read_location`) sans la configuration du propriétaire.
    crate::projects::git::set_env(test_git::isolated_env(dir.path()));
    let fake: &'static Fake = Box::leak(Box::new(Fake::new(rules)));
    let db = crate::db::open(&dir.path().join("nyris.db")).unwrap();
    let projects = Projects::new(Arc::new(StdMutex::new(db)), broadcast::channel(256).0);
    for i in 0..n {
        let (host, repo) = match provider {
            "github" => (
                "github.com",
                if i == 0 {
                    "o/r".to_owned()
                } else {
                    format!("o/r{i}")
                },
            ),
            _ => ("gitlab.example.com", format!("g/p{i}")),
        };
        let home = dir.path().join(format!("p{i}"));
        std::fs::create_dir(&home).unwrap();
        let root = test_git::repo(&home);
        let url = format!("https://{host}/{repo}");
        test_git::sh_git(&root, &["config", "remote.origin.url", &url]);
        let (p, c, w) = (format!("p{i}"), format!("c{i}"), format!("w{i}"));
        {
            let db = projects.db();
            let project = ProjectRow {
                id: p.clone(),
                name: p.clone(),
                kind: "git".into(),
                ..Default::default()
            };
            db.project_upsert(&project).unwrap();
            db.checkout_upsert(&CheckoutRow {
                id: c.clone(),
                project_id: p.clone(),
                host_id: "local".into(),
                path: root.display().to_string(),
                ..Default::default()
            })
            .unwrap();
            db.workspace_upsert(&WorkspaceRow {
                id: w.clone(),
                checkout_id: Some(c.clone()),
                path: root.display().to_string(),
                kind: "worktree".into(),
                instance_id: w.clone(),
                origin: "nyris".into(),
                ..Default::default()
            })
            .unwrap();
        }
        projects.set_forge(
            &p,
            Some(v1::ForgeRef {
                provider: provider.into(),
                host: host.into(),
                repo,
                state: "ok".into(),
                ..Default::default()
            }),
        );
        let status = v1::GitStatus {
            upstream: "origin/feat".into(),
            ..Default::default()
        };
        projects.scm.record(&projects, &w, &c, status);
    }
    let mut poller = Poller::new(&fake.forge, projects.clone(), WriteGate::default());
    let bin = |cli: &str| {
        Some(
            fake.tmp
                .path()
                .join("bin")
                .join(format!("{cli}{}", std::env::consts::EXE_SUFFIX)),
        )
    };
    poller.ctx.bins = [bin("gh"), bin("glab")];
    Env {
        fake,
        projects,
        poller,
        dir,
    }
}

impl Env {
    pub(crate) async fn step(&mut self) {
        let now = self.fake.forge.now();
        self.poller.step(now, &HashMap::new()).await;
    }

    pub(crate) fn calls(&self) -> Vec<Value> {
        self.fake.calls()
    }

    /// Appels dont un argument contient `needle`.
    fn calls_with(&self, needle: &str) -> usize {
        let calls = self.calls();
        let hit = |c: &&Value| {
            let args = c["args"].as_array().cloned().unwrap_or_default();
            args.iter()
                .any(|a| a.as_str().is_some_and(|a| a.contains(needle)))
        };
        calls.iter().filter(hit).count()
    }

    pub(crate) fn rules(&self, rules: Value) {
        let path = self.fake.path("scenario.json");
        std::fs::write(path, json!({ "rules": rules }).to_string()).unwrap();
    }

    pub(crate) fn review(&self, w: &str) -> Option<v1::ReviewSummary> {
        self.projects.reviewed(w).review
    }

    /// `origin` du projet `p<i>` pointé sur `url`.
    pub(crate) fn origin(&self, i: usize, url: &str) {
        let root = self.dir.path().join(format!("p{i}")).join("repo");
        test_git::sh_git(&root, &["config", "remote.origin.url", url]);
    }

    /// Hébergeur du projet `p<i>` : dépôt GitHub `repo`.
    fn forge(&self, i: usize, repo: &str) {
        let f = v1::ForgeRef {
            provider: "github".into(),
            host: "github.com".into(),
            repo: repo.into(),
            state: "ok".into(),
            ..Default::default()
        };
        self.projects.set_forge(&format!("p{i}"), Some(f));
    }

    fn window(&self, host: &str) -> usize {
        let now = self.fake.forge.now();
        let host = self.poller.hosts[host].try_lock().unwrap();
        host.pacer.window(now)
    }
}

fn gh_pull(n: u64, branch: &str) -> Value {
    json!({ "number": n, "title": format!("PR {n}"), "state": "open", "draft": false,
            "html_url": format!("https://github.com/o/r/pull/{n}"),
            "head": { "ref": branch, "sha": "a".repeat(40), "repo": { "full_name": "o/r" } } })
}

fn gql(n: u64, state: &str) -> String {
    json!({ "data": { "repository": { format!("p{n}"): {
        "reviewDecision": "APPROVED",
        "commits": { "nodes": [{ "commit": { "statusCheckRollup": { "state": state } } }] } } } } })
    .to_string()
}

/// Liste de PR à ETag (304 s'il est renvoyé), vérifications `SUCCESS`.
pub(crate) fn github_rules() -> Value {
    json!([
        { "args": ["If-None-Match"], "exit": 1, "status": 304, "headers": [["Etag", "\"e1\""]] },
        { "args": ["graphql"], "status": 200, "stdout": gql(7, "SUCCESS") },
        { "args": ["pulls?state=open"], "status": 200, "headers": [["Etag", "\"e1\""]],
          "stdout": json!([gh_pull(7, "feat"), gh_pull(8, "main")]).to_string() },
    ])
}

pub(crate) fn select(e: &Env, w: &str) {
    e.projects.scm.watch(1, Vec::new(), w.into(), Vec::new());
}

/// Espace sélectionné : relu toutes les 60 s (pas avant), PR liée par sa branche, vérifications et
/// décision par GraphQL ; republié en événements séparés (`review`, `checks`).
#[tokio::test]
async fn selected_polled_every_60s() {
    let mut e = env("github", 1, github_rules());
    select(&e, "w0");
    let mut events = e.projects.events();
    e.step().await;
    let r = e.review("w0").expect("PR liée");
    assert_eq!((r.number, r.state.as_str()), (7, "open"));
    assert_eq!(
        (r.checks.as_str(), r.decision.as_str()),
        ("success", "approved")
    );
    assert_eq!(r.url, "https://github.com/o/r/pull/7");
    assert!(!r.stale && r.fetched_at > 0);
    assert_eq!(
        (e.calls_with("pulls?state=open"), e.calls_with("graphql")),
        (1, 1)
    );
    let mut kinds = Vec::new();
    while let Ok(ev) = events.try_recv() {
        // Ceux de l'espace ; celui du dépôt (liste des PR ouvertes) : `open_list_change_published`.
        if let Some(v1::event::Kind::GitChanged(g)) = ev.kind
            && g.workspace_id == "w0"
        {
            assert_eq!(g.kinds.len(), 1, "un genre par événement");
            kinds.extend(g.kinds);
        }
    }
    kinds.sort();
    assert_eq!(kinds, ["checks", "review"]);
    // En cache, avec `state` (lu par `cache_open`).
    let row = e
        .projects
        .db()
        .cache_get("github", "github.com", "o/r", 7)
        .unwrap()
        .unwrap();
    assert_eq!(summary_of(&row.summary_json).unwrap().state, "open");
    assert_eq!(
        e.projects
            .db()
            .cache_open("github", "github.com", "o/r")
            .unwrap()
            .len(),
        2
    );

    e.fake.forge.advance(30_000);
    e.step().await;
    assert_eq!(e.calls().len(), 2, "30 s : pas encore");
    e.fake.forge.advance(30_000);
    e.step().await;
    assert_eq!(e.calls().len(), 3, "60 s : relu");
    assert_eq!(e.calls_with("If-None-Match: \"e1\""), 1, "ETag renvoyé");
    assert_eq!(
        e.calls_with("graphql"),
        1,
        "liste inchangée, vérifications finies : pas de GraphQL"
    );
    assert_eq!(
        e.review("w0").unwrap().checks,
        "success",
        "304 : le cache sert"
    );

    // Plus montré ni sélectionné, sans terminal : plus jamais lu.
    e.projects
        .scm
        .watch(1, Vec::new(), String::new(), Vec::new());
    e.fake.forge.advance(3_600_000);
    e.step().await;
    assert_eq!(e.calls().len(), 3);
}

/// Un tour calme (304) ne coûte rien : ni lecture comptée par la cadence, ni reste du budget local.
#[tokio::test]
async fn quiet_round_costs_nothing() {
    let mut e = env("github", 1, github_rules());
    select(&e, "w0");
    e.step().await;
    let counted = e.window("github.com");
    assert_eq!(counted, 2, "liste et GraphQL");
    let now = e.fake.forge.now();
    let reset = (now / 1000 + 3600).to_string();
    let h = |k: &str, v: &str| (k.to_owned(), v.to_owned());
    let headers = [
        h("x-ratelimit-limit", "5000"),
        h("x-ratelimit-remaining", "4000"),
        h("x-ratelimit-reset", &reset),
        h("x-ratelimit-resource", "core"),
    ];
    e.fake
        .forge
        .budget("github.com", |b| b.update_github_headers(&headers, now));
    e.fake.forge.advance(60_000);
    e.step().await;
    assert_eq!(e.calls().len(), 3);
    assert_eq!(e.window("github.com"), counted, "304 non compté");
    let mut host = v1::ForgeHost::default();
    let now = e.fake.forge.now();
    e.fake
        .forge
        .budget("github.com", |b| b.fill(&mut host, now));
    assert_eq!(host.core_remaining, 4000, "budget local inchangé");
}

/// 403 « API rate limit exceeded » : disjoncteur, plus aucun lancement pendant 5 min (`ForgeRefresh`
/// compris), `Project.forge.state = rate_limited` ; puis une sonde.
#[tokio::test]
async fn breaker_stops_everything() {
    let mut e = env(
        "github",
        1,
        json!([{ "args": ["api"], "exit": 1,
        "stderr": "HTTP 403: API rate limit exceeded for user ID 1." }]),
    );
    select(&e, "w0");
    e.step().await;
    assert_eq!(e.calls().len(), 1, "quota : pas de réessai");
    assert_eq!(e.projects.forge_of("p0").unwrap().state, "rate_limited");
    e.fake.forge.refresh_project("p0");
    for _ in 0..29 {
        e.fake.forge.advance(10_000);
        e.step().await;
    }
    assert_eq!(e.calls().len(), 1, "5 min : rien lancé");
    e.rules(github_rules());
    e.fake.forge.advance(11_000);
    e.step().await;
    assert_eq!(e.calls_with("pulls?state=open"), 2, "fermé : une sonde");
    assert_eq!(e.projects.forge_of("p0").unwrap().state, "ok");
}

/// Hors ligne : résumés gardés, `stale`, `fetched_at` d'avant ; plus aucun appel de fond pendant le
/// recul (60 s), `Project.forge.state = offline` ; au premier succès, frais et `ok`.
#[tokio::test]
async fn offline_keeps_stale_dated() {
    let mut e = env("github", 1, github_rules());
    select(&e, "w0");
    e.step().await;
    let first = e.review("w0").unwrap();
    e.rules(json!([{ "args": ["api"], "exit": 1,
                     "stderr": "dial tcp: lookup api.github.com: no such host" }]));
    e.fake.forge.advance(60_000);
    e.step().await;
    let calls = e.calls().len();
    let stale = e.review("w0").unwrap();
    assert!(stale.stale);
    assert_eq!((stale.number, stale.fetched_at), (7, first.fetched_at));
    assert_eq!(e.projects.forge_of("p0").unwrap().state, "offline");
    e.fake.forge.advance(30_000);
    e.step().await;
    assert_eq!(e.calls().len(), calls, "recul : rien lancé");
    e.rules(github_rules());
    e.fake.forge.advance(31_000);
    e.step().await;
    assert_eq!(e.calls().len(), calls + 1, "recul fini : relu");
    let fresh = e.review("w0").unwrap();
    assert!(!fresh.stale && fresh.fetched_at > first.fetched_at);
    assert_eq!(e.projects.forge_of("p0").unwrap().state, "ok");
}

/// GitLab sans en-têtes de quota : le plafond local (20 lectures comptées par 5 min et par hôte) tient,
/// pipelines en cours (détail et approbations de chaque MR à chaque tour) compris.
#[tokio::test]
async fn gitlab_without_headers_uses_cap() {
    let mr = |i: u64| {
        json!({ "iid": 5, "title": format!("MR {i}"), "state": "opened", "source_branch": "feat",
                "source_project_id": i, "target_project_id": i, "sha": "b".repeat(40),
                "web_url": format!("https://gitlab.example.com/g/p{i}/-/merge_requests/5"),
                "head_pipeline": { "status": "running", "sha": "b".repeat(40) } })
    };
    let mut rules = vec![json!({ "args": ["approvals"], "status": 200,
                                 "stdout": r#"{"approved":false,"approvals_left":1}"# })];
    for i in 0..4 {
        let enc = format!("g%2Fp{i}");
        rules.push(
            json!({ "args": [format!("{enc}/merge_requests/5")], "status": 200,
                           "stdout": mr(i).to_string() }),
        );
        rules.push(
            json!({ "args": [format!("{enc}/merge_requests?state=opened")], "status": 200,
                           "stdout": json!([mr(i)]).to_string() }),
        );
    }
    let mut e = env("gitlab", 4, Value::Array(rules));
    let all: Vec<String> = (0..4).map(|i| format!("w{i}")).collect();
    e.projects.scm.watch(1, Vec::new(), String::new(), all);
    e.step().await;
    let r = e.review("w0").expect("MR liée");
    assert_eq!(
        (r.number, r.checks.as_str(), r.decision.as_str()),
        (5, "pending", "review_required")
    );
    let mut max = 0;
    for _ in 0..180 {
        e.fake.forge.advance(10_000);
        e.step().await;
        max = max.max(e.window("gitlab.example.com"));
    }
    assert!(
        max <= crate::forge::poll::CAP,
        "{max} lectures comptées en 5 min"
    );
    assert!(e.calls().len() > 60, "pas affamé : {}", e.calls().len());
}

/// `ForgeRefresh` passe intervalle et répit (relu aussitôt), jamais le disjoncteur.
#[tokio::test]
async fn refresh_bypasses_wait_not_breaker() {
    let mut e = env("github", 1, github_rules());
    select(&e, "w0");
    e.step().await;
    e.fake.forge.advance(2_000);
    e.fake.forge.refresh_project("p0");
    e.step().await;
    assert_eq!(e.calls_with("pulls?state=open"), 2, "aussitôt");
    let now = e.fake.forge.now();
    e.fake
        .forge
        .budget("github.com", |b| b.trip(Bucket::Core, now));
    e.fake.forge.refresh_project("p0");
    e.step().await;
    assert_eq!(e.calls_with("pulls?state=open"), 2, "disjoncteur");
}

/// Au démarrage, la PR de la branche de l'amont vient de `review_cache`, `stale` jusqu'à la relecture ;
/// une PR d'un fork au même nom n'est pas prise.
#[tokio::test]
async fn seeded_from_cache_stale() {
    let mut e = env("github", 1, json!([]));
    let put = |number: u32, fork: bool| {
        let s = v1::ReviewSummary {
            provider: "github".into(),
            number,
            state: "open".into(),
            head_branch: "feat".into(),
            fork,
            url: format!("https://github.com/o/r/pull/{number}"),
            fetched_at: 5,
            ..Default::default()
        };
        let key = RepoKey {
            provider: "github".into(),
            host: "github.com".into(),
            repo: "o/r".into(),
        };
        let p = Pr {
            number,
            head_branch: "feat".into(),
            ..Default::default()
        };
        e.projects.db().cache_put(&cache_row(&key, &p, &s)).unwrap();
    };
    put(3, false);
    put(9, true);
    e.step().await;
    let r = e.review("w0").expect("amorcé");
    assert_eq!((r.number, r.stale, r.fetched_at), (3, true, 5));
    assert!(e.calls().is_empty(), "jamais montré : rien lu");
}

/// Le dépôt de l'espace change (autre dépôt, même numéro de PR) : la PR d'avant n'est jamais relue par son
/// numéro dans le nouveau dépôt ; sans PR de la branche, l'espace n'en a pas.
#[tokio::test]
async fn upstream_switch_drops_previous_number() {
    let other = json!({ "number": 7, "title": "Autre", "state": "open",
        "html_url": "https://github.com/o/other/pull/7",
        "head": { "ref": "ailleurs", "sha": "c".repeat(40), "repo": { "full_name": "o/other" } } });
    let mut rules = github_rules().as_array().unwrap().clone();
    rules.splice(0..0, [
        json!({ "args": ["repos/o/other/pulls/7"], "status": 200, "stdout": other.to_string() }),
        json!({ "args": ["repos/o/other/pulls?state"], "status": 200, "stdout": "[]" }),
    ]);
    let mut e = env("github", 1, Value::Array(rules));
    select(&e, "w0");
    e.step().await;
    assert_eq!(e.review("w0").unwrap().number, 7);
    e.forge(0, "o/other");
    e.origin(0, "https://github.com/o/other");
    e.fake.forge.advance(60_000);
    e.step().await;
    assert_eq!(
        e.calls_with("repos/o/other/pulls/7"),
        0,
        "numéro d'un autre dépôt"
    );
    assert_eq!(e.review("w0"), None);
}

/// Deux espaces d'un même dépôt suivent la même branche `feat` de deux dépôts (l'original et un fork) :
/// la PR fermée de l'un n'est jamais donnée à l'autre.
#[tokio::test]
async fn closed_lookup_keyed_by_repo_and_branch() {
    let merged = json!({ "number": 3, "title": "PR 3", "state": "closed",
        "merged_at": "2026-01-01T00:00:00Z", "html_url": "https://github.com/o/r/pull/3",
        "head": { "ref": "feat", "sha": "a".repeat(40), "repo": { "full_name": "o/r" } } });
    let mut e = env(
        "github",
        2,
        json!([
            { "args": ["head=o%3Afeat"], "status": 200, "stdout": json!([merged]).to_string() },
            { "args": ["pulls?state=closed"], "status": 200, "stdout": "[]" },
            { "args": ["pulls?state=open"], "status": 200, "stdout": "[]" },
        ]),
    );
    e.forge(1, "o/r");
    e.origin(1, "https://github.com/moi/r");
    let watch = vec!["w0".to_owned(), "w1".to_owned()];
    e.projects.scm.watch(1, Vec::new(), "w0".into(), watch);
    e.step().await;
    let r = e.review("w0").expect("PR fusionnée de o:feat");
    assert_eq!((r.number, r.state.as_str()), (3, "merged"));
    assert_eq!(e.review("w1"), None, "moi:feat n'a pas de PR");
}

/// Un emplacement à clé de transport locale jamais relevé (aucun `trust_of`) : aucun appel réseau, pas
/// même au geste ; le relevé du tour le rend connu.
#[tokio::test]
async fn unread_trust_blocks_network() {
    let mut e = env("github", 1, github_rules());
    let root = e.dir.path().join("p0").join("repo");
    test_git::sh_git(&root, &["config", "http.proxy", "http://127.0.0.1:9"]);
    assert!(e.projects.scm.trust_of("c0").is_none(), "jamais relevé");
    select(&e, "w0");
    e.step().await;
    e.fake.forge.refresh_project("p0");
    e.step().await;
    assert!(
        e.calls().is_empty(),
        "clé de transport non approuvée : {:?}",
        e.calls()
            .iter()
            .map(|c| c["args"].clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(e.review("w0"), None);
}

/// Même `owner/repo` sur deux hôtes : l'amont sur un GHES n'est jamais lié à la PR de github.com ; un
/// alias SSH déjà résolu vers github.com l'est.
#[tokio::test]
async fn upstream_on_other_host_not_linked() {
    let mut e = env("github", 1, github_rules());
    select(&e, "w0");
    e.origin(0, "https://ghe.example.com/o/r");
    e.step().await;
    assert_eq!(e.review("w0"), None, "amont sur un autre hôte");
    e.fake
        .forge
        .hosts()
        .resolved("gh-perso", "github.com".into(), std::time::Instant::now());
    e.origin(0, "git@gh-perso:o/r.git");
    e.fake.forge.advance(60_000);
    e.step().await;
    assert_eq!(e.review("w0").map(|r| r.number), Some(7), "alias connu");
}

/// GitLab, dépôt sélectionné à quatre espaces dont les MR ont un pipeline en cours : la sélection n'est
/// jamais repoussée, mais ses lectures restent sous le plafond de l'hôte ; chaque MR est relue à son tour.
#[tokio::test]
async fn gitlab_selected_pipelines_bounded() {
    let branches = ["feat", "b1", "b2", "b3"];
    let mr = |iid: u64, branch: &str| {
        json!({ "iid": iid, "title": format!("MR {iid}"), "state": "opened", "source_branch": branch,
                "source_project_id": 1, "target_project_id": 1, "sha": "b".repeat(40),
                "web_url": format!("https://gitlab.example.com/g/p0/-/merge_requests/{iid}"),
                "head_pipeline": { "status": "running", "sha": "b".repeat(40) } })
    };
    let all: Vec<Value> = (0..4).map(|i| mr(5 + i as u64, branches[i])).collect();
    let mut rules = vec![json!({ "args": ["approvals"], "status": 200,
                                 "stdout": r#"{"approved":false,"approvals_left":1}"# })];
    for (i, m) in all.iter().enumerate() {
        rules.push(
            json!({ "args": [format!("merge_requests/{}", 5 + i)], "status": 200,
                           "stdout": m.to_string() }),
        );
    }
    rules.push(
        json!({ "args": ["merge_requests?state=opened"], "status": 200,
                       "stdout": Value::Array(all).to_string() }),
    );
    let mut e = env("gitlab", 1, Value::Array(rules));
    let root = e.dir.path().join("p0").join("repo");
    for (i, branch) in branches.iter().enumerate().skip(1) {
        let w = format!("w0{i}");
        e.projects
            .db()
            .workspace_upsert(&WorkspaceRow {
                id: w.clone(),
                checkout_id: Some("c0".into()),
                path: root.join(&w).display().to_string(),
                kind: "worktree".into(),
                instance_id: w.clone(),
                origin: "nyris".into(),
                ..Default::default()
            })
            .unwrap();
        let status = v1::GitStatus {
            upstream: format!("origin/{branch}"),
            ..Default::default()
        };
        e.projects.scm.record(&e.projects, &w, "c0", status);
    }
    select(&e, "w0");
    let mut max = 0;
    for _ in 0..30 {
        e.step().await;
        max = max.max(e.window("gitlab.example.com"));
        e.fake.forge.advance(60_000);
    }
    assert!(
        max <= crate::forge::poll::CAP,
        "{max} lectures comptées en 5 min"
    );
    for iid in 5..9 {
        let path = format!("merge_requests/{iid}/approvals");
        assert!(e.calls_with(&path) >= 2, "MR {iid} jamais relue");
    }
}

/// Emplacement à approuver (clé exécutable `core.fsmonitor`, sans clé de transport) et jamais approuvé :
/// jamais interrogé, geste compris ; l'hébergeur dit `git_trust_required`.
#[tokio::test]
async fn unapproved_without_transport_not_polled() {
    let mut e = env("github", 1, github_rules());
    let root = e.dir.path().join("p0").join("repo");
    test_git::sh_git(&root, &["config", "core.fsmonitor", "./x"]);
    select(&e, "w0");
    e.step().await;
    e.fake.forge.refresh_project("p0");
    e.step().await;
    let args: Vec<Value> = e.calls().iter().map(|c| c["args"].clone()).collect();
    assert!(args.is_empty(), "non approuvé : {args:?}");
    assert_eq!(e.review("w0"), None);
    assert_eq!(
        e.projects.forge_of("p0").unwrap().state,
        "git_trust_required"
    );
}

/// Sonde A : l'issue liée répond 404 ; la PR de la branche est posée quand même, et fraîche.
#[tokio::test]
async fn linked_issue_404_keeps_branch_pr() {
    let mut rules = vec![json!({ "args": ["issues/999"], "exit": 1, "status": 404,
                                 "stderr": "gh: Not Found (HTTP 404)" })];
    rules.extend(github_rules().as_array().cloned().unwrap());
    let mut e = env("github", 1, Value::Array(rules));
    e.projects
        .db()
        .set_links("w0", None, Some("github:999"))
        .unwrap();
    select(&e, "w0");
    e.step().await;
    let r = e.review("w0").expect("PR de la branche");
    assert_eq!((r.number, r.stale), (7, false));
}

/// GraphQL en échec (droits du jeton) : la PR reste posée, marquée `stale` (vérifications inconnues).
#[tokio::test]
async fn graphql_failure_keeps_pr_stale() {
    let mut rules = vec![json!({ "args": ["graphql"], "exit": 1,
                                 "stderr": "gh: GraphQL: Resource not accessible by integration" })];
    rules.extend(github_rules().as_array().cloned().unwrap());
    let mut e = env("github", 1, Value::Array(rules));
    select(&e, "w0");
    e.step().await;
    let r = e.review("w0").expect("PR de la branche");
    assert_eq!((r.number, r.stale), (7, true));
}

/// Liste en échec (ni réseau ni quota) : les résumés passent `stale`, jamais frais indéfiniment.
#[tokio::test]
async fn list_failure_marks_stale() {
    let mut e = env("github", 1, github_rules());
    select(&e, "w0");
    e.step().await;
    assert!(!e.review("w0").unwrap().stale);
    e.rules(json!([{ "args": ["api"], "exit": 1, "status": 404,
                     "stderr": "gh: Not Found (HTTP 404)" }]));
    e.fake.forge.advance(60_000);
    e.step().await;
    let r = e.review("w0").unwrap();
    assert_eq!((r.number, r.stale), (7, true));
}

/// Sonde B : l'espace passe de `feat` à `other` alors que le plafond est atteint ; la PR de `feat` ne
/// reste pas attachée.
#[tokio::test]
async fn upstream_switch_under_cap_not_kept() {
    let mut e = env("github", 1, github_rules());
    select(&e, "w0");
    e.step().await;
    assert_eq!(e.review("w0").map(|r| r.number), Some(7));
    {
        let now = e.fake.forge.now();
        let mut host = e.poller.hosts["github.com"].try_lock().unwrap();
        for _ in 0..crate::forge::poll::CAP {
            host.pacer.counted(Priority::Other, now);
        }
    }
    let status = v1::GitStatus {
        upstream: "origin/other".into(),
        ..Default::default()
    };
    e.projects.scm.record(&e.projects, "w0", "c0", status);
    e.fake.forge.advance(60_000);
    e.step().await;
    assert_ne!(
        e.review("w0").map(|r| r.number),
        Some(7),
        "PR d'une autre branche"
    );
}

/// Sans aucun tour (`forge.refresh = off`), un changement de branche détache la PR retenue : l'identité
/// est revérifiée en local (amont relu, aucun appel), pas par l'URL seule.
#[tokio::test]
async fn branch_switch_without_round_detaches() {
    let mut e = env("github", 1, github_rules());
    select(&e, "w0");
    e.step().await;
    assert_eq!(e.review("w0").map(|r| r.number), Some(7));
    let off = json!("off");
    e.projects.db().setting_put("forge.refresh", &off).unwrap();
    e.fake.forge.advance(60_000);
    e.step().await;
    let calls = e.calls().len();
    assert_eq!(
        e.review("w0").map(|r| r.number),
        Some(7),
        "même branche : gardée"
    );
    let status = v1::GitStatus {
        upstream: "origin/other".into(),
        ..Default::default()
    };
    e.projects.scm.record(&e.projects, "w0", "c0", status);
    e.fake.forge.advance(60_000);
    e.step().await;
    assert_eq!(e.review("w0"), None);
    assert_eq!(e.calls().len(), calls, "aucun appel");
}

/// Sonde C : l'espace suit un fork (`moi/r`) ; le cache de `o/r` n'amorce pas sa PR de même branche.
#[tokio::test]
async fn seed_skips_fork_upstream() {
    let mut e = env("github", 1, json!([]));
    e.origin(0, "https://github.com/moi/r");
    let s = v1::ReviewSummary {
        provider: "github".into(),
        number: 3,
        state: "open".into(),
        head_branch: "feat".into(),
        url: "https://github.com/o/r/pull/3".into(),
        fetched_at: 5,
        ..Default::default()
    };
    let key = RepoKey {
        provider: "github".into(),
        host: "github.com".into(),
        repo: "o/r".into(),
    };
    let p = Pr {
        number: 3,
        head_branch: "feat".into(),
        ..Default::default()
    };
    e.projects.db().cache_put(&cache_row(&key, &p, &s)).unwrap();
    e.step().await;
    assert_eq!(e.review("w0"), None, "PR du dépôt de base, pas du fork");
}

/// Le projet perd son hébergeur : la PR de l'espace ne reste pas attachée.
#[tokio::test]
async fn lost_forge_clears_review() {
    let mut e = env("github", 1, github_rules());
    select(&e, "w0");
    e.step().await;
    assert!(e.review("w0").is_some());
    e.projects.set_forge("p0", None);
    e.step().await;
    assert_eq!(e.review("w0"), None);
}

/// Sonde D : dépôt sélectionné à 25 espaces dont l'amont n'a pas de PR ouverte ; le plafond de l'hôte
/// tient (les recherches des fermées de chaque espace comptent).
#[tokio::test]
async fn selected_many_spaces_under_cap() {
    let mut rules = vec![json!({ "args": ["state=closed"], "status": 200, "stdout": "[]" })];
    rules.extend(github_rules().as_array().cloned().unwrap());
    let mut e = env("github", 1, Value::Array(rules));
    let root = e.dir.path().join("p0").join("repo");
    for i in 0..25 {
        let w = format!("w0b{i}");
        e.projects
            .db()
            .workspace_upsert(&WorkspaceRow {
                id: w.clone(),
                checkout_id: Some("c0".into()),
                path: root.join(&w).display().to_string(),
                kind: "worktree".into(),
                instance_id: w.clone(),
                origin: "nyris".into(),
                ..Default::default()
            })
            .unwrap();
        let status = v1::GitStatus {
            upstream: format!("origin/b{i}"),
            ..Default::default()
        };
        e.projects.scm.record(&e.projects, &w, "c0", status);
    }
    select(&e, "w0");
    let mut max = 0;
    for _ in 0..40 {
        e.step().await;
        max = max.max(e.window("github.com"));
        e.fake.forge.advance(60_000);
    }
    assert!(
        max <= crate::forge::poll::CAP,
        "{max} lectures comptées en 5 min"
    );
}

/// Alias GraphQL absent (`null`) : pas de GraphQL payée à chaque tour calme.
#[tokio::test]
async fn graphql_null_alias_not_repaid() {
    let body = json!({ "data": { "repository": { "p7": null } } }).to_string();
    let mut rules = vec![json!({ "args": ["graphql"], "status": 200, "stdout": body })];
    rules.extend(github_rules().as_array().cloned().unwrap());
    let mut e = env("github", 1, Value::Array(rules));
    select(&e, "w0");
    e.step().await;
    let first = e.calls_with("graphql");
    for _ in 0..3 {
        e.fake.forge.advance(60_000);
        e.step().await;
    }
    assert_eq!(e.calls_with("graphql"), first, "liste inchangée (304)");
}

/// Nom de branche de plus de 255 octets : l'élément est écarté, jamais coupé (deux branches de même
/// préfixe se confondraient).
#[test]
fn long_head_branch_dropped() {
    let long = "b".repeat(300);
    let body = json!([gh_pull(7, &long), gh_pull(8, "main")]).to_string();
    let prs = github::parse_list(body.as_bytes(), "github.com").unwrap();
    assert_eq!(prs.iter().map(|p| p.number).collect::<Vec<_>>(), [8]);
}

/// Deux projets sur un même dépôt, tous deux à relire : un seul tour, aucune demande laissée en attente.
#[tokio::test]
async fn two_projects_one_repo_one_forced_round() {
    let mut e = env("github", 2, github_rules());
    e.forge(1, "o/r");
    e.step().await;
    let before = e.calls().len();
    e.fake.forge.refresh_project("p0");
    e.fake.forge.refresh_project("p1");
    e.step().await;
    let after = e.calls().len();
    assert!(after > before, "relu");
    e.step().await;
    assert_eq!(e.calls().len(), after, "demande restée en attente");
}

/// La cadence qui panique est relancée, après un délai qui double (5 s puis 10 s), jamais morte sans
/// bruit ; une fin normale arrête.
#[tokio::test(start_paused = true)]
async fn cadence_restarted_after_panic() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let runs = Arc::new(AtomicUsize::new(0));
    let counted = runs.clone();
    let supervised = supervise(Duration::from_secs(5), move || {
        let counted = counted.clone();
        async move {
            assert!(
                counted.fetch_add(1, Ordering::SeqCst) >= 2,
                "panique voulue"
            );
        }
    });
    let start = tokio::time::Instant::now();
    tokio::time::timeout(Duration::from_secs(120), supervised)
        .await
        .expect("relancée puis finie");
    assert_eq!(runs.load(Ordering::SeqCst), 3);
    assert!(start.elapsed() >= Duration::from_secs(15), "délai doublé");
}

/// Plafond atteint : tour repoussé, la PR (qui tient encore) reste, `stale`.
#[tokio::test]
async fn deferred_round_marks_stale() {
    let mut e = env("github", 1, github_rules());
    select(&e, "w0");
    e.step().await;
    {
        let now = e.fake.forge.now();
        let mut host = e.poller.hosts["github.com"].try_lock().unwrap();
        for _ in 0..crate::forge::poll::CAP {
            host.pacer.counted(Priority::Other, now);
        }
    }
    e.fake.forge.advance(60_000);
    e.step().await;
    let r = e.review("w0").unwrap();
    assert_eq!((r.number, r.stale), (7, true));
}

/// Plus de `gh` : rien de lu, la PR reste `stale`, jamais fraîche indéfiniment.
#[tokio::test]
async fn cli_missing_marks_stale() {
    let mut e = env("github", 1, github_rules());
    select(&e, "w0");
    e.step().await;
    e.poller.ctx.bins = [None, None];
    e.fake.forge.advance(60_000);
    e.step().await;
    let r = e.review("w0").unwrap();
    assert_eq!((r.number, r.stale), (7, true));
}

/// Événements `GitChanged{review}` à l'échelle du dépôt (sans espace), pris depuis `events`.
fn repo_review_events(events: &mut broadcast::Receiver<v1::Event>) -> Vec<String> {
    let mut out = Vec::new();
    while let Ok(ev) = events.try_recv() {
        if let Some(v1::event::Kind::GitChanged(g)) = ev.kind
            && g.workspace_id.is_empty()
            && g.kinds.iter().any(|k| k == "review")
        {
            out.push(g.checkout_id);
        }
    }
    out
}

/// J5d T12 tour 1 : la liste des PR ouvertes du dépôt change (PR d'une branche sans espace : nouvelle,
/// puis fermée) → `GitChanged{review}` pour chaque emplacement du dépôt, que le graphe ouvert relit ; une
/// liste inchangée (304) n'en publie aucun.
#[tokio::test]
async fn open_list_change_published() {
    let list = |pulls: Value, etag: &str| {
        json!([
            { "args": [format!("If-None-Match: \"{etag}\"")], "exit": 1, "status": 304,
              "headers": [["Etag", format!("\"{etag}\"")]] },
            { "args": ["graphql"], "status": 200, "stdout": gql(7, "SUCCESS") },
            { "args": ["pulls?state=closed"], "status": 200, "stdout": "[]" },
            { "args": ["pulls?state=open"], "status": 200,
              "headers": [["Etag", format!("\"{etag}\"")]], "stdout": pulls.to_string() },
        ])
    };
    let mut e = env(
        "github",
        1,
        list(json!([gh_pull(7, "feat"), gh_pull(9, "topic")]), "e1"),
    );
    select(&e, "w0");
    let mut events = e.projects.events();
    e.step().await;
    assert_eq!(repo_review_events(&mut events), ["c0"], "#9 apparue");

    e.fake.forge.advance(60_000);
    e.step().await;
    assert_eq!(e.calls_with("If-None-Match: \"e1\""), 1);
    assert!(
        repo_review_events(&mut events).is_empty(),
        "inchangée : rien"
    );

    e.rules(list(json!([gh_pull(7, "feat")]), "e2"));
    e.fake.forge.advance(60_000);
    e.step().await;
    assert_eq!(repo_review_events(&mut events), ["c0"], "#9 fermée");
    let open = e.projects.db().cache_open("github", "github.com", "o/r");
    assert_eq!(open.unwrap().len(), 1);

    // Plus aucune PR ouverte : la dernière quitte aussi le cache, et le graphe le sait.
    e.rules(list(json!([]), "e3"));
    e.fake.forge.advance(60_000);
    e.step().await;
    assert_eq!(repo_review_events(&mut events), ["c0"], "liste vide");
    let open = e.projects.db().cache_open("github", "github.com", "o/r");
    assert!(open.unwrap().is_empty());
}

/// J5d T12 tour 1 : `ForgeStatus { cached }` (étiquettes du graphe) d'un emplacement à approuver
/// (`git_trust_required`) ou d'un projet dossier : aucune PR, même en cache.
#[tokio::test]
async fn cached_status_empty_when_untrusted_or_folder() {
    let mut e = env("github", 1, github_rules());
    select(&e, "w0");
    e.step().await;
    let terminals = crate::terminals::tests::bare().0;
    let req = || v1::ForgeStatus {
        project_id: "p0".into(),
        cached: true,
    };
    let open = |s: v1::ForgeState| s.open_reviews.len();
    let got = crate::forge::status(&e.projects, &terminals, req()).await;
    assert_eq!(open(got.unwrap()), 2, "approuvé : le cache");
    let ok = e.projects.forge_of("p0").unwrap();
    let untrusted = v1::ForgeRef {
        state: "git_trust_required".into(),
        ..ok.clone()
    };
    e.projects.set_forge("p0", Some(untrusted));
    let got = crate::forge::status(&e.projects, &terminals, req()).await;
    assert_eq!(open(got.unwrap()), 0, "à approuver");
    e.projects.set_forge("p0", Some(ok));
    let folder = ProjectRow {
        id: "p0".into(),
        name: "p0".into(),
        kind: "folder".into(),
        ..Default::default()
    };
    e.projects.db().project_upsert(&folder).unwrap();
    let got = crate::forge::status(&e.projects, &terminals, req()).await;
    assert_eq!(open(got.unwrap()), 0, "dossier");
}
