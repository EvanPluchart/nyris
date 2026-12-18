//! Base SQLite du démon : migrations versionnées, identité de l'hôte, terminaux connus et disposition.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior};

/// Migrations dans l'ordre ; une version appliquée ne change plus jamais.
const MIGRATIONS: &[(i64, &str)] = &[
    (1, include_str!("../migrations/0001_init.sql")),
    (2, include_str!("../migrations/0002_terminals.sql")),
];

pub struct Db {
    conn: Connection,
    host_id: String,
}

/// Un terminal connu (table `terminals`).
#[derive(Debug, Clone, PartialEq)]
pub struct TerminalRow {
    pub id: String,
    pub cwd: String,
    pub argv: Vec<String>,
    pub background: bool,
    /// `exited_at` renseigné : ni restauré ni relancé.
    pub exited: bool,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// Ouvre (ou crée) la base, applique les migrations manquantes et fixe
/// l'identifiant de l'hôte au premier démarrage.
pub fn open(path: &Path) -> rusqlite::Result<Db> {
    let mut conn = Connection::open(path)?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY)",
    )?;
    for &(version, sql) in MIGRATIONS {
        // `Immediate` : la vérification et l'application forment un tout.
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let applied: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM schema_migrations WHERE version = ?1)",
            [version],
            |r| r.get(0),
        )?;
        if !applied {
            tx.execute_batch(sql)?;
            tx.execute(
                "INSERT INTO schema_migrations (version) VALUES (?1)",
                [version],
            )?;
        }
        tx.commit()?;
    }
    conn.execute(
        "INSERT OR IGNORE INTO meta (key, value) VALUES ('host_id', ?1)",
        [uuid::Uuid::now_v7().to_string()],
    )?;
    let host_id = conn.query_row("SELECT value FROM meta WHERE key = 'host_id'", [], |r| {
        r.get(0)
    })?;
    Ok(Db { conn, host_id })
}

impl Db {
    /// Identifiant UUIDv7 de cet hôte, stable d'un démarrage à l'autre.
    pub fn host_id(&self) -> String {
        self.host_id.clone()
    }

    pub fn terminal_insert(
        &self,
        id: &str,
        cwd: &str,
        argv: &[String],
        background: bool,
    ) -> rusqlite::Result<()> {
        let argv = serde_json::to_string(argv).expect("liste de chaînes");
        self.conn.execute(
            "INSERT OR REPLACE INTO terminals (id, cwd, argv, background, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            (id, cwd, argv, background, now_ms()),
        )?;
        Ok(())
    }

    /// Note la sortie (premier code gardé) : le terminal ne sera plus restauré.
    pub fn terminal_exited(&self, id: &str, code: Option<i32>) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE terminals SET exited_at = ?2, exit_code = ?3 WHERE id = ?1 AND exited_at IS NULL",
            (id, now_ms(), code),
        )?;
        Ok(())
    }

    pub fn terminal_delete(&self, id: &str) -> rusqlite::Result<()> {
        self.conn
            .execute("DELETE FROM terminals WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Tous les terminaux connus, par ordre de création.
    pub fn terminals(&self) -> rusqlite::Result<Vec<TerminalRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, cwd, argv, background, exited_at IS NOT NULL FROM terminals \
             ORDER BY created_at, id",
        )?;
        stmt.query_map([], |r| {
            let argv: Option<String> = r.get(2)?;
            Ok(TerminalRow {
                id: r.get(0)?,
                cwd: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                // Illisible : liste vide, le terminal reste restaurable.
                argv: argv
                    .and_then(|a| serde_json::from_str(&a).ok())
                    .unwrap_or_default(),
                background: r.get::<_, Option<bool>>(3)?.unwrap_or(false),
                exited: r.get(4)?,
            })
        })?
        .collect()
    }

    pub fn layout_get(&self) -> rusqlite::Result<Option<String>> {
        self.conn
            .query_row("SELECT tree FROM layout WHERE id = 1", [], |r| r.get(0))
            .optional()
    }

    pub fn layout_set(&self, tree: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO layout (id, tree) VALUES (1, ?1) \
             ON CONFLICT (id) DO UPDATE SET tree = excluded.tree",
            [tree],
        )?;
        Ok(())
    }
}
