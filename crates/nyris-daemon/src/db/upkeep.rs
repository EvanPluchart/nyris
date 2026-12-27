//! Entretien en base (J5e) : espace disque de chaque espace (`workspace_space`, `0009`). Ses lignes
//! partent avec leur espace (`ON DELETE CASCADE`) : aucun oubli à la main.

use super::Db;
use crate::upkeep::space::Measure;

/// `u64` rangé en `INTEGER` (signé), plafonné.
fn int(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

impl Db {
    /// Range la mesure de l'espace `ws` prise à `at` (ms). Espace absent (effacé pendant la mesure) :
    /// rien, `false`.
    pub(crate) fn space_put(&self, ws: &str, m: &Measure, at: i64) -> rusqlite::Result<bool> {
        let n = self.conn.execute(
            "INSERT INTO workspace_space (workspace_id, bytes, reclaimable_bytes, scanned_at) \
             SELECT ?1, ?2, ?3, ?4 WHERE EXISTS (SELECT 1 FROM workspaces WHERE id = ?1) \
             ON CONFLICT (workspace_id) DO UPDATE SET bytes = excluded.bytes, \
             reclaimable_bytes = excluded.reclaimable_bytes, scanned_at = excluded.scanned_at",
            (ws, int(m.bytes), int(m.reclaimable), at),
        )?;
        Ok(n > 0)
    }

    /// Toutes les lignes : (espace, octets, récupérables, mesurée à), par espace.
    pub(crate) fn space_all(&self) -> rusqlite::Result<Vec<(String, u64, u64, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT workspace_id, bytes, reclaimable_bytes, scanned_at FROM workspace_space \
             ORDER BY workspace_id",
        )?;
        let uint = |v: Option<i64>| u64::try_from(v.unwrap_or(0)).unwrap_or(0);
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get(0)?,
                uint(r.get(1)?),
                uint(r.get(2)?),
                r.get::<_, Option<i64>>(3)?.unwrap_or(0),
            ))
        })?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{GroupRow, WorkspaceRow};

    /// Base neuve avec l'espace dossier `w`.
    fn seeded(dir: &std::path::Path) -> Db {
        let db = crate::db::open(&dir.join("nyris.db")).unwrap();
        db.group_upsert(&GroupRow {
            id: "g".into(),
            name: "G".into(),
            created_from: "manual".into(),
            ..Default::default()
        })
        .unwrap();
        db.workspace_upsert(&WorkspaceRow {
            id: "w".into(),
            group_id: Some("g".into()),
            path: dir.display().to_string(),
            kind: "folder".into(),
            instance_id: "w-i".into(),
            origin: "nyris".into(),
            ..Default::default()
        })
        .unwrap();
        db
    }

    fn m(bytes: u64, reclaimable: u64) -> Measure {
        Measure {
            bytes,
            reclaimable,
            incomplete: false,
        }
    }

    #[test]
    fn space_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let db = seeded(dir.path());
        assert!(db.space_put("w", &m(10, 4), 7).unwrap());
        assert_eq!(db.space_all().unwrap(), [("w".into(), 10, 4, 7)]);
        assert!(db.space_put("w", &m(u64::MAX, 0), 8).unwrap());
        assert_eq!(
            db.space_all().unwrap(),
            [("w".into(), i64::MAX as u64, 0, 8)]
        );
    }

    /// Espace effacé pendant sa mesure : rien de rangé, pas d'erreur (la file continue).
    #[test]
    fn put_unknown_workspace_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let db = seeded(dir.path());
        assert!(!db.space_put("inconnu", &m(1, 1), 1).unwrap());
        assert!(db.space_all().unwrap().is_empty());
    }

    /// La ligne part avec son espace (cascade de `0009`), par où que passe le retrait.
    #[test]
    fn forget_drops_row() {
        let dir = tempfile::tempdir().unwrap();
        let db = seeded(dir.path());
        db.space_put("w", &m(1, 1), 1).unwrap();
        db.workspace_delete("w").unwrap();
        assert!(db.space_all().unwrap().is_empty());
    }
}
