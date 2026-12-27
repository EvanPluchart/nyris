//! Agents en base (J6a, migration `0011`) : empreinte du jeton d'agent de chaque terminal, lignes écrites
//! par un agent. Les autres tables de J6 n'ont pas de code ici (J6b à J6e).
// Appelants hors test : tâches 6 (jeton) et 8 (réception) ; retiré à la tâche 8.
#![cfg_attr(not(test), allow(dead_code))]

use rusqlite::{OptionalExtension, params};

use super::Db;

/// Lignes d'agent gardées par espace, les plus récentes.
pub(crate) const AGENT_LINES_MAX: i64 = 200_000;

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
    /// [`AGENT_LINES_MAX`] plus récentes de l'espace.
    pub(crate) fn agent_lines_add(
        &self,
        ws: &str,
        path: &str,
        hashes: &[u64],
        agent: &str,
        at: i64,
    ) -> rusqlite::Result<()> {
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
        let count: i64 = tx.query_row(
            "SELECT count(*) FROM agent_lines WHERE workspace_id = ?1",
            [ws],
            |r| r.get(0),
        )?;
        if count > AGENT_LINES_MAX {
            tx.execute(
                "DELETE FROM agent_lines WHERE rowid IN (SELECT rowid FROM agent_lines \
                 WHERE workspace_id = ?1 ORDER BY at, rowid LIMIT ?2)",
                params![ws, count - AGENT_LINES_MAX],
            )?;
        }
        tx.commit()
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

    /// 200 001 empreintes en deux appels : 200 000 gardées, la plus ancienne partie ; une même
    /// `(path, hash)` est remplacée, pas doublée ; un autre espace n'est pas touché.
    #[test]
    fn agent_lines_capped() {
        let dir = tempfile::tempdir().unwrap();
        let db = open(dir.path());
        db.agent_lines_add("autre", "a.rs", &[1, 2], "codex", 0)
            .unwrap();
        db.agent_lines_add("w", "vieux.rs", &[u64::MAX], "claude", 1)
            .unwrap();
        let hashes: Vec<u64> = (0..200_000).collect();
        db.agent_lines_add("w", "neuf.rs", &hashes, "claude", 2)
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
        db.agent_lines_add("w", "neuf.rs", &[5], "codex", 3)
            .unwrap();
        assert_eq!(lines(&db, "w"), AGENT_LINES_MAX);
        let (agent, at): (String, i64) = db
            .conn
            .query_row(
                "SELECT agent, at FROM agent_lines WHERE path = 'neuf.rs' AND hash = 5",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((agent.as_str(), at), ("codex", 3));
        assert_eq!(lines(&db, "autre"), 2);
    }
}
