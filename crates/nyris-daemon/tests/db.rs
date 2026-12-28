use nyris_daemon::db::{self, CheckoutRow, GroupRow, ProjectRow, WorkspaceRow};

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
    assert_eq!(versions, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
    for table in [
        "meta",
        "devices",
        "terminals",
        "layouts",
        "project_groups",
        "projects",
        "checkouts",
        "workspaces",
        "hook_trust",
        "retired_names",
        "git_undo",
        "review_notes",
        "daemon_settings",
        "workspace_space",
        "review_cache",
    ] {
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

/// Base de J5a (migrations 1 à 9) avec un espace importé d'Orca : la 10 s'applique, `review_cache` est là
/// et vide, l'espace garde ses champs et n'a encore aucun lien (la recopie d'Orca est faite par le démon,
/// pas par la migration) ; un lien posé survit à l'upsert entier de l'espace.
#[test]
fn migration_0010_on_0009() {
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
        (5, include_str!("../migrations/0005_named_layouts.sql")),
        (6, include_str!("../migrations/0006_projects.sql")),
        (7, include_str!("../migrations/0007_worktrees.sql")),
        (8, include_str!("../migrations/0008_tab_hints.sql")),
        (9, include_str!("../migrations/0009_git.sql")),
    ] {
        conn.execute_batch(sql).unwrap();
        conn.execute(
            "INSERT INTO schema_migrations (version) VALUES (?1)",
            [version],
        )
        .unwrap();
    }
    conn.execute_batch(
        "INSERT INTO projects (id, name, kind, badge_color, created_at, updated_at) \
         VALUES ('p', 'P', 'git', 'blue', 1, 1); \
         INSERT INTO checkouts (id, project_id, host_id, path, setup_method) \
         VALUES ('c', 'p', 'h', '/r', 'none'); \
         INSERT INTO workspaces (id, checkout_id, path, kind, instance_id, origin, last_activity_at, \
         created_at, extra_json, orca_id) VALUES ('w', 'c', '/r', 'main', 'w', 'orca', 1, 1, \
         '{\"linkedPR\":12}', 'o1'); \
         INSERT INTO daemon_settings (key, json) VALUES ('git.fetch', '\"off\"');",
    )
    .unwrap();
    drop(conn);

    let db = db::open(&path).unwrap();
    let w = db.workspace("w").unwrap().unwrap();
    assert_eq!(
        (w.extra_json.as_str(), w.orca_id.as_deref()),
        (r#"{"linkedPR":12}"#, Some("o1"))
    );
    assert_eq!(db.workspace_links("w").unwrap(), (None, None));
    assert_eq!(
        db.setting_get("git.fetch").unwrap(),
        Some(serde_json::json!("off"))
    );
    assert!(
        db.cache_open("github", "github.com", "o/r")
            .unwrap()
            .is_empty()
    );
    db.set_links("w", Some("github:12"), Some("gitlab:3"))
        .unwrap();
    db.workspace_upsert(&w).unwrap();
    assert_eq!(
        db.workspace_links("w").unwrap(),
        (Some("github:12".into()), Some("gitlab:3".into()))
    );
    drop(db);
    // Rouvrir ne réapplique rien.
    drop(db::open(&path).unwrap());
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

/// Base de J4 (migrations 1 à 8) avec un terminal, un projet et un espace : la 9 s'applique, ses quatre
/// tables sont là et vides, rien d'existant ne bouge ; le journal accepte une ligne de l'espace.
#[test]
fn migration_0009_applies_on_0008_base() {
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
        (5, include_str!("../migrations/0005_named_layouts.sql")),
        (6, include_str!("../migrations/0006_projects.sql")),
        (7, include_str!("../migrations/0007_worktrees.sql")),
        (8, include_str!("../migrations/0008_tab_hints.sql")),
    ] {
        conn.execute_batch(sql).unwrap();
        conn.execute(
            "INSERT INTO schema_migrations (version) VALUES (?1)",
            [version],
        )
        .unwrap();
    }
    conn.execute_batch(
        "INSERT INTO terminals (id, cwd, background, created_at, workspace_id, tab_title) \
         VALUES ('t', '/tmp', 0, 1, 'w', 'Serveur'); \
         INSERT INTO meta (key, value) VALUES ('active_workspace', 'w');",
    )
    .unwrap();
    drop(conn);
    {
        // Lignes de projet écrites par l'API de la version 8 (les colonnes de 0006 et 0007).
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "INSERT INTO projects (id, name, kind, badge_color, created_at, updated_at) \
             VALUES ('p', 'P', 'git', 'blue', 1, 1); \
             INSERT INTO checkouts (id, project_id, host_id, path, setup_method) \
             VALUES ('c', 'p', 'h', '/r', 'none'); \
             INSERT INTO workspaces (id, checkout_id, path, kind, instance_id, origin, last_activity_at, \
             created_at) VALUES ('w', 'c', '/r', 'main', 'w', 'nyris', 1, 1);",
        )
        .unwrap();
    }

    let db = db::open(&path).unwrap();
    let rows = db.terminals().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (
            rows[0].workspace_id.as_deref(),
            rows[0].tab_title.as_deref()
        ),
        (Some("w"), Some("Serveur"))
    );
    assert_eq!(db.workspaces().unwrap().len(), 1);
    assert_eq!(
        db.meta_get("active_workspace").unwrap().as_deref(),
        Some("w")
    );
    assert_eq!(db.undo_last("w").unwrap(), None);
    let row = db::UndoRow {
        workspace_id: "w".into(),
        op: "commit".into(),
        label: "Commit « x »".into(),
        created_at: 1,
        ..Default::default()
    };
    db.undo_push(&row).unwrap();
    assert_eq!(db.undo_last("w").unwrap().unwrap().label, "Commit « x »");
    drop(db);
    let conn = rusqlite::Connection::open(&path).unwrap();
    for table in [
        "git_undo",
        "review_notes",
        "daemon_settings",
        "workspace_space",
    ] {
        let n: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1, "table {table}");
    }
    // Rouvrir ne réapplique rien.
    drop(conn);
    drop(db::open(&path).unwrap());
}

