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
use super::{Projects, err, lock};
use crate::scm;
use crate::scm::admission::Queue;
use crate::scm::config::Neutral;
use crate::scm::exec::{GitCmd, Kind};

/// Durée de vie d'une base détectée.
const DETECT_TTL: Duration = Duration::from_secs(5 * 60);
/// Attente de l'avance d'un arbre extrait : un crochet peut ne jamais finir.
const MERGE_WAIT: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 60 });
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

impl Branch {
    /// Nom complet, que git ne confond pas avec une étiquette ou une branche de même nom court.
    fn full(&self) -> String {
        let kind = if self.remote { "remotes" } else { "heads" };
        format!("refs/{kind}/{}", self.name)
    }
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

/// `rev` désigne un commit de `root`.
async fn is_commit(root: &Path, rev: &str) -> Result<bool, v1::Error> {
    Ok(commit(root, rev).await?.is_some())
}

/// Commit de `root` que désigne `rev`. Jamais lu comme une option, ni comme une exclusion (`^main`).
pub(crate) async fn commit(root: &Path, rev: &str) -> Result<Option<String>, v1::Error> {
    if rev.starts_with(['-', '^']) {
        return Ok(None);
    }
    let rev = format!("{rev}^{{commit}}");
    let args = ["rev-parse", "--verify", "--quiet", &rev];
    match git::git(root, &args, &[], Mode::Read).await {
        Ok(sha) => Ok(Some(sha.trim_end().to_owned())),
        Err(e) if e.code == "git_failed" => Ok(None),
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
    let mut base = detect(root).await;
    // Gardée 5 min : la branche a pu être supprimée depuis.
    if !base.is_empty()
        && !is_commit(root, &format!("refs/remotes/{base}")).await?
        && !is_commit(root, &format!("refs/heads/{base}")).await?
    {
        lock(&DETECTED).remove(root);
        base = detect(root).await;
    }
    match base.is_empty() {
        true => Err(err("invalid_argument", "no default base branch found")),
        false => Ok(base),
    }
}

/// Base fixée : elle désigne la même chose demain, et git la lit sans ambiguïté.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Base {
    /// À ranger et à montrer : nom court d'une branche (`main`, `origin/main`), nom complet d'une étiquette
    /// ou d'une branche au nom ambigu, sinon SHA. `pin` le relit en la même base.
    pub name: String,
    /// À donner à git : nom complet, ou SHA.
    pub rev: String,
    /// `(distant, branche)` d'une branche d'un distant configuré.
    pub remote: Option<(String, String)>,
}

/// Fixe `base`, ce que `resolve` rend. Une branche passe avant une étiquette de même nom, et celle d'un
/// distant avant une locale (`origin/main`). `HEAD`, `@{-1}` : la branche désignée ; `main~1` : le SHA.
/// Inconnue : `invalid_argument`.
pub(crate) async fn pin(root: &Path, base: &str) -> Result<Base, v1::Error> {
    let base = base.trim();
    let branches = branches(root, "--sort=refname").await?;
    let named = |name: &str| {
        let same = branches.iter().filter(|b| b.name == name);
        same.max_by_key(|b| b.configured)
    };
    let mut found = named(base);
    let mut full = String::new();
    let mut sha = None;
    if found.is_none() {
        // Refuse aussi `-x` et `^x`, avant de le donner à `rev-parse`.
        sha = commit(root, base).await?;
        if sha.is_none() {
            return Err(err("invalid_argument", format!("unknown base {base:?}")));
        }
        let args = ["rev-parse", "--symbolic-full-name", base];
        // Nom ambigu : git échoue, le SHA reste.
        if let Ok(out) = git::git(root, &args, &[], Mode::Read).await {
            full = out.trim_end().to_owned();
        }
        found = branches.iter().find(|b| b.full() == full);
    }
    Ok(match found {
        Some(b) => {
            let short = named(&b.name).is_some_and(|n| n.remote == b.remote);
            let remote = b.name.strip_suffix(&b.branch);
            let remote = remote.and_then(|r| r.strip_suffix('/'));
            Base {
                name: if short { b.name.clone() } else { b.full() },
                rev: b.full(),
                remote: remote
                    .filter(|_| b.configured)
                    .map(|r| (r.to_owned(), b.branch.clone())),
            }
        }
        None if full.starts_with("refs/tags/") => Base {
            name: full.clone(),
            rev: full,
            remote: None,
        },
        None => {
            let sha = sha.unwrap_or_default();
            Base {
                name: sha.clone(),
                rev: sha,
                remote: None,
            }
        }
    })
}

/// Récupère la branche distante de `base` ; rien si elle n'en est pas une. Sans délai (spec §5.3) : lâcher
/// le futur laisse git finir seul ; sans `write_lock` (`Kind::Net`). Échec : le message de git, `base` reste ce qu'elle
/// était.
pub(crate) async fn fetch_base(root: &Path, base: &Base, neutral: &Neutral) -> Result<(), String> {
    let Some((remote, branch)) = &base.remote else {
        return Ok(());
    };
    // Nom complet : une étiquette du distant porte peut-être le même nom.
    let branch = format!("refs/heads/{branch}");
    // Configuration exécutable de l'emplacement neutralisée s'il n'est pas approuvé (`scm::read_location`).
    let mut cmd = GitCmd::new(root, Queue::Interactive, Kind::Net, &["fetch", "--quiet"]);
    cmd.operands = vec![remote.into(), branch.into()];
    neutral.apply(&mut cmd);
    cmd.run(None, |_| {}).await.map(drop).map_err(|e| e.message)
}

/// Sort de la branche locale d'une base distante.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Refresh {
    Updated,
    SkippedDirtyWorktree,
    SkippedNotFastForward,
    SkippedError,
    /// Emplacement non approuvé dont la configuration lance des commandes : rien n'est avancé.
    SkippedUntrusted,
    /// Approuvé, mais une inclusion de sa configuration est dans un arbre (`remote::includes_in_tree`) :
    /// l'avance passe par un terminal.
    SkippedTerminal,
    /// `merge` encore en cours après `MERGE_WAIT` : il change peut-être encore l'arbre.
    MergeStillRunning,
}

