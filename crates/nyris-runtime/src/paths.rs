//! Emplacement des données et du point d'accès local du démon.

use std::io;
use std::path::{Path, PathBuf};

use nyris_protocol::{PROTOCOL_VERSION, PTY_HOST_MAJOR};
use sha2::{Digest, Sha256};

/// Longueur maximale de `dir/name` pour un socket Unix : `sun_path` mesure
/// 104 octets sous macOS et 108 sous Linux, NUL final compris.
#[cfg(unix)]
const MAX_SOCKET_PATH: usize = 100;

#[derive(Debug, thiserror::Error)]
pub enum PathsError {
    #[error(
        "dossier de données introuvable : NYRIS_HOME absent et aucun dossier utilisateur connu"
    )]
    NoDataDir,
    #[error("{path} : {source}", path = .path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error(
        "{} n'est pas un dossier privé de l'utilisateur courant (propriétaire et droits 0700 attendus)",
        .0.display()
    )]
    InsecureDir(PathBuf),
}

impl PathsError {
    fn io(path: &Path, source: io::Error) -> Self {
        PathsError::Io {
            path: path.to_path_buf(),
            source,
        }
    }
}

/// Point d'accès local du démon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
    /// Socket Unix `dir/name`.
    UnixSocket { dir: PathBuf, name: String },
    /// Tube nommé Windows, nom complet (`\\.\pipe\...`).
    NamedPipe(String),
}

/// Emplacements des données de Nyris.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub data_dir: PathBuf,
    /// Dossier privé du démon (socket, jeton, verrou de vie).
    pub runtime_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub db_path: PathBuf,
}

impl Paths {
    /// `NYRIS_HOME` s'il est défini et non vide, sinon le dossier de données
    /// de l'utilisateur ; puis [`Paths::from_home`].
    pub fn resolve() -> Result<Paths, PathsError> {
        let home = match std::env::var_os("NYRIS_HOME").filter(|v| !v.is_empty()) {
            Some(home) => PathBuf::from(home),
            None => directories::ProjectDirs::from("dev", "nyris", "Nyris")
                .ok_or(PathsError::NoDataDir)?
                .data_dir()
                .to_path_buf(),
        };
        Self::from_home(home)
    }

    /// Range tout sous `home` et crée `home/daemon` en 0700 (Unix). Un
    /// `runtime_dir` déjà présent est vérifié, jamais corrigé.
    pub fn from_home(home: PathBuf) -> Result<Paths, PathsError> {
        // Chemin absolu : le démon lancé par un client doit viser le même dossier.
        let data_dir = std::path::absolute(&home).map_err(|e| PathsError::io(&home, e))?;
        std::fs::create_dir_all(&data_dir).map_err(|e| PathsError::io(&data_dir, e))?;
        let paths = Paths {
            runtime_dir: data_dir.join("daemon"),
            logs_dir: data_dir.join("logs"),
            db_path: data_dir.join("nyris.db"),
            data_dir,
        };
        ensure_private_dir(&paths.runtime_dir)?;
        Ok(paths)
    }

    /// Réglages de l'utilisateur : `data_dir/settings.json`.
    pub fn settings_path(&self) -> PathBuf {
        self.data_dir.join("settings.json")
    }

    /// Raccourcis de l'utilisateur : `data_dir/keybindings.json`.
    pub fn keybindings_path(&self) -> PathBuf {
        self.data_dir.join("keybindings.json")
    }

    /// Thèmes de l'utilisateur : `data_dir/themes`.
    pub fn themes_dir(&self) -> PathBuf {
        self.data_dir.join("themes")
    }

    /// Thèmes du terminal de l'utilisateur (un fichier JSON par thème) : `data_dir/terminal-themes`.
    pub fn terminal_themes_dir(&self) -> PathBuf {
        self.data_dir.join("terminal-themes")
    }

    /// Persistance des terminaux (journal et point de reprise de chacun) : `data_dir/terminals`.
    pub fn terminals_dir(&self) -> PathBuf {
        self.data_dir.join("terminals")
    }

    /// Chemin du jeton local : `runtime_dir/daemon-v{N}.token`.
    pub fn token_path(&self) -> PathBuf {
        self.runtime_dir
            .join(format!("daemon-v{PROTOCOL_VERSION}.token"))
    }

