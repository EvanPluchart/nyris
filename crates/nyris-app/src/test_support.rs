//! Démon et pty-host réels pour les tests, dans un `NYRIS_HOME` temporaire.
//!
//! Binaires `nyris-daemon` et `nyris-pty-host` cherchés dans `target/<profil>/`, au-dessus de
//! l'exécutable de test, et passés aux processus lancés (`NYRIS_PTY_HOST_BIN` pour le
//! démon) : l'environnement du processus de test n'est pas touché. Absents : le test est sauté avec un
//! message, sauf si `NYRIS_REQUIRE_DAEMON_TESTS=1` (CI) : échec. Les deux processus sont tués par leur
//! PID (`Child::kill`) à la destruction, démon d'abord ; aucun démon détaché n'est lancé
//! (`ensure_daemon` jamais appelé). Le démon lance git dans un environnement isolé (`test_git`, celui
//! des tests du démon) : ni la configuration ni l'identité du propriétaire.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use nyris_protocol::v1;
use nyris_runtime::Paths;
use nyris_runtime::client::{Connection, connect};
use nyris_runtime::endpoint::{Liveness, probe};
use nyris_runtime::token;

#[path = "../../nyris-daemon/src/projects/test_git.rs"]
mod test_git;

// La fenêtre réelle sur ce démon, et git isolé, pour les tests des autres modules.
// ponytail: `Harness`, `frame` (tâches 4, 5) et `sh_git` (tâche 8) n'ont pas encore d'appelant.
#[allow(unused_imports)]
pub(crate) use crate::workspace::harness::{Harness, block, frame, init, open_shell, wait};
#[allow(unused_imports)]
pub(crate) use test_git::sh_git;

const WAIT: Duration = Duration::from_secs(10);

/// Attend `cond` sans fenêtre (modèle seul), en laissant tourner l'app et passer le temps (E/S
/// du démon) ; échec après 20 s. Avec une fenêtre : `wait`.
pub(crate) fn until(
    cx: &mut gpui::TestAppContext,
    what: &str,
    mut cond: impl FnMut(&mut gpui::TestAppContext) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        cx.run_until_parked();
        if cond(cx) {
            return;
        }
        assert!(Instant::now() < deadline, "jamais : {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Dépôt git `<dir>/repo` (branche `main`, un commit vide), configuration isolée dans `<dir>`.
pub fn git_repo(dir: &Path) -> PathBuf {
    test_git::repo(dir)
}

/// Processus lancé par le test ; tué par son PID à la destruction.
struct Proc(Child);

impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Démon et pty-host d'un dossier temporaire (champs détruits dans l'ordre : démon, pty-host,
/// dossier).
pub struct Daemon {
    daemon: Option<Proc>,
    _host: Proc,
    pub paths: Paths,
    daemon_bin: PathBuf,
    host_bin: PathBuf,
    _dir: tempfile::TempDir,
}

/// Premier dossier parent de l'exécutable de test qui contient `name` : `target/<profil>/` est le
/// parent de `deps/` (ancienne disposition de cargo) ou de `build/nyris-app/<hash>/out/` (`build-dir`).
fn bin(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    exe.ancestors()
        .skip(1)
        .take(5)
        .map(|dir| dir.join(&name))
        .find(|p| p.is_file())
}

impl Daemon {
    /// `None` (message affiché) si les binaires manquent et que la CI ne les exige pas.
    pub async fn start() -> Option<Daemon> {
        let (Some(daemon_bin), Some(host_bin)) = (bin("nyris-daemon"), bin("nyris-pty-host"))
        else {
            let required = std::env::var("NYRIS_REQUIRE_DAEMON_TESTS").is_ok_and(|v| v == "1");
            let message = "binaires nyris-daemon / nyris-pty-host absents de target/<profil>/ \
                           (nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host)";
            assert!(!required, "{message}");
            eprintln!("test sauté : {message}");
            return None;
        };
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        // Le pty-host d'abord, jeton publié : le démon s'y attache au lieu d'en lancer un.
        let mut host = spawn(&host_bin, &host_bin, &paths, dir.path());
        let endpoint = paths.pty_host_endpoint().unwrap();
        let deadline = Instant::now() + WAIT;
        while !(token::read(&paths.pty_host_token_path()).is_ok()
            && probe(&endpoint).await == Liveness::Connected)
        {
            assert!(host.0.try_wait().unwrap().is_none(), "pty-host sorti");
            assert!(Instant::now() < deadline, "pty-host pas prêt");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let mut daemon = Daemon {
            daemon: None,
            _host: host,
            paths,
            daemon_bin,
            host_bin,
            _dir: dir,
        };
        daemon.start_daemon().await;
        Some(daemon)
    }

    /// Lance le démon (pty-host gardé : les terminaux survivent à un arrêt) et attend qu'il réponde.
    pub async fn start_daemon(&mut self) {
        assert!(self.daemon.is_none(), "démon déjà lancé");
        self.daemon = Some(spawn(
            &self.daemon_bin,
            &self.host_bin,
            &self.paths,
            self._dir.path(),
        ));
        let deadline = Instant::now() + WAIT;
        while connect(&self.paths, v1::ClientKind::Desktop).await.is_err() {
            assert!(Instant::now() < deadline, "démon pas prêt");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Tue le démon seul (par son PID), le pty-host continue.
    pub fn stop_daemon(&mut self) {
        drop(self.daemon.take());
    }

    pub async fn connect(&self) -> Arc<Connection> {
        Arc::new(connect(&self.paths, v1::ClientKind::Desktop).await.unwrap())
    }
}

/// Lance `bin` dans le `NYRIS_HOME` de `paths`, shells en `sh` sans la configuration de
/// l'utilisateur ; git isolé par `<dir>/gitconfig`, sans identité héritée. Sans `XDG_CONFIG_HOME`,
/// l'import d'Orca sous Linux cherche son profil sous `HOME` (le dossier du test), jamais dans celui
/// du propriétaire.
fn spawn(bin: &PathBuf, host_bin: &PathBuf, paths: &Paths, dir: &Path) -> Proc {
    let mut cmd = Command::new(bin);
    for var in test_git::IDENTITY_VARS {
        cmd.env_remove(var);
    }
    let child = cmd
        .envs(test_git::isolated_env(dir))
        .env_remove("XDG_CONFIG_HOME")
        .env("NYRIS_HOME", &paths.data_dir)
        .env("NYRIS_PTY_HOST_BIN", host_bin)
        .env("NYRIS_PTY_HOST_IDLE_MS", "30000")
        .env("SHELL", "/bin/sh")
        .env("HOME", &paths.data_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    Proc(child)
}
