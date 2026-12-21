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
    assert_eq!(versions, [1, 2, 3, 4]);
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
    assert_eq!(db.layout_get().unwrap(), (String::new(), 0));
    db.layout_set("{\"split\":[]}", None).unwrap().unwrap();
    db.layout_set("{\"leaf\":1}", None).unwrap().unwrap();
    db.terminal_insert("a", "/tmp", false).unwrap();
    db.terminal_insert("b", "", true).unwrap();
    db.terminal_exited("b", Some(3)).unwrap();
    drop(db);

    let db = db::open(&path).unwrap();
    assert_eq!(db.layout_get().unwrap(), ("{\"leaf\":1}".to_owned(), 2));
    let rows = db.terminals().unwrap();
    let ids: Vec<(&str, &str, bool, bool)> = rows
        .iter()
        .map(|t| (t.id.as_str(), t.cwd.as_str(), t.background, t.exited))
        .collect();
    assert_eq!(ids, [("a", "/tmp", false, false), ("b", "", true, true)]);
    db.terminal_delete("a").unwrap();
    assert_eq!(db.terminals().unwrap().len(), 1);
}

/// Version périmée : rien d'écrit, la version enregistrée rendue ; la bonne version écrit (+1).
#[test]
fn layout_set_rejects_stale_version() {
    let dir = tempfile::tempdir().unwrap();
    let db = db::open(&dir.path().join("nyris.db")).unwrap();
    assert_eq!(db.layout_set("a", Some(0)).unwrap(), Ok(1));
    assert_eq!(db.layout_set("b", Some(0)).unwrap(), Err(1));
    assert_eq!(db.layout_get().unwrap(), ("a".to_owned(), 1));
    assert_eq!(db.layout_set("c", Some(1)).unwrap(), Ok(2));
    assert_eq!(db.layout_get().unwrap(), ("c".to_owned(), 2));
}