/// Base de J2 (migrations 1 à 5) : la 6 s'applique, terminal et disposition gardés.
#[test]
fn migration_0006_on_0005_database_keeps_rows() {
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
        (5, include_str!("../migrations/0005_named_layouts.sql")),
    ] {
        conn.execute_batch(sql).unwrap();
        conn.execute(
            "INSERT INTO schema_migrations (version) VALUES (?1)",
            [version],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO terminals (id, cwd, background, created_at) VALUES ('a', '/tmp', 0, 1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO layouts (name, tree, version) VALUES ('main', 'm', 1)",
        [],
    )
    .unwrap();
    drop(conn);

    let db = db::open(&path).unwrap();
    let rows = db.terminals().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, "a");
    assert_eq!(rows[0].workspace_id, None);
    assert_eq!(db.layout_get("main").unwrap(), ("m".to_owned(), 1));
    drop(db);
    let conn = rusqlite::Connection::open(&path).unwrap();
    let six: bool = conn
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM schema_migrations WHERE version = 6)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(six, "version 6 appliquée");
}

fn group(id: &str, parent: Option<&str>) -> GroupRow {
    GroupRow {
        id: id.to_owned(),
        name: format!("groupe {id}"),
        parent_group_id: parent.map(str::to_owned),
        path: Some(format!("/src/{id}")),
        created_from: "manual".to_owned(),
        rank: Some(1.5),
        tab_order: 2,
        collapsed: true,
        color: Some("#ff0000".to_owned()),
        hook_settings_json: Some("{}".to_owned()),
        orca_id: None,
        imported_at: None,
        created_at: 10,
        updated_at: 11,
    }
}

