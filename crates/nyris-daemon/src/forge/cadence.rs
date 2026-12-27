//! Cadence des hébergeurs (J5d) : résumés de PR / MR et d'issue de chaque espace (`Workspace.review`,
//! `.issue`), lus par dépôt dans une tâche de fond (`spawn`), jamais dans `mutates()`.
//!
//! Un tour d'un dépôt : la liste des PR ouvertes (ETag : un tour calme coûte un 304, gratuit), la liaison
//! branche → PR (dépôt de tête = dépôt de l'amont ; un lien explicite a autorité), les PR liées sorties de
//! la liste lues une à une, les PR fermées d'une branche sans PR ouverte toutes les 15 min, puis, si la
//! liste a changé ou si une vérification est en cours, une requête GraphQL (GitHub) ou le détail et les
//! approbations de chaque MR liée (GitLab), et l'issue liée. Priorités, intervalles et plafond : `poll.rs`.
//! Hors ligne, disjoncteur, plafond ou lecture en échec : les résumés restent s'ils tiennent encore
//! (même dépôt, même lien ou même amont), `stale` et datés ; sinon retirés. Un emplacement à approuver qui
//! ne l'est pas : aucun appel, l'hébergeur du projet dit `git_trust_required`.
//!
//! Tout ce que rend l'hébergeur est borné à la lecture (`pr`, `issue`) et gardé brut : l'app l'échappe à
//! l'affichage (table des caractères cachés).
//!
//! PR liée prioritaire sur la recherche par branche : d'après Orca (MIT), `get-pr-for-branch.ts`. Code écrit
//! pour Nyris.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use nyris_protocol::v1;
use tokio::sync::{Mutex, broadcast};
use tokio::task::JoinSet;

use super::budget::Bucket;
use super::detect::{cli_of, is_ssh, parse_remote, public_provider};
use super::exec::{Cli, Forge, ForgeCall, Intent, Requests, host_ok, locate, repo_ok};
use super::poll::{Pacer, Priority, RepoKey, RepoState, interval};
use super::{github, gitlab, summary_of};
use crate::db::forge::CacheRow;
use crate::projects::discovery::db_err;
use crate::projects::{Projects, Reviewed, err, git};
use crate::scm::admission::Queue;
use crate::scm::read_location;
use crate::server::WriteGate;
use crate::terminals::Terminals;

/// Éléments d'une liste lus au plus (une page).
pub(crate) const ITEMS_MAX: usize = 100;
const TITLE_MAX: usize = 256;
const BRANCH_MAX: usize = 255;
const URL_MAX: usize = 2048;
/// Recherche des PR fermées d'une branche sans PR ouverte.
const CLOSED_EVERY_MS: i64 = 15 * 60_000;
/// Sommeil le plus long de la cadence (réglage `forge.refresh` relu au moins à ce rythme).
const SLEEP_MAX: Duration = Duration::from_secs(60);

/// Une PR / MR lue, bornée.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Pr {
    pub number: u32,
    pub title: String,
    /// `draft`, `open`, `merged` ou `closed`.
    pub state: String,
    pub head_branch: String,
    /// Dépôt de tête (`owner/name`, chemin GitLab) ; `None` : inconnu (fork GitLab, dépôt supprimé).
    pub head_repo: Option<String>,
    pub head_sha: String,
    /// https vers l'hôte du dépôt, sinon vide.
    pub url: String,
}

impl Pr {
    /// La tête n'est pas le dépôt `repo` (ou inconnue).
    pub(crate) fn fork(&self, repo: &str) -> bool {
        !self
            .head_repo
            .as_deref()
            .is_some_and(|h| h.eq_ignore_ascii_case(repo))
    }

    fn open(&self) -> bool {
        matches!(self.state.as_str(), "open" | "draft")
    }
}

/// PR bornée : numéro dans `u32` (0 refusé), titre 256 caractères, branche 255 octets (sinon écartée), sha hexadécimal,
/// URL https vers `host`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pr(
    number: u64,
    title: &str,
    state: &str,
    head_branch: &str,
    head_repo: Option<String>,
    head_sha: &str,
    url: &str,
    host: &str,
) -> Option<Pr> {
    let number = u32::try_from(number).ok().filter(|n| *n > 0)?;
    // Écartée, jamais coupée : deux branches de même préfixe se confondraient.
    if head_branch.len() > BRANCH_MAX {
        return None;
    }
    let sha_ok = head_sha.len() <= 64 && head_sha.bytes().all(|b| b.is_ascii_hexdigit());
    Some(Pr {
        number,
        title: chars(title, TITLE_MAX),
        state: state.to_owned(),
        head_branch: head_branch.to_owned(),
        head_repo: head_repo.filter(|r| r.len() <= 1024),
        head_sha: if sha_ok {
            head_sha.to_owned()
        } else {
            String::new()
        },
        url: https(url, host),
    })
}

/// Issue bornée comme une PR ; `state` : `open` ou `closed`.
pub(crate) fn issue(
    provider: &str,
    number: u64,
    title: &str,
    state: &str,
    url: &str,
    host: &str,
    fetched_at: i64,
) -> Option<v1::IssueSummary> {
    Some(v1::IssueSummary {
        provider: provider.to_owned(),
        number: u32::try_from(number).ok().filter(|n| *n > 0)?,
        title: chars(title, TITLE_MAX),
        state: match state {
            "open" | "closed" => state.to_owned(),
            _ => String::new(),
        },
        url: https(url, host),
        fetched_at,
        stale: false,
    })
}

fn chars(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// `url` si c'est une URL https vers `host` (ASCII visible, 2 048 octets au plus), sinon vide.
pub(crate) fn https(url: &str, host: &str) -> String {
    let ok = url.len() <= URL_MAX
        && url.bytes().all(|b| b.is_ascii_graphic())
        && url
            .strip_prefix("https://")
            .and_then(|rest| rest.split('/').next())
            .is_some_and(|authority| authority.eq_ignore_ascii_case(host));
    if ok { url.to_owned() } else { String::new() }
}

/// Encodage en pourcent d'un segment de chemin ou d'une valeur de requête (tout sauf `A-Za-z0-9-._~`).
pub(crate) fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Amont de la branche d'un espace.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Upstream {
    /// Statut pas encore lu : rien n'est décidé.
    Unknown,
    /// `(dépôt de l'amont, branche de l'amont)` ; `None` : sans amont, donc sans PR.
    Known(Option<(String, String)>),
}

/// La PR de l'espace dans `prs` : la PR liée si elle y est (elle a autorité ; hors liste : `None`, lue à
/// part), sinon celle dont la branche de tête est celle de l'amont **et** dont le dépôt de tête est celui
/// de l'amont (une PR de fork au même nom n'est jamais prise). La plus récente si plusieurs.
pub(crate) fn link<'a>(prs: &'a [Pr], up: &Upstream, linked: Option<u32>) -> Option<&'a Pr> {
    if let Some(n) = linked {
        return prs.iter().find(|p| p.number == n);
    }
    let Upstream::Known(Some((repo, branch))) = up else {
        return None;
    };
    prs.iter()
        .filter(|p| p.head_branch == *branch && !p.fork(repo))
        .max_by_key(|p| p.number)
}

/// Une requête de vérifications : liste changée, requête due (plafond au tour d'avant), ou vérifications
/// en cours.
pub(crate) fn needs_graphql<'a>(
    changed: bool,
    owed: bool,
    checks: impl IntoIterator<Item = &'a String>,
) -> bool {
    changed || owed || checks.into_iter().any(|c| c == "pending")
}

/// Un espace suivi.
#[derive(Debug, Clone)]
struct Space {
    id: String,
    checkout_id: String,
    /// Emplacement (distants lus là).
    root: PathBuf,
    priority: Priority,
    linked_review: Option<u32>,
    linked_issue: Option<u32>,
}

