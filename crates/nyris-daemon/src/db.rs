//! Base SQLite du démon : migrations versionnées, identité de l'hôte, terminaux connus et disposition.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior};

mod agents;
pub(crate) use agents::{SessionRow, SessionTouch};
pub mod forge;
pub mod projects;
pub mod scm;
mod upkeep;
pub use projects::{CheckoutRow, GroupRow, ProjectRow, WorkspaceRow};
pub use scm::{PathSnap, RefMove, UndoRow};

/// Migrations dans l'ordre ; une version appliquée ne change plus jamais.
const MIGRATIONS: &[(i64, &str)] = &[
    (1, include_str!("../migrations/0001_init.sql")),
    (2, include_str!("../migrations/0002_terminals.sql")),
    (3, include_str!("../migrations/0003_terminal_marks.sql")),
    (4, include_str!("../migrations/0004_layout_version.sql")),
    (5, include_str!("../migrations/0005_named_layouts.sql")),
    (6, include_str!("../migrations/0006_projects.sql")),
    (7, include_str!("../migrations/0007_worktrees.sql")),
    (8, include_str!("../migrations/0008_tab_hints.sql")),
    (9, include_str!("../migrations/0009_git.sql")),
    (10, include_str!("../migrations/0010_forge.sql")),
    (11, include_str!("../migrations/0011_agents.sql")),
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
    pub shell: ShellState,
    /// Espace de travail du terminal, `None` hors espace.
    pub workspace_id: Option<String>,
    /// Titre et couleur de l'onglet qui l'adoptera (`TerminalCreate`), déjà nettoyés.
    pub tab_title: Option<String>,
    pub tab_color: Option<String>,
}

/// Repères de l'intégration au shell d'un terminal, gardés en base.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShellState {
    pub shell_ready: bool,
    pub last_output: Option<String>,
    /// Début de `last_output` perdu.
    pub last_truncated: bool,
    pub last_exit_code: Option<i32>,
    /// `CommandPhase` du dernier repère OSC 133.
    pub last_phase: Option<i32>,
}