fn project(id: &str, group_id: Option<&str>) -> ProjectRow {
    ProjectRow {
        id: id.to_owned(),
        name: format!("projet {id}"),
        kind: "git".to_owned(),
        badge_color: "#8b5cf6".to_owned(),
        icon_json: Some(r#"{"emoji":"x"}"#.to_owned()),
        group_id: group_id.map(str::to_owned),
        group_rank: Some(0.5),
        hidden_at: None,
        external_visibility: "hide".to_owned(),
        agent_trust: None,
        orca_id: None,
        orca_project_id: Some("git:abc".to_owned()),
        imported_at: Some(12),
        created_at: 10,
        updated_at: 11,
    }
}

fn checkout(id: &str, project_id: &str, host_id: &str, path: &str) -> CheckoutRow {
    CheckoutRow {
        id: id.to_owned(),
        project_id: project_id.to_owned(),
        host_id: host_id.to_owned(),
        path: path.to_owned(),
        setup_method: "existing".to_owned(),
        base_ref: Some("origin/main".to_owned()),
        ..CheckoutRow::default()
    }
}

fn workspace(id: &str, checkout_id: &str, kind: &str, path: &str) -> WorkspaceRow {
    WorkspaceRow {
        id: id.to_owned(),
        checkout_id: Some(checkout_id.to_owned()),
        path: path.to_owned(),
        kind: kind.to_owned(),
        instance_id: format!("i-{id}"),
        origin: "nyris".to_owned(),
        last_activity_at: 20,
        created_at: 10,
        ..WorkspaceRow::default()
    }
}

/// Une base ouverte avec un groupe, un projet `p`, son emplacement `c` et deux espaces.
fn seeded(path: &std::path::Path) -> db::Db {
    let db = db::open(path).unwrap();
    let host = db.host_id();
    db.project_upsert(&project("p", None)).unwrap();
    db.checkout_upsert(&checkout("c", "p", &host, "/src/p"))
        .unwrap();
    db.workspace_upsert(&workspace("w1", "c", "main", "/src/p"))
        .unwrap();
    db.workspace_upsert(&workspace("w2", "c", "worktree", "/src/p-wt"))
        .unwrap();
    db
}

/// Chaque colonne écrite est relue telle quelle après réouverture ; une ligne par défaut porte du
/// JSON valide.
#[test]
fn project_rows_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nyris.db");
    let db = db::open(&path).unwrap();
    let host = db.host_id();
    let outer = group("g1", None);
    let inner = group("g2", Some("g1"));
    let proj = project("p", Some("g2"));
    let co = CheckoutRow {
        setup_state: "pending".to_owned(),
        worktree_root: Some("/wt".to_owned()),
        git_username: Some("me".to_owned()),
        hook_settings_json: r#"{"a":1}"#.to_owned(),
        shown_external_paths_json: r#"["/x"]"#.to_owned(),
        ..checkout("c", "p", &host, "/src/p")
    };
    let main = WorkspaceRow {
        display_name: Some("principal".to_owned()),
        pinned: true,
        status: Some("review".to_owned()),
        manual_order: Some(3.25),
        sort_order: 4,
        ..workspace("w1", "c", "main", "/src/p")
    };
    let wt = WorkspaceRow {
        display_name_pinned: true,
        comment: "note".to_owned(),
        unread: true,
        base_ref: Some("main".to_owned()),
        preserve_branch: true,
        parent_id: Some("w1".to_owned()),
        parent_instance_id: Some("i-w1".to_owned()),
        links_json: r#"[{"url":"u"}]"#.to_owned(),
        gone_at: Some(30),
        extra_json: r#"{"k":true}"#.to_owned(),
        orca_id: Some("o-w2".to_owned()),
        imported_at: Some(5),
        ..workspace("w2", "c", "worktree", "/src/p-wt")
    };
    db.group_upsert(&outer).unwrap();
    db.group_upsert(&inner).unwrap();
    db.project_upsert(&proj).unwrap();
    db.checkout_upsert(&co).unwrap();
    db.workspace_upsert(&main).unwrap();
    db.workspace_upsert(&wt).unwrap();
    drop(db);

    let db = db::open(&path).unwrap();
    assert_eq!(db.groups().unwrap(), [outer, inner]);
    assert_eq!(db.projects().unwrap(), [proj]);
    assert_eq!(db.checkouts().unwrap(), [co]);
    assert_eq!(db.workspaces().unwrap(), [main, wt.clone()]);
    assert_eq!(db.workspace("w2").unwrap(), Some(wt));
    assert_eq!(db.workspace("absent").unwrap(), None);

    assert_eq!(ProjectRow::default().external_visibility, "hide");
    let defaults = CheckoutRow::default();
    assert_eq!(defaults.setup_state, "ready");
    assert_eq!(defaults.hook_settings_json, "{}");
    assert_eq!(defaults.shown_external_paths_json, "[]");
    let defaults = WorkspaceRow::default();
    assert_eq!(defaults.links_json, "[]");
    assert_eq!(defaults.extra_json, "{}");
}

