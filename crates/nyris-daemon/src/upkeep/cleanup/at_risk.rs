//! Fichiers ignorés que `git worktree remove` effacerait sans copie identique à l'emplacement principal
//! (`.env`, réglages locaux). Le régénérable et les liens symboliques ne sont jamais à risque. La liste
//! (git) et les comparaisons (disque) ont chacune leur échéance ; un plafond, une échéance, un fichier
//! illisible ou un échec donnent `complete: false`, compté comme à risque : jamais « propre » faute de
//! preuve. Les noms viennent du dépôt : non fiables, jamais journalisés.
//!
//! Repris d'Orca (commit aa011193), Copyright (c) 2026 Lovecast Inc., licence MIT (voir
//! `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`) : `src/main/git/worktrees/removal/
//! worktree-at-risk-local-files.ts`, `regenerable-local-paths.ts` et `src/shared/worktree/removal/
//! at-risk-local-files.ts` (liste, plafonds, verdict par entrée, tri `.env*` d'abord). La règle MSBuild
//! d'Orca (`bin/` et `obj/` à côté d'un `.csproj`) n'est pas portée : ces dossiers restent à risque.

use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tokio::sync::OwnedMutexGuard;

use crate::scm::admission::Queue;
use crate::scm::config::Neutral;
use crate::scm::diff::nul_fields;
use crate::scm::exec::{GitCmd, Kind};

/// Dépendances, sorties de build et caches qu'un checkout neuf régénère (les 35 d'Orca, dont les 9 de la
/// spec, décision 9).
const REGENERABLE_DIRS: [&str; 35] = [
    "node_modules",
    "bower_components",
    ".pnpm-store",
    ".yarn",
    "dist",
    "build",
    "out",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".angular",
    ".expo",
    ".output",
    ".vite",
    ".turbo",
    ".parcel-cache",
    ".cache",
    "target",
    ".gradle",
    ".dart_tool",
    "Pods",
    "vendor",
    "_build",
    ".terraform",
    "DerivedData",
    ".build",
    ".venv",
    "venv",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".tox",
    "coverage",
    ".nyc_output",
];
const DISPOSABLE_FILES: [&str; 4] = [".DS_Store", "Thumbs.db", "desktop.ini", ".eslintcache"];
const DISPOSABLE_SUFFIXES: [&str; 4] = [".pyc", ".pyo", ".tsbuildinfo", ".log"];
const SAMPLE: usize = 3;
const PATHS_MAX: usize = 200;

/// Plafonds d'Orca ; abaissés par les tests.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Caps {
    /// Échéance de la liste, puis celle des comparaisons.
    pub deadline: Duration,
    pub listed: usize,
    pub entries: usize,
    pub bytes: u64,
    pub file_bytes: u64,
}