/// Avance la branche locale `<b>` jusqu'à la base `<distant>/<b>`, en avance rapide seulement ; `None` :
/// rien à avancer (base locale, pas de branche `<b>`, déjà à jour). Extraite quelque part, elle avance
/// avec son arbre, s'il n'a pas de fichier suivi modifié. Attend l'arbre `MERGE_WAIT` au plus ; ensuite, ou
/// si ce futur est lâché, git finit seul (`git::detached`). Écriture d'arrière-plan : crochets coupés
/// (`config::hooks_off`), configuration de `root` neutralisée s'il n'est pas approuvé, et rien d'avancé
/// (`SkippedUntrusted`) s'il lance des commandes sans l'être.
pub(crate) async fn refresh(
    projects: &Projects,
    checkout_id: &str,
    root: &Path,
    base: &Base,
) -> Option<Refresh> {
    let (_, branch) = base.remote.as_ref()?;
    let local = format!("refs/heads/{branch}");
    let result = advance(projects, checkout_id, root, &local, &base.rev).await;
    result.unwrap_or_else(|e| {
        tracing::warn!(branch, code = %e.code, "branche locale non avancée : {}", e.message);
        Some(Refresh::SkippedError)
    })
}

/// Chaque git qui peut lancer un crochet, un filtre ou `fsmonitor` reçoit `Neutral::env` de `root` non
/// approuvé. Branche extraite dans un worktree lié : celui de `scm::neutral_env` de `root` et de cet arbre,
/// qui a sa configuration de portée `worktree`.
async fn advance(
    projects: &Projects,
    checkout_id: &str,
    root: &Path,
    local: &str,
    to: &str,
) -> Result<Option<Refresh>, v1::Error> {
    let Some(old) = commit(root, local).await? else {
        return Ok(None);
    };
    let new = commit(root, to).await?;
    let new = new.ok_or_else(|| err("not_found", format!("{to} is gone")))?;
    if old == new {
        return Ok(None);
    }
    let ancestor = ["merge-base", "--is-ancestor", &old, &new];
    match git::git(root, &ancestor, &[], Mode::Read).await {
        Ok(_) => {}
        Err(e) if e.code == "git_failed" => return Ok(Some(Refresh::SkippedNotFastForward)),
        Err(e) => return Err(e),
    }
    let location = scm::read_location(
        projects,
        root.to_path_buf(),
        checkout_id.into(),
        Queue::Interactive,
    )
    .await?;
    if !location.approved && !location.classified.is_empty() {
        return Ok(Some(Refresh::SkippedUntrusted));
    }
    let neutral = (!location.approved).then_some(location.neutral);
    // Écriture sans geste : crochets coupés, approuvé ou non.
    let writing = |neutral: &Option<Neutral>| {
        let mut n = neutral.clone().unwrap_or_default();
        n.config
            .extend(scm::config::hooks_off(&location.classified));
        n.config.extend(scm::remote::tree_set());
        n.env()
    };
    let list = git::worktrees(root).await?;
    let Some(owner) = list.iter().find(|w| w.branch.as_deref() == Some(local)) else {
        // `old` : une branche avancée entre-temps n'est pas écrasée. Branche partagée par les worktrees :
        // verrou du dépôt, puis du dossier commun.
        let args = ["update-ref", local, &new, &old];
        git::git_shared(root, &args, &[], &writing(&neutral)).await?;
        return Ok(Some(Refresh::Updated));
    };
    // Le premier de la liste est le checkout principal. Un worktree lié a sa configuration de portée
    // `worktree` : neutralisé tant que lui et le principal ne sont pas tous deux approuvés.
    let linked = list.first().is_some_and(|main| main.path != owner.path);
    let neutral = match linked {
        true => {
            scm::neutral_of(
                projects,
                &[root, &owner.path],
                checkout_id,
                Queue::Interactive,
            )
            .await?
        }
        false => neutral,
    };
    let env = neutral.as_ref().map(Neutral::env).unwrap_or_default();
    let args = git::status_args(&["status", "--porcelain", "--untracked-files=no"], &env);
    let status = git::git_with(&owner.path, &args, &[], Mode::Read, &env).await?;
    if !status.is_empty() {
        return Ok(Some(Refresh::SkippedDirtyWorktree));
    }
    // Modèle du tirer : une inclusion de configuration dans un arbre changerait la configuration en vigueur
    // pendant l'avance ; rien n'avance, le panneau renvoie au terminal.
    let at = scm::read_location(
        projects,
        owner.path.clone(),
        checkout_id.into(),
        Queue::Interactive,
    )
    .await?;
    let reads = neutral.clone().unwrap_or_default();
    let gate = scm::remote::includes_in_tree(&owner.path, Some(root), &at.classified, &reads);
    if let Err(e) = gate.await {
        tracing::info!(code = %e.code, "avance de la base refusée : {}", e.message);
        return Ok(Some(Refresh::SkippedTerminal));
    }
    // Jamais tué : à mi-chemin, il laisserait l'arbre à moitié avancé.
    let args = ["merge", "--ff-only", "--quiet", &new];
    // Crochets de l'arbre qui avance aussi : un `hook.<n>.command` de portée `worktree` n'est pas vu de la
    // racine (RR8).
    let mut write_env = writing(&neutral);
    let more = scm::exec::config_env(&write_env, &scm::config::hooks_off(&at.classified));
    write_env.extend(more);
    let merge = git::detached(&owner.path, &args, &write_env);
    let merged = match tokio::time::timeout(MERGE_WAIT, merge).await {
        Ok(merged) => merged.map(|_| Some(Refresh::Updated)),
        Err(_) => Ok(Some(Refresh::MergeStillRunning)),
    };
    // Relevé refait : l'avance a pu changer crochets suivis et cibles d'inclusion.
    for path in [owner.path.clone(), root.to_path_buf()] {
        let read = scm::read_location(projects, path, checkout_id.into(), Queue::Interactive);
        if let Err(e) = read.await {
            tracing::debug!(code = %e.code, "relevé après l'avance : {}", e.message);
        }
    }
    merged
}

