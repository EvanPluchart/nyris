//! Base SQLite du démon : migrations versionnées et identité de l'hôte.

use std::path::Path;

use rusqlite::{Connection, TransactionBehavior};

/// Migrations dans l'ordre ; une version appliquée ne change plus jamais.
const MIGRATIONS: &[(i64, &str)] = &[(1, include_str!("../migrations/0001_init.sql"))];

pub struct Db {
    _conn: Connection,
    host_id: String,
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
    Ok(Db {
        _conn: conn,
        host_id,
    })
}

impl Db {
    /// Identifiant UUIDv7 de cet hôte, stable d'un démarrage à l'autre.
    pub fn host_id(&self) -> String {
        self.host_id.clone()
    }
}
