#[cfg(unix)]
use nyris_daemon::endpoint::{Liveness, probe};
use nyris_daemon::endpoint::{PublishError, publish};
use nyris_runtime::Endpoint;

/// Point d'accès propre au test ; sous Unix, le dossier temporaire doit vivre
/// aussi longtemps que le test.
#[cfg(unix)]
fn test_endpoint() -> (tempfile::TempDir, Endpoint) {
    let dir = tempfile::tempdir().unwrap();
    let endpoint = Endpoint::UnixSocket {
        dir: dir.path().to_path_buf(),
        name: "daemon-v1.sock".into(),
    };
    (dir, endpoint)
}

#[cfg(windows)]
fn test_endpoint() -> ((), Endpoint) {
    let id = getrandom::u64().unwrap();
    (
        (),
        Endpoint::NamedPipe(format!(r"\\.\pipe\nyris-test-{id:016x}")),
    )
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
    let (_dir, endpoint) = test_endpoint();
    let _listener = publish(&endpoint).await.unwrap();
    assert_eq!(probe(&endpoint).await, Liveness::Connected);
}

#[tokio::test]
async fn second_publish_is_already_running() {
    let (_dir, endpoint) = test_endpoint();
    let _first = publish(&endpoint).await.unwrap();
    let second = publish(&endpoint).await;
    assert!(
        matches!(second, Err(PublishError::AlreadyRunning)),
        "{second:?}"
    );
    // Windows : la sonde du second `publish` a pris l'unique instance du tube.
    #[cfg(unix)]
    assert_eq!(probe(&endpoint).await, Liveness::Connected);
}

/// Un démon vivant n'est jamais remplacé, même s'il ne répond pas : carnet
/// d'attente plein, sa sonde peut dire `Refused` (macOS) ; le verrou décide.
#[cfg(unix)]
#[tokio::test]
async fn live_daemon_not_replaced_even_if_unresponsive() {
    let (_dir, endpoint) = test_endpoint();
    let _first = publish(&endpoint).await.unwrap();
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
    let second = publish(&endpoint).await;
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

    let (_dir, endpoint) = test_endpoint();
    let mut listener = publish(&endpoint).await.unwrap();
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
    let (_dir, endpoint) = test_endpoint();
    drop(std::os::unix::net::UnixListener::bind(canonical(&endpoint)).unwrap());
    assert_eq!(probe(&endpoint).await, Liveness::Refused);
    let _listener = publish(&endpoint).await.unwrap();
    assert_eq!(probe(&endpoint).await, Liveness::Connected);
}

// Unix seulement : sous Windows, sans boucle d'acceptation, les sondes des
// perdants se disputent l'unique instance du tube (ERROR_PIPE_BUSY).
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
async fn concurrent_publish_one_winner() {
    let (_dir, endpoint) = test_endpoint();
    let tasks: Vec<_> = (0..8)
        .map(|_| {
            let endpoint = endpoint.clone();
            tokio::spawn(async move { publish(&endpoint).await })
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
    let (_dir, endpoint) = test_endpoint();
    drop(std::os::unix::net::UnixListener::bind(canonical(&endpoint)).unwrap());
    let tasks: Vec<_> = (0..8)
        .map(|_| {
            let endpoint = endpoint.clone();
            tokio::spawn(async move { publish(&endpoint).await })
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
    let (_dir, endpoint) = test_endpoint();
    let listener = publish(&endpoint).await.unwrap();
    drop(listener);
    assert!(canonical(&endpoint).exists());
}

/// Les noms privés `.p<hex>` ne doivent jamais traîner après `publish`.
#[cfg(unix)]
#[tokio::test]
async fn no_private_name_left_behind() {
    let (dir, endpoint) = test_endpoint();
    let _first = publish(&endpoint).await.unwrap();
    let _ = publish(&endpoint).await;
    let mut names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    names.sort();
    // Le verrou de remplacement reste, comme le socket canonique.
    assert_eq!(names, ["daemon-v1.lock", "daemon-v1.sock"]);
}