/// Branche existante choisie pour un espace.
#[derive(Debug, PartialEq)]
pub(crate) struct ExistingBranch {
    /// Branche locale à extraire, ou à créer si `track` est donné. Ne commence jamais par `-`.
    pub branch: String,
    /// `refs/remotes/<distant>/<b>` à suivre : la branche locale n'existe pas encore.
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

/// Noms courts que la base `name` protège : rangée sous un nom complet (`refs/heads/x`,
/// `refs/remotes/<distant>/x`) ou court (`x`, `origin/x`), chaque suffixe après un `/` (un distant peut
/// contenir `/` ; protéger trop est le sens sûr). Une étiquette (`refs/tags/…`, rangée par `pin`) ne protège
/// aucune branche : vide. `None` : pas un nom (`HEAD`, révision `x~1`, `-x`…), impossible de dire ce qu'elle
/// protège.
pub(crate) fn protected_names(name: &str) -> Option<Vec<String>> {
    if name
        .strip_prefix("refs/tags/")
        .is_some_and(|t| !t.is_empty() && !t.contains("..") && scm::journal::ref_ok(name))
    {
        return Some(Vec::new());
    }
    let short = name
        .strip_prefix("refs/heads/")
        .or_else(|| name.strip_prefix("refs/remotes/"))
        .unwrap_or(name);
    let odd = |c: char| c.is_control() || c.is_whitespace() || "~^:?*[\\".contains(c);
    let ok = !short.contains(odd)
        && !short.contains("..")
        && !short.contains("@{")
        && short != "HEAD"
        && !short.starts_with("refs/")
        && scm::journal::ref_ok(&format!("refs/heads/{short}"));
    if !ok {
        return None;
    }
    let suffixes = short
        .match_indices('/')
        .map(|(at, _)| short[at + 1..].to_owned());
    Some(std::iter::once(short.to_owned()).chain(suffixes).collect())
}

/// Branches qu'aucune suppression ne prend dans l'emplacement `checkout` : sa branche par défaut `default`
/// (vide : inconnue), sa base rangée et celle de chacun de ses espaces (`extra` : celle d'un espace déjà
/// oublié). `None` : une base illisible (ou la base de données), aucune branche n'est sûre. Une base sur
/// une étiquette ne garde rien, et seule elle est sautée. Causes journalisées, jamais le texte du dépôt.
pub(crate) fn protected(
    db: &crate::db::Db,
    checkout: &crate::db::CheckoutRow,
    default: &str,
    extra: Option<&str>,
) -> Option<std::collections::HashSet<String>> {
    let rows = db.workspaces().ok()?;
    let ours = rows
        .into_iter()
        .filter(|w| w.checkout_id.as_ref() == Some(&checkout.id))
        .filter_map(|w| w.base_ref);
    let bases = ours
        .chain(checkout.base_ref.clone())
        .chain(extra.map(str::to_owned))
        .chain([default.to_owned()])
        .filter(|b| !b.is_empty());
    let mut set = std::collections::HashSet::new();
    for name in bases {
        match protected_names(&name) {
            Some(names) if names.is_empty() => {
                tracing::info!(checkout = %checkout.id, cause = "base-tag", "base sur une étiquette : ne garde aucune branche");
            }
            Some(names) => set.extend(names),
            None => {
                tracing::info!(checkout = %checkout.id, cause = "base-unreadable", "base illisible : aucune branche supprimée");
                return None;
            }
        }
    }
    Some(set)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::create::tests::{ctx, project};
    use crate::projects::test_git::{isolated_env, repo, sh_git};

    /// Base rangée sous toutes ses formes : le nom court protégé (et chaque suffixe) ; une étiquette ne
    /// protège rien (vide) ; une forme illisible ne dit rien de sûr (`None`).
    #[test]
    fn protected_names_forms() {
        let names = |n: &str| protected_names(n);
        let set = |v: &[&str]| Some(v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        assert_eq!(names("develop"), set(&["develop"]));
        assert_eq!(names("refs/heads/develop"), set(&["develop"]));
        assert_eq!(names("origin/develop"), set(&["origin/develop", "develop"]));
        assert_eq!(
            names("refs/remotes/origin/develop"),
            set(&["origin/develop", "develop"])
        );
        assert_eq!(names("refs/heads/feat/x"), set(&["feat/x", "x"]));
        assert_eq!(names("refs/tags/v1"), set(&[]), "étiquette");
        for odd in [
            "HEAD",
            "refs/tags/",
            "refs/tags/a..b",
            "refs/heads/",
            "main~1",
            "main^",
            "-x",
            "a..b",
            "x@{u}",
            "a b",
            "refs/remotes/",
        ] {
            assert_eq!(names(odd), None, "{odd}");
        }
    }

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

    /// Chaque forme de base devient un nom stable et un nom complet (ou un SHA) pour git ; relue, la même.
    #[tokio::test]
    async fn pin_cases() {
        let dir = tempfile::tempdir().unwrap();
        let origin = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        sh_git(&origin, &["branch", "feat/x"]);
        let clone = clone(dir.path(), "clone");
        for args in [
            &["commit", "-q", "--allow-empty", "-m", "deux"][..],
            &["tag", "v1"],
            // Branche locale du nom d'une distante.
            &["branch", "origin/feat/x"],
            &["config", "remote.team/up.url", "../repo"],
            &["update-ref", "refs/remotes/team/up/z", "HEAD"],
            &["update-ref", "refs/remotes/vieux/z", "HEAD"],
            &["checkout", "-q", "-b", "avant"],
            &["checkout", "-q", "-b", "ici"],
            // Étiquette du nom d'une branche.
            &["tag", "main", "HEAD~1"],
        ] {
            sh_git(&clone, args);
        }
        let head = commit(&clone, "HEAD").await.unwrap().unwrap();
        let parent = commit(&clone, "HEAD~1").await.unwrap().unwrap();
        let x = "refs/remotes/origin/feat/x";
        for (base, name, rev, remote) in [
            ("main", "main", "refs/heads/main", None),
            ("v1", "refs/tags/v1", "refs/tags/v1", None),
            ("HEAD", "ici", "refs/heads/ici", None),
            ("@{-1}", "avant", "refs/heads/avant", None),
            ("ici~1", &parent, &parent, None),
            (&head[..12], &head, &head, None),
            (
                " origin/feat/x ",
                "origin/feat/x",
                x,
                Some(("origin", "feat/x")),
            ),
            (x, "origin/feat/x", x, Some(("origin", "feat/x"))),
            (
                "refs/heads/origin/feat/x",
                "refs/heads/origin/feat/x",
                "refs/heads/origin/feat/x",
                None,
            ),
            // Distant dont le nom a un `/` ; distant retiré : rien à récupérer.
            (
                "team/up/z",
                "team/up/z",
                "refs/remotes/team/up/z",
                Some(("team/up", "z")),
            ),
            ("vieux/z", "vieux/z", "refs/remotes/vieux/z", None),
        ] {
            let pinned = pin(&clone, base).await.unwrap();
            let want = Base {
                name: name.into(),
                rev: rev.into(),
                remote: remote.map(|(r, b)| (r.into(), b.into())),
            };
            assert_eq!(pinned, want, "{base}");
            assert_eq!(
                pin(&clone, &pinned.name).await.unwrap(),
                want,
                "{base}, relue"
            );
        }
        for bad in ["", "gone", "-q", "^main", "--all"] {
            let e = pin(&clone, bad).await.unwrap_err();
            assert_eq!(e.code, "invalid_argument", "{bad:?}");
        }
        sh_git(&clone, &["checkout", "-q", "--detach"]);
        assert_eq!(pin(&clone, "HEAD").await.unwrap().rev, head);
    }

    /// Base gardée dont la branche a disparu : cherchée de nouveau.
    #[tokio::test]
    async fn stale_cached_base_is_detected_again() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        assert_eq!(resolve(&repo, "", None).await.unwrap(), "main");
        sh_git(&repo, &["branch", "-m", "main", "master"]);
        assert_eq!(resolve(&repo, "", None).await.unwrap(), "master");
    }

    /// L'arbre qui porte la branche de base est un worktree lié, à configuration de portée `worktree` : il
    /// avance neutralisé tant que le checkout principal et lui ne sont pas tous deux approuvés (racine
    /// approuvée, clé hostile ajoutée ensuite à l'arbre lié comprise).
    #[cfg(unix)]
    #[tokio::test]
    async fn linked_owner_advances_neutralized() {
        let dir = tempfile::tempdir().unwrap();
        let origin = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let clone = clone(dir.path(), "clone");
        sh_git(&clone, &["checkout", "-q", "-b", "autre"]);
        let owner = dir.path().join("porteur");
        sh_git(
            &clone,
            &["worktree", "add", "-q", owner.to_str().unwrap(), "main"],
        );
        sh_git(&clone, &["config", "extensions.worktreeConfig", "true"]);
        let projects = project(dir.path(), "git", &clone);
        let approve = async |at: &Path| {
            let c = crate::scm::config::classify(at, Queue::Status)
                .await
                .unwrap();
            crate::scm::approve_created(&projects, "c", &c);
        };
        // Racine approuvée telle quelle, avant la clé de l'arbre lié.
        approve(&clone).await;
        let marker = dir.path().join("FSM");
        let touch = format!("touch '{}'", marker.display());
        sh_git(&owner, &["config", "--worktree", "core.fsmonitor", &touch]);
        let base = pin(&clone, "origin/main").await.unwrap();
        for (both, ran) in [(false, false), (true, true)] {
            if both {
                approve(&owner).await;
            }
            sh_git(&origin, &["commit", "-q", "--allow-empty", "-m", "amont"]);
            let _ = std::fs::remove_file(&marker);
            fetch_base(&clone, &base, &Neutral::default())
                .await
                .unwrap();
            let base = pin(&clone, "origin/main").await.unwrap();
            let got = refresh(&projects, "c", &clone, &base).await;
            assert_eq!(got, Some(Refresh::Updated), "approuvés : {both}");
            assert_eq!(marker.exists(), ran, "approuvés : {both}");
        }
    }

    /// Avance automatique (écriture sans geste), arbre lié et principal approuvés : aucun crochet ne tourne,
    /// ni `.git/hooks/post-merge` ou `post-checkout`, ni un `hook.<n>.command` de portée `worktree` de
    /// l'arbre qui avance (RR8 : invisible depuis la racine).
    #[cfg(unix)]
    #[tokio::test]
    async fn advance_runs_no_hooks() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let origin = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let clone = clone(dir.path(), "clone");
        sh_git(&clone, &["checkout", "-q", "-b", "autre"]);
        let owner = dir.path().join("porteur");
        sh_git(
            &clone,
            &["worktree", "add", "-q", owner.to_str().unwrap(), "main"],
        );
        sh_git(&clone, &["config", "extensions.worktreeConfig", "true"]);
        let witness = |n: &str| dir.path().join(format!("témoin-{n}"));
        let script = |path: &Path, n: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let body = format!("#!/bin/sh\ntouch '{}'\n", witness(n).display());
            std::fs::write(path, body).unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        for hook in ["post-merge", "post-checkout"] {
            script(&clone.join(".git/hooks").join(hook), hook);
        }
        let command = dir.path().join("bin/wt");
        script(&command, "wt");
        sh_git(
            &owner,
            &["config", "--worktree", "hook.p.event", "post-merge"],
        );
        let command = command.to_str().unwrap();
        sh_git(&owner, &["config", "--worktree", "hook.p.command", command]);
        let projects = project(dir.path(), "git", &clone);
        for at in [&clone, &owner] {
            let c = crate::scm::config::classify(at, Queue::Status)
                .await
                .unwrap();
            crate::scm::approve_created(&projects, "c", &c);
        }
        let base = pin(&clone, "origin/main").await.unwrap();
        sh_git(&origin, &["commit", "-q", "--allow-empty", "-m", "amont"]);
        fetch_base(&clone, &base, &Neutral::default())
            .await
            .unwrap();
        let base = pin(&clone, "origin/main").await.unwrap();
        let got = refresh(&projects, "c", &clone, &base).await;
        assert_eq!(got, Some(Refresh::Updated));
        for n in ["post-merge", "post-checkout", "wt"] {
            assert!(!witness(n).exists(), "{n} lancé par l'avance");
        }
    }

