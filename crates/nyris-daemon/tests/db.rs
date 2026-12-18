use nyris_daemon::db;

#[test]
fn migrations_create_tables_and_are_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nyris.db");
    drop(db::open(&path).unwrap());
    drop(db::open(&path).unwrap());

    let conn = rusqlite::Connection::open(&path).unwrap();
    let versions: Vec<i64> = conn
        .prepare("SELECT version FROM schema_migrations")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(versions, [1]);
    for table in ["meta", "devices"] {
        let n: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1, "table {table}");
    }
}

#[test]
fn host_id_is_stable_uuid_v7() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nyris.db");
    let first = db::open(&path).unwrap().host_id();
    let second = db::open(&path).unwrap().host_id();
    assert_eq!(first, second);
    assert_eq!(uuid::Uuid::parse_str(&first).unwrap().get_version_num(), 7);
}