/// Un dépôt suivi et ses espaces (de tous les projets qui l'ont pour hébergeur).
#[derive(Debug, Clone)]
struct Repo {
    key: RepoKey,
    projects: Vec<String>,
    spaces: Vec<Space>,
    /// Un emplacement à approuver qui ne l'est pas : aucun appel (`git_trust_required`).
    no_net: bool,
    /// `(dossier, checkout)` de chaque emplacement, relevés avant tout appel (`net_allowed`).
    checkouts: Vec<(PathBuf, String)>,
}

impl Repo {
    fn priority(&self) -> Priority {
        self.spaces
            .iter()
            .map(|s| s.priority)
            .min()
            .unwrap_or_default()
    }
}

/// Un tour à faire.
struct Job {
    repo: Repo,
    gesture: bool,
    now: i64,
}

/// Ce qu'un tour sait d'un dépôt entre deux tours.
#[derive(Debug, Default)]
struct Memo {
    list: Option<Vec<Pr>>,
    /// `numéro → (vérifications, décision)`.
    checks: HashMap<u32, (String, String)>,
    /// Vérifications dues (plafond atteint au tour d'avant).
    owed: bool,
    /// Par (dépôt de l'amont en minuscules, branche) : (prochaine recherche, PR fermée ou fusionnée
    /// trouvée). Deux forks d'une même branche `main` ne se prêtent jamais leur PR.
    closed: HashMap<(String, String), (i64, Option<Pr>)>,
    /// Par espace : l'amont (dépôt en minuscules, branche) sous lequel sa PR a été retenue. Une PR sortie
    /// de la liste n'est relue par son numéro que sous le même dépôt (ce `Memo`) et le même amont.
    owner: HashMap<String, (String, String)>,
    /// PR lues une à une (liées hors liste, sorties de la liste).
    single: HashMap<u32, Pr>,
    /// GitLab sélectionné : première MR liée à relire au tour suivant (à tour de rôle).
    turn: usize,
}

/// Un hôte : sa cadence et ses dépôts.
#[derive(Debug, Default)]
struct Host {
    pacer: Pacer,
    repos: HashMap<RepoKey, Memo>,
}

#[derive(Clone)]
struct Ctx {
    forge: &'static Forge,
    projects: Arc<Projects>,
    writes: WriteGate,
    /// `gh`, `glab` (rendus par `locate`).
    bins: [Option<PathBuf>; 2],
}

fn at(cli: Cli) -> usize {
    match cli {
        Cli::Gh => 0,
        Cli::Glab => 1,
    }
}

/// La cadence : dépôts suivis par hôte, demandes en attente.
pub(crate) struct Poller {
    ctx: Ctx,
    hosts: HashMap<String, Arc<Mutex<Host>>>,
    /// Espaces déjà amorcés depuis `review_cache`.
    seeded: HashSet<String>,
    /// Par espace : l'amont (`<distant>/<branche>`) sous lequel son résumé a été revérifié en local.
    checked: HashMap<String, String>,
    pending: Requests,
}

impl Poller {
    fn new(forge: &'static Forge, projects: Arc<Projects>, writes: WriteGate) -> Poller {
        Poller {
            ctx: Ctx {
                forge,
                projects,
                writes,
                bins: [None, None],
            },
            hosts: HashMap::new(),
            seeded: HashSet::new(),
            checked: HashMap::new(),
            pending: Requests::default(),
        }
    }

    /// Tours dus à `now`, par hôte libre. `live` : terminaux vivants par espace.
    async fn plan(
        &mut self,
        now: i64,
        live: &HashMap<String, u32>,
    ) -> Vec<(String, Arc<Mutex<Host>>, Vec<Job>)> {
        let taken = self.ctx.forge.take_requests();
        self.pending.projects.extend(taken.projects);
        self.pending.soon.extend(taken.soon);
        self.pending.pushed.extend(taken.pushed);
        let projects = self.ctx.projects.clone();
        let projects = &*projects;
        let factor = refresh_factor(projects);
        let repos = gather(projects, live);
        sweep(projects, &repos);
        self.seed(&repos).await;
        self.recheck(&repos).await;
        let known: HashSet<&str> = repos
            .iter()
            .flat_map(|r| r.projects.iter().map(String::as_str))
            .collect();
        self.pending.projects.retain(|p| known.contains(p.as_str()));
        self.pending.soon.retain(|p| known.contains(p.as_str()));
        self.pending
            .pushed
            .retain(|(p, _)| known.contains(p.as_str()));
        let mut by_host: HashMap<String, Vec<Repo>> = HashMap::new();
        for r in repos {
            by_host.entry(r.key.host.clone()).or_default().push(r);
        }
        self.hosts.retain(|h, _| by_host.contains_key(h));
        let mut out = Vec::new();
        for (name, repos) in by_host {
            let host = self.hosts.entry(name.clone()).or_default().clone();
            // Un tour en cours sur l'hôte : ses demandes attendent la fin.
            let Ok(mut st) = host.try_lock() else {
                continue;
            };
            st.pacer.retain(|k| repos.iter().any(|r| r.key == *k));
            st.repos.retain(|k, _| repos.iter().any(|r| r.key == *k));
            for r in &repos {
                // `no_net` : jamais dû (le cache seul répond).
                let (priority, every) = cadence_of(r, projects, factor);
                st.pacer.set(&r.key, priority, every.filter(|_| !r.no_net));
                let asked = r
                    .projects
                    .iter()
                    .filter(|p| self.pending.projects.remove(*p));
                if asked.count() > 0 && !r.no_net {
                    st.pacer.force(&r.key);
                }
                let soon = r.projects.iter().filter(|p| self.pending.soon.remove(*p));
                if soon.count() > 0 && !r.no_net {
                    st.pacer.soon(&r.key);
                }
                self.pending.pushed.retain(|(p, at)| {
                    let mine = r.projects.contains(p);
                    if mine && !r.no_net {
                        st.pacer.after_push(&r.key, *at);
                    }
                    !mine
                });
            }
            // Disjoncteur : plus aucun appel, geste compris. Recul hors ligne ou plancher : les gestes seuls.
            let (breaker, background) = self.ctx.forge.budget(&name, |b| {
                (
                    b.breaker_open(now),
                    b.allow(Bucket::Core, false, now).is_ok(),
                )
            });
            if breaker {
                continue;
            }
            let jobs: Vec<Job> = st
                .pacer
                .due(now)
                .into_iter()
                .filter_map(|k| {
                    let repo = repos.iter().find(|r| r.key == k)?;
                    let gesture = st.pacer.urgent(&k, now);
                    ((gesture || background) && !repo.no_net).then(|| Job {
                        repo: repo.clone(),
                        gesture,
                        now,
                    })
                })
                .collect();
            drop(st);
            if !jobs.is_empty() {
                out.push((name, host, jobs));
            }
        }
        out
    }

    /// Prochaine échéance des hôtes libres après `now` (ms).
    fn next_due(&self, now: i64) -> Option<i64> {
        self.hosts
            .values()
            .filter_map(|h| h.try_lock().ok()?.pacer.next(now))
            .min()
    }

    /// Tests : les tours dus à `now`, faits l'un après l'autre.
    #[cfg(test)]
    async fn step(&mut self, now: i64, live: &HashMap<String, u32>) {
        for (_, host, jobs) in self.plan(now, live).await {
            run_jobs(&self.ctx, &host, jobs).await;
        }
    }

