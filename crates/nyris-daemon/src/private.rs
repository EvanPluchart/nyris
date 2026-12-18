//! Fichiers privés de l'utilisateur : ce que ses terminaux ont affiché (journal, points de reprise, qui
//! peuvent contenir des secrets) et la base (dossiers de travail). Sous Unix, dossiers en 0700 et
//! fichiers en 0600, resserrés s'ils existaient plus ouverts. Sous Windows, l'ACL du dossier de données
//! du profil utilisateur suffit.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::Path;

/// Crée `path` (et ses parents) en 0700, ou le resserre.
pub(crate) fn dir(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)?;
    tighten(path, 0o700)
}

/// Ouvre `path` avec `options` : créé en 0600, ou resserré.
pub(crate) fn open(path: &Path, options: &mut OpenOptions) -> io::Result<File> {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(options, 0o600);
    let file = options.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    Ok(file)
}

/// Resserre un fichier ou un dossier qui existe ; absent, rien à faire.
pub(crate) fn tighten(path: &Path, mode: u32) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        match fs::set_permissions(path, fs::Permissions::from_mode(mode)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
        Ok(())
    }
}
