use std::path::PathBuf;

use nyris_daemon::endpoint::{Liveness, PublishError, probe, publish};
use nyris_runtime::Endpoint;

/// Point d'accès et verrou de vie propres au test ; le dossier temporaire
/// (verrou, et socket sous Unix) doit vivre aussi longtemps que le test.
fn test_endpoint() -> (tempfile::TempDir, Endpoint, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    let endpoint = Endpoint::UnixSocket {
        dir: dir.path().to_path_buf(),
        name: "daemon-v1.sock".into(),
    };
    #[cfg(windows)]
    let endpoint = {
        let id = getrandom::u64().unwrap();
        Endpoint::NamedPipe(format!(r"\\.\pipe\nyris-test-{id:016x}"))
    };
    let lock = dir.path().join("daemon-v1.lock");
    (dir, endpoint, lock)
}

#[cfg(unix)]
fn canonical(endpoint: &Endpoint) -> std::path::PathBuf {
    match endpoint {
        Endpoint::UnixSocket { dir, name } => dir.join(name),
        Endpoint::NamedPipe(_) => unreachable!(),
    }
}

#[cfg(unix)]
#[tokio::test]
async fn publish_on_empty_dir_succeeds() {
    let (_dir, endpoint, lock) = test_endpoint();
    let _listener = publish(&endpoint, &lock).await.unwrap();
    assert_eq!(probe(&endpoint).await, Liveness::Connected);
}

#[tokio::test]
async fn second_publish_is_already_running() {
    let (_dir, endpoint, lock) = test_endpoint();
    let _first = publish(&endpoint, &lock).await.unwrap();
    let second = publish(&endpoint, &lock).await;
    assert!(
        matches!(second, Err(PublishError::AlreadyRunning)),
        "{second:?}"
    );
    // Windows : le verrou a suffi, aucune sonde n'a pris l'instance du tube.
    assert_eq!(probe(&endpoint).await, Liveness::Connected);
}

/// Un démon vivant n'est jamais remplacé, même s'il ne répond pas : carnet
/// d'attente plein, sa sonde peut dire `Refused` (macOS) ; le verrou décide.
#[cfg(unix)]
#[tokio::test]
async fn live_daemon_not_replaced_even_if_unresponsive() {
    let (_dir, endpoint, lock) = test_endpoint();
    let _first = publish(&endpoint, &lock).await.unwrap();
    // Remplit le carnet d'attente (~128 sous macOS) : personne n'appelle `accept`.
    let mut pending = Vec::new();
    for _ in 0..256 {
        let connect = tokio::net::UnixStream::connect(canonical(&endpoint));
        match tokio::time::timeout(std::time::Duration::from_millis(100), connect).await {
            Ok(Ok(stream)) => pending.push(stream),
            _ => break,
        }
    }
    let start = std::time::Instant::now();
    let second = publish(&endpoint, &lock).await;
    assert!(
        matches!(second, Err(PublishError::AlreadyRunning)),
        "{second:?}"
    );
    assert!(start.elapsed() < std::time::Duration::from_millis(100));
}

#[cfg(unix)]
#[tokio::test]
async fn accepted_connection_roundtrip() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let (_dir, endpoint, lock) = test_endpoint();
    let mut listener = publish(&endpoint, &lock).await.unwrap();
    let mut client = tokio::net::UnixStream::connect(canonical(&endpoint))
        .await
        .unwrap();
    let mut server = listener.accept().await.unwrap();
    let mut byte = [0u8; 1];
    client.write_all(b"a").await.unwrap();
    server.read_exact(&mut byte).await.unwrap();
    assert_eq!(&byte, b"a");
    server.write_all(b"b").await.unwrap();
    client.read_exact(&mut byte).await.unwrap();
    assert_eq!(&byte, b"b");
}