pub(crate) fn now_ms() -> i64 {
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
    // Hors transaction : SQLite ignore ce réglage dans une transaction.
    conn.execute_batch("PRAGMA foreign_keys = ON")?;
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
        self.terminal_insert_in(id, cwd, background, None)
    }

    /// Comme `terminal_insert`, rattaché à l'espace `workspace_id`.
    pub fn terminal_insert_in(
        &self,
        id: &str,
        cwd: &str,
        background: bool,
        workspace_id: Option<&str>,
    ) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO terminals (id, cwd, background, created_at, workspace_id) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            (id, cwd, background, now_ms(), workspace_id),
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

    /// Titre et couleur d'onglet, posés à la création.
    pub fn terminal_set_tab_hints(
        &self,
        id: &str,
        title: Option<&str>,
        color: Option<&str>,
    ) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE terminals SET tab_title = ?2, tab_color = ?3 WHERE id = ?1",
            (id, title, color),
        )?;
        Ok(())
    }

    /// Dossier courant suivi (OSC 7 ou inspection) : un shell relancé après un redémarrage y repart.
    pub fn terminal_set_cwd(&self, id: &str, cwd: &str) -> rusqlite::Result<()> {
        self.conn
            .execute("UPDATE terminals SET cwd = ?2 WHERE id = ?1", (id, cwd))?;
        Ok(())
    }

    /// Dossier courant et repères de l'intégration au shell ; la dernière sortie (texte, troncature,
    /// code) seulement si `output` : elle ne change qu'au repère D, et pèse jusqu'à 1 Mio.
    pub fn terminal_save(
        &self,
        id: &str,
        cwd: &str,
        shell: &ShellState,
        output: bool,
    ) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE terminals SET cwd = ?2, shell_ready = ?3, last_phase = ?4 WHERE id = ?1",
            (id, cwd, shell.shell_ready, shell.last_phase),
        )?;
        if output {
            self.conn.execute(
                "UPDATE terminals SET last_output = ?2, last_truncated = ?3, last_exit_code = ?4 \
                 WHERE id = ?1",
                (
                    id,
                    &shell.last_output,
                    shell.last_truncated,
                    shell.last_exit_code,
                ),
            )?;
        }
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
            "SELECT id, cwd, background, exited_at IS NOT NULL, shell_ready, last_output, \
             last_exit_code, last_phase, last_truncated, workspace_id, tab_title, tab_color FROM terminals \
             ORDER BY created_at, id",
        )?;
        stmt.query_map([], |r| {
            Ok(TerminalRow {
                id: r.get(0)?,
                cwd: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                background: r.get::<_, Option<bool>>(2)?.unwrap_or(false),
                exited: r.get(3)?,
                shell: ShellState {
                    shell_ready: r.get(4)?,
                    last_output: r.get(5)?,
                    last_exit_code: r.get(6)?,
                    last_phase: r.get(7)?,
                    last_truncated: r.get(8)?,
                },
                workspace_id: r.get(9)?,
                tab_title: r.get(10)?,
                tab_color: r.get(11)?,
            })
        })?
        .collect()
    }

    /// La connexion elle-même, pour provoquer des erreurs dans les tests.
    #[cfg(test)]
    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    /// Disposition `name` enregistrée et sa version ; `("", 0)` si aucune.
    pub fn layout_get(&self, name: &str) -> rusqlite::Result<(String, u64)> {
        let row = self
            .conn
            .query_row(
                "SELECT tree, version FROM layouts WHERE name = ?1",
                [name],
                |r| Ok((r.get(0)?, r.get::<_, i64>(1)?)),
            )
            .optional()?;
        Ok(row.map_or((String::new(), 0), |(tree, version)| {
            (tree, u64::try_from(version).unwrap_or(0))
        }))
    }

    /// Écrit `tree` sous `name` si `expected` est absente ou égale à la version enregistrée : `Ok(nouvelle
    /// version)`, +1 ; sinon rien d'écrit, `Err(version enregistrée)`. Lecture et écriture non
    /// atomiques : l'appelant tient le verrou de la base.
    pub fn layout_set(
        &self,
        name: &str,
        tree: &str,
        expected: Option<u64>,
    ) -> rusqlite::Result<Result<u64, u64>> {
        let (_, current) = self.layout_get(name)?;
        if expected.is_some_and(|e| e != current) {
            return Ok(Err(current));
        }
        let next = current + 1;
        self.conn.execute(
            "INSERT INTO layouts (name, tree, version) VALUES (?1, ?2, ?3) \
             ON CONFLICT (name) DO UPDATE SET tree = excluded.tree, version = excluded.version",
            (name, tree, i64::try_from(next).unwrap_or(i64::MAX)),
        )?;
        Ok(Ok(next))
    }

    pub fn layout_delete(&self, name: &str) -> rusqlite::Result<()> {
        self.conn
            .execute("DELETE FROM layouts WHERE name = ?1", [name])?;
        Ok(())
    }

    pub fn meta_get(&self, key: &str) -> rusqlite::Result<Option<String>> {
        self.conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()
    }

    /// `None` supprime la clé.
    pub fn meta_set(&self, key: &str, value: Option<&str>) -> rusqlite::Result<()> {
        match value {
            Some(value) => self.conn.execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2) \
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                (key, value),
            )?,
            None => self
                .conn
                .execute("DELETE FROM meta WHERE key = ?1", [key])?,
        };
        Ok(())
    }

    /// `f` dans une transaction, validée si elle rend `Ok`, annulée sinon.
    pub fn in_transaction<T>(
        &self,
        f: impl FnOnce(&Db) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T> {
        let tx = self.conn.unchecked_transaction()?;
        let value = f(self)?;
        tx.commit()?;
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    /// Base de J3 (migrations 1 à 7) avec un terminal : la 8 s'applique, ni titre ni couleur d'onglet.
    #[test]
    fn migration_0008_applies_on_0007_base() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nyris.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY)")
            .unwrap();
        for &(version, sql) in super::MIGRATIONS.iter().filter(|(v, _)| *v <= 7) {
            conn.execute_batch(sql).unwrap();
            conn.execute(
                "INSERT INTO schema_migrations (version) VALUES (?1)",
                [version],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO terminals (id, cwd, background, created_at) VALUES ('t', '/tmp', 0, 1)",
            [],
        )
        .unwrap();
        drop(conn);

        let db = super::open(&path).unwrap();
        let rows = db.terminals().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].tab_title.as_deref(), rows[0].tab_color.as_deref()),
            (None, None)
        );
        // Écrits par `terminal_set_tab_hints`, relus.
        db.terminal_set_tab_hints("t", Some("Serveur"), Some("green"))
            .unwrap();
        let row = db.terminals().unwrap().remove(0);
        assert_eq!(
            (row.tab_title.as_deref(), row.tab_color.as_deref()),
            (Some("Serveur"), Some("green"))
        );
    }
}