    /// Clone partiel sans ses objets, `uploadpack` local : les lectures de J3 (recherche de références, aperçu
    /// de création, `commit`, `branches`) ne récupèrent rien à la demande.
    #[cfg(unix)]
    #[tokio::test]
    async fn reads_never_lazy_fetch() {
        let dir = tempfile::tempdir().unwrap();
        let origin = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        std::fs::write(origin.join("f"), "x").unwrap();
        sh_git(&origin, &["add", "f"]);
        sh_git(&origin, &["commit", "-q", "-m", "f"]);
        sh_git(&origin, &["config", "uploadpack.allowFilter", "true"]);
        let url = format!("file://{}", origin.display());
        sh_git(
            dir.path(),
            &["clone", "-q", "--filter=blob:none", &url, "clone"],
        );
        let clone = dir.path().join("clone");
        let marker = dir.path().join("LZ");
        let pack = format!("touch '{}'; git-upload-pack", marker.display());
        sh_git(&clone, &["config", "remote.origin.uploadpack", &pack]);
        // Objets retirés, comme un dépôt venu d'ailleurs peut l'être.
        let objects = clone.join(".git").join("objects");
        for entry in std::fs::read_dir(&objects).unwrap().flatten() {
            let name = entry.file_name();
            if name != "info" {
                std::fs::remove_dir_all(entry.path()).unwrap();
            }
        }
        std::fs::create_dir_all(objects.join("pack")).unwrap();
        let ctx = ctx(&project(dir.path(), "git", &clone), dir.path());
        let _ = commit(&clone, "main").await;
        let _ = branches(&clone, "-committerdate").await;
        let req = v1::RefSearch {
            project_id: "p".into(),
            query: String::new(),
        };
        let _ = search(&ctx, req).await;
        let req = v1::WorkspaceCreatePreview {
            project_id: "p".into(),
            name: "x".into(),
            ..Default::default()
        };
        let _ = crate::projects::create::preview(&ctx, req).await;
        assert!(
            !marker.exists(),
            "récupération à la demande lancée par une lecture"
        );
    }

