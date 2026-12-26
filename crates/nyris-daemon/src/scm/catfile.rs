//! Lecture des blobs par `git cat-file --batch`, un processus par emplacement fermé après `IDLE`
//! d'inactivité. D'après Orca (MIT, commit `aa011193`,
//! `src/main/git/source-control/diffs/git-cat-file-batch-pool.ts`), code écrit pour Nyris.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use nyris_protocol::v1;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout};
use tokio::time::Instant;

use crate::projects::err;
use crate::projects::git::{self, GIT_TIMEOUT, Mode};

/// Un processus oisif depuis autant est fermé.
const IDLE: Duration = Duration::from_secs(5);
/// En-tête `<sha> <type> <taille>` au plus.
const HEADER_MAX: u64 = 256;

struct Worker {
    _child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    used: Instant,
}

type Slot = Arc<tokio::sync::Mutex<Option<Worker>>>;

/// Processus par emplacement ; une entrée vide est relancée à la demande.
static POOL: LazyLock<Mutex<HashMap<PathBuf, Slot>>> = LazyLock::new(Default::default);

/// Sha complet d'un objet : 40 (SHA-1) ou 64 (SHA-256) chiffres hexadécimaux, rien d'autre (aucune
/// révision, aucun `HEAD:chemin` : `--batch` les accepterait).
pub(crate) fn is_sha(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Contenu du blob `sha` de l'emplacement `checkout`, `max` octets au plus. Absent (élagué par `git gc`) :
/// `undo_stale`. Hors ligne (`GIT_NO_LAZY_FETCH`, aucun transport), sans filtre ni `fsmonitor`. Au plus
/// `GIT_TIMEOUT` ; un processus en faute (délai, taille, en-tête illisible) est tué et oublié : son flux ne
/// se resynchronise pas.
pub(crate) async fn read_blob(
    checkout: &Path,
    sha: &str,
    max: usize,
) -> Result<Vec<u8>, v1::Error> {
    if !is_sha(sha) {
        return Err(err(
            "invalid_argument",
            format!("not an object id: {sha:?}"),
        ));
    }
    let slot = {
        let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
        pool.entry(checkout.to_path_buf()).or_default().clone()
    };
    let mut held = slot.lock().await;
    let fresh = held.is_none();
    if fresh {
        *held = Some(spawn(checkout)?);
    }
    let worker = held.as_mut().expect("posé juste avant");
    let asked = tokio::time::timeout(GIT_TIMEOUT, ask(worker, sha, max)).await;
    let out = match asked {
        Ok(Ok(Answer::Blob(bytes))) => Ok(bytes),
        Ok(Ok(Answer::Missing)) => Err(err(
            "undo_stale",
            format!("object {sha} is gone: snapshot pruned by git gc"),
        )),
        Ok(Err(e)) => {
            *held = None;
            Err(e)
        }
        Err(_) => {
            *held = None;
            Err(err("git_timeout", "git cat-file timed out"))
        }
    };
    if let Some(w) = held.as_mut() {
        w.used = Instant::now();
    }
    drop(held);
    if fresh {
        reap(slot);
    }
    out
}

/// `git cat-file --batch` dans `checkout`. Lancé depuis la tâche appelante : sous test, l'environnement de
/// `git::set_env` est celui de ce fil.
fn spawn(checkout: &Path) -> Result<Worker, v1::Error> {
    let args = [
        "--no-optional-locks",
        "-c",
        "core.fsmonitor=false",
        "cat-file",
        "--batch",
    ];
    let mut cmd = git::command(checkout, &args, &[], Mode::Read);
    let mut child = cmd
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(git::launch_error)?;
    let stdin = child.stdin.take().expect("stdin en tube");
    let stdout = BufReader::new(child.stdout.take().expect("stdout en tube"));
    Ok(Worker {
        _child: child,
        stdin,
        stdout,
        used: Instant::now(),
    })
}

/// Ferme le processus de `slot` dès qu'il est resté `IDLE` sans servir.
fn reap(slot: Slot) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(IDLE).await;
            let mut held = slot.lock().await;
            match held.as_ref() {
                None => return,
                Some(w) if w.used.elapsed() >= IDLE => {
                    *held = None;
                    return;
                }
                Some(_) => {}
            }
        }
    });
}