    /// Hors tour (cadence coupée, PR fusionnée, espace `Other`, dépôt non approuvé) : le résumé d'un espace
    /// dont l'amont a changé est revérifié en local (`holds` : hôte, dépôt et branche de l'amont relus, aucun
    /// appel), et retiré s'il ne tient plus. Un tour en cours sur l'hôte revérifie lui-même. Juste après un
    /// redémarrage (aucun mémo d'hôte), un amont de fork ne tient pas : détaché jusqu'au tour ou au geste
    /// suivant (fermé par défaut).
    async fn recheck(&mut self, repos: &[Repo]) {
        let projects = self.ctx.projects.clone();
        let mut seen = HashSet::new();
        for r in repos {
            for s in &r.spaces {
                seen.insert(s.id.clone());
                let (Some(review), Some(summary)) =
                    (projects.reviewed(&s.id).review, projects.scm.summary(&s.id))
                else {
                    continue;
                };
                if self.checked.get(&s.id) == Some(&summary.upstream) {
                    continue;
                }
                let mut m = Memo::default();
                if let Some(host) = self.hosts.get(&r.key.host) {
                    let Ok(st) = host.try_lock() else { continue };
                    if let Some(owner) = st.repos.get(&r.key).and_then(|x| x.owner.get(&s.id)) {
                        m.owner.insert(s.id.clone(), owner.clone());
                    }
                }
                self.checked.insert(s.id.clone(), summary.upstream.clone());
                let remotes = git::remote_urls(&s.root).await.unwrap_or_default();
                let up = upstream_of(Some(summary), &remotes, self.ctx.forge, &r.key.host);
                if !holds(&r.key, &review, s, &up, &m) {
                    let mut cur = projects.reviewed(&s.id);
                    cur.review = None;
                    set_reviewed(&projects, &s.id, &s.checkout_id, cur);
                }
            }
        }
        self.checked.retain(|id, _| seen.contains(id));
    }

    /// Amorce depuis `review_cache` (`stale: true` jusqu'à la première lecture) chaque espace sans résumé :
    /// sa PR liée, sinon la plus récente de la branche de son amont, si l'amont est ce dépôt (sur cet hôte)
    /// et la PR n'est pas d'un fork ; un amont sur un fork n'est pas amorcé (le cache ne dit pas lequel).
    async fn seed(&mut self, repos: &[Repo]) {
        let projects = self.ctx.projects.clone();
        for r in repos.iter().filter(|r| !r.no_net) {
            for s in &r.spaces {
                if self.seeded.contains(&s.id) || projects.reviewed(&s.id).review.is_some() {
                    continue;
                }
                let k = &r.key;
                let found = if let Some(n) = s.linked_review {
                    let row = projects.db().cache_get(&k.provider, &k.host, &k.repo, n);
                    row.ok()
                        .flatten()
                        .and_then(|row| summary_of(&row.summary_json))
                } else {
                    let Some(summary) = projects.scm.summary(&s.id) else {
                        continue;
                    };
                    let remotes = git::remote_urls(&s.root).await.unwrap_or_default();
                    let up = upstream_of(Some(summary), &remotes, self.ctx.forge, &k.host);
                    let Upstream::Known(Some((repo, branch))) = up else {
                        self.seeded.insert(s.id.clone());
                        continue;
                    };
                    let rows = match repo.eq_ignore_ascii_case(&k.repo) {
                        true => projects
                            .db()
                            .cache_by_branch(&k.provider, &k.host, &k.repo, &branch)
                            .unwrap_or_default(),
                        false => Vec::new(),
                    };
                    rows.into_iter()
                        .filter_map(|row| summary_of(&row.summary_json))
                        .find(|s| !s.fork && s.head_branch == branch)
                };
                self.seeded.insert(s.id.clone());
                let Some(mut review) = found.filter(|f| of_repo(k, &f.url)) else {
                    continue;
                };
                review.stale = true;
                let mut cur = projects.reviewed(&s.id);
                cur.review = Some(review);
                set_reviewed(&projects, &s.id, &s.checkout_id, cur);
            }
        }
    }
}

/// Résumés qui ne tiennent plus sans lecture : espace qui n'est plus suivi (projet sans hébergeur, espace
/// parti) ou PR d'un autre dépôt que celui de son projet (hébergeur changé) : retirés ; dépôt à approuver
/// et non approuvé : `stale`, l'hébergeur dit `git_trust_required`.
fn sweep(projects: &Projects, repos: &[Repo]) {
    let mut followed: HashMap<&str, (&Repo, &Space)> = HashMap::new();
    for r in repos {
        for s in &r.spaces {
            followed.insert(&s.id, (r, s));
        }
    }
    for id in projects.reviewed_ids() {
        let mut cur = projects.reviewed(&id);
        let before = cur.clone();
        match followed.get(id.as_str()) {
            None => cur = Reviewed::default(),
            Some((r, _)) => {
                cur.review = cur.review.filter(|x| of_repo(&r.key, &x.url));
                cur.issue = cur.issue.filter(|x| of_repo(&r.key, &x.url));
                if r.no_net {
                    for stale in [
                        cur.review.as_mut().map(|x| &mut x.stale),
                        cur.issue.as_mut().map(|x| &mut x.stale),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        *stale = true;
                    }
                }
            }
        }
        if cur != before {
            let checkout = match followed.get(id.as_str()) {
                Some((_, s)) => s.checkout_id.clone(),
                None => projects
                    .db()
                    .workspaces()
                    .unwrap_or_default()
                    .into_iter()
                    .find(|w| w.id == id)
                    .and_then(|w| w.checkout_id)
                    .unwrap_or_default(),
            };
            set_reviewed(projects, &id, &checkout, cur);
        }
    }
    for r in repos.iter().filter(|r| r.no_net) {
        for p in &r.projects {
            if let Some(mut f) = projects
                .forge_of(p)
                .filter(|f| f.state != "git_trust_required")
            {
                f.state = "git_trust_required".into();
                projects.set_forge(p, Some(f));
            }
        }
    }
}

/// `forge.refresh` (`daemon_settings`) : `default` 1, `reduced` 5, `minimal` 10, `off` 0.
fn refresh_factor(projects: &Projects) -> u32 {
    let v = projects.db().setting_get("forge.refresh").ok().flatten();
    match v.as_ref().and_then(|v| v.as_str()) {
        Some("reduced") => 5,
        Some("minimal") => 10,
        Some("off") => 0,
        _ => 1,
    }
}

/// Priorité du dépôt (la plus haute de ses espaces) et intervalle (le plus court de ses espaces).
fn cadence_of(r: &Repo, projects: &Projects, factor: u32) -> (Priority, Option<Duration>) {
    let every = r
        .spaces
        .iter()
        .filter_map(|s| {
            let state = repo_state(projects.reviewed(&s.id).review.as_ref());
            interval(s.priority, state, factor)
        })
        .min();
    (r.priority(), every)
}

fn repo_state(review: Option<&v1::ReviewSummary>) -> RepoState {
    match review.map(|r| (r.state.as_str(), r.checks.as_str())) {
        None => RepoState::NoReview,
        Some(("merged", "pending")) => RepoState::MergedPending,
        Some(("merged", _)) => RepoState::Merged,
        Some(("closed", _)) => RepoState::Closed,
        Some(_) => RepoState::Open,
    }
}

/// Numéro d'un lien `github:412` / `gitlab:45` pour `provider` (`linear:`, `jira:` : J10e).
pub(crate) fn link_number(link: Option<&String>, provider: &str) -> Option<u32> {
    let (p, n) = link?.split_once(':')?;
    (p == provider).then(|| n.parse().ok()).flatten()
}

