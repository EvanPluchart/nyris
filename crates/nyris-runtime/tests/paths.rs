use nyris_runtime::Paths;

#[cfg(unix)]
mod unix {
    use super::*;
    use nyris_runtime::{Endpoint, PathsError};
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    fn mode(p: &Path) -> u32 {
        std::fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    fn uid() -> u32 {
        // SAFETY: getuid n'a ni précondition ni effet de bord.
        unsafe { libc::getuid() }
    }

    fn long_home(tmp: &tempfile::TempDir) -> std::path::PathBuf {
        tmp.path().join("x".repeat(150))
    }

    #[test]
    fn short_path_keeps_socket_in_runtime_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(tmp.path().to_path_buf()).unwrap();

        let Endpoint::UnixSocket { dir, name } = paths.endpoint().unwrap() else {
            panic!("un chemin court doit donner un socket Unix");
        };

        assert_eq!(dir, paths.runtime_dir);
        assert_eq!(name, "daemon-v1.sock");
        assert_eq!(
            paths.token_path(),
            paths.runtime_dir.join("daemon-v1.token")
        );
    }

    #[test]
    fn long_path_falls_back_to_tmp() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(long_home(&tmp)).unwrap();

        let Endpoint::UnixSocket { dir, name } = paths.endpoint().unwrap() else {
            panic!("un chemin long doit donner un socket Unix de repli");
        };

        let base = format!("/tmp/.nyris-daemon-{}", uid());
        assert!(dir.starts_with(format!("{base}/")), "{dir:?}");
        assert_eq!(name, "daemon-v1.sock");
        assert!(dir.join(&name).as_os_str().len() <= 100);
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(Path::new(&base)), 0o700);
        // Appel répété : le dossier existant et conforme est accepté tel quel.
        assert!(matches!(
            paths.endpoint().unwrap(),
            Endpoint::UnixSocket { dir: again, .. } if again == dir
        ));

        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn fallback_dir_with_wrong_mode_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(long_home(&tmp)).unwrap();
        let Endpoint::UnixSocket { dir, .. } = paths.endpoint().unwrap() else {
            panic!("un chemin long doit donner un socket Unix de repli");
        };
        // Seule la feuille `<hash12>` (propre à ce test) est modifiée.
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();

        let err = paths.endpoint().unwrap_err();

        assert!(
            matches!(err, PathsError::InsecureDir(ref p) if *p == dir),
            "{err:?}"
        );
        assert_eq!(
            mode(&dir),
            0o755,
            "les droits d'un dossier existant ne sont pas corrigés"
        );
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn runtime_dir_with_wrong_mode_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let runtime_dir = tmp.path().join("daemon");
        std::fs::create_dir(&runtime_dir).unwrap();
        std::fs::set_permissions(&runtime_dir, std::fs::Permissions::from_mode(0o755)).unwrap();

        let err = Paths::from_home(tmp.path().to_path_buf()).unwrap_err();

        assert!(
            matches!(err, PathsError::InsecureDir(ref p) if *p == runtime_dir),
            "{err:?}"
        );
        assert_eq!(mode(&runtime_dir), 0o755);
    }
}

#[test]
fn from_home_lays_out_the_data_dir() {
    let tmp = tempfile::tempdir().unwrap();

    let paths = Paths::from_home(tmp.path().to_path_buf()).unwrap();

    assert_eq!(paths.data_dir, tmp.path());
    assert_eq!(paths.runtime_dir, tmp.path().join("daemon"));
    assert_eq!(paths.logs_dir, tmp.path().join("logs"));
    assert_eq!(paths.db_path, tmp.path().join("nyris.db"));
}

#[test]
fn user_file_paths() {
    let tmp = tempfile::tempdir().unwrap();

    let paths = Paths::from_home(tmp.path().to_path_buf()).unwrap();

    assert_eq!(paths.settings_path(), tmp.path().join("settings.json"));
    assert_eq!(
        paths.keybindings_path(),
        tmp.path().join("keybindings.json")
    );
    assert_eq!(paths.themes_dir(), tmp.path().join("themes"));
    assert!(paths.settings_path().is_absolute());
    assert!(paths.keybindings_path().is_absolute());
    assert!(paths.themes_dir().is_absolute());
}

#[cfg(windows)]
#[test]
fn endpoint_is_a_named_pipe_with_hash12() {
    use nyris_runtime::Endpoint;

    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::from_home(tmp.path().to_path_buf()).unwrap();

    let Endpoint::NamedPipe(name) = paths.endpoint().unwrap() else {
        panic!("Windows doit donner un tube nommé");
    };

    let hash = name.strip_prefix(r"\\.\pipe\nyris-daemon-v1-").unwrap();
    assert_eq!(hash.len(), 12);
    assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(paths.endpoint().unwrap(), Endpoint::NamedPipe(name));
}

#[test]
fn pty_host_has_its_own_endpoint_lock_and_token() {
    use nyris_runtime::Endpoint;

    let tmp = tempfile::tempdir().unwrap();
    let paths = Paths::from_home(tmp.path().to_path_buf()).unwrap();

    assert_eq!(
        paths.pty_host_lock_path(),
        paths.runtime_dir.join("pty-host-v1.lock")
    );
    assert_eq!(
        paths.pty_host_token_path(),
        paths.runtime_dir.join("pty-host-v1.token")
    );
    match paths.pty_host_endpoint().unwrap() {
        Endpoint::UnixSocket { dir, name } => {
            assert_eq!(dir, paths.runtime_dir);
            assert_eq!(name, "pty-host-v1.sock");
        }
        Endpoint::NamedPipe(name) => {
            assert!(name.starts_with(r"\\.\pipe\nyris-pty-host-v1-"), "{name}")
        }
    }
}
