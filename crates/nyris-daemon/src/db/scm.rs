//! Git en base (J5) : journal des opérations (`git_undo`, 20 lignes par espace) et réglages du démon
//! (`daemon_settings`, JSON par clé).

use rusqlite::{OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use super::Db;

/// Lignes du journal gardées par espace.
pub const UNDO_KEEP: i64 = 20;

/// Une référence touchée par une opération : `name` complet (`refs/heads/x`), ou `HEAD` (nom symbolique
/// `refs/heads/x`, ou sha détaché) ; `None` : absente.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RefMove {
    pub name: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// Un chemin d'un instantané (spec §5.12) : `blob` et `mode` du disque avant l'écriture (`None`, 0 :
/// absent), entrée d'index d'avant (`None` : aucune), `disk_hash` l'empreinte du disque après l'écriture
/// (`snapshot::seal` ; `""` : absent).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PathSnap {
    pub path: String,
    pub blob: Option<String>,
    pub mode: u32,
    pub index_blob: Option<String>,
    pub index_mode: Option<u32>,
    pub tracked: bool,
    pub disk_hash: String,
    /// Droits d'un fichier ordinaire (`0o600` d'un `.env`) : remis tels quels.
    #[serde(default)]
    pub perm: Option<u32>,
    /// Étapes de conflit d'avant (`(mode, sha, étape)`, étapes 1 à 3) : remises telles quelles, le
    /// conflit revient.
    #[serde(default)]
    pub index_stages: Vec<(u32, String, u8)>,
}

/// Une ligne de `git_undo`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UndoRow {
    pub id: i64,
    pub workspace_id: String,
    pub op: String,
    pub label: String,
    pub refs: Vec<RefMove>,
    pub head_before: Option<String>,
    pub head_after: Option<String>,
    pub snapshot: Vec<PathSnap>,
    pub created_at: i64,
}

fn json_err(e: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(e))
}

/// Colonne JSON `i` de `r` ; `NULL` : liste vide.
fn parsed<T: serde::de::DeserializeOwned>(r: &Row<'_>, i: usize) -> rusqlite::Result<Vec<T>> {
    match r.get::<_, Option<String>>(i)? {
        None => Ok(Vec::new()),
        Some(t) => serde_json::from_str(&t).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
        }),
    }
}

fn undo_from_row(r: &Row<'_>) -> rusqlite::Result<UndoRow> {
    let refs = parsed(r, 4)?;
    let snapshot = parsed(r, 7)?;
    Ok(UndoRow {
        id: r.get(0)?,
        workspace_id: r.get(1)?,
        op: r.get(2)?,
        label: r.get(3)?,
        refs,
        head_before: r.get(5)?,
        head_after: r.get(6)?,
        snapshot,
        created_at: r.get(8)?,
    })
}