/// Dépôts suivis : chaque projet à hébergeur connu, ses espaces vivants et leur priorité.
fn gather(projects: &Projects, live: &HashMap<String, u32>) -> Vec<Repo> {
    let (rows, checkouts, workspaces, links) = {
        let db = projects.db();
        (
            db.projects().unwrap_or_default(),
            db.checkouts().unwrap_or_default(),
            db.workspaces().unwrap_or_default(),
            db.workspace_links_all().unwrap_or_default(),
        )
    };
    let (selected, visible) = (projects.scm.selected(), projects.scm.visible());
    let mut repos: Vec<Repo> = Vec::new();
    for p in rows {
        let Some(f) = projects.forge_of(&p.id) else {
            continue;
        };
        // Hôte et dépôt viennent de `remote.<n>.url` : vérifiés avant tout chemin ou argv.
        let valid = matches!(f.provider.as_str(), "github" | "gitlab")
            && host_ok(&f.host)
            && repo_ok(cli_of(&f.provider), &f.repo);
        if !valid {
            continue;
        }
        let key = RepoKey {
            provider: f.provider.clone(),
            host: f.host.to_ascii_lowercase(),
            repo: f.repo.clone(),
        };
        let mine: Vec<_> = checkouts.iter().filter(|c| c.project_id == p.id).collect();
        // Relevé connu et non approuvé : jamais dû. Pas encore relevé : le tour relève avant tout appel
        // (`net_allowed`), fermé par défaut.
        let no_net = mine.iter().any(|c| {
            projects
                .scm
                .trust_of(&c.id)
                .is_some_and(|t| !t.approved && !(t.keys.is_empty() && t.hooks.is_empty()))
        });
        let spaces = workspaces
            .iter()
            .filter(|w| w.gone_at.is_none())
            .filter_map(|w| {
                let c = mine
                    .iter()
                    .find(|c| Some(&c.id) == w.checkout_id.as_ref())?;
                let (review, issue) = links.get(&w.id).cloned().unwrap_or_default();
                let priority = if selected.contains(&w.id) {
                    Priority::Selected
                } else if visible.contains(&w.id) {
                    Priority::Shown
                } else if live.get(&w.id).is_some_and(|&n| n > 0) {
                    Priority::Live
                } else {
                    Priority::Other
                };
                Some(Space {
                    id: w.id.clone(),
                    checkout_id: c.id.clone(),
                    root: PathBuf::from(&c.path),
                    priority,
                    linked_review: link_number(review.as_ref(), &key.provider),
                    linked_issue: link_number(issue.as_ref(), &key.provider),
                })
            });
        let spaces: Vec<Space> = spaces.collect();
        let located = mine.iter().map(|c| (PathBuf::from(&c.path), c.id.clone()));
        match repos.iter_mut().find(|r| r.key == key) {
            Some(r) => {
                r.projects.push(p.id.clone());
                r.spaces.extend(spaces);
                r.no_net |= no_net;
                r.checkouts.extend(located);
            }
            None => repos.push(Repo {
                key,
                projects: vec![p.id.clone()],
                spaces,
                no_net,
                checkouts: located.collect(),
            }),
        }
    }
    repos
}

/// Amont de l'espace d'après son résumé git (`<distant>/<branche>`, le plus long nom de distant qui
/// préfixe) et les distants de son emplacement. Un amont sur un autre hôte que `host` (même
/// `owner/repo` sur un GHES) : sans PR. Un alias SSH ne se lit que dans la table déjà connue, jamais par
/// `ssh`.
pub(crate) fn upstream_of(
    summary: Option<v1::GitSummary>,
    remotes: &[(String, String)],
    forge: &Forge,
    host: &str,
) -> Upstream {
    let Some(s) = summary else {
        return Upstream::Unknown;
    };
    let found = remotes
        .iter()
        .filter(|(n, _)| {
            s.upstream
                .strip_prefix(n.as_str())
                .is_some_and(|rest| rest.len() > 1 && rest.starts_with('/'))
        })
        .max_by_key(|(n, _)| n.len());
    Upstream::Known(found.and_then(|(n, url)| {
        let (at, repo) = repo_at(url, forge)?;
        at.eq_ignore_ascii_case(host)
            .then(|| (repo, s.upstream[n.len() + 1..].to_owned()))
    }))
}

/// (hôte, dépôt) de l'URL `url` ; un alias SSH lu seulement dans la table déjà connue, jamais par `ssh`.
pub(crate) fn repo_at(url: &str, forge: &Forge) -> Option<(String, String)> {
    let (mut at, repo) = parse_remote(url)?;
    if is_ssh(url) && public_provider(&at).is_none() {
        let known = forge
            .hosts()
            .alias(&at, true, std::time::Instant::now())
            .map(str::to_owned);
        at = known.unwrap_or(at);
    }
    Some((at, repo))
}

async fn run_jobs(ctx: &Ctx, host: &Mutex<Host>, jobs: Vec<Job>) {
    let mut st = host.lock().await;
    for job in jobs {
        round(ctx, &mut st, job).await;
    }
}

/// Lecture d'un tour : appels comptés (non-304, hors geste) et plafond vérifié avant chacun.
struct Reader<'a> {
    ctx: &'a Ctx,
    bin: PathBuf,
    cli: Cli,
    key: RepoKey,
    gesture: bool,
    priority: Priority,
    now: i64,
    pacer: &'a mut Pacer,
}

/// Corps lu ; `fresh` : pas un 304.
struct Got {
    body: Vec<u8>,
    fresh: bool,
}

impl Reader<'_> {
    fn room(&self) -> bool {
        self.gesture || self.pacer.room(self.priority, self.now)
    }

    fn call(&self, args: Vec<String>, bucket: Bucket) -> ForgeCall {
        ForgeCall {
            cli: self.cli,
            bin: self.bin.clone(),
            host: self.key.host.clone(),
            repo: None,
            args: args.into_iter().map(Into::into).collect(),
            stdin: None,
            gesture: self.gesture,
            bucket,
            intent: Intent::Read,
            include: true,
            log: false,
        }
    }

    fn count(&mut self) {
        if !self.gesture {
            self.pacer.counted(self.priority, self.now);
        }
    }

    /// `api <path>` (avec `If-None-Match` si `etag` et une réponse gardée). `None` : plafond atteint.
    async fn get(&mut self, path: &str, etag: bool) -> Result<Option<Got>, v1::Error> {
        if !self.room() {
            return Ok(None);
        }
        let host = self.key.host.clone();
        let cached = etag
            .then(|| {
                let mut etags = self.ctx.forge.etags();
                let (e, body) = etags.get(&host, path)?;
                Some((e.to_owned(), body.to_vec()))
            })
            .flatten();
        let mut args = vec!["api".to_owned(), path.to_owned()];
        if let Some((e, _)) = &cached {
            args.extend(["-H".to_owned(), format!("If-None-Match: {e}")]);
        }
        let out = self.ctx.forge.run(self.call(args, Bucket::Core)).await?;
        if out.status == 304 {
            return Ok(cached.map(|(_, body)| Got { body, fresh: false }));
        }
        self.count();
        let tag = out.headers.iter().find(|(k, _)| k == "etag");
        if let Some((_, e)) = tag.filter(|(_, e)| etag && etag_ok(e)) {
            self.ctx.forge.etags().put(&host, path, e, out.body.clone());
        }
        Ok(Some(Got {
            body: out.body,
            fresh: true,
        }))
    }

    /// `api graphql -f query=…` (lecture, réessayable). `None` : plafond atteint.
    async fn graphql(&mut self, query: &str) -> Result<Option<Vec<u8>>, v1::Error> {
        if !self.room() {
            return Ok(None);
        }
        let args = ["api", "graphql", "-f"].map(str::to_owned);
        let mut args = args.to_vec();
        args.push(format!("query={query}"));
        let out = self.ctx.forge.run(self.call(args, Bucket::Graphql)).await?;
        self.count();
        Ok(Some(out.body))
    }
}

/// ETag d'une réponse, renvoyé sur la ligne de commande : ASCII visible, 1 Kio au plus.
fn etag_ok(e: &str) -> bool {
    !e.is_empty() && e.len() <= 1024 && e.bytes().all(|b| b.is_ascii_graphic())
}