enum Answer {
    Blob(Vec<u8>),
    Missing,
}

async fn ask(w: &mut Worker, sha: &str, max: usize) -> Result<Answer, v1::Error> {
    let io = |e: std::io::Error| err("git_failed", format!("git cat-file: {e}"));
    let garbled = || err("git_failed", "git cat-file: unreadable answer");
    w.stdin
        .write_all(format!("{sha}\n").as_bytes())
        .await
        .map_err(io)?;
    w.stdin.flush().await.map_err(io)?;
    let mut header = Vec::new();
    (&mut w.stdout)
        .take(HEADER_MAX)
        .read_until(b'\n', &mut header)
        .await
        .map_err(io)?;
    let header = std::str::from_utf8(&header).map_err(|_| garbled())?;
    let header = header.strip_suffix('\n').ok_or_else(garbled)?;
    let fields: Vec<&str> = header.split(' ').collect();
    match fields[..] {
        [s, "missing"] if s.eq_ignore_ascii_case(sha) => Ok(Answer::Missing),
        [s, "blob", size] if s.eq_ignore_ascii_case(sha) => {
            let size: usize = size.parse().map_err(|_| garbled())?;
            if size > max {
                return Err(err(
                    "snapshot_too_large",
                    format!("blob {sha} is {size} bytes, over {max}"),
                ));
            }
            let mut bytes = vec![0; size + 1];
            w.stdout.read_exact(&mut bytes).await.map_err(io)?;
            if bytes.pop() != Some(b'\n') {
                return Err(garbled());
            }
            Ok(Answer::Blob(bytes))
        }
        [s, _, _] if s.eq_ignore_ascii_case(sha) => Err(err(
            "invalid_argument",
            format!("object {sha} is not a blob"),
        )),
        _ => Err(garbled()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::git::set_env;
    use crate::projects::test_git::{isolated_env, repo};

    #[test]
    fn only_full_shas() {
        assert!(is_sha(&"a".repeat(40)) && is_sha(&"0F".repeat(32)));
        for bad in [
            "HEAD",
            "HEAD:f",
            &"a".repeat(39),
            &format!("{}\n", "a".repeat(40)),
        ] {
            assert!(!is_sha(bad), "{bad:?}");
        }
    }

    /// Un blob lu, deux fois par le même processus ; trop gros refusé puis relu ; un commit refusé ; un sha
    /// inconnu : `undo_stale`.
    #[tokio::test]
    async fn reads_blobs_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo(dir.path());
        set_env(isolated_env(dir.path()));
        std::fs::write(repo.join("f"), "bonjour\n").unwrap();
        let out = std::process::Command::new("git")
            .args(["hash-object", "-w", "f"])
            .current_dir(&repo)
            .envs(isolated_env(dir.path()))
            .env("HOME", dir.path())
            .env_remove("XDG_CONFIG_HOME")
            .output()
            .unwrap();
        let sha = String::from_utf8(out.stdout).unwrap().trim().to_owned();
        for _ in 0..2 {
            assert_eq!(read_blob(&repo, &sha, 64).await.unwrap(), b"bonjour\n");
        }
        assert_eq!(
            read_blob(&repo, &sha, 3).await.unwrap_err().code,
            "snapshot_too_large"
        );
        assert_eq!(read_blob(&repo, &sha, 64).await.unwrap(), b"bonjour\n");
        let e = read_blob(&repo, "HEAD", 64).await.unwrap_err();
        assert_eq!(e.code, "invalid_argument");
        let e = read_blob(&repo, &"b".repeat(40), 64).await.unwrap_err();
        assert_eq!(e.code, "undo_stale");
        assert!(e.message.contains("pruned"), "{}", e.message);
    }
}