/// L'upsert met la ligne à jour sans la remplacer : ses enfants restent.
#[test]
fn upsert_keeps_children() {
    let dir = tempfile::tempdir().unwrap();
    let db = seeded(&dir.path().join("nyris.db"));
    let renamed = ProjectRow {
        name: "autre nom".to_owned(),
        ..project("p", None)
    };
    db.project_upsert(&renamed).unwrap();
    assert_eq!(db.projects().unwrap(), [renamed]);
    assert_eq!(db.checkouts().unwrap().len(), 1);
    assert_eq!(db.workspaces().unwrap().len(), 2);
}

/// Groupe supprimé : ses projets reviennent à la racine. Projet supprimé : emplacements et espaces
/// partent avec lui.
#[test]
fn deletes_cascade_and_ungroup() {
    let dir = tempfile::tempdir().unwrap();
    let db = seeded(&dir.path().join("nyris.db"));
    db.group_upsert(&group("g", None)).unwrap();
    db.group_upsert(&group("child", Some("g"))).unwrap();
    db.project_upsert(&project("p", Some("g"))).unwrap();
    let folder = WorkspaceRow {
        checkout_id: None,
        group_id: Some("g".to_owned()),
        ..workspace("f", "", "folder", "/src/g")
    };
    db.workspace_upsert(&folder).unwrap();
    db.group_delete("g").unwrap();
    let projects = db.projects().unwrap();
    assert_eq!(projects[0].group_id, None);
    let groups = db.groups().unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].id, "child");
    assert_eq!(groups[0].parent_group_id, None);
    assert_eq!(db.workspace("f").unwrap(), None);

    db.workspace_delete("w2").unwrap();
    assert_eq!(db.workspaces().unwrap().len(), 1);
    db.project_delete("p").unwrap();
    assert!(db.projects().unwrap().is_empty());
    assert!(db.checkouts().unwrap().is_empty());
    assert!(db.workspaces().unwrap().is_empty());
}

#[test]
fn orca_id_unique_when_present() {
    let dir = tempfile::tempdir().unwrap();
    let db = db::open(&dir.path().join("nyris.db")).unwrap();
    db.project_upsert(&project("a", None)).unwrap();
    db.project_upsert(&project("b", None)).unwrap();
    let orca = |id: &str| ProjectRow {
        orca_id: Some("r1".to_owned()),
        ..project(id, None)
    };
    db.project_upsert(&orca("c")).unwrap();
    let err = db.project_upsert(&orca("d")).unwrap_err();
    assert_eq!(
        err.sqlite_error_code(),
        Some(rusqlite::ErrorCode::ConstraintViolation),
        "{err}"
    );
}

/// Un seul espace vivant par chemin et par emplacement ; un espace disparu libère son chemin ; les
/// dossiers ne sont pas concernés.
#[test]
fn live_path_unique_but_gone_reusable() {
    let dir = tempfile::tempdir().unwrap();
    let db = seeded(&dir.path().join("nyris.db"));
    let twin = workspace("w3", "c", "worktree", "/src/p-wt");
    let err = db.workspace_upsert(&twin).unwrap_err();
    assert_eq!(
        err.sqlite_error_code(),
        Some(rusqlite::ErrorCode::ConstraintViolation),
        "{err}"
    );
    let mut first = db.workspace("w2").unwrap().unwrap();
    first.gone_at = Some(40);
    db.workspace_upsert(&first).unwrap();
    db.workspace_upsert(&twin).unwrap();

    db.workspace_upsert(&workspace("f1", "c", "folder", "/src/dossier"))
        .unwrap();
    db.workspace_upsert(&workspace("f2", "c", "folder", "/src/dossier"))
        .unwrap();
    assert_eq!(db.workspaces().unwrap().len(), 5);
}

#[test]
fn meta_and_layout_delete() {
    let dir = tempfile::tempdir().unwrap();
    let db = db::open(&dir.path().join("nyris.db")).unwrap();
    assert_eq!(db.meta_get("active_workspace").unwrap(), None);
    db.meta_set("active_workspace", Some("w")).unwrap();
    assert_eq!(
        db.meta_get("active_workspace").unwrap().as_deref(),
        Some("w")
    );
    db.meta_set("active_workspace", None).unwrap();
    assert_eq!(db.meta_get("active_workspace").unwrap(), None);

    // Transaction en échec : rien d'écrit.
    let failed: rusqlite::Result<()> = db.in_transaction(|db| {
        db.meta_set("k", Some("v"))?;
        Err(rusqlite::Error::QueryReturnedNoRows)
    });
    assert!(failed.is_err());
    assert_eq!(db.meta_get("k").unwrap(), None);
    db.in_transaction(|db| db.meta_set("k", Some("v"))).unwrap();
    assert_eq!(db.meta_get("k").unwrap().as_deref(), Some("v"));

    db.layout_set("ws:x", "t", None).unwrap().unwrap();
    db.layout_delete("ws:x").unwrap();
    assert_eq!(db.layout_get("ws:x").unwrap(), (String::new(), 0));
}

