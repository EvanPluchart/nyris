//! Client du démon, partagé par la CLI et l'application : connexion
//! authentifiée et démarrage automatique du démon.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use nyris_protocol::v1::{self, Envelope, envelope::Kind, hello::Auth, request::Method};
use nyris_protocol::{FrameError, PROTOCOL_VERSION, read_frame, write_frame};
use tokio::sync::{broadcast, mpsc};
use tokio::time::{Instant, sleep, timeout};

use crate::mux::Mux;
use crate::{Endpoint, Paths, token};

/// Connexion locale ouverte par [`open`].
#[cfg(unix)]
pub type LocalStream = tokio::net::UnixStream;
#[cfg(windows)]
pub type LocalStream = tokio::net::windows::named_pipe::NamedPipeClient;

/// Durée maximale d'une poignée de main, et de l'attente de l'EOF après `Shutdown`.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
/// Délai accordé au démon lancé pour répondre.
const START_TIMEOUT: Duration = Duration::from_secs(5);
const RETRY_EVERY: Duration = Duration::from_millis(50);

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("le démon Nyris ne tourne pas")]
    NotRunning,
    #[error("binaire du démon introuvable : {} (NYRIS_DAEMON_BIN pour un autre chemin)", .0.display())]
    DaemonBinaryMissing(PathBuf),
    #[error("connexion refusée par le démon : {0:?}")]
    Rejected(v1::RejectReason),
    #[error(
        "le démon lancé ne répond pas après {} s (voir {})",
        START_TIMEOUT.as_secs(),
        .logs_dir.join("daemon.log.*").display()
    )]
    StartTimeout { logs_dir: PathBuf },
    #[error("réponse inattendue du démon : {0}")]
    Protocol(String),
    #[error("erreur d'entrée/sortie : {0}")]
    Io(#[from] io::Error),
}

impl From<FrameError> for ClientError {
    fn from(e: FrameError) -> Self {
        match e {
            FrameError::Io(e) => ClientError::Io(e),
            // Démon arrêté au milieu d'une trame : « pas prêt », pas un bug.
            FrameError::Truncated => ClientError::Io(io::ErrorKind::UnexpectedEof.into()),
            e => ClientError::Protocol(e.to_string()),
        }
    }
}

/// Pourquoi une connexion s'est fermée, selon [`Connection::closed`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClosedReason {
    /// Le démon a annoncé son arrêt (événement `ShuttingDown`).
    ShuttingDown,
    /// Fin de flux sans annonce : démon tué, ou arrêté en pleine trame.
    Eof,
    /// Erreur d'E/S ou de décodage, avec son message.
    Error(String),
}

/// Connexion authentifiée et multiplexée au démon : requêtes concurrentes,
/// événements et flux partagent la connexion (capacité `mux.v1`).
#[derive(Debug)]
pub struct Connection {
    ack: v1::HelloAck,
    mux: Mux,
}

impl Connection {
    pub fn hello_ack(&self) -> &v1::HelloAck {
        &self.ack
    }

    pub async fn status(&self) -> Result<v1::Status, ClientError> {
        match self.request(Method::GetStatus(v1::GetStatus {})).await? {
            v1::response::Result::Status(status) => Ok(status),
            other => Err(ClientError::Protocol(format!("Status attendu : {other:?}"))),
        }
    }

    /// Envoie une requête et attend sa réponse ; plusieurs appels peuvent être
    /// en vol à la fois. Annulable à tout moment.
    pub async fn request(&self, method: Method) -> Result<v1::response::Result, ClientError> {
        self.mux.request(method).await
    }

    /// Événements reçus à partir de cet appel.
    pub fn events(&self) -> broadcast::Receiver<v1::Event> {
        self.mux.events()
    }

    /// Trames du flux `stream_id` reçues à partir de cet appel ; celles d'un
    /// flux sans abonné sont jetées. Un abonné qui laisse 64 trames en attente
    /// voit son flux fermé (`recv` rend `None`) : il se réattache pour repartir
    /// d'un instantané neuf. La connexion, elle, n'attend jamais un abonné.
    pub fn subscribe(&self, stream_id: u64) -> mpsc::Receiver<v1::StreamData> {
        self.mux.subscribe(stream_id)
    }

    /// Demande l'arrêt et attend que le démon ferme la connexion : il le fait
    /// après avoir libéré son verrou, un démon suivant peut alors démarrer.
    pub async fn shutdown(mut self) -> Result<(), ClientError> {
        match self.request(Method::Shutdown(v1::Shutdown {})).await? {
            v1::response::Result::Ok(_) => {}
            other => return Err(ClientError::Protocol(format!("Ok attendu : {other:?}"))),
        }
        timeout(HANDSHAKE_TIMEOUT, self.mux.finished())
            .await
            .map_err(|_| io::Error::from(io::ErrorKind::TimedOut).into())
    }