#[cfg(unix)]
#[tokio::test]
async fn stale_socket_is_replaced() {
    let (_dir, endpoint, lock) = test_endpoint();
    drop(std::os::unix::net::UnixListener::bind(canonical(&endpoint)).unwrap());
    assert_eq!(probe(&endpoint).await, Liveness::Refused);
    let _listener = publish(&endpoint, &lock).await.unwrap();
    assert_eq!(probe(&endpoint).await, Liveness::Connected);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn concurrent_publish_one_winner() {
    let (_dir, endpoint, lock) = test_endpoint();
    let tasks: Vec<_> = (0..8)
        .map(|_| {
            let (endpoint, lock) = (endpoint.clone(), lock.clone());
            tokio::spawn(async move { publish(&endpoint, &lock).await })
        })
        .collect();
    // Tous les résultats restent vivants jusqu'au décompte : un gagnant lâché
    // trop tôt laisserait un retardataire remplacer son socket.
    let mut results = Vec::new();
    for task in tasks {
        results.push(task.await.unwrap());
    }
    let winners = results.iter().filter(|r| r.is_ok()).count();
    let running = results
        .iter()
        .filter(|r| matches!(r, Err(PublishError::AlreadyRunning)))
        .count();
    assert_eq!((winners, running), (1, 7), "{results:?}");
    assert_eq!(probe(&endpoint).await, Liveness::Connected);
}

/// Huit publieurs face au même socket orphelin : un seul le remplace.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn concurrent_publish_over_stale_one_winner() {
    let (_dir, endpoint, lock) = test_endpoint();
    drop(std::os::unix::net::UnixListener::bind(canonical(&endpoint)).unwrap());
    let tasks: Vec<_> = (0..8)
        .map(|_| {
            let (endpoint, lock) = (endpoint.clone(), lock.clone());
            tokio::spawn(async move { publish(&endpoint, &lock).await })
        })
        .collect();
    let mut results = Vec::new();
    for task in tasks {
        results.push(task.await.unwrap());
    }
    let winners = results.iter().filter(|r| r.is_ok()).count();
    let running = results
        .iter()
        .filter(|r| matches!(r, Err(PublishError::AlreadyRunning)))
        .count();
    assert_eq!((winners, running), (1, 7), "{results:?}");
    assert_eq!(probe(&endpoint).await, Liveness::Connected);
}

#[cfg(unix)]
#[tokio::test]
async fn dropping_listener_keeps_socket_file() {
    let (_dir, endpoint, lock) = test_endpoint();
    let listener = publish(&endpoint, &lock).await.unwrap();
    drop(listener);
    assert!(canonical(&endpoint).exists());
}

/// Les noms privés `.p<hex>` ne doivent jamais traîner après `publish`.
#[cfg(unix)]
#[tokio::test]
async fn no_private_name_left_behind() {
    let (dir, endpoint, lock) = test_endpoint();
    let _first = publish(&endpoint, &lock).await.unwrap();
    let _ = publish(&endpoint, &lock).await;
    let mut names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    names.sort();
    // Le verrou de vie reste, comme le socket canonique.
    assert_eq!(names, ["daemon-v1.lock", "daemon-v1.sock"]);
}

/// Verrou en main, un tube déjà posé n'est pas notre démon : on ne publie pas.
#[cfg(windows)]
#[tokio::test]
async fn foreign_pipe_is_undecidable() {
    let (_dir, endpoint, lock) = test_endpoint();
    let Endpoint::NamedPipe(name) = &endpoint else {
        unreachable!()
    };
    let _foreign = tokio::net::windows::named_pipe::ServerOptions::new()
        .create(name)
        .unwrap();
    let got = publish(&endpoint, &lock).await;
    assert!(matches!(got, Err(PublishError::Undecidable)), "{got:?}");
}

/// Le verrou vit hors du dossier du socket : un nettoyeur de /tmp qui efface
/// le socket ne laisse pas un second démon gagner.
#[cfg(unix)]
#[tokio::test]
async fn lock_elsewhere_survives_socket_cleanup() {
    let (dir, endpoint, _) = test_endpoint();
    let lock_dir = tempfile::tempdir().unwrap();
    let lock = lock_dir.path().join("daemon-v1.lock");
    let _first = publish(&endpoint, &lock).await.unwrap();
    // Le nettoyeur vide tout le dossier du socket.
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        std::fs::remove_file(entry.unwrap().path()).unwrap();
    }
    let second = publish(&endpoint, &lock).await;
    assert!(
        matches!(second, Err(PublishError::AlreadyRunning)),
        "{second:?}"
    );
    // Refusé avant de toucher au point d'accès.
    assert!(!canonical(&endpoint).exists());
}