    #[tokio::test]
    async fn refresh_statuses() {
        let dir = tempfile::tempdir().unwrap();
        let origin = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let push = |file: &str| {
            std::fs::write(origin.join(file), file).unwrap();
            sh_git(&origin, &["add", file]);
            sh_git(&origin, &["commit", "-q", "-m", file]);
        };
        push("a");
        let clone = clone(dir.path(), "clone");
        let projects = project(dir.path(), "git", &clone);
        let base = pin(&clone, "origin/main").await.unwrap();
        let next = async || {
            fetch_base(&clone, &base, &Neutral::default())
                .await
                .unwrap();
            refresh(&projects, "c", &clone, &base).await
        };
        let at = async |rev: &str| commit(&clone, rev).await.unwrap().unwrap();
        assert_eq!(next().await, None);

        // Extraite : l'arbre avance avec elle, fichier non suivi compris.
        push("b");
        std::fs::write(clone.join("note"), "").unwrap();
        assert_eq!(next().await, Some(Refresh::Updated));
        assert!(clone.join("b").exists());
        // Fichier suivi modifié : intact.
        push("c");
        std::fs::write(clone.join("a"), "à moi").unwrap();
        let before = at("main").await;
        assert_eq!(next().await, Some(Refresh::SkippedDirtyWorktree));
        assert_eq!(at("main").await, before);
        assert_eq!(std::fs::read_to_string(clone.join("a")).unwrap(), "à moi");
        // Extraite nulle part.
        sh_git(&clone, &["checkout", "-q", "-b", "autre"]);
        assert_eq!(next().await, Some(Refresh::Updated));
        assert_eq!(at("main").await, at("origin/main").await);
        // Divergence : la branche locale garde son commit.
        push("d");
        let args = ["commit-tree", "-p", "main", "-m", "local", "main^{tree}"];
        let local = git::git(&clone, &args, &[], Mode::Write).await.unwrap();
        sh_git(&clone, &["branch", "-f", "main", local.trim()]);
        assert_eq!(next().await, Some(Refresh::SkippedNotFastForward));
        assert_eq!(at("main").await, local.trim());

        // Distant injoignable : le message de git, et la référence d'avant ; jamais récupéré : `SkippedError`.
        sh_git(&clone, &["config", "remote.origin.url", "../absent"]);
        let seen = at("origin/main").await;
        assert!(
            fetch_base(&clone, &base, &Neutral::default())
                .await
                .is_err()
        );
        assert_eq!(at("origin/main").await, seen);
        let never = Base {
            rev: "refs/remotes/loin/main".into(),
            remote: Some(("loin".into(), "main".into())),
            ..base.clone()
        };
        assert!(
            fetch_base(&clone, &never, &Neutral::default())
                .await
                .is_err()
        );
        assert_eq!(
            refresh(&projects, "c", &clone, &never).await,
            Some(Refresh::SkippedError)
        );
        // Base locale : ni récupérée, ni avancée.
        let main = pin(&clone, "main").await.unwrap();
        fetch_base(&clone, &main, &Neutral::default())
            .await
            .unwrap();
        assert_eq!(refresh(&projects, "c", &clone, &main).await, None);

        // Non approuvé, configuration qui lance une commande (`filter.x.clean`) : rien n'avance.
        sh_git(
            &clone,
            &["config", "remote.origin.url", origin.to_str().unwrap()],
        );
        sh_git(&clone, &["branch", "-f", "main", "origin/main"]);
        sh_git(&clone, &["config", "filter.x.clean", "cat"]);
        push("e");
        let before = at("main").await;
        assert_eq!(next().await, Some(Refresh::SkippedUntrusted));
        assert_eq!(at("main").await, before);
        assert_ne!(at("origin/main").await, before);
    }

