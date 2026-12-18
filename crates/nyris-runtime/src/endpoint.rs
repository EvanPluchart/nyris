//! Publication d'un point d'accès local (démon, pty-host) : un seul processus
//! le détient, et l'entrée d'un détenteur mort n'est remplacée qu'après preuve
//! de sa mort.
//!
//! Sur toutes les plateformes, la preuve de mort est un verrou de vie
//! (`runtime_dir/daemon-v{N}.lock`, [`Paths::lock_path`], ou
//! [`Paths::pty_host_lock_path`]), pris avant de toucher au point d'accès, tenu
//! par le publieur toute sa vie et rendu par le système à sa mort (`kill -9`
//! compris). Il vit dans `runtime_dir`, jamais à côté d'un socket replié sous
//! `/tmp` qu'un nettoyeur pourrait vider. Le fichier n'est jamais supprimé
//! (Unix : 0600). Un socket qui refuse les connexions ne prouve rien : un
//! publieur vivant au carnet d'attente plein répond aussi `ECONNREFUSED` sous
//! macOS.
//!
//! Windows : verrou en main, un tube déjà présent appartient à un étranger ou
//! à des clients du publieur précédent ; on ne publie pas (`Undecidable`).
//!
//! Unix : le socket canonique n'est jamais supprimé, ni à l'arrêt ni dans un `Drop` :
//! seul le publieur suivant, verrou en main, le remplace (`link` exclusif,
//! sinon `rename`).

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

use crate::Endpoint;
#[cfg(doc)]
use crate::Paths;
use tokio::io::{AsyncRead, AsyncWrite};

/// Délai de connexion d'une sonde (Unix ; l'ouverture d'un tube est immédiate).
#[cfg(unix)]
const PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);

/// État d'un point d'accès vu par une tentative de connexion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Liveness {
    /// Quelqu'un écoute.
    Connected,
    /// Connexion refusée : personne n'écoute, ou carnet d'attente plein
    /// (macOS). Pas une preuve de mort.
    Refused,
    /// Aucune entrée.
    Missing,
    /// Délai dépassé ou autre erreur : ni vivant ni mort prouvé.
    Unknown,
}

#[derive(Debug, thiserror::Error)]
pub enum PublishError {
    #[error("un processus écoute déjà sur ce point d'accès")]
    AlreadyRunning,
    #[error("impossible de prouver que le détenteur précédent est mort")]
    Undecidable,
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Connexion acceptée par le publieur.
pub trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

/// Point d'accès publié. Le lâcher ferme l'écoute sans supprimer l'entrée.
#[derive(Debug)]
pub enum Listener {
    #[cfg(unix)]
    Unix {
        listener: tokio::net::UnixListener,
        /// Verrou de vie du publieur, rendu avec le `Listener`.
        _lock: File,
    },
    #[cfg(windows)]
    Pipe {
        name: String,
        server: tokio::net::windows::named_pipe::NamedPipeServer,
        /// Verrou de vie du publieur, rendu avec le `Listener`.
        _lock: File,
    },
}

// La boucle d'acceptation tourne dans une tâche tokio.
const _: fn() = || {
    fn assert_send<T: Send>() {}
    assert_send::<Listener>();
};

impl Listener {
    pub async fn accept(&mut self) -> io::Result<Box<dyn Stream>> {
        match self {
            #[cfg(unix)]
            Listener::Unix { listener, .. } => Ok(Box::new(listener.accept().await?.0)),
            #[cfg(windows)]
            Listener::Pipe { name, server, .. } => loop {
                let connected = server.connect().await;
                // Instance suivante avant de rendre celle-ci : le tube ne
                // disparaît jamais, personne ne peut le recréer entre-temps.
                // Si la création échoue, l'instance courante reste en place :
                // déjà connectée, le prochain `connect` la rend aussitôt
                // (ERROR_PIPE_CONNECTED vaut succès) ; morte, il la remplace.
                let next = pipe::create(name, false)?;
                let current = std::mem::replace(server, next);
                match connected {
                    Ok(()) => return Ok(Box::new(current)),
                    // Instance inutilisable : jetée, on attend sur la neuve.
                    Err(e) => tracing::warn!(error = %e, "connexion au tube échouée"),
                }
            },
        }
    }
}

/// Tente une connexion (500 ms au plus) et la referme aussitôt.
pub async fn probe(endpoint: &Endpoint) -> Liveness {
    match endpoint {
        #[cfg(unix)]
        Endpoint::UnixSocket { dir, name } => probe_path(&dir.join(name)).await,
        #[cfg(windows)]
        Endpoint::NamedPipe(name) => pipe::probe(name),
        _ => Liveness::Unknown,
    }
}

fn liveness(connected: io::Result<()>) -> Liveness {
    match connected {
        Ok(()) => Liveness::Connected,
        Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => Liveness::Refused,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Liveness::Missing,
        Err(_) => Liveness::Unknown,
    }
}

/// Prend le verrou de vie `lock_path`, puis publie le point d'accès. Échoue
/// si un autre processus tient déjà le verrou, ou si l'on ne peut pas prouver
/// que le précédent est mort.
pub async fn publish(endpoint: &Endpoint, lock_path: &Path) -> Result<Listener, PublishError> {
    publish_locked(endpoint, lock(lock_path)?).await
}

/// Publie le point d'accès, verrou de vie `lock` déjà pris par [`lock`] :
/// le publieur peut préparer ce qui doit exister avant le socket (un jeton).
pub async fn publish_locked(endpoint: &Endpoint, lock: File) -> Result<Listener, PublishError> {
    match endpoint {
        #[cfg(unix)]
        Endpoint::UnixSocket { dir, name } => unix::publish(dir, name, lock).await,
        #[cfg(windows)]
        Endpoint::NamedPipe(name) => pipe::publish(name, lock),
        _ => Err(io::Error::from(io::ErrorKind::Unsupported).into()),
    }
}

/// Prend le verrou de vie `path` : libre, il prouve que l'ancien détenteur
/// est mort. `AlreadyRunning` s'il est tenu.
pub fn lock(path: &Path) -> Result<File, PublishError> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let lock = options.open(path)?;
    match lock.try_lock() {
        Ok(()) => Ok(lock),
        Err(TryLockError::WouldBlock) => Err(PublishError::AlreadyRunning),
        Err(TryLockError::Error(e)) => Err(e.into()),
    }
}

