//! Client partagé : chaque test démarre de vrais démons (binaire
//! `nyris-daemon`) sous un dossier temporaire et les arrête à la fin.
//! `nyris-pty-host` doit être construit à côté (`cargo test --workspace`).

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use nyris_protocol::v1::ClientKind;
use nyris_runtime::Paths;
use nyris_runtime::client::{ClientError, ClosedReason, connect, ensure_daemon_with};
use tokio::time::timeout;

fn daemon_bin() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_nyris-daemon"))
}

/// Dossier temporaire du test, avec un pty-host lancé par le test : les
/// démons s'y attachent au lieu d'en lancer un qui survivrait 60 s. À la
/// destruction, arrête le démon qui y tournerait encore (test en échec), puis
/// le pty-host par son PID, avant d'effacer le dossier : un démon détaché
/// survit à la panique du test.
struct Home {
    paths: Paths,
    _host: common::Proc,
    _dir: tempfile::TempDir,
}

impl Home {
    async fn new() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().to_path_buf()).unwrap();
        let host = common::launch_host(&paths).await;
        Home {
            paths,
            _host: host,
            _dir: dir,
        }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let paths = self.paths.clone();
        // Fil à part : on ne peut pas bloquer sur un runtime depuis un autre.
        let _ = std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    if let Ok(conn) = connect(&paths, ClientKind::Cli).await {
                        let _ = conn.shutdown().await;
                    }
                });
        })
        .join();
    }
}

#[tokio::test]
async fn connect_without_daemon_is_not_running() {
    let home = Home::new().await;
    let got = connect(&home.paths, ClientKind::Cli).await;
    assert!(matches!(got, Err(ClientError::NotRunning)), "{got:?}");
}

#[tokio::test]
async fn ensure_starts_daemon_then_status() {
    let home = Home::new().await;
    let conn = ensure_daemon_with(&home.paths, ClientKind::Cli, daemon_bin())
        .await
        .unwrap();
    assert_eq!(conn.hello_ack().protocol_version, 1);
    let status = conn.status().await.unwrap();
    assert_ne!(status.pid, std::process::id());
    // Le démon s'attache au pty-host en arrière-plan.
    let deadline = Instant::now() + Duration::from_secs(5);
    while !conn.status().await.unwrap().pty_host_alive {
        assert!(Instant::now() < deadline, "pty-host pas attaché en 5 s");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // Ids croissants : une seconde requête sur la même connexion.
    assert_eq!(conn.status().await.unwrap().pid, status.pid);
    conn.shutdown().await.unwrap();

    let after = connect(&home.paths, ClientKind::Cli).await;
    assert!(matches!(after, Err(ClientError::NotRunning)), "{after:?}");
}

#[tokio::test]
async fn missing_binary_is_clear_error() {
    let home = Home::new().await;
    let missing = Path::new("/nonexistent/nyris-daemon");
    let started = Instant::now();
    let got = ensure_daemon_with(&home.paths, ClientKind::Cli, missing).await;
    assert!(started.elapsed() < Duration::from_secs(1));
    match got {
        Err(ClientError::DaemonBinaryMissing(p)) => {
            assert_eq!(p, missing);
            let message = ClientError::DaemonBinaryMissing(p).to_string();
            assert!(message.contains("/nonexistent/nyris-daemon"), "{message}");
        }
        other => panic!("DaemonBinaryMissing attendu : {other:?}"),
    }
}

#[tokio::test]
async fn concurrent_ensure_single_daemon() {
    let home = Home::new().await;
    let paths = &home.paths;
    let ensure = || ensure_daemon_with(paths, ClientKind::Cli, daemon_bin());
    let (a, b, c, d) = tokio::join!(ensure(), ensure(), ensure(), ensure());
    let conns = [a.unwrap(), b.unwrap(), c.unwrap(), d.unwrap()];
    let mut pids = Vec::new();
    for conn in &conns {
        pids.push(conn.status().await.unwrap().pid);
    }
    assert!(pids.iter().all(|&pid| pid == pids[0]), "{pids:?}");

    let [first, ..] = conns;
    first.shutdown().await.unwrap();
}

/// Un démon qui s'arrête : le premier essai entre dans la file d'attente du
/// socket puis voit l'EOF ; les suivants sont refusés. `ensure` doit alors
/// lancer un démon, qui finit par répondre. Son délai de 5 s peut expirer sous
/// charge avant la réponse : toléré, on attend alors le socket du démon lancé.
#[cfg(unix)]
#[tokio::test]
async fn ensure_starts_daemon_after_attempt_on_stopping_one() {
    let home = Home::new().await;
    let nyris_runtime::Endpoint::UnixSocket { dir, name } = home.paths.endpoint().unwrap() else {
        unreachable!()
    };
    // Faux démon finissant : jeton présent, socket qui accepte une fois puis disparaît.
    nyris_runtime::token::create(&home.paths.token_path()).unwrap();
    let listener = std::os::unix::net::UnixListener::bind(dir.join(name)).unwrap();
    let stopping = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        drop(listener);
        drop(stream);
    });

    // Sous charge, le démon lancé peut répondre après les 5 s d'`ensure` : on attend alors le signal
    // réel (le socket répond), 30 s au plus. Sans démon lancé par `ensure`, rien ne répondrait.
    let conn = match ensure_daemon_with(&home.paths, ClientKind::Cli, daemon_bin()).await {
        Ok(conn) => conn,
        Err(ClientError::StartTimeout { .. }) => {
            // Un démon qui répond aussitôt : `ensure` a abandonné alors qu'il était là.
            let first = connect(&home.paths, ClientKind::Cli).await;
            assert!(
                first.is_err(),
                "`ensure` a abandonné un démon qui répondait"
            );
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                if let Ok(conn) = connect(&home.paths, ClientKind::Cli).await {
                    break conn;
                }
                assert!(Instant::now() < deadline, "aucun démon lancé par `ensure`");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
        Err(e) => panic!("{e:?}"),
    };
    stopping.join().unwrap();
    assert_ne!(conn.status().await.unwrap().pid, std::process::id());
    conn.shutdown().await.unwrap();
}

/// Un autre client demande l'arrêt : le démon prévient les connexions restantes.
#[tokio::test]
async fn closed_reports_shutting_down() {
    let home = Home::new().await;
    let a = ensure_daemon_with(&home.paths, ClientKind::Cli, daemon_bin())
        .await
        .unwrap();
    a.status().await.unwrap();
    let b = connect(&home.paths, ClientKind::Cli).await.unwrap();
    b.shutdown().await.unwrap();

    let reason = timeout(Duration::from_secs(5), a.closed()).await.unwrap();

    assert_eq!(reason, ClosedReason::ShuttingDown);
}

/// Démon tué sans arrêt propre : pas d'événement, la connexion se ferme.
#[cfg(unix)]
#[tokio::test]
async fn closed_reports_eof_when_daemon_killed() {
    let home = Home::new().await;
    let a = ensure_daemon_with(&home.paths, ClientKind::Cli, daemon_bin())
        .await
        .unwrap();
    let pid = a.status().await.unwrap().pid;
    // SAFETY: `pid` est celui du démon que ce test vient de lancer.
    assert_eq!(unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) }, 0);

    let reason = timeout(Duration::from_secs(5), a.closed()).await.unwrap();

    assert_eq!(reason, ClosedReason::Eof);
}