    /// Attend que la connexion se ferme ; `ShuttingDown` dès l'annonce du
    /// démon. Annulable à tout moment, la connexion continue de servir.
    pub async fn closed(&self) -> ClosedReason {
        self.mux.closed().await
    }
}

/// Se connecte au démon s'il tourne ; ne démarre rien.
pub async fn connect(paths: &Paths, kind: v1::ClientKind) -> Result<Connection, ClientError> {
    connect_within(paths, kind, HANDSHAKE_TIMEOUT).await
}

/// [`ensure_daemon_with`] et le binaire de [`daemon_binary`].
pub async fn ensure_daemon(paths: &Paths, kind: v1::ClientKind) -> Result<Connection, ClientError> {
    ensure_daemon_with(paths, kind, &daemon_binary()).await
}

/// Se connecte au démon, en lançant `daemon_bin` s'il ne tourne pas.
pub async fn ensure_daemon_with(
    paths: &Paths,
    kind: v1::ClientKind,
    daemon_bin: &Path,
) -> Result<Connection, ClientError> {
    let mut spawned = false;
    match connect(paths, kind).await {
        Err(ClientError::NotRunning) => {
            spawn_daemon(paths, daemon_bin)?;
            spawned = true;
        }
        Err(e) if not_ready(&e) => {}
        done => return done,
    }
    // Plusieurs clients peuvent lancer chacun un démon : un seul publie, les
    // autres sortent aussitôt (« daemon déjà lancé »). On réessaie jusqu'au délai.
    let deadline = Instant::now() + START_TIMEOUT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ClientError::StartTimeout {
                logs_dir: paths.logs_dir.clone(),
            });
        }
        match connect_within(paths, kind, left.min(HANDSHAKE_TIMEOUT)).await {
            // Premier essai tombé sur un démon en train de s'arrêter : il est
            // parti depuis, on lance le nôtre (une fois par appel).
            Err(ClientError::NotRunning) if !spawned => {
                spawn_daemon(paths, daemon_bin)?;
                spawned = true;
            }
            Err(e) if not_ready(&e) => sleep(RETRY_EVERY).await,
            // Le délai de la poignée de main est borné par `left` : il a expiré.
            Err(ClientError::Io(e)) if e.kind() == io::ErrorKind::TimedOut => {
                return Err(ClientError::StartTimeout {
                    logs_dir: paths.logs_dir.clone(),
                });
            }
            done => return done,
        }
    }
}

/// `NYRIS_DAEMON_BIN` (rendu absolu : le démon est lancé depuis un autre
/// dossier), sinon `nyris-daemon` à côté de l'exécutable courant.
pub fn daemon_binary() -> PathBuf {
    if let Some(bin) = std::env::var_os("NYRIS_DAEMON_BIN").filter(|v| !v.is_empty()) {
        let bin = PathBuf::from(bin);
        return std::path::absolute(&bin).unwrap_or(bin);
    }
    let name = format!("nyris-daemon{}", std::env::consts::EXE_SUFFIX);
    match std::env::current_exe() {
        Ok(exe) => exe.with_file_name(name),
        Err(_) => PathBuf::from(name),
    }
}

/// Erreurs de la fenêtre de démarrage : socket pas encore publié, jeton pas
/// encore écrit ou encore celui du démon précédent, démon qui s'arrête et
/// coupe la connexion, tube momentanément occupé.
fn not_ready(e: &ClientError) -> bool {
    match e {
        ClientError::NotRunning | ClientError::Rejected(v1::RejectReason::BadToken) => true,
        ClientError::Io(e) => {
            #[cfg(windows)]
            if e.raw_os_error() == Some(windows_sys::Win32::Foundation::ERROR_PIPE_BUSY as i32) {
                return true;
            }
            matches!(
                e.kind(),
                io::ErrorKind::NotFound
                    | io::ErrorKind::ConnectionRefused
                    | io::ErrorKind::ConnectionReset
                    | io::ErrorKind::ConnectionAborted
                    | io::ErrorKind::BrokenPipe
                    | io::ErrorKind::UnexpectedEof
            )
        }
        _ => false,
    }
}