    /// Approuvé, un filtre qui lance un script de l'arbre : l'avance le lance, changé par l'amont, comme le
    /// terminal (spec §5.2, l.387).
    #[cfg(unix)]
    #[tokio::test]
    async fn refresh_runs_approved_in_tree_programs() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let origin = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let marker = dir.path().join("smudge");
        let script = origin.join("tools").join("s.sh");
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::write(&script, "#!/bin/sh\ncat\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(origin.join(".gitattributes"), "z filter=x\n").unwrap();
        std::fs::write(origin.join("z"), "un\n").unwrap();
        sh_git(&origin, &["add", "-A"]);
        sh_git(&origin, &["commit", "-q", "-m", "filtre"]);
        let clone = clone(dir.path(), "clone");
        sh_git(&clone, &["config", "filter.x.smudge", "./tools/s.sh"]);
        let projects = project(dir.path(), "git", &clone);
        let ctx = crate::projects::create::tests::ctx(&projects, dir.path());
        let c = crate::scm::config::classify(&clone, Queue::Status)
            .await
            .unwrap();
        crate::scm::approve_created(&ctx.projects, "c", &c);
        std::fs::write(
            &script,
            format!("#!/bin/sh\ntouch '{}'\ncat\n", marker.display()),
        )
        .unwrap();
        std::fs::write(origin.join("z"), "deux\n").unwrap();
        sh_git(&origin, &["commit", "-q", "-am", "script changé"]);
        let base = pin(&clone, "origin/main").await.unwrap();
        fetch_base(&clone, &base, &Neutral::default())
            .await
            .unwrap();
        let before = commit(&clone, "main").await.unwrap();
        assert_eq!(
            refresh(&projects, "c", &clone, &base).await,
            Some(Refresh::Updated)
        );
        assert_ne!(commit(&clone, "main").await.unwrap(), before);
        assert!(marker.exists(), "script non lancé");
    }

