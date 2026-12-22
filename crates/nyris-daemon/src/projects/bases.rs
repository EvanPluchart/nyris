//! Base des nouveaux espaces : détection, résolution et recherche des références.
//!
//! Ordre de détection d'Orca (MIT, commit `aa011193`, `src/shared/git/refs/git-default-base-ref.ts`), code
//! écrit pour Nyris.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use nyris_protocol::v1;

use super::config::checkout_kind;
use super::git::{self, Mode};
use super::operations::OpCtx;
use super::{err, lock};

/// Durée de vie d'une base détectée.
const DETECT_TTL: Duration = Duration::from_secs(5 * 60);
/// Résultats rendus par `search`.
const MAX_RESULTS: usize = 25;

/// Bases détectées, par racine, avec leur échéance.
static DETECTED: LazyLock<Mutex<HashMap<PathBuf, (Instant, String)>>> =
    LazyLock::new(Mutex::default);

/// Branche locale ou distante.
pub(crate) struct Branch {
    /// `feat/x` ou `origin/feat/x`.
    pub name: String,
    /// Sans le nom du distant : `feat/x`.
    pub branch: String,
    pub remote: bool,
    /// Le distant est configuré (faux : distant retiré dont les références restent, ou branche locale).
    configured: bool,
}

/// Distants qui ont une URL. Pas `git remote` : il invente `origin` dès qu'un `remote.origin.prune` est
/// réglé globalement.
async fn remotes(root: &Path) -> Result<Vec<String>, v1::Error> {
    let args = [
        "config",
        "--name-only",
        "--get-regexp",
        r"^remote\..*\.url$",
    ];
    let out = match git::git(root, &args, &[], Mode::Read).await {
        Ok(out) => out,
        // Aucune clé trouvée.
        Err(e) if e.code == "git_failed" => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let name = |key: &str| {
        Some(
            key.strip_prefix("remote.")?
                .strip_suffix(".url")?
                .to_owned(),
        )
    };
    Ok(out.lines().filter_map(name).collect())
}

/// Branches de `root`, dans l'ordre `sort` (option de `for-each-ref`), sans les `<distant>/HEAD`. Le nom
/// d'un distant peut contenir `/` : le plus long qui convient gagne ; inconnu, il s'arrête au premier `/`.
pub(crate) async fn branches(root: &Path, sort: &str) -> Result<Vec<Branch>, v1::Error> {
    let remotes = remotes(root).await?;
    let args = [
        "for-each-ref",
        "--format=%(refname)",
        sort,
        "refs/heads",
        "refs/remotes",
    ];
    let out = git::git(root, &args, &[], Mode::Read).await?;
    let parse = |r: &str| {
        if let Some(name) = r.strip_prefix("refs/heads/") {
            return Some(Branch {
                name: name.into(),
                branch: name.into(),
                remote: false,
                configured: false,
            });
        }
        let name = r.strip_prefix("refs/remotes/")?;
        let known = remotes
            .iter()
            .filter_map(|r| name.strip_prefix(r.as_str())?.strip_prefix('/'))
            .min_by_key(|b| b.len());
        let branch = known.or_else(|| Some(name.split_once('/')?.1))?;
        (branch != "HEAD").then(|| Branch {
            name: name.into(),
            branch: branch.into(),
            remote: true,
            configured: known.is_some(),
        })
    };
    Ok(out.lines().filter_map(parse).collect())
}

/// Base par défaut du dépôt `root` (le checkout principal), gardée 5 min ; vide si rien ne convient.
pub(crate) async fn detect(root: &Path) -> String {
    let cached = lock(&DETECTED).get(root).cloned();
    if let Some((until, base)) = cached
        && Instant::now() < until
    {
        return base;
    }
    let base = detect_now(root).await.unwrap_or_default();
    // Rien trouvé, ou git en échec : redemandé la fois suivante.
    if !base.is_empty() {
        let entry = (Instant::now() + DETECT_TTL, base.clone());
        lock(&DETECTED).insert(root.to_path_buf(), entry);
    }
    base
}

async fn detect_now(root: &Path) -> Result<String, v1::Error> {
    const HEAD: &str = "refs/remotes/origin/HEAD";
    const PROBES: [(&str, &str); 4] = [
        ("refs/remotes/origin/main", "origin/main"),
        ("refs/remotes/origin/master", "origin/master"),
        ("refs/heads/main", "main"),
        ("refs/heads/master", "master"),
    ];
    let mut args = vec!["for-each-ref", "--format=%(refname) %(symref)", HEAD];
    args.extend(PROBES.map(|(r, _)| r));
    let out = git::git(root, &args, &[], Mode::Read).await?;
    // Un motif rend aussi ce qui est au-dessous (`main/x`) : comparé exactement. Un `origin/HEAD` dont la
    // cible a disparu n'est pas listé.
    let found: HashMap<&str, &str> = out.lines().filter_map(|l| l.split_once(' ')).collect();
    let target = found
        .get(HEAD)
        .and_then(|t| t.strip_prefix("refs/remotes/"));
    let probe = || PROBES.iter().find(|(r, _)| found.contains_key(r));
    if let Some(base) = target.or_else(|| Some(probe()?.1)) {
        return Ok(base.into());
    }
    if !remotes(root).await?.is_empty() {
        return Ok(String::new());
    }
    for args in [
        &["config", "--get", "init.defaultBranch"][..],
        &["symbolic-ref", "--quiet", "HEAD"],
    ] {
        let Ok(out) = git::git(root, args, &[], Mode::Read).await else {
            continue;
        };
        let branch = out.trim_end();
        let branch = branch.strip_prefix("refs/heads/").unwrap_or(branch);
        if is_commit(root, &format!("refs/heads/{branch}")).await? {
            return Ok(branch.into());
        }
    }
    Ok(String::new())
}

/// `rev` désigne un commit de `root`. Jamais lu comme une option, ni comme une exclusion (`^main`).
async fn is_commit(root: &Path, rev: &str) -> Result<bool, v1::Error> {
    if rev.starts_with(['-', '^']) {
        return Ok(false);
    }
    let rev = format!("{rev}^{{commit}}");
    let args = ["rev-parse", "--verify", "--quiet", &rev];
    match git::git(root, &args, &[], Mode::Read).await {
        Ok(_) => Ok(true),
        Err(e) if e.code == "git_failed" => Ok(false),
        Err(e) => Err(e),
    }
}

/// Base d'un nouvel espace : `explicit` (inconnue : `invalid_argument`), sinon celle de l'emplacement si
/// elle existe encore, sinon la base détectée (aucune : `invalid_argument`).
pub(crate) async fn resolve(
    root: &Path,
    explicit: &str,
    checkout_base: Option<&str>,
) -> Result<String, v1::Error> {
    let explicit = explicit.trim();
    if !explicit.is_empty() {
        return match is_commit(root, explicit).await? {
            true => Ok(explicit.into()),
            false => Err(err(
                "invalid_argument",
                format!("unknown base {explicit:?}"),
            )),
        };
    }
    if let Some(base) = checkout_base
        && is_commit(root, base).await?
    {
        return Ok(base.into());
    }
    match detect(root).await {
        base if base.is_empty() => Err(err("invalid_argument", "no default base branch found")),
        base => Ok(base),
    }
}

/// Branche existante choisie pour un espace.
#[derive(Debug, PartialEq)]
pub(crate) struct ExistingBranch {
    /// Branche locale à extraire, ou à créer si `track` est donné. Ne commence jamais par `-`.
    pub branch: String,
    /// `refs/remotes/<distant>/<b>` à suivre : la branche locale n'existe pas encore.
    #[allow(dead_code)] // ponytail: lu par la tâche 5
    pub track: Option<String>,
}

/// Branche désignée par `name`, tel que `search` le rend : la branche locale de ce nom exact, sinon
/// `<distant>/<b>` (distant configuré). Inconnu, ou `-…` : `invalid_argument`. `name` est cherché dans la
/// liste des branches, jamais passé à git.
pub(crate) async fn existing_branch(root: &Path, name: &str) -> Result<ExistingBranch, v1::Error> {
    let name = name.trim();
    let branches = branches(root, "--sort=refname").await?;
    let local = |b: &str| branches.iter().any(|r| !r.remote && r.name == b);
    let found = if local(name) {
        Some((name, None))
    } else {
        branches
            .iter()
            .find(|r| r.configured && r.name == name)
            .map(|r| {
                let track = (!local(&r.branch)).then(|| format!("refs/remotes/{name}"));
                (r.branch.as_str(), track)
            })
    };
    match found {
        Some((branch, track)) if !branch.starts_with('-') => Ok(ExistingBranch {
            branch: branch.into(),
            track,
        }),
        _ => Err(err("invalid_argument", format!("unknown branch {name:?}"))),
    }
}

/// Branches locales et distantes dont le nom contient `query` (casse et `*?[]\` ignorés), la base par
/// défaut en tête puis les plus récentes, 25 au plus. Projet dossier : aucune.
pub(crate) async fn search(
    ctx: &OpCtx,
    req: v1::RefSearch,
) -> Result<v1::response::Result, v1::Error> {
    let (checkout, folder) = checkout_kind(&ctx.projects.db(), &req.project_id)?;
    let mut refs = Vec::new();
    if !folder {
        let root = Path::new(&checkout.path);
        let query = req.query.replace(['*', '?', '[', ']', '\\'], "");
        let query = query.trim().to_lowercase();
        let base = detect(root).await;
        refs = branches(root, "--sort=-committerdate")
            .await?
            .into_iter()
            .filter(|b| b.name.to_lowercase().contains(&query))
            .map(|b| v1::Ref {
                is_default: b.name == base,
                name: b.name,
                remote: b.remote,
            })
            .collect();
        refs.sort_by_key(|r| !r.is_default);
        refs.truncate(MAX_RESULTS);
    }
    Ok(v1::response::Result::RefList(v1::RefList { refs }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::create::tests::{ctx, project};
    use crate::projects::test_git::{isolated_env, repo, sh_git};

    /// Clone `<dir>/<name>` de `<dir>/repo`.
    fn clone(dir: &Path, name: &str) -> PathBuf {
        sh_git(dir, &["clone", "-q", "repo", name]);
        dir.join(name)
    }

    #[tokio::test]
    async fn detect_order() {
        let dir = tempfile::tempdir().unwrap();
        let origin = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        sh_git(&origin, &["checkout", "-q", "-b", "develop"]);
        let clone = clone(dir.path(), "clone");
        let is = async |want: &str| assert_eq!(detect_now(&clone).await.unwrap(), want);
        let head = "refs/remotes/origin/HEAD";
        is("origin/develop").await;
        // `origin/HEAD` cassé, puis absent.
        sh_git(&clone, &["symbolic-ref", head, "refs/remotes/origin/gone"]);
        is("origin/main").await;
        sh_git(&clone, &["symbolic-ref", "--delete", head]);
        is("origin/main").await;
        sh_git(&clone, &["branch", "main"]);
        sh_git(&clone, &["branch", "master"]);
        sh_git(
            &clone,
            &["update-ref", "refs/remotes/origin/master", "HEAD"],
        );
        sh_git(&clone, &["update-ref", "-d", "refs/remotes/origin/main"]);
        is("origin/master").await;
        sh_git(&clone, &["update-ref", "-d", "refs/remotes/origin/master"]);
        is("main").await;
        sh_git(&clone, &["branch", "-D", "main"]);
        // `main/x` n'est pas `main`.
        sh_git(&clone, &["branch", "main/x"]);
        is("master").await;
        // Un distant mais aucune branche par défaut connue : pas de base devinée depuis HEAD.
        sh_git(&clone, &["branch", "-D", "master"]);
        is("").await;
    }

    #[tokio::test]
    async fn detect_without_remote() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let is = async |want: &str| assert_eq!(detect_now(&repo).await.unwrap(), want);
        sh_git(&repo, &["branch", "-m", "main", "trunk"]);
        sh_git(&repo, &["checkout", "-q", "-b", "autre"]);
        // Réglage souvent global, qui ne fait pas un distant.
        sh_git(&repo, &["config", "remote.origin.prune", "true"]);
        sh_git(&repo, &["config", "init.defaultBranch", "trunk"]);
        is("trunk").await;
        sh_git(&repo, &["config", "init.defaultBranch", "absente"]);
        is("autre").await;
        sh_git(&repo, &["checkout", "-q", "--detach"]);
        is("").await;
        assert_eq!(detect(&dir.path().join("absent")).await, "");
        // Dépôt sans commit : sa branche n'existe pas encore.
        sh_git(dir.path(), &["init", "-q", "-b", "main", "vide"]);
        assert_eq!(detect_now(&dir.path().join("vide")).await.unwrap(), "");
    }

    #[tokio::test]
    async fn detected_base_is_cached() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        sh_git(&repo, &["checkout", "-q", "--detach"]);
        sh_git(&repo, &["branch", "-m", "main", "trunk"]);
        // Rien trouvé : pas gardé.
        assert_eq!(detect(&repo).await, "");
        sh_git(&repo, &["branch", "master"]);
        assert_eq!(detect(&repo).await, "master");
        sh_git(&repo, &["branch", "main"]);
        assert_eq!(detect(&repo).await, "master");
        lock(&DETECTED).get_mut(&repo).unwrap().0 = Instant::now();
        assert_eq!(detect(&repo).await, "main");
    }

    #[tokio::test]
    async fn explicit_base_must_exist() {
        let dir = tempfile::tempdir().unwrap();
        repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let clone = clone(dir.path(), "clone");
        sh_git(&clone, &["branch", "autre"]);
        for ok in ["autre", " origin/main ", "refs/heads/autre"] {
            assert_eq!(resolve(&clone, ok, None).await.unwrap(), ok.trim());
        }
        for bad in ["gone", "-q", "--all", "^main", "main..autre", "a b"] {
            let e = resolve(&clone, bad, Some("autre")).await.unwrap_err();
            assert_eq!(e.code, "invalid_argument", "{bad:?}");
        }
        let gone = resolve(&dir.path().join("absent"), "main", None).await;
        assert_eq!(gone.unwrap_err().code, "not_found");
    }

    #[tokio::test]
    async fn stale_checkout_base_falls_back() {
        let dir = tempfile::tempdir().unwrap();
        repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let clone = clone(dir.path(), "clone");
        sh_git(&clone, &["branch", "autre"]);
        let base = async |b| resolve(&clone, " ", b).await.unwrap();
        assert_eq!(base(Some("autre")).await, "autre");
        assert_eq!(base(Some("gone")).await, "origin/main");
        assert_eq!(base(None).await, "origin/main");
        sh_git(dir.path(), &["init", "-q", "-b", "main", "vide"]);
        let e = resolve(&dir.path().join("vide"), "", None).await;
        assert_eq!(e.unwrap_err().code, "invalid_argument");
    }

    #[tokio::test]
    async fn search_limits_and_filters() {
        let dir = tempfile::tempdir().unwrap();
        let origin = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        sh_git(&origin, &["branch", "Feat/loin"]);
        let clone = clone(dir.path(), "clone");
        for n in 0..30 {
            sh_git(&clone, &["branch", &format!("b{n:02}")]);
        }
        sh_git(&clone, &["branch", "feature"]);
        // Distant dont le nom contient `/`.
        sh_git(&clone, &["remote", "add", "team/up", "../repo"]);
        sh_git(&clone, &["fetch", "-q", "team/up"]);
        let head = "refs/remotes/team/up/HEAD";
        sh_git(&clone, &["symbolic-ref", head, "refs/remotes/team/up/main"]);
        let ctx = ctx(&project(dir.path(), "git", &clone), dir.path());
        let search = async |query: &str| {
            let req = v1::RefSearch {
                project_id: "p".into(),
                query: query.into(),
            };
            match search(&ctx, req).await.unwrap() {
                v1::response::Result::RefList(l) => l.refs,
                other => panic!("{other:?}"),
            }
        };
        let names = |refs: &[v1::Ref]| refs.iter().map(|r| r.name.clone()).collect::<Vec<_>>();

        // Base par défaut en tête, même quand la liste est coupée.
        let all = search("").await;
        assert_eq!(all.len(), 25);
        let first = v1::Ref {
            name: "origin/main".into(),
            remote: true,
            is_default: true,
        };
        assert_eq!(all[0], first);
        assert_eq!(all.iter().filter(|r| r.is_default).count(), 1);

        let mut feat = names(&search(" * Fe*[a]?\\t ").await);
        feat.sort();
        assert_eq!(feat, ["feature", "origin/Feat/loin", "team/up/Feat/loin"]);
        assert_eq!(names(&search("head").await), Vec::<String>::new());
        assert!(!search("b07").await[0].remote);
        assert!(search("absente").await.is_empty());
    }

    #[tokio::test]
    async fn existing_branch_cases() {
        let dir = tempfile::tempdir().unwrap();
        let origin = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        for b in ["feat/x", "feat/y", "origin/feat/x"] {
            sh_git(&origin, &["branch", b]);
        }
        sh_git(&origin, &["update-ref", "refs/heads/-q", "HEAD"]);
        let clone = clone(dir.path(), "clone");
        sh_git(&clone, &["branch", "--no-track", "feat/y"]);
        for remote in ["team", "team/up"] {
            sh_git(
                &clone,
                &["config", &format!("remote.{remote}.url"), "../repo"],
            );
        }
        // Distant retiré, références restées ; branche nommée comme une option.
        for r in ["heads/-l", "remotes/team/up/z", "remotes/vieux/z"] {
            sh_git(&clone, &["update-ref", &format!("refs/{r}"), "HEAD"]);
        }
        let get = async |name: &str| existing_branch(&clone, name).await;
        let found = |branch: &str, track: Option<&str>| ExistingBranch {
            branch: branch.into(),
            track: track.map(str::to_owned),
        };

        let x = get("origin/feat/x").await.unwrap();
        assert_eq!(x, found("feat/x", Some("refs/remotes/origin/feat/x")));
        assert_eq!(get("origin/feat/y").await.unwrap(), found("feat/y", None));
        assert_eq!(get(" feat/y ").await.unwrap(), found("feat/y", None));
        let z = get("team/up/z").await.unwrap();
        assert_eq!(z, found("z", Some("refs/remotes/team/up/z")));
        for bad in [
            "",
            "absente",
            "feat/x",
            "feat/",
            "origin",
            "origin/absente",
            "origin/HEAD",
            "vieux/z",
            "-l",
            "--all",
            "origin/-q",
        ] {
            let e = get(bad).await.unwrap_err();
            assert_eq!(e.code, "invalid_argument", "{bad:?}");
        }

        // La référence rendue convient à git telle quelle.
        let track = x.track.unwrap();
        let add = [
            "worktree", "add", "-q", "--track", "-b", &x.branch, "../wt", &track,
        ];
        sh_git(&clone, &add);
        assert_eq!(get("origin/feat/x").await.unwrap(), found("feat/x", None));
        // Une branche locale du nom exact gagne sur la distante.
        sh_git(&clone, &["branch", "origin/feat/x"]);
        let local = get("origin/feat/x").await.unwrap();
        assert_eq!(local, found("origin/feat/x", None));
    }
}