impl Db {
    /// Ajoute `row` (`id` ignoré) au journal de son espace, puis n'y garde que les `UNDO_KEEP` dernières ;
    /// rend l'identifiant donné. L'espace doit exister (clé étrangère).
    pub fn undo_push(&self, row: &UndoRow) -> rusqlite::Result<i64> {
        let refs = serde_json::to_string(&row.refs).map_err(json_err)?;
        let snapshot = if row.snapshot.is_empty() {
            None
        } else {
            Some(serde_json::to_string(&row.snapshot).map_err(json_err)?)
        };
        let push = |db: &Db| {
            db.conn.execute(
                "INSERT INTO git_undo (workspace_id, op, label, refs_json, head_before, head_after, \
                 snapshot_json, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                (
                    &row.workspace_id,
                    &row.op,
                    &row.label,
                    refs,
                    &row.head_before,
                    &row.head_after,
                    snapshot,
                    row.created_at,
                ),
            )?;
            let id = db.conn.last_insert_rowid();
            db.conn.execute(
                "DELETE FROM git_undo WHERE workspace_id = ?1 AND id NOT IN \
                 (SELECT id FROM git_undo WHERE workspace_id = ?1 ORDER BY id DESC LIMIT ?2)",
                (&row.workspace_id, UNDO_KEEP),
            )?;
            Ok(id)
        };
        // Déjà dans une transaction (`in_transaction` d'un appelant) : y reste, sans `BEGIN` imbriqué.
        if self.conn.is_autocommit() {
            self.in_transaction(push)
        } else {
            push(self)
        }
    }

    /// Dernière ligne du journal de l'espace `ws`.
    pub fn undo_last(&self, ws: &str) -> rusqlite::Result<Option<UndoRow>> {
        self.conn
            .query_row(
                "SELECT id, workspace_id, op, label, refs_json, head_before, head_after, snapshot_json, \
                 created_at FROM git_undo WHERE workspace_id = ?1 ORDER BY id DESC LIMIT 1",
                [ws],
                undo_from_row,
            )
            .optional()
    }

    pub fn undo_delete(&self, id: i64) -> rusqlite::Result<()> {
        self.conn
            .execute("DELETE FROM git_undo WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Réglage du démon `key` (`daemon_settings`) ; jamais dans `meta`.
    pub fn setting_get(&self, key: &str) -> rusqlite::Result<Option<serde_json::Value>> {
        let text: Option<String> = self
            .conn
            .query_row(
                "SELECT json FROM daemon_settings WHERE key = ?1",
                [key],
                |r| r.get(0),
            )
            .optional()?;
        text.map(|t| {
            serde_json::from_str(&t).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })
        })
        .transpose()
    }

    pub fn setting_put(&self, key: &str, v: &serde_json::Value) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO daemon_settings (key, json) VALUES (?1, ?2) \
             ON CONFLICT (key) DO UPDATE SET json = excluded.json",
            (key, v.to_string()),
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{CheckoutRow, ProjectRow, WorkspaceRow};

    /// Base neuve avec le projet `p`, l'emplacement `c` et l'espace `w` (disparu : oubliable).
    fn seeded(dir: &std::path::Path) -> Db {
        let db = crate::db::open(&dir.join("nyris.db")).unwrap();
        db.project_upsert(&ProjectRow {
            id: "p".into(),
            name: "P".into(),
            kind: "git".into(),
            ..Default::default()
        })
        .unwrap();
        db.checkout_upsert(&CheckoutRow {
            id: "c".into(),
            project_id: "p".into(),
            host_id: "local".into(),
            path: dir.join("repo").display().to_string(),
            ..Default::default()
        })
        .unwrap();
        db.workspace_upsert(&WorkspaceRow {
            id: "w".into(),
            checkout_id: Some("c".into()),
            path: dir.join("wt").display().to_string(),
            kind: "worktree".into(),
            instance_id: "w".into(),
            origin: "nyris".into(),
            gone_at: Some(1),
            ..Default::default()
        })
        .unwrap();
        db
    }

    fn row(label: &str) -> UndoRow {
        UndoRow {
            workspace_id: "w".into(),
            op: "commit".into(),
            label: label.into(),
            refs: vec![RefMove {
                name: "refs/heads/main".into(),
                before: Some("a".repeat(40)),
                after: None,
            }],
            head_before: Some("a".repeat(40)),
            snapshot: vec![PathSnap {
                path: "f".into(),
                mode: 0o100644,
                ..Default::default()
            }],
            created_at: 7,
            ..Default::default()
        }
    }

    /// 22 lignes poussées : les 20 dernières restent, les deux plus anciennes parties ; relue telle quelle.
    #[test]
    fn undo_keeps_twenty() {
        let dir = tempfile::tempdir().unwrap();
        let db = seeded(dir.path());
        assert_eq!(db.undo_last("w").unwrap(), None);
        for i in 0..22 {
            db.undo_push(&row(&format!("op {i}"))).unwrap();
        }
        let labels: Vec<String> = db
            .conn()
            .prepare("SELECT label FROM git_undo ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(labels.len(), 20);
        assert_eq!(labels[0], "op 2");
        let last = db.undo_last("w").unwrap().unwrap();
        assert_eq!(
            last,
            UndoRow {
                id: last.id,
                ..row("op 21")
            }
        );
        db.undo_delete(last.id).unwrap();
        assert_eq!(db.undo_last("w").unwrap().unwrap().label, "op 20");
    }

    #[test]
    fn settings_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let db = seeded(dir.path());
        let v = serde_json::json!({"a": 1});
        db.setting_put("forge.x", &v).unwrap();
        assert_eq!(db.setting_get("forge.x").unwrap(), Some(v));
        assert_eq!(db.setting_get("absent").unwrap(), None);
        // Jamais dans `meta`.
        assert_eq!(db.meta_get("forge.x").unwrap(), None);
    }

    /// Oublier un espace (`WorkspaceForget`) purge son journal, ses notes de revue et son espace disque.
    #[test]
    fn forget_space_purges_git_undo() {
        let dir = tempfile::tempdir().unwrap();
        let db = std::sync::Arc::new(std::sync::Mutex::new(seeded(dir.path())));
        let projects = crate::projects::Projects::new(db, tokio::sync::broadcast::channel(16).0);
        {
            let db = projects.db();
            db.undo_push(&row("x")).unwrap();
            db.conn()
                .execute_batch(
                    "INSERT INTO review_notes (id, workspace_id, path, side, body, created_at, \
                     updated_at) VALUES ('n', 'w', 'f', 'new', 'b', 1, 1); \
                     INSERT INTO workspace_space (workspace_id, bytes) VALUES ('w', 3);",
                )
                .unwrap();
        }
        crate::projects::mutate::workspace_forget(&projects, "w").unwrap();
        let db = projects.db();
        assert_eq!(db.undo_last("w").unwrap(), None);
        for table in ["git_undo", "review_notes", "workspace_space"] {
            let n: i64 = db
                .conn()
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 0, "{table}");
        }
    }
}
