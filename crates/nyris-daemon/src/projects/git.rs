//! Appels à git (tâche 2) : tout passe par `git()` (CLI, jamais libgit2 ni `gix`).
//!
//! Valeurs et règles d'Orca (MIT), code écrit pour Nyris : checkout principal d'un sous-module ou d'un
//! `--separate-git-dir` rendu à sa racine (`worktree-list-reader.ts:159-190`).

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use nyris_protocol::v1;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

use super::{err, path_key};

/// Délai de tout appel git.
pub(crate) const GIT_TIMEOUT: Duration = Duration::from_secs(15);

/// `Read` n'écrit rien (`GIT_OPTIONAL_LOCKS=0`) ; `Write` prend d'abord `write_lock`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Mode {
    Read,
    Write,
}

/// `git <args> [-- <operands>]` dans `cwd` ; stdout si git réussit. `operands` : chemins ou URL
/// venus de l'utilisateur, jamais lus comme options. Annuler = lâcher le futur (git est tué).
pub(crate) async fn git(
    cwd: &Path,
    args: &[&str],
    operands: &[&OsStr],
    mode: Mode,
) -> Result<String, v1::Error> {
    // Un `current_dir` absent ferait `NotFound` au lancement, pris à tort pour git absent.
    if !cwd.is_dir() {
        return Err(err(
            "not_found",
            format!("{} is not a directory", cwd.display()),
        ));
    }
    let _guard = match mode {
        Mode::Write => Some(write_lock(cwd).await),
        Mode::Read => None,
    };
    let out = run(command(cwd, args, operands, mode), GIT_TIMEOUT).await?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        return Err(err(failure_code(&stderr), stderr));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Variables qui désignent un dépôt ailleurs que `cwd` (héritées d'un crochet git, par exemple) :
/// toujours retirées, sinon git lirait et écrirait dans un autre dépôt.
const LOCATION_VARS: &[&str] = &[
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
];

fn command(cwd: &Path, args: &[&str], operands: &[&OsStr], mode: Mode) -> Command {
    let mut cmd = Command::new("git");
    // Messages anglais pour `failure_code`, sans toucher la locale des crochets : `LANGUAGE` passe
    // avant `LC_ALL` dès que la locale n'est pas `C` (et en `C`, git parle déjà anglais).
    cmd.current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LANGUAGE", "C")
        .env("LC_MESSAGES", "C");
    if mode == Mode::Read {
        cmd.env("GIT_OPTIONAL_LOCKS", "0");
    }
    #[cfg(test)]
    {
        for var in super::test_git::IDENTITY_VARS {
            cmd.env_remove(var);
        }
        TEST_ENV.with(|e| cmd.envs(e.borrow().iter().cloned()));
    }
    // Après l'environnement de test : il ne peut pas les remettre.
    for var in LOCATION_VARS {
        cmd.env_remove(var);
    }
    cmd.args(args);
    if !operands.is_empty() {
        cmd.arg("--").args(operands);
    }
    cmd
}

/// Lance `cmd` (stdin nul) et attend sa sortie au plus `limit` ; au-delà, il est tué et ramassé.
async fn run(mut cmd: Command, limit: Duration) -> Result<Output, v1::Error> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => err("git_missing", format!("git not found: {e}")),
            _ => err("git_failed", format!("cannot run git: {e}")),
        })?;
    let mut stdout = child.stdout.take().expect("stdout en tube");
    let mut stderr = child.stderr.take().expect("stderr en tube");
    let waited = tokio::time::timeout(limit, async {
        let (mut out, mut errs) = (Vec::new(), Vec::new());
        let (status, ..) = tokio::try_join!(
            child.wait(),
            stdout.read_to_end(&mut out),
            stderr.read_to_end(&mut errs),
        )?;
        Ok::<_, std::io::Error>(Output {
            status,
            stdout: out,
            stderr: errs,
        })
    })
    .await;
    match waited {
        Ok(out) => out.map_err(|e| err("git_failed", format!("git output: {e}"))),
        Err(_) => {
            let _ = child.kill().await;
            Err(err("git_timeout", format!("git timed out after {limit:?}")))
        }
    }
}