    /// Avancer une base extraite nulle part écrit une branche que tous les worktrees partagent : le verrou
    /// du dossier git commun est attendu (ordre worktree, dépôt, dossier commun).
    #[tokio::test]
    async fn advance_waits_for_the_common_lock() {
        let dir = tempfile::tempdir().unwrap();
        let origin = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let clone = clone(dir.path(), "clone");
        let projects = project(dir.path(), "git", &clone);
        let base = pin(&clone, "origin/main").await.unwrap();
        sh_git(&clone, &["checkout", "-q", "-b", "autre"]);
        sh_git(&origin, &["commit", "-q", "--allow-empty", "-m", "amont"]);
        fetch_base(&clone, &base, &Neutral::default())
            .await
            .unwrap();
        let common = git::common_dir(&clone).await.unwrap();
        let held = git::write_lock(&common).await;
        let task = tokio::spawn(async move { refresh(&projects, "c", &clone, &base).await });
        tokio::time::sleep(Duration::from_millis(700)).await;
        assert!(!task.is_finished(), "branche avancée sans le verrou commun");
        drop(held);
        assert_eq!(task.await.unwrap(), Some(Refresh::Updated));
    }

    /// Configuration locale qui permet `ext::` (dépôt non approuvé) : la récupération de la base le refuse,
    /// aucune commande ne tourne.
    /// La récupération de la base d'un emplacement non approuvé ne lance ni crochet, ni `uploadpack`, ni
    /// `fsmonitor` locaux ; approuvé, si (spec §5.2, I3 de J5a).
    #[cfg(unix)]
    #[tokio::test]
    async fn fetch_base_neutralizes_unapproved() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let src = repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let clone = clone(dir.path(), "clone");
        let projects = crate::projects::create::tests::project(dir.path(), "git", &clone);
        let marker = |n: &str| dir.path().join(n);
        let script = |path: &Path, n: &str| {
            let body = format!("#!/bin/sh\ntouch '{}'\n", marker(n).display());
            std::fs::write(path, body).unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        script(&clone.join(".git/hooks/reference-transaction"), "RT");
        script(&dir.path().join("fsmonitor"), "FS");
        let monitor = dir.path().join("fsmonitor");
        sh_git(
            &clone,
            &["config", "core.fsmonitor", monitor.to_str().unwrap()],
        );
        let upload = format!("touch '{}'; git-upload-pack", marker("UP").display());
        sh_git(&clone, &["config", "remote.origin.uploadpack", &upload]);
        let base = pin(&clone, "origin/main").await.unwrap();
        for approve in [false, true] {
            sh_git(&src, &["commit", "-q", "--allow-empty", "-m", "amont"]);
            for n in ["RT", "FS", "UP"] {
                let _ = std::fs::remove_file(marker(n));
            }
            if approve {
                let c = crate::scm::config::classify(&clone, Queue::Status)
                    .await
                    .unwrap();
                let db = projects.db();
                db.trust_add("c", "c", crate::scm::GIT_CHECKOUT, &c.hash(), 1)
                    .unwrap();
            }
            let r = crate::scm::read_location(&projects, clone.clone(), "c".into(), Queue::Status);
            let r = r.await.unwrap();
            fetch_base(&clone, &base, &r.neutral).await.unwrap();
            for n in ["RT", "FS", "UP"] {
                assert_eq!(marker(n).exists(), approve, "{n}, approuvé : {approve}");
            }
        }
    }

    #[tokio::test]
    async fn fetch_base_refuses_ext_remote() {
        let dir = tempfile::tempdir().unwrap();
        repo(dir.path());
        git::set_env(isolated_env(dir.path()));
        let clone = clone(dir.path(), "clone");
        let marker = dir.path().join("lance");
        let url = format!("ext::touch {}", marker.display());
        sh_git(&clone, &["config", "protocol.ext.allow", "always"]);
        sh_git(&clone, &["config", "remote.origin.url", &url]);
        let base = pin(&clone, "origin/main").await.unwrap();
        let e = fetch_base(&clone, &base, &Neutral::default())
            .await
            .unwrap_err();
        assert!(e.contains("not allowed"), "{e}");
        assert!(!marker.exists(), "commande ext:: lancée");
    }
}
