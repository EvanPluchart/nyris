//! Jeton local de 32 octets : preuve que le client lit le dossier privé du démon.

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;

use subtle::ConstantTimeEq;

/// Tire un jeton neuf et le publie à `path` (droits 0600 sous Unix) en
/// remplaçant l'ancien. Écriture dans un fichier temporaire du même dossier
/// puis `rename` : un lecteur voit l'ancien jeton ou le nouveau, jamais un
/// fichier partiel.
pub fn create(path: &Path) -> io::Result<[u8; 32]> {
    let mut token = [0u8; 32];
    getrandom::fill(&mut token)?;

    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    // Reste éventuel d'un crash antérieur : `create_new` exige un fichier neuf.
    let _ = std::fs::remove_file(&tmp);
    let published = write_private(&tmp, &token).and_then(|()| std::fs::rename(&tmp, path));
    if published.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    published?;
    Ok(token)
}

fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(bytes)
}

/// Lit le jeton ; `InvalidData` si le fichier ne fait pas exactement 32 octets.
pub fn read(path: &Path) -> io::Result<[u8; 32]> {
    std::fs::read(path)?
        .try_into()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "jeton de longueur inattendue"))
}

/// Compare en temps constant ; une longueur différente de 32 est refusée.
pub fn matches(expected: &[u8; 32], got: &[u8]) -> bool {
    expected.as_slice().ct_eq(got).into()
}
