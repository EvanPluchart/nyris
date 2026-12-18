use nyris_runtime::token;

#[test]
fn token_roundtrip_and_mode() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("daemon-v1.token");

    let created = token::create(&path).unwrap();
    let read = token::read(&path).unwrap();

    assert_eq!(created, read);
    assert_ne!(created, [0u8; 32]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn token_create_replaces_existing_without_leaving_a_temp_file() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("daemon-v1.token");
    std::fs::write(&path, b"ancien").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    }

    let first = token::create(&path).unwrap();
    let second = token::create(&path).unwrap();

    assert_ne!(first, second);
    assert_eq!(token::read(&path).unwrap(), second);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let entries: Vec<_> = std::fs::read_dir(tmp.path()).unwrap().collect();
    assert_eq!(entries.len(), 1, "seul le jeton doit rester : {entries:?}");
}

#[test]
fn token_read_rejects_wrong_length() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("daemon-v1.token");
    std::fs::write(&path, [7u8; 31]).unwrap();

    let err = token::read(&path).unwrap_err();

    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
}

#[test]
fn token_matches_rejects_wrong_and_short() {
    let expected = [9u8; 32];

    assert!(token::matches(&expected, &[9u8; 32]));
    assert!(!token::matches(&expected, &[8u8; 32]));
    assert!(!token::matches(&expected, &expected[..31]));
    assert!(!token::matches(&expected, &[]));
}