/// Code d'erreur d'un échec de git, d'après son stderr.
fn failure_code(stderr: &str) -> &'static str {
    if stderr.contains("dubious ownership") {
        "dubious_ownership"
    } else if stderr.contains("not a git repository") {
        "not_a_git_repository"
    } else {
        "git_failed"
    }
}

/// Verrou d'écriture du checkout `path`, un par `path_key`.
fn lock_of(path: &Path) -> Arc<tokio::sync::Mutex<()>> {
    // ponytail: la table ne se vide jamais, une entrée par checkout écrit ; élaguer si ça compte.
    static LOCKS: LazyLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
        LazyLock::new(Mutex::default);
    let key = path_key(path);
    let mut locks = LOCKS.lock().unwrap_or_else(|e| e.into_inner());
    locks.entry(key).or_default().clone()
}

/// Sérialise les écritures git d'un même checkout. Non réentrant : `git(.., Mode::Write)` le prend
/// lui-même ; qui le tient n'appelle git sur le même chemin qu'en `Mode::Read`, sinon blocage.
pub(crate) async fn write_lock(checkout: &Path) -> tokio::sync::OwnedMutexGuard<()> {
    lock_of(checkout).lock_owned().await
}

/// Fiche de `git worktree list --porcelain -z`.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct WorktreeEntry {
    pub path: PathBuf,
    pub head: String,
    /// `refs/heads/…`.
    pub branch: Option<String>,
    pub bare: bool,
    pub detached: bool,
    pub locked: bool,
    pub prunable: bool,
}

/// Attributs séparés par NUL, fiches par un NUL vide ; attribut inconnu ignoré. La première fiche
/// est le checkout principal.
pub(crate) fn parse_worktree_list(z: &[u8]) -> Vec<WorktreeEntry> {
    let mut list = Vec::new();
    let mut cur: Option<WorktreeEntry> = None;
    for field in z.split(|&b| b == 0) {
        let field = String::from_utf8_lossy(field);
        let (key, value) = field.split_once(' ').unwrap_or((&field, ""));
        if key.is_empty() || key == "worktree" {
            list.extend(cur.take());
        }
        if key == "worktree" {
            cur = Some(WorktreeEntry {
                path: value.into(),
                ..Default::default()
            });
        }
        let Some(e) = cur.as_mut() else { continue };
        match key {
            "HEAD" => e.head = value.into(),
            "branch" => e.branch = Some(value.into()),
            "bare" => e.bare = true,
            "detached" => e.detached = true,
            "locked" => e.locked = true,
            "prunable" => e.prunable = true,
            _ => {}
        }
    }
    list.extend(cur);
    list
}

/// Worktrees du dépôt de `checkout`, principal d'abord. Sous-module ou `--separate-git-dir` : git
/// liste le principal à son dossier git, rendu ici à sa racine (Orca `normalizeMainWorktreePath`,
/// `worktree-list-reader.ts:159-190`), seulement relu depuis le principal lui-même (un worktree lié
/// prendrait sa propre racine pour celle du principal).
pub(crate) async fn worktrees(checkout: &Path) -> Result<Vec<WorktreeEntry>, v1::Error> {
    let out = git(
        checkout,
        &["worktree", "list", "--porcelain", "-z"],
        &[],
        Mode::Read,
    )
    .await?;
    let mut list = parse_worktree_list(out.as_bytes());
    let Some(main) = list.first_mut().filter(|m| !m.bare) else {
        return Ok(list);
    };
    if path_key(&main.path) == path_key(checkout) {
        return Ok(list);
    }
    let args = [
        "rev-parse",
        "--path-format=absolute",
        "--git-dir",
        "--git-common-dir",
        "--show-toplevel",
    ];
    // Échec (dépôt nu…) : la liste telle quelle.
    let Ok(out) = git(checkout, &args, &[], Mode::Read).await else {
        return Ok(list);
    };
    let lines: Vec<&str> = out.lines().collect();
    if let [git_dir, common, top] = lines[..] {
        let common = path_key(Path::new(common));
        if path_key(&main.path) == common && path_key(Path::new(git_dir)) == common {
            main.path = top.into();
        }
    }
    Ok(list)
}