#[cfg(unix)]
async fn probe_path(path: &std::path::Path) -> Liveness {
    match tokio::time::timeout(PROBE_TIMEOUT, tokio::net::UnixStream::connect(path)).await {
        Ok(connected) => liveness(connected.map(drop)),
        Err(_elapsed) => Liveness::Unknown,
    }
}

#[cfg(unix)]
mod unix {
    use std::fs::{self, File};
    use std::io;
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::net::UnixListener;
    use std::path::Path;

    use super::{Listener, PublishError};

    /// `lock` : verrou de vie déjà tenu.
    pub(super) async fn publish(
        dir: &Path,
        name: &str,
        lock: File,
    ) -> Result<Listener, PublishError> {
        let canonical = dir.join(name);
        // 48 bits : `.p` + 12 hex = 14 octets, pas plus que `daemon-v1.sock` ou
        // `pty-host-v1.sock`, pour que le nom privé tienne dans `sun_path` dès
        // que le canonique y tient.
        let random = getrandom::u64().map_err(io::Error::from)? & 0xffff_ffff_ffff;
        let private = dir.join(format!(".p{random:012x}"));
        let listener = UnixListener::bind(&private)?;
        let placed = place(listener, &private, &canonical);
        // Après un `link`, le nom privé est en trop ; après un `rename`, il
        // n'existe plus ; en cas d'échec, il ne doit pas traîner.
        let _ = fs::remove_file(&private);
        Ok(Listener::Unix {
            listener: placed?,
            _lock: lock,
        })
    }

    /// Place le socket `private` sous le nom `canonical`, verrou tenu.
    fn place(
        listener: UnixListener,
        private: &Path,
        canonical: &Path,
    ) -> Result<tokio::net::UnixListener, PublishError> {
        // Prêt à servir avant d'être visible : rien à défaire après la pose.
        listener.set_nonblocking(true)?;
        let listener = tokio::net::UnixListener::from_std(listener)?;
        let own = fs::symlink_metadata(private)?.ino();
        match fs::hard_link(private, canonical) {
            Ok(()) => {}
            // Entrée d'un publieur mort (le verrou le prouve) : on la remplace.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => fs::rename(private, canonical)?,
            Err(e) => return Err(e.into()),
        }
        // Verrou tenu, seul un acteur hors protocole a pu toucher l'entrée.
        if fs::symlink_metadata(canonical)?.ino() != own {
            return Err(PublishError::Undecidable);
        }
        Ok(listener)
    }
}

/// Tube nommé Windows réservé à l'utilisateur courant.
#[cfg(windows)]
mod pipe {
    use std::fs::File;
    use std::io;
    use std::ptr;

    use crate::win_pipe;
    use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;

    use super::{Listener, Liveness, PublishError, liveness};

    /// `lock` : verrou de vie déjà tenu.
    pub(super) fn publish(name: &str, lock: File) -> Result<Listener, PublishError> {
        match create(name, true) {
            Ok(server) => Ok(Listener::Pipe {
                name: name.to_owned(),
                server,
                _lock: lock,
            }),
            // `first_pipe_instance` : le tube existe déjà. Verrou en main, ce
            // n'est pas notre publieur : un étranger, ou une instance que des
            // clients du publieur précédent tiennent encore.
            Err(e) if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => {
                Err(PublishError::Undecidable)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// `Connected` seulement si le serveur du tube appartient à l'utilisateur courant.
    pub(super) fn probe(name: &str) -> Liveness {
        match ClientOptions::new().open(name) {
            Ok(client) => match win_pipe::pipe_server_is_current_user(&client) {
                Ok(true) => Liveness::Connected,
                _ => Liveness::Unknown,
            },
            Err(e) => liveness(Err(e)),
        }
    }

    /// Instance du tube accessible au seul utilisateur courant, fermée aux
    /// clients distants.
    pub(super) fn create(name: &str, first: bool) -> io::Result<NamedPipeServer> {
        let sddl: Vec<u16> = format!("D:P(A;;GA;;;{})\0", win_pipe::current_user_sid()?)
            .encode_utf16()
            .collect();
        let mut descriptor = ptr::null_mut();
        // SAFETY: `sddl` est terminée par NUL ; `descriptor` reçoit un bloc
        // alloué par le système, libéré plus bas.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut attrs = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        // SAFETY: `attrs` et `descriptor` restent valides pendant l'appel.
        let server = unsafe {
            ServerOptions::new()
                .first_pipe_instance(first)
                .reject_remote_clients(true)
                .create_with_security_attributes_raw(name, (&raw mut attrs).cast())
        };
        // SAFETY: bloc alloué par ConvertStringSecurityDescriptorToSecurityDescriptorW.
        unsafe { LocalFree(descriptor) };
        server
    }
}
