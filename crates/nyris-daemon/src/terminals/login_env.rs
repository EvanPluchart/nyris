//! Environnement de connexion de l'utilisateur (spec §5.3) : une app lancée depuis le Finder n'a pas le
//! `PATH` d'un terminal. Le démon lance une fois, en arrière-plan, le shell de connexion de
//! l'utilisateur en interactif, qui affiche son environnement (`env -0`) entre deux marqueurs : ce que
//! ses fichiers de configuration écrivent autour est jeté.

use std::time::Duration;

/// Variables propres au shell qui a servi à la résolution, jamais reprises.
#[cfg(unix)]
const SHELL_LOCAL: &[&str] = &["PWD", "OLDPWD", "SHLVL", "_"];

/// Environnement du shell de connexion `shell` (son argv, `-l` compris), ou `None` s'il ne répond pas
/// en `timeout` (le démon garde alors le sien). Toujours `None` sous Windows : pas de shell de
/// connexion, l'environnement d'une app y est déjà celui de la session.
#[cfg(windows)]
pub(crate) async fn resolve_login_env(
    _shell: &[String],
    _timeout: Duration,
) -> Option<Vec<(String, String)>> {
    None
}

#[cfg(unix)]
pub(crate) async fn resolve_login_env(
    shell: &[String],
    timeout: Duration,
) -> Option<Vec<(String, String)>> {
    use tokio::io::AsyncReadExt;

    let (program, args) = shell.split_first()?;
    let marker = format!("__NYRIS_ENV_{}__", uuid::Uuid::now_v7().simple());
    // Compris par sh, bash, zsh et fish ; les marqueurs ne contiennent que des caractères sûrs.
    let script = format!("printf '%s' {marker}; command env -0; printf '%s' {marker}");
    let mut child = tokio::process::Command::new(program)
        .args(args)
        .args(["-i", "-c", &script])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        // Son propre groupe : tué en entier (aides lancées par les fichiers de l'utilisateur
        // comprises), sans toucher au démon.
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .inspect_err(|e| tracing::warn!(shell = program, error = %e, "shell de connexion"))
        .ok()?;
    let pid = child.id();
    let mut stdout = child.stdout.take()?;
    // Lu jusqu'au second marqueur, pas jusqu'à la fin du flux : une aide restée en arrière-plan
    // peut garder la sortie ouverte.
    let read = async {
        let mut out = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            if let Some(env) = between_markers(&out, marker.as_bytes()) {
                return Some(env);
            }
            match stdout.read(&mut chunk).await {
                Ok(0) | Err(_) => return None,
                Ok(n) => out.extend_from_slice(&chunk[..n]),
            }
        }
    };
    let env = tokio::time::timeout(timeout, read).await.ok().flatten();
    if let Some(pid) = pid.and_then(|p| i32::try_from(p).ok()) {
        // SAFETY: `kill(2)` n'a pas de précondition mémoire ; `-pid` vise le groupe que ce `spawn` a
        // créé (son chef n'est pas encore récolté : le numéro n'a pas pu être réattribué).
        unsafe { libc::kill(-pid, libc::SIGKILL) };
    }
    let _ = child.wait().await;
    if env.is_none() {
        tracing::warn!(
            shell = program,
            "environnement de connexion non résolu en {timeout:?}"
        );
    }
    env
}

/// Variables `clé=valeur` séparées par NUL entre deux `marker`.
#[cfg(unix)]
fn between_markers(out: &[u8], marker: &[u8]) -> Option<Vec<(String, String)>> {
    let find = |from: usize| {
        out.get(from..)?
            .windows(marker.len())
            .position(|w| w == marker)
            .map(|at| from + at)
    };
    let start = find(0)? + marker.len();
    let end = find(start)?;
    let env = out[start..end]
        .split(|&b| b == 0)
        .filter_map(|entry| {
            let (key, value) = std::str::from_utf8(entry).ok()?.split_once('=')?;
            (!key.is_empty() && !SHELL_LOCAL.contains(&key))
                .then(|| (key.to_owned(), value.to_owned()))
        })
        .collect();
    Some(env)
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::time::Instant;

    use super::*;

    /// Faux shell exécutable `script` dans `dir`.
    fn fake_shell(dir: &Path, script: &str) -> PathBuf {
        let path = dir.join("faux-shell");
        std::fs::write(&path, format!("#!/bin/sh\n{script}")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// Le bruit des fichiers de l'utilisateur (avant et après) est jeté ; les variables propres au
    /// shell aussi.
    #[tokio::test]
    async fn login_env_strips_rc_noise() {
        let dir = tempfile::tempdir().unwrap();
        // Comme `zsh -l -i -c <commande>` : la commande est le dernier argument.
        let shell = fake_shell(
            dir.path(),
            "echo 'BRUIT=avant'\nexport NYRIS_FAUX=\"a b\nc\"\nfor last; do :; done\neval \"$last\"\necho 'BRUIT=apres'\n",
        );
        let argv = [shell.to_string_lossy().into_owned(), "-l".into()];
        let env = resolve_login_env(&argv, Duration::from_secs(5))
            .await
            .unwrap();
        let get = |k: &str| {
            env.iter()
                .find(|(key, _)| key == k)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get("NYRIS_FAUX"), Some("a b\nc"));
        assert_eq!(get("BRUIT"), None);
        for key in SHELL_LOCAL {
            assert_eq!(get(key), None, "{key}");
        }
        assert!(get("PATH").is_some());
    }

    /// Un shell qui ne répond pas : `None` dans le délai, et il est tué (lui seul, par son groupe).
    #[tokio::test]
    async fn login_env_timeout_falls_back() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let shell = fake_shell(
            dir.path(),
            &format!("echo $$ > '{}'\nexec sleep 10\n", pid_file.display()),
        );
        let argv = [shell.to_string_lossy().into_owned(), "-l".into()];
        let start = Instant::now();
        let env = resolve_login_env(&argv, Duration::from_millis(500)).await;
        assert!(env.is_none(), "{env:?}");
        assert!(
            start.elapsed() < Duration::from_secs(3),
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
        assert!(!alive, "faux shell {pid} toujours vivant");
    }
}
