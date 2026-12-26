//! Démon et pty-host réels pour les tests, dans un `NYRIS_HOME` temporaire.
//!
//! Binaires `nyris-daemon` et `nyris-pty-host` cherchés dans `target/<profil>/`, au-dessus de
//! l'exécutable de test, et passés aux processus lancés (`NYRIS_PTY_HOST_BIN` pour le
//! démon) : l'environnement du processus de test n'est pas touché. Absents : le test est sauté avec un
//! message, sauf si `NYRIS_REQUIRE_DAEMON_TESTS=1` (CI) : échec. Les deux processus sont tués par leur
//! PID (`Child::kill`) à la destruction, démon d'abord ; aucun démon détaché n'est lancé
//! (`ensure_daemon` jamais appelé). Le démon lance git dans un environnement isolé (`test_git`, celui
//! des tests du démon) : ni la configuration ni l'identité du propriétaire.

#[cfg(unix)]
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
#[cfg(unix)]
use std::time::{Duration, Instant};

use nyris_protocol::v1;
use nyris_runtime::Paths;
#[cfg(unix)]
use nyris_runtime::client::{Connection, connect};
#[cfg(unix)]
use nyris_runtime::endpoint::{Liveness, probe};
#[cfg(unix)]
use nyris_runtime::token;

#[cfg(unix)]
#[path = "../../nyris-daemon/src/projects/test_git.rs"]
mod test_git;

// La fenêtre réelle sur ce démon, et git isolé, pour les tests des autres modules.
#[cfg(unix)]
pub(crate) use crate::tab_area::harness::{Harness, block, frame, init, open_shell, wait};
#[cfg(unix)]
pub(crate) use test_git::{fast_import, sh_git};

#[cfg(unix)]
const WAIT: Duration = Duration::from_secs(10);

#[cfg(unix)]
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

#[cfg(unix)]
/// Dépôt git `<dir>/repo` (branche `main`, un commit vide), configuration isolée dans `<dir>`.
pub fn git_repo(dir: &Path) -> PathBuf {
    test_git::repo(dir)
}

#[cfg(unix)]
/// Processus lancé par le test ; tué par son PID à la destruction.
struct Proc(Child);

#[cfg(unix)]
impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(unix)]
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

#[cfg(unix)]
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

#[cfg(unix)]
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
        // Binaire d'avant J5 (cargo test -p nyris-app ne le reconstruit pas) : un échec clair plutôt
        // que le toast « git indisponible » sur les boutons.
        assert!(
            daemon.connect().await.supports(nyris_protocol::CAP_GIT),
            "binaire nyris-daemon périmé : il n'annonce pas git.v1, le reconstruire \
             (nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host)"
        );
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

#[cfg(unix)]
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

/// Terminaux que le faux démon a reçu l'ordre de tuer.
pub(crate) type Killed = Arc<Mutex<Vec<String>>>;

/// Faux démon : une connexion, poignée de main, puis `Ok` à toute requête (terminaux tués notés).
pub(crate) async fn fake_daemon(paths: Paths, killed: Killed) -> nyris_runtime::client::Connection {
    fake_daemon_with(paths, killed, &["mux.v1"]).await
}

/// `fake_daemon` qui annonce `capabilities`.
pub(crate) async fn fake_daemon_with(
    paths: Paths,
    killed: Killed,
    capabilities: &[&str],
) -> nyris_runtime::client::Connection {
    use v1::request::Method;
    fake_daemon_answering(paths, capabilities, move |method| {
        if let Some(Method::TerminalKill(kill)) = method {
            killed.lock().unwrap().push(kill.terminal_id.clone());
        }
        v1::response::Result::Ok(v1::Empty {})
    })
    .await
}

/// Code d'erreur qu'une réponse de `fake_daemon_answering` porte pour n'être jamais envoyée.
pub(crate) const NO_REPLY: &str = "test:no-reply";

/// Instantané qu'un faux démon envoie sur le flux d'un `TerminalAttach`, par terminal.
pub(crate) type Snapshots = Arc<Mutex<std::collections::HashMap<String, v1::TerminalSnapshot>>>;

/// Faux démon qui annonce `capabilities`, puis répond `answer(méthode)` à chaque requête, sur chaque
/// connexion (celle rendue, et celles que la liaison de l'app ouvre par `paths`).
pub(crate) async fn fake_daemon_answering(
    paths: Paths,
    capabilities: &[&str],
    answer: impl Fn(Option<&v1::request::Method>) -> v1::response::Result + Send + 'static,
) -> nyris_runtime::client::Connection {
    fake_daemon_streaming(paths, capabilities, Snapshots::default(), answer).await
}