/// Base de J5 (migrations 1 à 9 ; `0010` de J5d n'est pas encore dans l'arbre) avec un terminal et un
/// espace : la 11 s'applique ; `muted` vaut 0 et `agent_token_hash` NULL ; les huit tables de J6 sont là ;
/// une session sans terminal (chat de J7) est acceptée ; `usage_scan` porte ses colonnes de session et son
/// index `(cwd)` ; `usage_keys` refuse un second `(provider, account_id, key)`.
#[test]
fn migration_0011_applies_on_j5_base() {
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
        (5, include_str!("../migrations/0005_named_layouts.sql")),
        (6, include_str!("../migrations/0006_projects.sql")),
        (7, include_str!("../migrations/0007_worktrees.sql")),
        (8, include_str!("../migrations/0008_tab_hints.sql")),
        (9, include_str!("../migrations/0009_git.sql")),
    ] {
        conn.execute_batch(sql).unwrap();
        conn.execute(
            "INSERT INTO schema_migrations (version) VALUES (?1)",
            [version],
        )
        .unwrap();
    }
    conn.execute_batch(
        "INSERT INTO terminals (id, cwd, background, created_at, workspace_id) \
         VALUES ('t', '/tmp', 0, 1, 'w'); \
         INSERT INTO projects (id, name, kind, badge_color, created_at, updated_at) \
         VALUES ('p', 'P', 'git', 'blue', 1, 1); \
         INSERT INTO checkouts (id, project_id, host_id, path, setup_method) \
         VALUES ('c', 'p', 'h', '/r', 'none'); \
         INSERT INTO workspaces (id, checkout_id, path, kind, instance_id, origin, last_activity_at, \
         created_at) VALUES ('w', 'c', '/r', 'main', 'w', 'nyris', 1, 1);",
    )
    .unwrap();
    drop(conn);

    let db = db::open(&path).unwrap();
    assert_eq!(db.terminals().unwrap().len(), 1);
    assert_eq!(db.workspaces().unwrap().len(), 1);
    drop(db);
    let conn = rusqlite::Connection::open(&path).unwrap();
    let muted: i64 = conn
        .query_row("SELECT muted FROM workspaces WHERE id = 'w'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(muted, 0);
    let hash: Option<Vec<u8>> = conn
        .query_row(
            "SELECT agent_token_hash FROM terminals WHERE id = 't'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(hash, None);
    for table in [
        "agent_sessions",
        "agent_lines",
        "agent_generated",
        "agent_accounts",
        "usage_readings",
        "usage_scan",
        "usage_daily",
        "usage_keys",
    ] {
        let n: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1, "table {table}");
    }
    conn.execute(
        "INSERT INTO agent_sessions (id, agent, session_id, cwd, state, started_at, last_event_at) \
         VALUES ('s', 'claude', 'abc', '/r', 'idle', 1, 1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO usage_scan (path, provider, account_id, session_id, cwd, started_at, title) \
         VALUES ('/t.jsonl', 'claude', 'a', 's', '/r', 1, 'T')",
        [],
    )
    .unwrap();
    let index: i64 = conn
        .query_row(
            "SELECT count(*) FROM pragma_index_info('usage_scan_cwd') WHERE name = 'cwd'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(index, 1, "index (cwd) de usage_scan");
    conn.execute(
        "INSERT INTO usage_readings (provider, account_id, window, observed_at, source) \
         VALUES ('claude', 'a', 'five_hour', 1, 'statusline')",
        [],
    )
    .unwrap();
    let key = "INSERT INTO usage_keys (provider, account_id, key) VALUES ('claude', 'a', 'k')";
    conn.execute(key, []).unwrap();
    assert!(conn.execute(key, []).is_err(), "clé d'usage unique");
    // Rouvrir ne réapplique rien.
    drop(conn);
    drop(db::open(&path).unwrap());
}
