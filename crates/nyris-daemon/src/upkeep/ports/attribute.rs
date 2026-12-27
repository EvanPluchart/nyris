//! Attribution d'un port à un espace : son dossier courant est dans l'espace, sinon sa ligne de
//! commande contient le chemin de l'espace, sinon (Windows) son image est sous l'espace. Chemins
//! résolus d'abord ; une correspondance ne compte qu'à une frontière de chemin, l'espace le plus
//! profond gagne.
//!
//! Règle d'Orca (commit aa011193), Copyright (c) 2026 Lovecast Inc., licence MIT (voir
//! `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`) : `src/main/ports/
//! local-workspace-port-attribution.ts`, `workspace-port-path-index.ts`.

use std::path::{Path, PathBuf};

use super::scan::Listener;

/// Espace de `l` et la preuve (`cwd`, `command` ou `image`). `spaces` : (identifiant, chemin résolu).
pub(crate) fn attribute(
    l: &Listener,
    spaces: &[(String, PathBuf)],
) -> Option<(String, &'static str)> {
    if let Some(id) = l.cwd.as_deref().and_then(|p| deepest(&resolve(p), spaces)) {
        return Some((id, "cwd"));
    }
    if let Some(id) = l.command.as_deref().and_then(|c| in_command(c, spaces)) {
        return Some((id, "command"));
    }
    let id = l
        .image
        .as_deref()
        .and_then(|p| deepest(&resolve(p), spaces))?;
    Some((id, "image"))
}

/// L'espace le plus profond qui contient `path` (comparaison par composants : `/repo` ne prend pas
/// `/repo-2/x`).
fn deepest(path: &Path, spaces: &[(String, PathBuf)]) -> Option<String> {
    spaces
        .iter()
        .filter(|(_, s)| path.starts_with(s))
        .max_by_key(|(_, s)| s.components().count())
        .map(|(id, _)| id.clone())
}

/// Le plus long chemin d'espace que contient `command`, précédé du début, d'une espace, d'un guillemet
/// ou de `=`, et suivi de la fin, d'un séparateur, d'une espace ou d'un guillemet.
fn in_command(command: &str, spaces: &[(String, PathBuf)]) -> Option<String> {
    let command = fold(command);
    spaces
        .iter()
        .filter_map(|(id, s)| {
            let s = s.to_str()?;
            let found = command.match_indices(s).any(|(at, _)| {
                let before = command[..at].chars().next_back();
                let after = command[at + s.len()..].chars().next();
                matches!(before, None | Some(' ' | '\t' | '"' | '\'' | '='))
                    && matches!(after, None | Some('/' | '\\' | ' ' | '"' | '\''))
            });
            (found && !s.is_empty()).then_some((id, s.len()))
        })
        .max_by_key(|&(_, len)| len)
        .map(|(id, _)| id.clone())
}

/// Casse repliée sous Windows (chemins insensibles à la casse), intacte ailleurs.
fn fold(s: &str) -> String {
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s.to_owned()
    }
}

/// `p` résolu (`canonicalize`, `\\?\` retiré), ou tel quel s'il ne se résout pas ; casse repliée sous
/// Windows.
pub(crate) fn resolve(p: &Path) -> PathBuf {
    let resolved = dunce::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let text = resolved.to_string_lossy();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    PathBuf::from(fold(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spaces(list: &[(&str, &str)]) -> Vec<(String, PathBuf)> {
        list.iter()
            .map(|(id, p)| (id.to_string(), PathBuf::from(fold(p))))
            .collect()
    }

    fn at(cwd: Option<&str>, command: Option<&str>, image: Option<&str>) -> Listener {
        Listener {
            pid: 9,
            port: 3000,
            cwd: cwd.map(PathBuf::from),
            command: command.map(str::to_owned),
            image: image.map(PathBuf::from),
            ..Listener::default()
        }
    }

    #[test]
    fn cwd_wins_deepest() {
        let s = spaces(&[("r", "/r"), ("a", "/r/wt/a")]);
        assert_eq!(
            attribute(&at(Some("/r/wt/a/src"), None, None), &s),
            Some(("a".into(), "cwd"))
        );
        assert_eq!(
            attribute(&at(Some("/r/other"), None, None), &s),
            Some(("r".into(), "cwd"))
        );
    }

    #[test]
    fn boundary_only() {
        let s = spaces(&[("repo", "/repo")]);
        assert_eq!(attribute(&at(Some("/repo-2/x"), None, None), &s), None);
        assert_eq!(
            attribute(&at(None, Some("node /repo-2/x.js"), None), &s),
            None
        );
        // Frontière à gauche aussi : `/x/repo` n'est pas `/repo`.
        assert_eq!(
            attribute(&at(None, Some("node /x/repo/server.js"), None), &s),
            None
        );
        assert_eq!(
            attribute(&at(None, Some("node --root=/repo/a.js"), None), &s),
            Some(("repo".into(), "command"))
        );
        assert_eq!(
            attribute(&at(None, Some("node \"/repo\""), None), &s),
            Some(("repo".into(), "command"))
        );
    }

    #[test]
    fn command_fallback() {
        let s = spaces(&[("r", "/r"), ("a", "/r/wt/a")]);
        assert_eq!(
            attribute(&at(None, Some("node /r/wt/a/server.js"), None), &s),
            Some(("a".into(), "command"))
        );
        // Dossier courant hors de tout espace : la ligne de commande décide.
        assert_eq!(
            attribute(&at(Some("/ailleurs"), Some("node /r/wt/a"), None), &s),
            Some(("a".into(), "command"))
        );
    }

    /// Sous Windows, ni dossier ni ligne de commande : l'image sous l'espace (casse repliée).
    #[test]
    fn image_on_windows() {
        let root = if cfg!(windows) {
            r"C:\R\Wt\A"
        } else {
            "/R/Wt/A"
        };
        let image = if cfg!(windows) {
            r"c:\r\wt\a\target\server.exe"
        } else {
            "/R/Wt/A/target/server"
        };
        let s = vec![("a".to_string(), resolve(Path::new(root)))];
        assert_eq!(
            attribute(&at(None, None, Some(image)), &s),
            Some(("a".into(), "image"))
        );
        assert_eq!(attribute(&at(None, None, Some("/x/server")), &s), None);
    }

    /// Un espace rangé par un chemin qui passe par un lien (`/var` → `/private/var` de macOS) prend le
    /// dossier courant que le système rend résolu.
    #[cfg_attr(windows, ignore = "lien symbolique : privilège requis sous Windows")]
    #[test]
    fn resolved_paths_match() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real");
        std::fs::create_dir_all(real.join("space/src")).unwrap();
        let link = dir.path().join("link");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let stored = link.join("space");
        let s = vec![("w".to_string(), resolve(&stored))];
        let cwd = std::fs::canonicalize(real.join("space/src")).unwrap();
        assert_eq!(
            attribute(&at(Some(cwd.to_str().unwrap()), None, None), &s),
            Some(("w".into(), "cwd"))
        );
    }
}