/// `fake_daemon_answering` ; un `TerminalAttach` réussi d'un terminal de `snapshots` reçoit ensuite
/// son instantané sur le flux (un seul morceau).
pub(crate) async fn fake_daemon_streaming(
    paths: Paths,
    capabilities: &[&str],
    snapshots: Snapshots,
    answer: impl Fn(Option<&v1::request::Method>) -> v1::response::Result + Send + 'static,
) -> nyris_runtime::client::Connection {
    use nyris_protocol::v1::Envelope;
    use nyris_protocol::v1::envelope::Kind as Frame;
    use nyris_protocol::{PROTOCOL_VERSION, read_frame, write_frame};
    use prost::Message as _;

    let capabilities: Vec<String> = capabilities.iter().map(|c| (*c).into()).collect();
    let mut listener =
        nyris_runtime::endpoint::publish(&paths.endpoint().unwrap(), &paths.lock_path())
            .await
            .unwrap();
    nyris_runtime::token::create(&paths.token_path()).unwrap();
    // Partagée par les connexions, une requête à la fois.
    let answer = Arc::new(Mutex::new(answer));
    tokio::spawn(async move {
        while let Ok(mut s) = listener.accept().await {
            let (answer, capabilities) = (answer.clone(), capabilities.clone());
            let snapshots = snapshots.clone();
            tokio::spawn(async move {
                let _hello = read_frame::<_, Envelope>(&mut s).await;
                let ack = Frame::HelloAck(v1::HelloAck {
                    protocol_version: PROTOCOL_VERSION,
                    capabilities,
                    ..Default::default()
                });
                write_frame(&mut s, &Envelope { kind: Some(ack) })
                    .await
                    .unwrap();
                while let Ok(Some(Envelope {
                    kind: Some(Frame::Request(req)),
                })) = read_frame::<_, Envelope>(&mut s).await
                {
                    let result = answer.lock().unwrap()(req.method.as_ref());
                    // Requête laissée sans réponse (un document qui tarde).
                    if matches!(&result, v1::response::Result::Error(e) if e.code == NO_REPLY) {
                        continue;
                    }
                    let attached = matches!(result, v1::response::Result::TerminalAttached(_));
                    let reply = Frame::Response(v1::Response {
                        id: req.id,
                        result: Some(result),
                    });
                    if write_frame(&mut s, &Envelope { kind: Some(reply) })
                        .await
                        .is_err()
                    {
                        return;
                    }
                    let Some(v1::request::Method::TerminalAttach(a)) = &req.method else {
                        continue;
                    };
                    let snapshot = snapshots.lock().unwrap().get(&a.terminal_id).cloned();
                    let Some(snapshot) = snapshot.filter(|_| attached) else {
                        continue;
                    };
                    let chunk = v1::SnapshotChunk {
                        index: 0,
                        total: 1,
                        data: snapshot.encode_to_vec(),
                    };
                    let item = v1::TerminalStreamItem {
                        kind: Some(v1::terminal_stream_item::Kind::Chunk(chunk)),
                    };
                    let data = Frame::StreamData(v1::StreamData {
                        stream_id: a.stream_id,
                        seq: 0,
                        data: item.encode_to_vec(),
                    });
                    if write_frame(&mut s, &Envelope { kind: Some(data) })
                        .await
                        .is_err()
                    {
                        return;
                    }
                }
            });
        }
    });
    nyris_runtime::client::connect(&paths, v1::ClientKind::Desktop)
        .await
        .unwrap()
}

/// `bench` sur un contexte de test dont le texte est mis en forme par la plateforme (CoreText) au
/// lieu du `NoopTextSystem` de `#[gpui::test]` : même montage et même démontage que la macro.
#[cfg(target_os = "macos")]
pub(crate) fn with_platform_text(bench: fn(&mut gpui::TestAppContext)) {
    gpui::run_test(
        1,
        &[0],
        0,
        &mut |dispatcher, _| {
            let text = std::sync::Arc::new(gpui_platform_apple::AppleTextSystem::new());
            let mut cx =
                gpui::TestAppContext::build_with_text_system(dispatcher.clone(), None, text);
            bench(&mut cx);
            cx.run_until_parked();
            cx.update(|cx| {
                cx.background_executor().forbid_parking();
                cx.quit();
            });
            cx.run_until_parked();
            drop(cx);
            dispatcher.drain_tasks();
        },
        None,
    );
}

/// Nœuds de l'arbre AccessKit de la dernière image (`simulate_accessibility_activation` d'abord),
/// par clé : `aria` (rôle, libellé, valeurs), `element_id`, `children` (clés) ; et la clé du nœud
/// focalisé (`gpui_focus`).
pub(crate) fn a11y_tree(
    cx: &mut gpui::VisualTestContext,
) -> (serde_json::Map<String, serde_json::Value>, Option<String>) {
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("accessibilité activée");
    let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
    let focus = tree["gpui_focus"].as_str().map(str::to_owned);
    (
        tree["nodes"].as_object().cloned().unwrap_or_default(),
        focus,
    )
}

/// `aria` des nœuds de `nodes` au rôle `role` (`"Splitter"`, `"Tab"`…).
pub(crate) fn a11y_role<'a>(
    nodes: &'a serde_json::Map<String, serde_json::Value>,
    role: &str,
) -> Vec<&'a serde_json::Value> {
    nodes
        .values()
        .map(|n| &n["aria"])
        .filter(|a| a["role"] == role)
        .collect()
}