/// Ce que le tour décide pour un espace.
#[derive(Debug, Clone)]
enum Pick {
    /// Rien de su (statut pas lu, plafond) : le résumé reste.
    Keep,
    None,
    Pr(Pr),
}

/// Résultat d'un tour réussi.
#[derive(Default)]
struct Fresh {
    /// Liste relue (non-304) ou vérifications relues : ses PR vont au cache.
    write_list: bool,
    list: Vec<Pr>,
    /// PR lues à part ce tour (cache).
    extra: Vec<Pr>,
    picks: Vec<Pick>,
    /// Issue de chaque espace : `None` = rien de su.
    issues: Vec<Option<Option<v1::IssueSummary>>>,
    /// Vérifications pas relues (lecture en échec) : les PR choisies passent `stale`.
    checks_unknown: bool,
}

/// Erreur d'une lecture d'un seul espace : hors ligne ou quota arrêtent le tour ; toute autre (404, droits,
/// GraphQL) ne touche que cet espace, gardé `stale`.
fn per_space(e: v1::Error) -> Result<(), v1::Error> {
    if matches!(e.code.as_str(), "forge_offline" | "forge_rate_limited") {
        return Err(e);
    }
    tracing::warn!(code = %e.code, "lecture d'un espace en échec");
    Ok(())
}

impl Fresh {
    /// Rien d'appris pour `n` espaces.
    fn kept(n: usize) -> Fresh {
        Fresh {
            picks: vec![Pick::Keep; n],
            issues: vec![None; n],
            ..Fresh::default()
        }
    }
}

fn in_progress(m: &Memo, n: u32) -> bool {
    m.checks.get(&n).is_some_and(|c| c.0 == "pending")
}

async fn read_repo(
    r: &mut Reader<'_>,
    m: &mut Memo,
    spaces: &[Space],
    ups: &[Upstream],
) -> Result<Fresh, v1::Error> {
    let key = r.key.clone();
    let gh = r.cli == Cli::Gh;
    let path = match gh {
        true => github::list_path(&key.repo),
        false => gitlab::list_path(&key.repo),
    };
    let Some(got) = r.get(&path, true).await? else {
        return Ok(Fresh::kept(spaces.len()));
    };
    let parsed = match gh {
        true => github::parse_list(&got.body, &key.host),
        false => gitlab::parse_list(&got.body, &key.host, &key.repo),
    };
    let prs = parsed.ok_or_else(|| err("forge_failed", "unreadable review list"))?;
    let changed = m.list.as_ref() != Some(&prs);
    m.list = Some(prs.clone());
    let mut fresh = Fresh {
        write_list: got.fresh,
        ..Fresh::default()
    };
    let repo_priority = r.priority;
    for (s, up) in spaces.iter().zip(ups) {
        // Lectures d'un espace : à la priorité de l'espace (la sélection du dépôt ne les exempte pas).
        r.priority = repo_priority.max(s.priority);
        let pick = match pick(r, m, &prs, s, up, &mut fresh.extra).await {
            Ok(p) => p,
            Err(e) => {
                per_space(e)?;
                Pick::Keep
            }
        };
        fresh.picks.push(pick);
    }
    r.priority = repo_priority;
    // Vérifications : PR ouvertes choisies, et fusionnées dont les vérifications tournent encore.
    let mut numbers: Vec<u32> = fresh
        .picks
        .iter()
        .filter_map(|p| match p {
            Pick::Pr(p) if p.open() || in_progress(m, p.number) => Some(p.number),
            _ => None,
        })
        .collect();
    numbers.sort_unstable();
    numbers.dedup();
    let unknown = numbers.iter().any(|n| !m.checks.contains_key(n));
    let known = numbers.iter().filter_map(|n| m.checks.get(n)).map(|c| &c.0);
    if !numbers.is_empty() && needs_graphql(changed || unknown, m.owed, known) {
        match checks(r, m, &numbers).await {
            Ok(done) => {
                m.owed = !done;
                fresh.write_list = true;
            }
            Err(e) => {
                per_space(e)?;
                m.owed = true;
                fresh.checks_unknown = true;
            }
        }
    }
    for s in spaces {
        r.priority = repo_priority.max(s.priority);
        let issue = match s.linked_issue {
            None => Some(None),
            Some(n) => {
                let path = match gh {
                    true => github::issue_path(&key.repo, n),
                    false => gitlab::issue_path(&key.repo, n),
                };
                let got = match r.get(&path, true).await {
                    Ok(got) => got,
                    Err(e) => {
                        per_space(e)?;
                        None
                    }
                };
                match got {
                    None => None,
                    Some(got) => Some(match gh {
                        true => github::parse_issue(&got.body, &key.host, r.now),
                        false => gitlab::parse_issue(&got.body, &key.host, r.now),
                    }),
                }
            }
        };
        fresh.issues.push(issue);
    }
    r.priority = repo_priority;
    fresh.list = prs;
    Ok(fresh)
}

/// La PR d'un espace : liée ou par branche dans la liste ; liée hors liste, lue à part (une fois finie,
/// gardée) ; sortie de la liste, relue par son numéro seulement sous le même dépôt et le même amont, et
/// gardée seulement si elle est encore celle de la branche ; sinon cherchée parmi les fermées toutes les
/// 15 min.
async fn pick(
    r: &mut Reader<'_>,
    m: &mut Memo,
    prs: &[Pr],
    s: &Space,
    up: &Upstream,
    extra: &mut Vec<Pr>,
) -> Result<Pick, v1::Error> {
    let picked = choose(r, m, prs, s, up, extra).await?;
    match (&picked, up) {
        (Pick::Keep, _) => {}
        (Pick::Pr(_), Upstream::Known(Some((repo, branch)))) => {
            let ident = (repo.to_ascii_lowercase(), branch.clone());
            m.owner.insert(s.id.clone(), ident);
        }
        _ => {
            m.owner.remove(&s.id);
        }
    }
    Ok(picked)
}

async fn choose(
    r: &mut Reader<'_>,
    m: &mut Memo,
    prs: &[Pr],
    s: &Space,
    up: &Upstream,
    extra: &mut Vec<Pr>,
) -> Result<Pick, v1::Error> {
    if let Some(p) = link(prs, up, s.linked_review) {
        return Ok(Pick::Pr(p.clone()));
    }
    // Lien explicite : il a autorité, quelle que soit la branche.
    if let Some(n) = s.linked_review {
        return Ok(by_number(r, m, n, extra)
            .await?
            .map_or(Pick::Keep, Pick::Pr));
    }
    let Upstream::Known(up) = up else {
        return Ok(Pick::Keep);
    };
    let Some((repo, branch)) = up else {
        return Ok(Pick::None);
    };
    let ident = (repo.to_ascii_lowercase(), branch.clone());
    let mine = |p: &Pr| p.head_branch == *branch && !p.fork(repo);
    let prev = r.ctx.projects.reviewed(&s.id).review;
    let left = prev
        .filter(|p| matches!(p.state.as_str(), "open" | "draft"))
        .map(|p| p.number)
        .filter(|_| m.owner.get(&s.id) == Some(&ident));
    if let Some(n) = left {
        match by_number(r, m, n, extra).await? {
            None => return Ok(Pick::Keep),
            Some(p) if mine(&p) => return Ok(Pick::Pr(p)),
            Some(_) => {}
        }
    }
    if let Some((next, found)) = m.closed.get(&ident)
        && r.now < *next
    {
        return Ok(found.clone().filter(mine).map_or(Pick::None, Pick::Pr));
    }
    let key = r.key.clone();
    let path = match r.cli {
        Cli::Gh => {
            let owner = repo.split_once('/').map_or(repo.as_str(), |(o, _)| o);
            github::closed_path(&key.repo, owner, branch)
        }
        Cli::Glab => gitlab::closed_path(&key.repo, branch),
    };
    let Some(got) = r.get(&path, false).await? else {
        return Ok(Pick::Keep);
    };
    let parsed = match r.cli {
        Cli::Gh => github::parse_list(&got.body, &key.host),
        Cli::Glab => gitlab::parse_list(&got.body, &key.host, &key.repo),
    };
    let found = parsed
        .unwrap_or_default()
        .into_iter()
        .find(|p| !p.open() && mine(p));
    m.closed
        .insert(ident, (r.now + CLOSED_EVERY_MS, found.clone()));
    if let Some(p) = &found {
        extra.push(p.clone());
    }
    Ok(found.map_or(Pick::None, Pick::Pr))
}