async fn connect_within(
    paths: &Paths,
    kind: v1::ClientKind,
    limit: Duration,
) -> Result<Connection, ClientError> {
    let endpoint = paths.endpoint().map_err(io::Error::other)?;
    // R14 : le délai couvre toute la poignée de main ; s'il expire, la
    // connexion est abandonnée avec la lecture en cours.
    timeout(limit, handshake(&endpoint, paths, kind))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

async fn handshake(
    endpoint: &Endpoint,
    paths: &Paths,
    kind: v1::ClientKind,
) -> Result<Connection, ClientError> {
    let mut stream = open(endpoint).await?;
    // Relu à chaque tentative : le démon le recrée à chaque démarrage.
    let token = token::read(&paths.token_path())?;
    let hello = Kind::Hello(v1::Hello {
        protocol_version: PROTOCOL_VERSION,
        client_kind: kind as i32,
        client_version: env!("CARGO_PKG_VERSION").into(),
        capabilities: vec![],
        auth: Some(Auth::LocalToken(token.to_vec())),
    });
    write_frame(&mut stream, &Envelope { kind: Some(hello) }).await?;
    match read_frame::<_, Envelope>(&mut stream).await? {
        Some(Envelope {
            kind: Some(Kind::HelloAck(ack)),
        }) => Ok(Connection {
            ack,
            mux: Mux::start(stream),
        }),
        Some(Envelope {
            kind: Some(Kind::HelloRejected(r)),
        }) => Err(ClientError::Rejected(
            v1::RejectReason::try_from(r.reason).unwrap_or(v1::RejectReason::Unspecified),
        )),
        None => Err(io::Error::from(io::ErrorKind::UnexpectedEof).into()),
        Some(other) => Err(ClientError::Protocol(format!(
            "HelloAck attendu : {other:?}"
        ))),
    }
}

/// Ouvre le point d'accès (démon ou pty-host) ; absent ou refusé →
/// `NotRunning`. Sous Windows, refuse un tube dont le serveur n'est pas
/// l'utilisateur courant.
pub async fn open(endpoint: &Endpoint) -> Result<LocalStream, ClientError> {
    let opened = match endpoint {
        #[cfg(unix)]
        Endpoint::UnixSocket { dir, name } => tokio::net::UnixStream::connect(dir.join(name)).await,
        #[cfg(windows)]
        Endpoint::NamedPipe(name) => {
            tokio::net::windows::named_pipe::ClientOptions::new().open(name)
        }
        other => {
            return Err(ClientError::Protocol(format!(
                "point d'accès inattendu sur cette plateforme : {other:?}"
            )));
        }
    };
    let stream = match opened {
        Ok(stream) => stream,
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
            ) =>
        {
            return Err(ClientError::NotRunning);
        }
        Err(e) => return Err(e.into()),
    };
    // R15 : un tube peut avoir été créé par un autre utilisateur ; le jeton
    // ne part que vers un serveur de l'utilisateur courant.
    #[cfg(windows)]
    if !crate::win_pipe::pipe_server_is_current_user(&stream)? {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "le tube appartient à un autre utilisateur",
        )
        .into());
    }
    Ok(stream)
}

/// Lance le démon ; binaire absent → `DaemonBinaryMissing`.
fn spawn_daemon(paths: &Paths, daemon_bin: &Path) -> Result<(), ClientError> {
    spawn_detached(paths, daemon_bin).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => ClientError::DaemonBinaryMissing(daemon_bin.to_path_buf()),
        _ => e.into(),
    })
}

/// Lance `bin` (démon ou pty-host) détaché de ce processus (nouvelle session,
/// ou `DETACHED_PROCESS` sous Windows), sans entrée ni sortie, dans le dossier
/// de données de `paths` et avec `NYRIS_HOME` ; le reste de l'environnement
/// est hérité. Binaire absent : `NotFound`.
pub fn spawn_detached(paths: &Paths, bin: &Path) -> io::Result<()> {
    if !bin.is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let mut command = Command::new(bin);
    command
        .env("NYRIS_HOME", &paths.data_dir)
        // Ne retient pas le dossier courant du lanceur (démontage, suppression).
        .current_dir(&paths.data_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid est async-signal-safe, seul appel entre fork et exec.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(())
                }
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::Foundation::{
            HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, SetHandleInformation,
        };
        use windows_sys::Win32::System::Console::{
            GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
        };
        use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        // std appelle CreateProcessW avec bInheritHandles = TRUE : tout handle
        // héritable d'ici suit le processus lancé, nos stdout/stderr compris.
        // Tube de `nyris status | jq` ou d'assert_cmd : son lecteur attendrait
        // l'EOF toute sa vie. On les rend non héritables, pour de bon :
        // un `Stdio::inherit` ultérieur les duplique en handles héritables.
        for id in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            // SAFETY: GetStdHandle n'a pas de précondition ; SetHandleInformation
            // ne reçoit qu'un handle valide de ce processus, et son échec est sans
            // conséquence.
            unsafe {
                let handle = GetStdHandle(id);
                if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
                    SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
                }
            }
        }
    }
    let mut child = command.spawn()?;
    // Récolte le processus à sa sortie (sinon zombie sous Unix tant que ce
    // processus vit) ; le fil dort jusque-là.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
