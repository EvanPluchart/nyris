//! Publication du point d'accès du démon : un seul démon le détient, et
//! l'entrée d'un démon mort n'est remplacée qu'après preuve de sa mort.
//!
//! Le socket canonique n'est jamais supprimé, ni à l'arrêt ni dans un `Drop` :
//! seul le publieur suivant le remplace (`link` exclusif, puis `rename`).

use std::io;

use nyris_runtime::Endpoint;
use tokio::io::{AsyncRead, AsyncWrite};

/// Délai de connexion d'une sonde (Unix ; l'ouverture d'un tube est immédiate).
#[cfg(unix)]
const PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);

/// État d'un point d'accès vu par une tentative de connexion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Liveness {
    /// Quelqu'un écoute.
    Connected,
    /// L'entrée existe mais personne n'écoute : le démon est mort.
    Refused,
    /// Aucune entrée.
    Missing,
    /// Délai dépassé ou autre erreur : ni vivant ni mort prouvé.
    Unknown,
}

#[derive(Debug, thiserror::Error)]
pub enum PublishError {
    #[error("un démon écoute déjà sur ce point d'accès")]
    AlreadyRunning,
    #[error("impossible de prouver que le démon précédent est mort")]
    Undecidable,
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Connexion acceptée par le démon.
pub trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

/// Point d'accès publié. Le lâcher ferme l'écoute sans supprimer l'entrée.
#[derive(Debug)]
pub enum Listener {
    #[cfg(unix)]
    Unix(tokio::net::UnixListener),
    #[cfg(windows)]
    Pipe {
        name: String,
        server: tokio::net::windows::named_pipe::NamedPipeServer,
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
            Listener::Unix(listener) => Ok(Box::new(listener.accept().await?.0)),
            #[cfg(windows)]
            Listener::Pipe { name, server } => {
                server.connect().await?;
                // Instance suivante avant de rendre celle-ci : le tube ne
                // disparaît jamais, personne ne peut le recréer entre-temps.
                let next = pipe::create(name, false)?;
                Ok(Box::new(std::mem::replace(server, next)))
            }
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

/// Publie le point d'accès, ou échoue si un démon le détient déjà ou si l'on
/// ne peut pas prouver que le précédent est mort.
pub async fn publish(endpoint: &Endpoint) -> Result<Listener, PublishError> {
    match endpoint {
        #[cfg(unix)]
        Endpoint::UnixSocket { dir, name } => unix::publish(dir, name).await,
        #[cfg(windows)]
        Endpoint::NamedPipe(name) => pipe::publish(name),
        _ => Err(io::Error::from(io::ErrorKind::Unsupported).into()),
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
    use std::fs::{self, File, OpenOptions, TryLockError};
    use std::io;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    use std::os::unix::net::UnixListener;
    use std::path::Path;
    use std::time::Duration;

    use tokio::time::{Instant, sleep};

    use super::{Listener, Liveness, PublishError, probe_path};

    /// Tentatives quand l'entrée disparaît sous nos pieds.
    const MAX_ATTEMPTS: usize = 3;
    /// Attente maximale du verrou de remplacement : son détenteur ne fait
    /// qu'une sonde (500 ms au plus) et un `rename`.
    const LOCK_TIMEOUT: Duration = Duration::from_secs(2);
    const LOCK_RETRY: Duration = Duration::from_millis(10);

    pub(super) async fn publish(dir: &Path, name: &str) -> Result<Listener, PublishError> {
        let canonical = dir.join(name);
        // 48 bits : `.p` + 12 hex = 14 octets, la longueur de `daemon-v1.sock`,
        // pour que le nom privé tienne dans `sun_path` dès que le canonique y tient.
        let random = getrandom::u64().map_err(io::Error::from)? & 0xffff_ffff_ffff;
        let private = dir.join(format!(".p{random:012x}"));
        // `bind` écoute déjà : un concurrent qui sonde après le lien voit `Connected`.
        let listener = UnixListener::bind(&private)?;
        let placed = place(&private, &canonical).await;
        // Après un `link`, le nom privé est en trop ; après un `rename`, il
        // n'existe plus ; en cas d'échec, il ne doit pas traîner.
        let _ = fs::remove_file(&private);
        placed?;
        listener.set_nonblocking(true)?;
        Ok(Listener::Unix(tokio::net::UnixListener::from_std(
            listener,
        )?))
    }

    /// Place le socket `private` sous le nom `canonical`.
    async fn place(private: &Path, canonical: &Path) -> Result<(), PublishError> {
        let own = fs::symlink_metadata(private)?.ino();
        for _ in 0..MAX_ATTEMPTS {
            // Entrée libre : le lien exclusif suffit, sans verrou.
            match fs::hard_link(private, canonical) {
                Ok(()) => return Ok(()),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
            // Entrée occupée : un seul publieur à la fois la remplace, après
            // preuve de mort. Le verrou est rendu en sortant de l'itération.
            let _lock = lock(&canonical.with_extension("lock")).await?;
            let Some(before) = inode(canonical)? else {
                continue;
            };
            match probe_path(canonical).await {
                Liveness::Refused => {}
                Liveness::Missing => continue,
                Liveness::Connected => return Err(PublishError::AlreadyRunning),
                Liveness::Unknown => return Err(PublishError::Undecidable),
            }
            // Sous le verrou, seul un `link` peut encore changer l'entrée, et
            // seulement si elle a disparu.
            if inode(canonical)? != Some(before) {
                continue;
            }
            fs::rename(private, canonical)?;
            return if inode(canonical)? == Some(own) {
                Ok(())
            } else {
                Err(PublishError::AlreadyRunning)
            };
        }
        Err(PublishError::Undecidable)
    }

    /// Verrou exclusif sur `path` (créé en 0600, jamais supprimé), sans
    /// bloquer le runtime ; `Undecidable` passé [`LOCK_TIMEOUT`].
    async fn lock(path: &Path) -> Result<File, PublishError> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path)?;
        let deadline = Instant::now() + LOCK_TIMEOUT;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                    sleep(LOCK_RETRY).await;
                }
                Err(TryLockError::WouldBlock) => return Err(PublishError::Undecidable),
                Err(TryLockError::Error(e)) => return Err(e.into()),
            }
        }
    }

    /// Inode de l'entrée elle-même (sans suivre de lien), `None` si absente.
    fn inode(path: &Path) -> io::Result<Option<u64>> {
        match fs::symlink_metadata(path) {
            Ok(meta) => Ok(Some(meta.ino())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// Tube nommé Windows réservé à l'utilisateur courant.
#[cfg(windows)]
mod pipe {
    use std::io;
    use std::ptr;

    use nyris_runtime::win_pipe;
    use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;

    use super::{Listener, Liveness, PublishError, liveness};

    pub(super) fn publish(name: &str) -> Result<Listener, PublishError> {
        match create(name, true) {
            Ok(server) => Ok(Listener::Pipe {
                name: name.to_owned(),
                server,
            }),
            // `first_pipe_instance` : le tube existe déjà. Seul un serveur de
            // l'utilisateur courant prouve que notre démon tourne ; un tube
            // posé par un autre utilisateur n'est pas un démon vivant.
            Err(e) if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => match probe(name) {
                Liveness::Connected => Err(PublishError::AlreadyRunning),
                _ => Err(PublishError::Undecidable),
            },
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