/// La PR `n` du dépôt : gardée si finie (vérifications finies), sinon relue à part. `None` : plafond.
async fn by_number(
    r: &mut Reader<'_>,
    m: &mut Memo,
    n: u32,
    extra: &mut Vec<Pr>,
) -> Result<Option<Pr>, v1::Error> {
    let done = m.single.get(&n).filter(|p| !p.open() && !in_progress(m, n));
    if let Some(p) = done {
        return Ok(Some(p.clone()));
    }
    let Some(p) = single(r, m, n).await? else {
        return Ok(None);
    };
    m.single.insert(n, p.clone());
    extra.push(p.clone());
    Ok(Some(p))
}

/// Une PR lue à part (`pulls/N`, `merge_requests/:iid` avec son pipeline). `None` : plafond.
async fn single(r: &mut Reader<'_>, m: &mut Memo, n: u32) -> Result<Option<Pr>, v1::Error> {
    let key = r.key.clone();
    match r.cli {
        Cli::Gh => {
            let got = r.get(&github::pull_path(&key.repo, n), false).await?;
            Ok(got.and_then(|g| github::parse_pull(&g.body, &key.host)))
        }
        Cli::Glab => {
            let got = r.get(&gitlab::mr_path(&key.repo, n), false).await?;
            let Some((p, checks)) =
                got.and_then(|g| gitlab::parse_mr(&g.body, &key.host, &key.repo))
            else {
                return Ok(None);
            };
            let decision = m.checks.get(&n).map(|c| c.1.clone()).unwrap_or_default();
            m.checks.insert(n, (checks, decision));
            Ok(Some(p))
        }
    }
}

/// Vérifications et décision des PR `numbers`. Faux : plafond atteint avant la fin (dues au tour suivant).
async fn checks(r: &mut Reader<'_>, m: &mut Memo, numbers: &[u32]) -> Result<bool, v1::Error> {
    let key = r.key.clone();
    if r.cli == Cli::Gh {
        let Some(q) = github::graphql_query(&key.repo, numbers) else {
            return Ok(true);
        };
        let Some(body) = r.graphql(&q).await? else {
            return Ok(false);
        };
        m.checks.extend(github::parse_graphql(&body, numbers));
        // Alias absent ou `null` : connu (`none`), jamais payé de nouveau à chaque tour calme.
        for n in numbers {
            m.checks
                .entry(*n)
                .or_insert_with(|| ("none".to_owned(), String::new()));
        }
        return Ok(true);
    }
    // ponytail: la sélection n'est jamais repoussée par le plafond, donc hors geste une seule MR liée par
    // tour (ses deux lectures tiennent dans la part réservée), à tour de rôle ; les autres restent dues.
    // Plusieurs par tour si un jour le plafond de l'hôte se partage autrement.
    let one = !r.gesture && r.priority == Priority::Selected && numbers.len() > 1;
    let start = if one { m.turn % numbers.len() } else { 0 };
    let take = if one { 1 } else { numbers.len() };
    m.turn = m.turn.wrapping_add(take);
    let turn: Vec<u32> = numbers
        .iter()
        .cycle()
        .skip(start)
        .take(take)
        .copied()
        .collect();
    for n in turn {
        if single(r, m, n).await?.is_none() {
            return Ok(false);
        }
        let Some(got) = r.get(&gitlab::approvals_path(&key.repo, n), false).await? else {
            return Ok(false);
        };
        if let Some(c) = m.checks.get_mut(&n) {
            c.1 = gitlab::parse_approvals(&got.body);
        }
    }
    Ok(!one)
}

/// Un tour du dépôt `job.repo` : lecture, puis cache, résumés et événements ; échec réseau ou quota :
/// résumés gardés, `stale`. État de l'hôte reporté sur `Project.forge`.
async fn round(ctx: &Ctx, st: &mut Host, job: Job) {
    let Job { repo, gesture, now } = job;
    let priority = repo.priority();
    let ups = upstreams(ctx, &repo).await;
    let Host { pacer, repos } = st;
    let memo = repos.entry(repo.key.clone()).or_default();
    // Plafond atteint : repoussé ; rien de lu, résumés `stale` (et vérifiés contre l'identité actuelle).
    if !gesture && !pacer.room(priority, now) {
        let kept = Fresh::kept(repo.spaces.len());
        apply(ctx, &repo, memo, kept, &ups, now).await;
        return;
    }
    pacer.polled(&repo.key, now);
    let cli = cli_of(&repo.key.provider);
    // Sans CLI : rien de lu, résumés `stale` (jamais frais indéfiniment).
    let Some(bin) = ctx.bins[at(cli)].clone() else {
        let kept = Fresh::kept(repo.spaces.len());
        apply(ctx, &repo, memo, kept, &ups, now).await;
        return;
    };
    let mut places = repo.checkouts.clone();
    places.extend(
        repo.spaces
            .iter()
            .map(|s| (s.root.clone(), s.checkout_id.clone())),
    );
    if !net_allowed(&ctx.projects, places).await {
        let kept = Fresh::kept(repo.spaces.len());
        apply(ctx, &repo, memo, kept, &ups, now).await;
        return;
    }
    let mut reader = Reader {
        ctx,
        bin,
        cli,
        key: repo.key.clone(),
        gesture,
        priority,
        now,
        pacer,
    };
    match read_repo(&mut reader, memo, &repo.spaces, &ups).await {
        Ok(fresh) => apply(ctx, &repo, memo, fresh, &ups, now).await,
        Err(e) => {
            tracing::warn!(host = %repo.key.host, code = %e.code, "lecture d'hébergeur en échec");
            // Tout échec du tour : résumés gardés s'ils tiennent encore, `stale` (jamais frais).
            let kept = Fresh::kept(repo.spaces.len());
            apply(ctx, &repo, memo, kept, &ups, now).await;
        }
    }
    overlay_state(ctx, &repo, now);
}

/// Amont de chaque espace du dépôt (distants lus en local, jamais `ssh`).
async fn upstreams(ctx: &Ctx, repo: &Repo) -> Vec<Upstream> {
    let mut remotes: HashMap<PathBuf, Vec<(String, String)>> = HashMap::new();
    for s in &repo.spaces {
        if !remotes.contains_key(&s.root) {
            let urls = git::remote_urls(&s.root).await.unwrap_or_default();
            remotes.insert(s.root.clone(), urls);
        }
    }
    repo.spaces
        .iter()
        .map(|s| {
            let summary = ctx.projects.scm.summary(&s.id);
            upstream_of(summary, &remotes[&s.root], ctx.forge, &repo.key.host)
        })
        .collect()
}

/// Chaque emplacement du dépôt relevé avant tout appel (SPEC BOUNDARY) : un relevé en échec, ou un
/// emplacement à approuver qui ne l'est pas, et le tour ne fait aucun appel. Un emplacement jamais relevé
/// n'est donc jamais tenu pour approuvé.
/// Aussi la page de PR (`review`), pour les emplacements de son projet.
pub(crate) async fn net_allowed(
    projects: &Projects,
    places: impl IntoIterator<Item = (PathBuf, String)>,
) -> bool {
    net_check(projects, places).await.is_ok()
}

