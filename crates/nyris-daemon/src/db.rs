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
///
/// La base et ses fichiers annexes sont privés (0600 sous Unix, resserrés s'ils existaient) : elle
/// garde les dossiers de travail des terminaux. SQLite crée ses annexes avec les droits de la base.
pub fn open(path: &Path) -> rusqlite::Result<Db> {
    let private = || -> std::io::Result<()> {
        let mut options = std::fs::OpenOptions::new();
        options.create(true).append(true);
        crate::private::open(path, &mut options)?;
        for annex in ["-wal", "-shm", "-journal"] {
            let mut annex_path = path.as_os_str().to_owned();
            annex_path.push(annex);
            crate::private::tighten(Path::new(&annex_path), 0o600)?;
        }
        Ok(())
    };
    private().map_err(|e| {
        rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CANTOPEN),
            Some(format!("{} : {e}", path.display())),
        )
    })?;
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

    pub fn terminal_insert(&self, id: &str, cwd: &str, background: bool) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO terminals (id, cwd, background, created_at) \
             VALUES (?1, ?2, ?3, ?4)",
            (id, cwd, background, now_ms()),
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

    /// Terminal sorti relancé (`TerminalRelaunch`) : de nouveau restauré au démarrage, et sa prochaine
    /// sortie notée.
    pub fn terminal_relaunched(&self, id: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE terminals SET exited_at = NULL, exit_code = NULL WHERE id = ?1",
            [id],
        )?;
        Ok(())
    }

    /// Dossier courant suivi (OSC 7 ou inspection) : un shell relancé après un redémarrage y repart.
    pub fn terminal_set_cwd(&self, id: &str, cwd: &str) -> rusqlite::Result<()> {
        self.conn
            .execute("UPDATE terminals SET cwd = ?2 WHERE id = ?1", (id, cwd))?;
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
            "SELECT id, cwd, background, exited_at IS NOT NULL FROM terminals \
             ORDER BY created_at, id",
        )?;
        stmt.query_map([], |r| {
            Ok(TerminalRow {
                id: r.get(0)?,
                cwd: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                background: r.get::<_, Option<bool>>(2)?.unwrap_or(false),
                exited: r.get(3)?,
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
