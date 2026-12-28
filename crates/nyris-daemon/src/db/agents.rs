//! Agents en base (J6a, migration `0011`) : empreinte du jeton d'agent de chaque terminal, lignes écrites
//! par un agent. Les autres tables de J6 n'ont pas de code ici (J6b à J6e).

use rusqlite::{OptionalExtension, params};

use super::Db;

/// Lignes d'agent gardées par espace, les plus récentes.
pub(crate) const AGENT_LINES_MAX: i64 = 200_000;
/// Dépassement toléré avant une purge, qui redescend alors à [`AGENT_LINES_MAX`] : un hook ne paie pas un
/// tri de l'espace à chaque appel.
const AGENT_LINES_SLACK: i64 = 10_000;

impl Db {
    /// Range l'empreinte SHA-256 du jeton d'agent du shell vivant de `terminal_id`. Terminal inconnu :
    /// rien.
    pub(crate) fn agent_token_set(
        &self,
        terminal_id: &str,
        hash: &[u8; 32],
    ) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE terminals SET agent_token_hash = ?2 WHERE id = ?1",
            params![terminal_id, &hash[..]],
        )?;
        Ok(())
    }

    /// Empreinte du jeton d'agent de `terminal_id` ; `None` : terminal inconnu, sans jeton, ou valeur
    /// illisible.
    pub(crate) fn agent_token_hash(&self, terminal_id: &str) -> rusqlite::Result<Option<[u8; 32]>> {
        let hash: Option<Option<Vec<u8>>> = self
            .conn
            .query_row(
                "SELECT agent_token_hash FROM terminals WHERE id = ?1",
                [terminal_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(hash.flatten().and_then(|h| <[u8; 32]>::try_from(h).ok()))
    }

    /// Range les empreintes `hashes` des lignes de `path` (relatif à l'espace `ws`) écrites par `agent` à
    /// `at` (ms) : une même `(path, hash)` est remplacée, pas doublée. Puis ne garde que les
    /// [`AGENT_LINES_MAX`] plus récentes de l'espace, purgées quand elles dépassent ce plafond de
    /// [`AGENT_LINES_SLACK`]. Espace inconnu : erreur de clé étrangère. Ne s'appelle pas sous
    /// `Db::in_transaction` (transaction propre).
    pub(crate) fn agent_lines_add(
        &self,
        ws: &str,
        path: &str,
        hashes: &[u64],
        agent: &str,
        at: i64,
    ) -> rusqlite::Result<()> {
        if hashes.is_empty() {
            return Ok(());
        }
        let tx = self.conn.unchecked_transaction()?;
        {
            let mut insert = tx.prepare_cached(
                "INSERT OR REPLACE INTO agent_lines (workspace_id, path, hash, agent, at) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for &hash in hashes {
                // Bits gardés tels quels : `INTEGER` est signé.
                insert.execute(params![ws, path, hash as i64, agent, at])?;
            }
        }
        // Plafond dépassé de la marge ? Une seule ligne lue au-delà, pas un compte de l'espace.
        let over: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM agent_lines WHERE workspace_id = ?1 LIMIT 1 OFFSET ?2)",
            params![ws, AGENT_LINES_MAX + AGENT_LINES_SLACK],
            |r| r.get(0),
        )?;
        if over {
            let count: i64 = tx.query_row(
                "SELECT count(*) FROM agent_lines WHERE workspace_id = ?1",
                [ws],
                |r| r.get(0),
            )?;
            tx.execute(
                "DELETE FROM agent_lines WHERE rowid IN (SELECT rowid FROM agent_lines \
                 WHERE workspace_id = ?1 ORDER BY at, rowid LIMIT ?2)",
                params![ws, count - AGENT_LINES_MAX],
            )?;
        }
        tx.commit()
    }
}