/// Racine du worktree qui contient `path`.
pub(crate) async fn toplevel(path: &Path) -> Result<PathBuf, v1::Error> {
    line(git(path, &["rev-parse", "--show-toplevel"], &[], Mode::Read).await?)
}

/// Dossier git commun (`.git` du checkout principal), absolu.
pub(crate) async fn common_dir(path: &Path) -> Result<PathBuf, v1::Error> {
    let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    line(git(path, &args, &[], Mode::Read).await?)
}

/// Chemin d'une sortie d'une ligne : seul le saut de ligne final est retiré (un chemin peut finir
/// par une espace).
pub(super) fn line(out: String) -> Result<PathBuf, v1::Error> {
    let path = out.strip_suffix('\n').unwrap_or(&out);
    Ok(path.strip_suffix('\r').unwrap_or(path).into())
}

#[cfg(test)]
thread_local! {
    static TEST_ENV: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Environnement ajouté par `git()` sur ce fil (tests `#[tokio::test]` sur un seul fil).
#[cfg(test)]
pub(crate) fn set_env(vars: Vec<(String, String)>) {
    TEST_ENV.with(|e| *e.borrow_mut() = vars);
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::*;
    use crate::projects::path_key;
    use crate::projects::test_git::{IDENTITY_VARS, isolated_env, repo, sh_git};

    fn entry(path: &str) -> WorktreeEntry {
        WorktreeEntry {
            path: path.into(),
            ..Default::default()
        }
    }

    #[test]
    fn porcelain_main_and_linked() {
        let z = b"worktree /r/main\0HEAD 1111\0branch refs/heads/main\0\0\
                  worktree /r/wt\0HEAD 2222\0branch refs/heads/feat\0\0";
        let got = parse_worktree_list(z);
        assert_eq!(
            got,
            vec![
                WorktreeEntry {
                    head: "1111".into(),
                    branch: Some("refs/heads/main".into()),
                    ..entry("/r/main")
                },
                WorktreeEntry {
                    head: "2222".into(),
                    branch: Some("refs/heads/feat".into()),
                    ..entry("/r/wt")
                },
            ]
        );
        assert_eq!(got[0].path, Path::new("/r/main"));
    }

    #[test]
    fn porcelain_detached_locked_prunable() {
        let z = b"worktree /r/main\0HEAD 1111\0branch refs/heads/main\0\0\
                  worktree /r/a\0HEAD 2222\0detached\0locked raison\0\0\
                  worktree /r/b\0HEAD 3333\0branch refs/heads/b\0locked\0\
                  prunable gitdir file points to non-existent location\0\0";
        let got = parse_worktree_list(z);
        assert_eq!(got.len(), 3);
        let a = &got[1];
        assert_eq!(a.path, Path::new("/r/a"));
        assert_eq!(a.head, "2222");
        assert_eq!(a.branch, None);
        assert!(a.detached && a.locked && !a.prunable && !a.bare);
        let b = &got[2];
        assert_eq!(b.branch.as_deref(), Some("refs/heads/b"));
        assert!(b.locked && b.prunable && !b.detached);
    }

    #[test]
    fn porcelain_bare() {
        let z = b"worktree /r/bare.git\0bare\0\0worktree /r/wt\0HEAD 2222\0detached\0\0";
        let got = parse_worktree_list(z);
        assert_eq!(
            got,
            vec![
                WorktreeEntry {
                    bare: true,
                    ..entry("/r/bare.git")
                },
                WorktreeEntry {
                    head: "2222".into(),
                    detached: true,
                    ..entry("/r/wt")
                },
            ]
        );
        assert!(got[0].bare && got[0].head.is_empty());
    }

    #[test]
    fn porcelain_ignores_unknown_attributes() {
        let z = b"worktree /r/main\0HEAD 1111\0futur x y\0branch refs/heads/main\0nouveau\0\0";
        assert_eq!(
            parse_worktree_list(z),
            vec![WorktreeEntry {
                head: "1111".into(),
                branch: Some("refs/heads/main".into()),
                ..entry("/r/main")
            }]
        );
    }

    #[test]
    fn porcelain_path_with_newline() {
        let z = b"worktree /r/a\nb c\0HEAD 1111\0detached\0\0";
        let got = parse_worktree_list(z);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].path, Path::new("/r/a\nb c"));
        assert!(got[0].detached);
    }

    #[test]
    fn failure_code_maps_git_messages() {
        assert_eq!(
            failure_code(
                "fatal: detected dubious ownership in repository at '/r'\nTo add an exception…"
            ),
            "dubious_ownership"
        );
        assert_eq!(
            failure_code("fatal: not a git repository (or any of the parent directories): .git"),
            "not_a_git_repository"
        );
        assert_eq!(failure_code("fatal: invalid reference: nope"), "git_failed");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn slow_command_times_out_and_is_killed() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg(r#"echo $$ > "$0"; exec sleep 30"#)
            .arg(&pid_file);
        let start = std::time::Instant::now();
        let e = run(cmd, Duration::from_millis(50)).await.unwrap_err();
        assert_eq!(e.code, "git_timeout");
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{:?}",
            start.elapsed()
        );
        let pid: i32 = std::fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // SAFETY: `kill(pid, 0)` ne fait que tester l'existence du processus que ce test a lancé.
        let alive = unsafe { libc::kill(pid, 0) } == 0;
        assert!(!alive, "sleep {pid} toujours vivant");
    }

    #[test]
    fn command_env_and_separator() {
        let env = |cmd: &Command, key: &str| {
            cmd.as_std()
                .get_envs()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.map(OsStr::to_owned))
        };
        let operand = OsString::from("-x évil");
        let read = command(
            Path::new("."),
            &["worktree", "add"],
            &[&operand],
            Mode::Read,
        );
        assert_eq!(env(&read, "GIT_TERMINAL_PROMPT"), Some(Some("0".into())));
        assert_eq!(env(&read, "GIT_OPTIONAL_LOCKS"), Some(Some("0".into())));
        assert_eq!(env(&read, "LANGUAGE"), Some(Some("C".into())));
        assert_eq!(env(&read, "LC_MESSAGES"), Some(Some("C".into())));
        assert_eq!(env(&read, "LC_ALL"), None);
        for var in LOCATION_VARS {
            assert_eq!(env(&read, var), Some(None), "{var} retiré");
        }
        for var in IDENTITY_VARS {
            assert_eq!(env(&read, var), Some(None), "{var} retiré");
        }
        let args: Vec<_> = read.as_std().get_args().collect();
        assert_eq!(
            args,
            [
                OsStr::new("worktree"),
                OsStr::new("add"),
                OsStr::new("--"),
                &operand
            ]
        );
        let write = command(Path::new("."), &["status"], &[], Mode::Write);
        assert_eq!(env(&write, "GIT_TERMINAL_PROMPT"), Some(Some("0".into())));
        assert_eq!(env(&write, "GIT_OPTIONAL_LOCKS"), None);
        assert_eq!(
            write.as_std().get_args().collect::<Vec<_>>(),
            [OsStr::new("status")]
        );
    }

    #[tokio::test]
    async fn write_lock_serializes_same_checkout() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        std::fs::create_dir(&a).unwrap();
        let other = dir.path().join("b");
        std::fs::create_dir(&other).unwrap();
        let first = write_lock(&a).await;
        // Même dossier, écrit autrement.
        let same = lock_of(&a.join("..").join("a").join(""));
        assert!(same.try_lock().is_err());
        assert!(lock_of(&other).try_lock().is_ok());
        drop(first);
        assert!(same.try_lock().is_ok());
    }

    #[tokio::test]
    async fn worktrees_lists_real_repo() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        // `Write` et opérande après `--`.
        git(
            &repo,
            &["worktree", "add", "-q", "-b", "feat"],
            &[OsStr::new("../wt")],
            Mode::Write,
        )
        .await
        .unwrap();
        let list = worktrees(&repo).await.unwrap();
        assert_eq!(list.len(), 2, "{list:?}");
        assert_eq!(path_key(&list[0].path), path_key(&repo));
        assert_eq!(list[0].branch.as_deref(), Some("refs/heads/main"));
        assert_eq!(path_key(&list[1].path), path_key(&dir.path().join("wt")));
        assert_eq!(list[1].branch.as_deref(), Some("refs/heads/feat"));
        let common = common_dir(&dir.path().join("wt")).await.unwrap();
        assert_eq!(path_key(&common), path_key(&repo.join(".git")));
    }

    /// `--separate-git-dir` et sous-module : git liste le principal au dossier git ; `worktrees` le
    /// rend à sa racine (Orca `normalizeMainWorktreePath`). Un dépôt nu garde le sien.
    #[tokio::test]
    async fn main_worktree_is_toplevel_for_separate_git_dir_and_submodule() {
        let dir = tempfile::tempdir().unwrap();
        let source = repo(dir.path());
        set_env(isolated_env(dir.path()));
        sh_git(
            dir.path(),
            &[
                "init",
                "-q",
                "-b",
                "main",
                "--separate-git-dir",
                "sep.git",
                "work",
            ],
        );
        let work = dir.path().join("work");
        sh_git(
            &work,
            &["commit", "-q", "--allow-empty", "--no-verify", "-m", "i"],
        );
        let list = worktrees(&work).await.unwrap();
        assert_eq!(list.len(), 1, "{list:?}");
        assert_eq!(path_key(&list[0].path), path_key(&work));

        let outer = dir.path().join("outer");
        std::fs::create_dir(&outer).unwrap();
        sh_git(&outer, &["init", "-q", "-b", "main"]);
        let src = source.to_string_lossy().into_owned();
        sh_git(
            &outer,
            &[
                "-c",
                "protocol.file.allow=always",
                "submodule",
                "add",
                "-q",
                &src,
                "sub",
            ],
        );
        let sub = outer.join("sub");
        let list = worktrees(&sub).await.unwrap();
        assert_eq!(list.len(), 1, "{list:?}");
        assert_eq!(path_key(&list[0].path), path_key(&sub));

        sh_git(dir.path(), &["init", "-q", "--bare", "nu.git"]);
        let bare = dir.path().join("nu.git");
        let list = worktrees(&bare).await.unwrap();
        assert!(
            list[0].bare && path_key(&list[0].path) == path_key(&bare),
            "{list:?}"
        );
    }

    #[tokio::test]
    async fn inherited_git_dir_is_ignored() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let (repo_a, repo_b) = (repo(a.path()), repo(b.path()));
        let mut env = isolated_env(a.path());
        env.push((
            "GIT_DIR".into(),
            repo_b.join(".git").to_string_lossy().into_owned(),
        ));
        set_env(env);
        let common = common_dir(&repo_a).await.unwrap();
        assert_eq!(path_key(&common), path_key(&repo_a.join(".git")));
        assert_eq!(
            path_key(&toplevel(&repo_a).await.unwrap()),
            path_key(&repo_a)
        );
    }

    #[tokio::test]
    async fn toplevel_from_subdir_and_not_a_repo() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        let sub = repo.join("src").join("deep");
        std::fs::create_dir_all(&sub).unwrap();
        let top = toplevel(&sub).await.unwrap();
        assert_eq!(path_key(&top), path_key(&repo));
        let plain = dir.path().join("plain");
        std::fs::create_dir(&plain).unwrap();
        assert_eq!(
            toplevel(&plain).await.unwrap_err().code,
            "not_a_git_repository"
        );
        let missing = dir.path().join("absent");
        assert_eq!(toplevel(&missing).await.unwrap_err().code, "not_found");
    }
}
