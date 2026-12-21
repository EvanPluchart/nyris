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
    assert_eq!(versions, [1, 2, 3, 4, 5]);
    for table in ["meta", "devices", "terminals", "layouts"] {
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
    assert_eq!(db.layout_get("main").unwrap(), (String::new(), 0));
    db.layout_set("main", "{\"split\":[]}", None)
        .unwrap()
        .unwrap();
    db.layout_set("main", "{\"leaf\":1}", None)
        .unwrap()
        .unwrap();
    db.terminal_insert("a", "/tmp", false).unwrap();
    db.terminal_insert("b", "", true).unwrap();
    db.terminal_exited("b", Some(3)).unwrap();
    drop(db);

    let db = db::open(&path).unwrap();
    assert_eq!(
        db.layout_get("main").unwrap(),
        ("{\"leaf\":1}".to_owned(), 2)
    );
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
    assert_eq!(db.layout_set("main", "a", Some(0)).unwrap(), Ok(1));
    assert_eq!(db.layout_set("main", "b", Some(0)).unwrap(), Err(1));
    assert_eq!(db.layout_get("main").unwrap(), ("a".to_owned(), 1));
    assert_eq!(db.layout_set("main", "c", Some(1)).unwrap(), Ok(2));
    assert_eq!(db.layout_get("main").unwrap(), ("c".to_owned(), 2));
}

/// Base de J2c1 (migrations 1 à 4) avec sa disposition unique, version 7 : à la réouverture, elle
/// devient `main`, même arbre et même version ; l'ancienne table reste, figée. Les dispositions ont
/// chacune leur version.
#[test]
fn migration_0005_moves_layout_to_main() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nyris.db");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY)")
        .unwrap();
    for (version, sql) in [
        (1, include_str!("../migrations/0001_init.sql")),
        (2, include_str!("../migrations/0002_terminals.sql")),
        (3, include_str!("../migrations/0003_terminal_marks.sql")),
        (4, include_str!("../migrations/0004_layout_version.sql")),
    ] {
        conn.execute_batch(sql).unwrap();
        conn.execute(
            "INSERT INTO schema_migrations (version) VALUES (?1)",
            [version],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO layout (id, tree, version) VALUES (1, '{\"terminal\":\"a\"}', 7)",
        [],
    )
    .unwrap();
    drop(conn);

    let db = db::open(&path).unwrap();
    assert_eq!(
        db.layout_get("main").unwrap(),
        (r#"{"terminal":"a"}"#.to_owned(), 7)
    );
    assert_eq!(db.layout_get("floating").unwrap(), (String::new(), 0));
    assert_eq!(db.layout_set("floating", "f", Some(0)).unwrap(), Ok(1));
    assert_eq!(db.layout_set("main", "b", Some(7)).unwrap(), Ok(8));
    assert_eq!(db.layout_get("floating").unwrap(), ("f".to_owned(), 1));
    drop(db);
    let conn = rusqlite::Connection::open(&path).unwrap();
    let old: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'layout'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    // Gardée telle quelle : un démon plus ancien relancé sur cette base y lit encore la principale.
    assert_eq!(old, 1, "table layout gardée");
    let name_null = conn.execute("INSERT INTO layouts (name, tree) VALUES (NULL, 'x')", []);
    assert!(name_null.is_err(), "nom NULL refusé");
}