#[cfg(all(test, unix))]
impl Db {
    /// Lignes d'agent de l'espace `ws` : (chemin, nombre d'empreintes), par chemin.
    pub(crate) fn agent_lines_of(&self, ws: &str) -> rusqlite::Result<Vec<(String, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT path, count(*) FROM agent_lines WHERE workspace_id = ?1 GROUP BY path ORDER BY path",
        )?;
        let rows = stmt.query_map([ws], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(dir: &std::path::Path) -> Db {
        crate::db::open(&dir.join("nyris.db")).unwrap()
    }

    /// Empreinte rangée puis relue ; terminal sans jeton ou inconnu : `None`.
    #[test]
    fn token_hash_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let db = open(dir.path());
        db.terminal_insert("t", "/tmp", false).unwrap();
        assert_eq!(db.agent_token_hash("t").unwrap(), None);
        assert_eq!(db.agent_token_hash("inconnu").unwrap(), None);
        let hash = [7u8; 32];
        db.agent_token_set("t", &hash).unwrap();
        assert_eq!(db.agent_token_hash("t").unwrap(), Some(hash));
        db.agent_token_set("t", &[9u8; 32]).unwrap();
        assert_eq!(db.agent_token_hash("t").unwrap(), Some([9u8; 32]));
        // Valeur qui n'a pas 32 octets : illisible, donc aucune.
        db.conn
            .execute(
                "UPDATE terminals SET agent_token_hash = x'01' WHERE id = 't'",
                [],
            )
            .unwrap();
        assert_eq!(db.agent_token_hash("t").unwrap(), None);
    }

    fn lines(db: &Db, ws: &str) -> i64 {
        db.conn
            .query_row(
                "SELECT count(*) FROM agent_lines WHERE workspace_id = ?1",
                [ws],
                |r| r.get(0),
            )
            .unwrap()
    }

    /// Base avec les espaces dossiers `ids`.
    fn with_workspaces(dir: &std::path::Path, ids: &[&str]) -> Db {
        use crate::db::{GroupRow, WorkspaceRow};
        let db = open(dir);
        db.group_upsert(&GroupRow {
            id: "g".into(),
            name: "G".into(),
            created_from: "manual".into(),
            ..Default::default()
        })
        .unwrap();
        for id in ids {
            db.workspace_upsert(&WorkspaceRow {
                id: (*id).into(),
                group_id: Some("g".into()),
                path: dir.join(id).display().to_string(),
                kind: "folder".into(),
                instance_id: format!("{id}-i"),
                origin: "nyris".into(),
                ..Default::default()
            })
            .unwrap();
        }
        db
    }

    /// Au-delà du plafond et de sa marge : redescendu au plafond, les plus anciennes parties ; une même
    /// `(path, hash)` est remplacée, pas doublée ; un autre espace n'est pas touché ; un espace effacé
    /// emporte ses lignes ; un espace inconnu est refusé.
    #[test]
    fn agent_lines_capped() {
        let dir = tempfile::tempdir().unwrap();
        let db = with_workspaces(dir.path(), &["w", "autre"]);
        db.agent_lines_add("autre", "a.rs", &[1, 2], "codex", 0)
            .unwrap();
        db.agent_lines_add("w", "vieux.rs", &[u64::MAX], "claude", 1)
            .unwrap();
        let n = (AGENT_LINES_MAX + AGENT_LINES_SLACK) as u64;
        let hashes: Vec<u64> = (0..n - 1).collect();
        db.agent_lines_add("w", "neuf.rs", &hashes, "claude", 2)
            .unwrap();
        assert_eq!(lines(&db, "w"), n as i64, "sous la marge : rien de purgé");
        db.agent_lines_add("w", "neuf.rs", &[n], "claude", 2)
            .unwrap();
        assert_eq!(lines(&db, "w"), AGENT_LINES_MAX);
        let old: i64 = db
            .conn
            .query_row(
                "SELECT count(*) FROM agent_lines WHERE path = 'vieux.rs'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(old, 0, "la plus ancienne est partie");
        db.agent_lines_add("w", "neuf.rs", &[n], "codex", 3)
            .unwrap();
        assert_eq!(lines(&db, "w"), AGENT_LINES_MAX);
        let (agent, at): (String, i64) = db
            .conn
            .query_row(
                "SELECT agent, at FROM agent_lines WHERE path = 'neuf.rs' AND hash = ?1",
                [n as i64],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((agent.as_str(), at), ("codex", 3));
        assert_eq!(lines(&db, "autre"), 2);
        assert!(
            db.agent_lines_add("inconnu", "a.rs", &[1], "claude", 0)
                .is_err()
        );
        db.conn
            .execute("DELETE FROM workspaces WHERE id = 'autre'", [])
            .unwrap();
        assert_eq!(lines(&db, "autre"), 0, "effacées avec l'espace");
    }
}