/// [`net_allowed`] avec sa raison : `git_trust_required` pour un emplacement à approuver, sinon le code
/// de la lecture de l'emplacement (dépôt disparu, git absent).
pub(crate) async fn net_check(
    projects: &Projects,
    places: impl IntoIterator<Item = (PathBuf, String)>,
) -> Result<(), v1::Error> {
    let mut seen = HashSet::new();
    for (root, checkout) in places {
        if !seen.insert(root.clone()) {
            continue;
        }
        // Emplacement à approuver (crochets ou clé exécutable) et non approuvé : jamais interrogé, clé de
        // transport ou non (SPEC BOUNDARY) ; rien à approuver : interrogé (comme `gesture_guard`).
        let r = read_location(projects, root, checkout, Queue::Background).await?;
        if !r.approved && !r.classified.is_empty() {
            return Err(super::review::trust_required());
        }
    }
    Ok(())
}

/// `Project.forge.state` des projets du dépôt d'après l'hôte : `rate_limited` (disjoncteur), `offline`
/// (recul), sinon un état d'hôte passé redevient `ok` (un appel vient de réussir).
fn overlay_state(ctx: &Ctx, repo: &Repo, now: i64) {
    let (breaker, offline) = ctx
        .forge
        .budget(&repo.key.host, |b| (b.breaker_open(now), b.is_offline()));
    for p in &repo.projects {
        let Some(mut f) = ctx.projects.forge_of(p) else {
            continue;
        };
        f.state = match (breaker, offline) {
            (true, _) => "rate_limited".into(),
            (false, true) => "offline".into(),
            _ if matches!(
                f.state.as_str(),
                "offline" | "rate_limited" | "git_trust_required"
            ) =>
            {
                "ok".into()
            }
            _ => f.state,
        };
        ctx.projects.set_forge(p, Some(f));
    }
}

/// Résumé d'une PR pour l'instantané et `review_cache`.
fn summary(key: &RepoKey, p: &Pr, m: &Memo, fetched_at: i64) -> v1::ReviewSummary {
    let (checks, decision) = m
        .checks
        .get(&p.number)
        .cloned()
        .unwrap_or_else(|| ("none".to_owned(), String::new()));
    v1::ReviewSummary {
        provider: key.provider.clone(),
        number: p.number,
        title: p.title.clone(),
        state: p.state.clone(),
        checks,
        decision,
        url: p.url.clone(),
        fetched_at,
        stale: false,
        head_branch: p.head_branch.clone(),
        fork: p.fork(&key.repo),
        head_sha: p.head_sha.clone(),
    }
}

/// `summary_json` de `review_cache` : les clés que lit `summary_of`, `state` compris (`cache_open`).
fn summary_json(s: &v1::ReviewSummary) -> String {
    serde_json::json!({
        "provider": s.provider, "number": s.number, "title": s.title, "state": s.state,
        "checks": s.checks, "decision": s.decision, "url": s.url, "fetched_at": s.fetched_at,
        "stale": s.stale, "head_branch": s.head_branch, "fork": s.fork, "head_sha": s.head_sha,
    })
    .to_string()
}

pub(crate) fn cache_row(key: &RepoKey, p: &Pr, s: &v1::ReviewSummary) -> CacheRow {
    CacheRow {
        provider: key.provider.clone(),
        host: key.host.clone(),
        repo: key.repo.clone(),
        number: p.number,
        head_branch: p.head_branch.clone(),
        head_sha: p.head_sha.clone(),
        summary_json: summary_json(s),
        etag: None,
        fetched_at: s.fetched_at,
    }
}

/// Le résumé `r` d'une PR tient encore pour l'espace `s` : PR de ce dépôt (`url`), et son lien, sinon la
/// branche et le dépôt de tête de l'amont actuel (un fork : sous le même amont qu'au choix, `m.owner`).
/// Amont inconnu ou absent : ne tient pas.
fn holds(key: &RepoKey, r: &v1::ReviewSummary, s: &Space, up: &Upstream, m: &Memo) -> bool {
    if !of_repo(key, &r.url) {
        return false;
    }
    if let Some(n) = s.linked_review {
        return r.number == n;
    }
    let Upstream::Known(Some((repo, branch))) = up else {
        return false;
    };
    let ident = (repo.to_ascii_lowercase(), branch.clone());
    r.head_branch == *branch
        && match repo.eq_ignore_ascii_case(&key.repo) {
            true => !r.fork,
            false => r.fork && m.owner.get(&s.id) == Some(&ident),
        }
}

/// `url` (déjà passée par `https`) est une page du dépôt `key`.
fn of_repo(key: &RepoKey, url: &str) -> bool {
    let base = format!("https://{}/{}/", key.host, key.repo).to_ascii_lowercase();
    url.to_ascii_lowercase().starts_with(&base)
}

/// Résumé gardé sans lecture : seulement s'il tient encore, et `stale`.
fn kept_review(
    key: &RepoKey,
    cur: Option<v1::ReviewSummary>,
    s: &Space,
    up: &Upstream,
    m: &Memo,
) -> Option<v1::ReviewSummary> {
    let mut r = cur.filter(|r| holds(key, r, s, up, m))?;
    r.stale = true;
    Some(r)
}

/// Issue gardée sans lecture : celle du lien, de ce dépôt, `stale`.
fn kept_issue(key: &RepoKey, cur: Option<v1::IssueSummary>, s: &Space) -> Option<v1::IssueSummary> {
    let mut i = cur.filter(|i| Some(i.number) == s.linked_issue && of_repo(key, &i.url))?;
    i.stale = true;
    Some(i)
}

async fn apply(ctx: &Ctx, repo: &Repo, m: &Memo, fresh: Fresh, ups: &[Upstream], now: i64) {
    let key = &repo.key;
    let mut rows: Vec<CacheRow> = Vec::new();
    if fresh.write_list {
        rows.extend(
            fresh
                .list
                .iter()
                .map(|p| cache_row(key, p, &summary(key, p, m, now))),
        );
    }
    rows.extend(
        fresh
            .extra
            .iter()
            .map(|p| cache_row(key, p, &summary(key, p, m, now))),
    );
    // Liste relue vide : ses PR ouvertes en cache passent quand même à « inconnu ».
    if !rows.is_empty() || fresh.write_list {
        // Écriture de fond : sous la barrière, refusée dès l'arrêt.
        let Ok(_entered) = ctx.writes.enter().await else {
            return;
        };
        let db = ctx.projects.db();
        // Ouvertes en cache, absentes de la liste relue et pas relues à part : état inconnu (jamais
        // « fusionné » sans lecture).
        let open = db
            .cache_open(&key.provider, &key.host, &key.repo)
            .unwrap_or_default();
        let before = open_view(&open);
        let gone = open
            .into_iter()
            .filter(|row| fresh.write_list && !rows.iter().any(|r| r.number == row.number));
        let gone: Vec<CacheRow> = gone
            .filter_map(|mut row| {
                let mut s = summary_of(&row.summary_json)?;
                s.state = String::new();
                s.stale = true;
                row.summary_json = summary_json(&s);
                Some(row)
            })
            .collect();
        for row in rows.iter().chain(&gone) {
            if let Err(e) = db.cache_put(row).map_err(db_err) {
                tracing::warn!(code = %e.code, "review_cache non écrit");
                break;
            }
        }
        // PR ouvertes du dépôt changées (une branche sans espace comprise) : chaque emplacement le dit,
        // le graphe ouvert relit le cache (J5d T12 tour 1) ; inchangées, rien.
        let after = db.cache_open(&key.provider, &key.host, &key.repo);
        drop(db);
        if after.is_ok_and(|after| open_view(&after) != before) {
            let mut seen = HashSet::new();
            for (_, checkout) in &repo.checkouts {
                if seen.insert(checkout) {
                    ctx.projects
                        .publish(v1::event::Kind::GitChanged(v1::GitChanged {
                            checkout_id: checkout.clone(),
                            kinds: vec!["review".into()],
                            ..Default::default()
                        }));
                }
            }
        }
    }
    let spaces = repo.spaces.iter().zip(ups);
    for ((s, up), (pick, issue)) in spaces.zip(fresh.picks.into_iter().zip(fresh.issues)) {
        let mut cur = ctx.projects.reviewed(&s.id);
        cur.review = match pick {
            Pick::Keep => kept_review(key, cur.review, s, up, m),
            Pick::None => None,
            Pick::Pr(p) => Some(v1::ReviewSummary {
                stale: fresh.checks_unknown,
                ..summary(key, &p, m, now)
            }),
        };
        cur.issue = match issue {
            Some(issue) => issue,
            None => kept_issue(key, cur.issue, s),
        };
        set_reviewed(&ctx.projects, &s.id, &s.checkout_id, cur);
    }
}

