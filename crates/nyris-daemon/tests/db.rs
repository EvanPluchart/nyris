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
    assert_eq!(versions, [1, 2]);
    for table in ["meta", "devices", "terminals", "layout"] {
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

/// Terminaux connus et disposition : écrits, relus après réouverture, sortie notée, oubli.
#[test]
fn terminals_and_layout_survive_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nyris.db");
    let db = db::open(&path).unwrap();
    assert_eq!(db.layout_get().unwrap(), None);
    db.layout_set("{\"split\":[]}").unwrap();
    db.layout_set("{\"leaf\":1}").unwrap();
    let argv = vec!["sh".to_string(), "-l".to_string()];
    db.terminal_insert("a", "/tmp", &argv, false).unwrap();
    db.terminal_insert("b", "", &[], true).unwrap();
    db.terminal_exited("b", Some(3)).unwrap();
    drop(db);

    let db = db::open(&path).unwrap();
    assert_eq!(db.layout_get().unwrap().as_deref(), Some("{\"leaf\":1}"));
    let rows = db.terminals().unwrap();
    let ids: Vec<(&str, &str, bool, bool)> = rows
        .iter()
        .map(|t| (t.id.as_str(), t.cwd.as_str(), t.background, t.exited))
        .collect();
    assert_eq!(ids, [("a", "/tmp", false, false), ("b", "", true, true)]);
    assert_eq!(rows[0].argv, argv);
    db.terminal_delete("a").unwrap();
    assert_eq!(db.terminals().unwrap().len(), 1);
}