    /// Verrou de vie du démon, sur toutes les plateformes :
    /// `runtime_dir/daemon-v{N}.lock`.
    pub fn lock_path(&self) -> PathBuf {
        self.runtime_dir
            .join(format!("daemon-v{PROTOCOL_VERSION}.lock"))
    }

    /// Point d'accès du démon : [`Paths::endpoint_named`] de `daemon-v{N}`.
    pub fn endpoint(&self) -> Result<Endpoint, PathsError> {
        self.endpoint_named(&format!("daemon-v{PROTOCOL_VERSION}"))
    }

    /// Jeton du pty-host : `runtime_dir/pty-host-v{M}.token`.
    pub fn pty_host_token_path(&self) -> PathBuf {
        self.runtime_dir
            .join(format!("pty-host-v{PTY_HOST_MAJOR}.token"))
    }

    /// Verrou de vie du pty-host : `runtime_dir/pty-host-v{M}.lock`.
    pub fn pty_host_lock_path(&self) -> PathBuf {
        self.runtime_dir
            .join(format!("pty-host-v{PTY_HOST_MAJOR}.lock"))
    }

    /// Point d'accès du pty-host : [`Paths::endpoint_named`] de
    /// `pty-host-v{M}` (version majeure seulement).
    pub fn pty_host_endpoint(&self) -> Result<Endpoint, PathsError> {
        self.endpoint_named(&format!("pty-host-v{PTY_HOST_MAJOR}"))
    }

    /// Sous Unix, `runtime_dir/{stem}.sock` si le chemin tient dans
    /// `sun_path`, sinon `/tmp/.nyris-daemon-<uid>/<hash12>/{stem}.sock` (créé
    /// en 0700, ou refusé s'il existe sans être privé). Sous Windows, le tube
    /// `\\.\pipe\nyris-{stem}-<hash12>`.
    fn endpoint_named(&self, stem: &str) -> Result<Endpoint, PathsError> {
        #[cfg(unix)]
        {
            let name = format!("{stem}.sock");
            if self.runtime_dir.join(&name).as_os_str().len() <= MAX_SOCKET_PATH {
                return Ok(Endpoint::UnixSocket {
                    dir: self.runtime_dir.clone(),
                    name,
                });
            }
            // `/tmp` en dur : `temp_dir()` vaut un long /var/folders/... sous macOS.
            let base = PathBuf::from(format!("/tmp/.nyris-daemon-{}", getuid()));
            let dir = base.join(self.hash12());
            ensure_private_dir(&base)?;
            ensure_private_dir(&dir)?;
            Ok(Endpoint::UnixSocket { dir, name })
        }
        #[cfg(not(unix))]
        {
            Ok(Endpoint::NamedPipe(format!(
                r"\\.\pipe\nyris-{stem}-{}",
                self.hash12()
            )))
        }
    }

    /// 12 premiers caractères hexadécimaux du SHA-256 de `runtime_dir`.
    fn hash12(&self) -> String {
        let digest = Sha256::digest(self.runtime_dir.as_os_str().as_encoded_bytes());
        digest.iter().take(6).map(|b| format!("{b:02x}")).collect()
    }
}

#[cfg(unix)]
fn getuid() -> u32 {
    // SAFETY: getuid n'a ni précondition ni effet de bord.
    unsafe { libc::getuid() }
}

/// Crée `path` en 0700, ou vérifie qu'il existe déjà, appartient à
/// l'utilisateur courant et n'est ouvert ni au groupe ni aux autres. Un dossier
/// existant n'est jamais modifié ; un lien symbolique est refusé.
#[cfg(unix)]
fn ensure_private_dir(path: &Path) -> Result<(), PathsError> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};

    match std::fs::DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => return Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(PathsError::io(path, e)),
    }
    // lstat : ne suit pas un lien symbolique posé là par un autre utilisateur.
    let meta = std::fs::symlink_metadata(path).map_err(|e| PathsError::io(path, e))?;
    if meta.is_dir() && meta.uid() == getuid() && meta.mode() & 0o077 == 0 {
        Ok(())
    } else {
        Err(PathsError::InsecureDir(path.to_path_buf()))
    }
}

/// Windows : les droits du dossier viennent du profil utilisateur, pas de vérification.
#[cfg(not(unix))]
fn ensure_private_dir(path: &Path) -> Result<(), PathsError> {
    std::fs::create_dir_all(path).map_err(|e| PathsError::io(path, e))
}
