//! Seul test de ce processus : il modifie l'environnement, ce qui n'est sûr
//! qu'en l'absence de tout autre fil qui le lit.

use nyris_runtime::Paths;

#[test]
fn resolve_uses_nyris_home() {
    let tmp = tempfile::tempdir().unwrap();
    // SAFETY: unique test de ce binaire, aucun autre fil ne lit l'environnement.
    unsafe { std::env::set_var("NYRIS_HOME", tmp.path()) };

    let paths = Paths::resolve().unwrap();

    assert_eq!(paths.data_dir, tmp.path());
    assert_eq!(paths.runtime_dir, tmp.path().join("daemon"));
    assert!(paths.runtime_dir.is_dir());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&paths.runtime_dir)
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700);
    }
}