/// Ce que le graphe montre des PR ouvertes en cache (numéro, branche, état, titre, fork) : `fetched_at`
/// change à chaque tour sans rien changer à l'écran.
fn open_view(rows: &[CacheRow]) -> Vec<(u32, String, String, String, bool)> {
    rows.iter()
        .map(|row| {
            let s = summary_of(&row.summary_json).unwrap_or_default();
            (row.number, s.head_branch, s.state, s.title, s.fork)
        })
        .collect()
}

/// Retient la PR et l'issue de l'espace ; un genre par événement (un client `git.v1` seul ne perd jamais
/// un autre genre).
fn set_reviewed(projects: &Projects, workspace_id: &str, checkout_id: &str, cur: Reviewed) {
    let (checks, review) = projects.set_reviewed(workspace_id, cur);
    for (changed, kind) in [(checks, "checks"), (review, "review")] {
        if changed {
            projects.publish(v1::event::Kind::GitChanged(v1::GitChanged {
                workspace_id: workspace_id.to_owned(),
                checkout_id: checkout_id.to_owned(),
                kinds: vec![kind.to_owned()],
            }));
        }
    }
}

/// `ForgeRefresh` : relit le dépôt de l'espace ou du projet aussitôt, sans attendre (`Empty`). Hébergeur
/// pas encore détecté : détection de fond (git seul) puis la demande, dans une tâche ; jamais oubliée.
pub(crate) fn refresh(
    projects: &Arc<Projects>,
    terminals: &Arc<Terminals>,
    r: &v1::ForgeRefresh,
) -> Result<(), v1::Error> {
    let project = if !r.workspace_id.is_empty() {
        let (workspaces, checkouts) = {
            let db = projects.db();
            (
                db.workspaces().map_err(db_err)?,
                db.checkouts().map_err(db_err)?,
            )
        };
        let ws = workspaces.into_iter().find(|w| w.id == r.workspace_id);
        let ws = ws.ok_or_else(|| err("unknown_workspace", "no such workspace"))?;
        let c = checkouts
            .into_iter()
            .find(|c| Some(&c.id) == ws.checkout_id.as_ref());
        c.ok_or_else(|| err("unknown_workspace", "workspace without project"))?
            .project_id
    } else if !r.project_id.is_empty() {
        let known = projects.db().projects().map_err(db_err)?;
        if !known.iter().any(|p| p.id == r.project_id) {
            return Err(err("unknown_project", "no such project"));
        }
        r.project_id.clone()
    } else {
        return Err(err(
            "invalid_argument",
            "workspace_id or project_id required",
        ));
    };
    if projects.forge_of(&project).is_some() {
        super::exec::forge().refresh_project(&project);
        return Ok(());
    }
    let (projects, terminals) = (projects.clone(), terminals.clone());
    tokio::spawn(async move {
        let found = super::detect_project(&projects, &terminals, &project, false).await;
        if matches!(found, Ok(Some(_))) {
            super::exec::forge().refresh_project(&project);
        }
    });
    Ok(())
}

/// La cadence, jusqu'à l'arrêt (tâche arrêtée à l'étape 4 ; un `gh` en vol n'est jamais tué).
pub(crate) fn spawn(
    projects: Arc<Projects>,
    terminals: Arc<Terminals>,
    writes: WriteGate,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(supervise(RESTART, move || {
        run(projects.clone(), terminals.clone(), writes.clone())
    }))
}

/// Premier délai avant de relancer une cadence qui a paniqué ; doublé à chaque panique jusqu'à
/// `RESTART_MAX` (une relance repart d'un plafond vide : une panique répétée ne doit pas lancer une vague
/// de lectures toutes les 5 s), remis au premier après une vie plus longue que `RESTART_MAX`.
const RESTART: Duration = Duration::from_secs(5);
const RESTART_MAX: Duration = Duration::from_secs(300);

/// Lance `make()` et le relance après un délai croissant s'il panique (journalisé) ; une fin normale (canal
/// fermé) arrête. Annulé (arrêt du démon), la tâche en cours l'est aussi (`JoinSet` rendu).
async fn supervise<F, Fut>(first: Duration, mut make: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    let mut pause = first;
    loop {
        let started = tokio::time::Instant::now();
        let mut task = JoinSet::new();
        task.spawn(make());
        match task.join_next().await {
            Some(Err(e)) if e.is_panic() => {
                if started.elapsed() > RESTART_MAX {
                    pause = first;
                }
                tracing::error!(
                    pause_s = pause.as_secs(),
                    "cadence des hébergeurs : panique, relancée"
                );
                tokio::time::sleep(pause).await;
                pause = (pause * 2).min(RESTART_MAX);
            }
            _ => return,
        }
    }
}

async fn run(projects: Arc<Projects>, terminals: Arc<Terminals>, writes: WriteGate) {
    {
        let forge = super::exec::forge();
        let mut events = projects.events();
        let mut poller = Poller::new(forge, projects, writes);
        let mut running: JoinSet<()> = JoinSet::new();
        // Hôte de chaque tour en cours : libéré à sa fin, panique comprise.
        let mut busy: HashMap<tokio::task::Id, String> = HashMap::new();
        loop {
            for cli in [Cli::Gh, Cli::Glab] {
                poller.ctx.bins[at(cli)] = locate(cli, &terminals).await;
            }
            let now = forge.now();
            let live = terminals.live_by_workspace();
            for (name, host, jobs) in poller.plan(now, &live).await {
                if !busy.values().any(|h| *h == name) {
                    let ctx = poller.ctx.clone();
                    let task = running.spawn(async move { run_jobs(&ctx, &host, jobs).await });
                    busy.insert(task.id(), name);
                }
            }
            let sleep = poller
                .next_due(now)
                .map(|t| Duration::from_millis(u64::try_from(t.saturating_sub(now)).unwrap_or(0)))
                .unwrap_or(SLEEP_MAX)
                .min(SLEEP_MAX);
            tokio::select! {
                () = tokio::time::sleep(sleep) => {}
                () = forge.wake.notified() => {}
                open = projects_changed(&mut events) => if !open { return },
                Some(done) = running.join_next_with_id(), if !running.is_empty() => {
                    if let Err(e) = &done && e.is_panic() {
                        tracing::error!("tour d'hébergeur : panique");
                    }
                    let id = done.map_or_else(|e| e.id(), |(id, ())| id);
                    busy.remove(&id);
                }
            }
        }
    }
}

/// Attend un `ProjectsChanged` (ou des événements perdus) ; faux : canal fermé.
async fn projects_changed(events: &mut broadcast::Receiver<v1::Event>) -> bool {
    loop {
        match events.recv().await {
            Ok(v1::Event {
                kind: Some(v1::event::Kind::ProjectsChanged(_)),
            })
            | Err(broadcast::error::RecvError::Lagged(_)) => return true,
            Err(broadcast::error::RecvError::Closed) => return false,
            Ok(_) => {}
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
