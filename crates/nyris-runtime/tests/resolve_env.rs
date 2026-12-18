//! Tests qui modifient l'environnement du processus, ce qui n'est sûr qu'en
//! l'absence de tout autre fil qui le lit : `ENV` les sérialise, et chacun le
//! prend avant son premier accès à l'environnement (`tempdir` lit `TMPDIR`).

use std::sync::{Mutex, MutexGuard, PoisonError};

use nyris_runtime::Paths;
use nyris_runtime::client::daemon_binary;

static ENV: Mutex<()> = Mutex::new(());

fn env_lock() -> MutexGuard<'static, ()> {
    ENV.lock().unwrap_or_else(PoisonError::into_inner)
}

#[test]
fn resolve_uses_nyris_home() {
    let _env = env_lock();
    let tmp = tempfile::tempdir().unwrap();
    // SAFETY: `ENV` est tenu, aucun autre test de ce binaire ne lit l'environnement.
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

#[test]
fn relative_daemon_bin_is_made_absolute() {
    let _env = env_lock();
    // SAFETY: `ENV` est tenu, aucun autre test de ce binaire ne lit l'environnement.
    unsafe { std::env::set_var("NYRIS_DAEMON_BIN", "bin/nyris-daemon") };

    let bin = daemon_binary();

    // SAFETY: idem.
    unsafe { std::env::remove_var("NYRIS_DAEMON_BIN") };
    assert!(bin.is_absolute(), "{bin:?}");
    assert!(bin.ends_with("bin/nyris-daemon"), "{bin:?}");
}