impl Default for Caps {
    fn default() -> Self {
        Caps {
            deadline: Duration::from_secs(8),
            listed: 5000,
            entries: 1000,
            bytes: 32 << 20,
            file_bytes: 4 << 20,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct AtRisk {
    pub count: u32,
    /// Trois chemins, `.env*` d'abord.
    pub sample: Vec<String>,
    /// Triés comme `sample`, 200 au plus.
    pub paths: Vec<String>,
    pub complete: bool,
}

pub(crate) fn has_risk(a: &AtRisk) -> bool {
    a.count > 0 || !a.complete
}

fn regenerable_dir(name: &str) -> bool {
    REGENERABLE_DIRS.contains(&name)
}

fn disposable_file(name: &str) -> bool {
    DISPOSABLE_FILES.contains(&name) || DISPOSABLE_SUFFIXES.iter().any(|s| name.ends_with(s))
}

/// Chemin relatif (`/` final : dossier) régénéré par un checkout neuf.
pub(crate) fn is_regenerable(rel: &str) -> bool {
    let dir = rel.ends_with('/');
    let mut segments: Vec<&str> = rel.split('/').filter(|s| !s.is_empty()).collect();
    let name = segments.pop().unwrap_or_default();
    segments.iter().any(|s| regenerable_dir(s))
        || if dir {
            regenerable_dir(name)
        } else {
            disposable_file(name)
        }
}

/// Fichiers ignorés listés par git, hors régénérable ; `complete` faux au-delà de `caps.listed`, sur
/// une échéance ou un échec.
#[derive(Debug, Default)]
pub(crate) struct Listing {
    pub paths: Vec<String>,
    pub complete: bool,
}

/// `git ls-files` des fichiers ignorés de `ws`, en flux (jamais toute la sortie en mémoire), en
/// arrière-plan, neutralisé, sans transport.
pub(crate) async fn list(ws: &Path, neutral: &Neutral, caps: &Caps) -> Listing {
    let args = [
        "ls-files",
        "-z",
        "--others",
        "--ignored",
        "--exclude-standard",
        "--directory",
        "--no-empty-directory",
    ];
    let mut cmd = GitCmd::new(ws, Queue::Background, Kind::Read(caps.deadline), &[]);
    cmd.args = args.iter().map(OsString::from).collect();
    neutral.apply(&mut cmd);
    cmd.no_net = true;
    let (mut paths, mut over, mut partial) = (Vec::new(), false, Vec::new());
    let read = cmd
        .run_streamed(|chunk| {
            nul_fields(&mut partial, chunk, |name| {
                let rel = String::from_utf8_lossy(name);
                if rel.is_empty() || is_regenerable(&rel) {
                    return;
                }
                if paths.len() < caps.listed {
                    paths.push(rel.into_owned());
                } else {
                    over = true;
                }
            });
        })
        .await;
    // Une échéance, un échec : le reste non listé est inconnu, jamais sûr.
    let complete = read.is_ok() && !over && partial.is_empty();
    Listing { paths, complete }
}

/// Liste sous `held` (le `write_lock` de l'espace), rendu avant les comparaisons.
pub(crate) async fn read(
    ws: &Path,
    main: Option<&Path>,
    neutral: &Neutral,
    held: OwnedMutexGuard<()>,
    caps: &Caps,
) -> AtRisk {
    let listing = list(ws, neutral, caps).await;
    drop(held);
    compare(ws, main, listing, caps).await
}

/// Ce que la suppression perdrait de `listing`. Sans emplacement principal : tout.
pub(crate) async fn compare(
    ws: &Path,
    main: Option<&Path>,
    listing: Listing,
    caps: &Caps,
) -> AtRisk {
    let Some(main) = main else {
        return summarize(listing.paths, listing.complete);
    };
    let (ws, main, caps) = (ws.to_path_buf(), main.to_path_buf(), *caps);
    let deadline = Instant::now() + caps.deadline;
    // Sur un fil : les lectures de fichiers bloquent. Un montage figé : l'échéance répond sans lui.
    // ponytail: réservoir bloquant de tokio ; un montage figé y garde un fil, et l'arrêt du runtime l'attend
    // (un fil à soi comme `space::walk_thread` sinon).
    let work = tokio::task::spawn_blocking(move || {
        let mut budget = Budget {
            entries: caps.entries,
            bytes: caps.bytes,
            file_bytes: caps.file_bytes,
            deadline,
            ws_real: dunce::canonicalize(&ws).unwrap_or_else(|_| ws.clone()),
        };
        let mut risky = Vec::new();
        let mut unverified = false;
        for rel in listing.paths {
            if !budget.left() {
                unverified = true;
                break;
            }
            match verdict(&ws.join(&rel), &main.join(&rel), &mut budget) {
                Verdict::Saved => {}
                Verdict::Unsaved => risky.push(rel),
                Verdict::Unknown => unverified = true,
            }
        }
        summarize(risky, listing.complete && !unverified)
    });
    match tokio::time::timeout(caps.deadline + Duration::from_secs(1), work).await {
        Ok(Ok(found)) => found,
        _ => AtRisk::default(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Verdict {
    Saved,
    Unsaved,
    Unknown,
}

struct Budget {
    entries: usize,
    bytes: u64,
    file_bytes: u64,
    deadline: Instant,
    ws_real: PathBuf,
}

impl Budget {
    fn left(&self) -> bool {
        self.entries > 0 && Instant::now() < self.deadline
    }

    fn spend(&mut self) -> bool {
        let ok = self.left();
        self.entries = self.entries.saturating_sub(1);
        ok
    }
}

fn verdict(entry: &Path, main: &Path, b: &mut Budget) -> Verdict {
    if !b.spend() {
        return Verdict::Unknown;
    }
    // Git vient de le voir : un échec dit une course ou un nom mal décodé.
    let Ok(meta) = fs::symlink_metadata(entry) else {
        return Verdict::Unknown;
    };
    // La suppression délie le lien sans toucher sa cible.
    if meta.file_type().is_symlink() {
        Verdict::Saved
    } else if meta.is_dir() {
        dir_verdict(entry, main, b)
    } else if meta.is_file() {
        file_verdict(entry, meta.len(), main, b)
    } else {
        Verdict::Saved
    }
}

fn dir_verdict(dir: &Path, main: &Path, b: &mut Budget) -> Verdict {
    let Ok(children) = fs::read_dir(dir) else {
        return Verdict::Unknown;
    };
    for child in children {
        let Ok(child) = child else {
            return Verdict::Unknown;
        };
        let name = child.file_name();
        let Ok(kind) = child.file_type() else {
            return Verdict::Unknown;
        };
        let regenerable = match name.to_str() {
            Some(n) if kind.is_dir() => regenerable_dir(n),
            Some(n) => !kind.is_symlink() && disposable_file(n),
            None => false,
        };
        if regenerable {
            if !b.spend() {
                return Verdict::Unknown;
            }
            continue;
        }
        let v = verdict(&dir.join(&name), &main.join(&name), b);
        if v != Verdict::Saved {
            return v;
        }
    }
    Verdict::Saved
}

fn file_verdict(file: &Path, size: u64, main: &Path, b: &mut Budget) -> Verdict {
    let resolved = match fs::canonicalize(main) {
        Ok(p) => p,
        Err(e) if e.kind() == ErrorKind::NotFound => return Verdict::Unsaved,
        Err(_) => return Verdict::Unknown,
    };
    // Un lien du principal vers cet espace n'est pas une copie : la suppression efface sa cible.
    let resolved = dunce::simplified(&resolved);
    if resolved.starts_with(&b.ws_real) {
        return Verdict::Unsaved;
    }
    let Ok(meta) = fs::metadata(resolved) else {
        return Verdict::Unknown;
    };
    if !meta.is_file() || meta.len() != size {
        return Verdict::Unsaved;
    }
    if size > b.file_bytes || size.saturating_mul(2) > b.bytes {
        return Verdict::Unknown;
    }
    b.bytes -= size * 2;
    match (fs::read(file), fs::read(resolved)) {
        (Ok(a), Ok(m)) if a == m => Verdict::Saved,
        (Ok(_), Ok(_)) => Verdict::Unsaved,
        _ => Verdict::Unknown,
    }
}

/// `.env*` d'abord, puis les moins profonds, puis par nom.
fn summarize(mut paths: Vec<String>, complete: bool) -> AtRisk {
    let env = |p: &str| {
        let name = p
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or_default();
        !name.starts_with(".env")
    };
    paths.sort_by(|a, b| {
        (env(a), a.split('/').count(), a.as_str()).cmp(&(env(b), b.split('/').count(), b.as_str()))
    });
    AtRisk {
        count: u32::try_from(paths.len()).unwrap_or(u32::MAX),
        sample: paths.iter().take(SAMPLE).cloned().collect(),
        paths: paths.into_iter().take(PATHS_MAX).collect(),
        complete,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::git::set_env;
    use crate::projects::test_git::{isolated_env, repo, sh_git};

    /// Dépôt principal `repo` qui ignore `.env`, `notes.txt`, `node_modules/`, `target/` et `*.log`, et son
    /// worktree lié `lie`.
    fn bench() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let main = repo(dir.path());
        set_env(isolated_env(dir.path()));
        fs::write(
            main.join(".gitignore"),
            ".env*\nnotes.txt\nnode_modules/\ntarget/\n.DS_Store\n*.log\nlien\n",
        )
        .unwrap();
        sh_git(&main, &["add", ".gitignore"]);
        sh_git(&main, &["commit", "-q", "--no-verify", "-m", "ignore"]);
        let wt = dir.path().join("lie");
        sh_git(
            &main,
            &["worktree", "add", "-q", "-b", "lie", wt.to_str().unwrap()],
        );
        (dir, main, wt)
    }

    async fn run(wt: &Path, main: &Path, caps: &Caps) -> AtRisk {
        let held = crate::scm::status::status_lock(wt).await.unwrap();
        read(wt, Some(main), &Neutral::default(), held, caps).await
    }

    #[test]
    fn regenerable_list_is_orca() {
        assert_eq!(REGENERABLE_DIRS.len(), 35);
        let spec = [
            "node_modules",
            "target",
            "dist",
            "build",
            ".next",
            ".turbo",
            ".venv",
            "__pycache__",
            ".gradle",
        ];
        assert!(spec.iter().all(|d| is_regenerable(&format!("{d}/"))));
        assert!(is_regenerable("a/node_modules/x/.env"));
        assert!(is_regenerable("x.pyc") && is_regenerable("a/.DS_Store"));
        assert!(!is_regenerable(".env") && !is_regenerable("target") && !is_regenerable("a/b/"));
    }

    #[tokio::test]
    async fn env_file_blocks() {
        let (_dir, main, wt) = bench();
        fs::write(wt.join(".env"), "SECRET=1").unwrap();
        let a = run(&wt, &main, &Caps::default()).await;
        assert_eq!(
            a,
            AtRisk {
                count: 1,
                sample: vec![".env".into()],
                paths: vec![".env".into()],
                complete: true
            }
        );
        assert!(has_risk(&a));
    }

    #[tokio::test]
    async fn regenerable_never_blocks() {
        let (_dir, main, wt) = bench();
        for d in ["node_modules/pkg", "target/debug"] {
            fs::create_dir_all(wt.join(d)).unwrap();
            fs::write(wt.join(d).join("f"), "x").unwrap();
        }
        fs::write(wt.join(".DS_Store"), "x").unwrap();
        fs::write(wt.join("build.log"), "x").unwrap();
        let a = run(&wt, &main, &Caps::default()).await;
        assert_eq!((a.count, a.complete), (0, true), "{a:?}");
        assert!(!has_risk(&a));
    }

    #[tokio::test]
    async fn identical_copy_saved() {
        let (_dir, main, wt) = bench();
        fs::write(wt.join(".env"), "SECRET=1").unwrap();
        fs::write(main.join(".env"), "SECRET=1").unwrap();
        fs::write(wt.join("notes.txt"), "a").unwrap();
        fs::write(main.join("notes.txt"), "b").unwrap();
        let a = run(&wt, &main, &Caps::default()).await;
        assert_eq!(
            (a.count, a.paths, a.complete),
            (1, vec!["notes.txt".into()], true)
        );
    }

    #[tokio::test]
    async fn env_sorted_first() {
        let (_dir, main, wt) = bench();
        for f in ["notes.txt", ".env.local", ".env"] {
            fs::write(wt.join(f), "x").unwrap();
        }
        let a = run(&wt, &main, &Caps::default()).await;
        assert_eq!(a.sample, [".env", ".env.local", "notes.txt"]);
    }

    #[tokio::test]
    async fn incomplete_counts_as_risk() {
        let (_dir, main, wt) = bench();
        for f in ["notes.txt", ".env"] {
            fs::write(wt.join(f), "x").unwrap();
            fs::write(main.join(f), "x").unwrap();
        }
        let full = run(&wt, &main, &Caps::default()).await;
        assert!(!has_risk(&full), "{full:?}");
        for caps in [
            Caps {
                listed: 1,
                ..Caps::default()
            },
            Caps {
                entries: 1,
                ..Caps::default()
            },
            Caps {
                file_bytes: 0,
                ..Caps::default()
            },
            Caps {
                deadline: Duration::ZERO,
                ..Caps::default()
            },
        ] {
            let a = run(&wt, &main, &caps).await;
            assert!(!a.complete && has_risk(&a), "{caps:?} : {a:?}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn symlink_saved() {
        let (dir, main, wt) = bench();
        let outside = dir.path().join("dehors");
        fs::write(&outside, "x").unwrap();
        std::os::unix::fs::symlink(&outside, wt.join("lien")).unwrap();
        let a = run(&wt, &main, &Caps::default()).await;
        assert_eq!((a.count, a.complete), (0, true), "{a:?}");
        // Un lien du principal vers l'espace n'est pas une copie.
        fs::write(wt.join(".env"), "x").unwrap();
        std::os::unix::fs::symlink(wt.join(".env"), main.join(".env")).unwrap();
        let a = run(&wt, &main, &Caps::default()).await;
        assert_eq!(a.paths, [".env"]);
    }

    /// Un dossier ignoré est comparé entrée par entrée.
    #[tokio::test]
    async fn ignored_dir_compared_per_entry() {
        let (_dir, main, wt) = bench();
        fs::write(main.join(".gitignore"), "conf/\n").unwrap();
        fs::write(wt.join(".gitignore"), "conf/\n").unwrap();
        for root in [&wt, &main] {
            fs::create_dir_all(root.join("conf/node_modules")).unwrap();
            fs::write(root.join("conf/a"), "1").unwrap();
        }
        fs::write(wt.join("conf/node_modules/x"), "y").unwrap();
        let a = run(&wt, &main, &Caps::default()).await;
        assert_eq!((a.count, a.complete), (0, true), "{a:?}");
        fs::write(wt.join("conf/b"), "2").unwrap();
        let a = run(&wt, &main, &Caps::default()).await;
        assert_eq!(a.paths, ["conf/"]);
    }
}
