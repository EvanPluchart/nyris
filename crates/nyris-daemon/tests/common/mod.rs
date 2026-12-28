//! Aides partagées par les tests qui lancent de vrais processus.
#![allow(dead_code)]

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use nyris_daemon::endpoint::{Liveness, probe};
use nyris_protocol::v1::ClientKind;
use nyris_runtime::client::{Connection, connect, ensure_daemon_with};
use nyris_runtime::{Paths, token};

/// Aides git du démon (C8) : environnement isolé, dépôts temporaires. `#![allow(dead_code)]` ci-dessus
/// couvre celles qu'un test n'emploie pas.
#[path = "../../src/projects/test_git.rs"]
pub mod test_git;

/// Dépôts synthétiques des bancs du graphe (150 000 commits).
pub mod synthetic;

/// Démon et faux agents des tests d'agents (J6a, J6c).
#[cfg(unix)]
pub mod agent;

/// Dépôt `<dir>/repo` (branche `main`, un commit vide), configuration git isolée dans
/// `<dir>/gitconfig`.
pub fn git_repo(dir: &Path) -> PathBuf {
    test_git::repo(dir)
}

/// `git <args>` dans `dir`, même environnement isolé ; échec = panique.
pub fn git(dir: &Path, args: &[&str]) {
    test_git::sh_git(dir, args);
}

/// `git <args>` dans `dir` ; sa sortie, blancs de fin retirés.
pub fn git_out(dir: &Path, args: &[&str]) -> String {
    test_git::sh_git_out(dir, args)
}

/// Délai de retrait injecté au pty-host qu'un démon lance : il sort 300 ms
/// après le départ du démon s'il n'a plus de PTY, au lieu de 60 s.
pub const HOST_IDLE_MS: &str = "300";
/// Délai de retrait du pty-host lancé par le test : assez long pour qu'il ne
/// sorte pas avant que le démon s'y attache (le démon en relancerait un qui
/// hériterait de l'environnement du test, sans délai court). Le test le tue
/// par son PID.
const LAUNCHED_IDLE_MS: &str = "30000";

pub fn daemon_bin() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_nyris-daemon"))
}

pub fn host_bin() -> PathBuf {
    daemon_bin().with_file_name(format!("nyris-pty-host{}", std::env::consts::EXE_SUFFIX))
}

/// Échéance de garde des attentes de processus : jamais atteinte quand tout va bien, assez large pour
/// une machine chargée (on attend un signal réel, pas une durée).
pub const GUARD: Duration = Duration::from_secs(30);

/// Processus lancé par le test ; tué par son PID (`Child`) à la destruction.
pub struct Proc(pub Child);

impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Proc {
    /// Attend la sortie du processus, `GUARD` au plus.
    pub async fn exited(&mut self) {
        let deadline = Instant::now() + GUARD;
        while self.0.try_wait().unwrap().is_none() {
            assert!(
                Instant::now() < deadline,
                "processus toujours vivant après {GUARD:?}"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

/// Lance le pty-host de `paths` et attend qu'il écoute avec son jeton publié.
pub async fn launch_host(paths: &Paths) -> Proc {
    let child = Command::new(host_bin())
        .env("NYRIS_HOME", &paths.data_dir)
        .env("NYRIS_PTY_HOST_IDLE_MS", LAUNCHED_IDLE_MS)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut host = Proc(child);
    let endpoint = paths.pty_host_endpoint().unwrap();
    let deadline = Instant::now() + GUARD;
    loop {
        if let Some(status) = host.0.try_wait().unwrap() {
            panic!("le pty-host est sorti : {status}");
        }
        if token::read(&paths.pty_host_token_path()).is_ok()
            && probe(&endpoint).await == Liveness::Connected
        {
            return host;
        }
        assert!(Instant::now() < deadline, "pty-host pas prêt en {GUARD:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Arrête tout démon de `paths`, jusqu'à ce qu'aucun ne réponde ni ne tienne son verrou de vie
/// pendant 500 ms (10 s au plus). Un démon vivant tient ce verrou avant même de répondre (base qui
/// s'ouvre, machine lente, test déjà en échec) : il est attendu, pas laissé derrière le test. Un
/// perdant d'une course à `ensure`, lent à démarrer, peut se publier après l'arrêt du gagnant ; il
/// ne survit pas au test, ni le pty-host qu'il lancerait. Sur un fil à part : appelable depuis un
/// `Drop` sous un runtime.
pub fn stop_daemons(paths: &Paths) {
    let paths = paths.clone();
    let _ = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let deadline = Instant::now() + Duration::from_secs(10);
                let mut quiet = Instant::now();
                while quiet.elapsed() < Duration::from_millis(500) && Instant::now() < deadline {
                    if let Ok(conn) = connect(&paths, ClientKind::Cli).await {
                        let _ = conn.shutdown().await;
                        quiet = Instant::now();
                    }
                    // Pris un instant ici : un démon qui le demande à ce moment sort (« déjà lancé »).
                    let held = matches!(
                        nyris_runtime::endpoint::lock(&paths.lock_path()),
                        Err(nyris_runtime::endpoint::PublishError::AlreadyRunning)
                    );
                    if held {
                        quiet = Instant::now();
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            });
    })
    .join();
}

/// Dossier temporaire, pty-host lancé par le test et démon ; démon arrêté, puis pty-host tué par son
/// PID, à la destruction.
pub struct Home {
    /// Démon lancé par `desktop_git`, s'il y en a un.
    pub daemon: Option<Proc>,
    pub paths: Paths,
    _host: Proc,
    pub dir: tempfile::TempDir,
}

impl Home {
    pub async fn new() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().to_path_buf()).unwrap();
        let host = launch_host(&paths).await;
        Home {
            daemon: None,
            paths,
            _host: host,
            dir,
        }
    }

    /// Démon lancé par `ensure_daemon`, environnement du test.
    pub async fn desktop(&self) -> Connection {
        ensure_daemon_with(&self.paths, ClientKind::Desktop, daemon_bin())
            .await
            .unwrap()
    }

    /// Démon lancé par le test : git isolé (`<dossier du test>/gitconfig`, sans identité héritée),
    /// `HOME` et `USERPROFILE` au dossier du test, sans `XDG_CONFIG_HOME` (C11) : `git config --list
    /// --show-scope` n'y lit rien du propriétaire.
    pub async fn desktop_git(&mut self) -> Connection {
        self.desktop_git_with(&[]).await
    }

    /// `desktop_git`, `extra` en plus dans l'environnement du démon (un `PATH`, par exemple).
    pub async fn desktop_git_with(&mut self, extra: &[(&str, &OsStr)]) -> Connection {
        // Réveillé à chaque changement du dossier du démon (jeton, socket), pas à intervalle fixe.
        let (tx, mut changed) = tokio::sync::mpsc::unbounded_channel();
        let mut watcher = notify::recommended_watcher(move |_: notify::Result<notify::Event>| {
            let _ = tx.send(());
        })
        .unwrap();
        notify::Watcher::watch(
            &mut watcher,
            &self.paths.runtime_dir,
            notify::RecursiveMode::NonRecursive,
        )
        .unwrap();
        let mut cmd = Command::new(daemon_bin());
        for var in test_git::IDENTITY_VARS {
            cmd.env_remove(var);
        }
        // L'éditeur de git est choisi par le démon (`GitRefOp` continuer), jamais hérité du test.
        cmd.env_remove("GIT_EDITOR");
        let child = cmd
            .envs(test_git::isolated_env(self.dir.path()))
            .env("NYRIS_HOME", &self.paths.data_dir)
            .env("HOME", self.dir.path())
            .env("USERPROFILE", self.dir.path())
            .env_remove("XDG_CONFIG_HOME")
            .envs(extra.iter().copied())
            .current_dir(&self.paths.data_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        self.daemon = Some(Proc(child));
        let deadline = Instant::now() + GUARD;
        loop {
            if let Ok(conn) = connect(&self.paths, ClientKind::Desktop).await {
                return conn;
            }
            assert!(Instant::now() < deadline, "démon pas prêt");
            // Garde : l'écoute peut suivre le dernier changement vu.
            let _ = tokio::time::timeout(Duration::from_millis(500), changed.recv()).await;
        }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        stop_daemons(&self.paths);
    }
}
