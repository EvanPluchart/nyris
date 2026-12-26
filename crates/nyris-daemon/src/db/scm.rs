//! Git en base (J5) : journal des opérations (`git_undo`, 20 lignes par espace), notes de revue
//! (`review_notes`, J5b) et réglages du démon (`daemon_settings`, JSON par clé).

use rusqlite::{OptionalExtension, Row};
use serde::{Deserialize, Serialize};

use super::Db;

/// Lignes du journal gardées par espace.
pub const UNDO_KEEP: i64 = 20;

/// Notes de revue par espace, résolues comprises : `ReviewNotes` rend toutes celles d'un espace en une
/// trame (16 Mio) ; 200 corps de 64 Kio et leurs chemins y tiennent.
pub const NOTES_MAX: i64 = 200;

/// Une ligne de `review_notes` : `side` `old` | `new` ; lignes 0 et 0 = tout le fichier ; `state`
/// `open` | `sent` | `resolved` ; `sent_at` posé au passage à `sent`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NoteRow {
    pub id: String,
    pub workspace_id: String,
    pub path: String,
    pub side: String,
    pub line_start: u32,
    pub line_end: u32,
    pub body: String,
    pub source: String,
    pub state: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub sent_at: Option<i64>,
}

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

    /// Notes de l'espace `ws`, par chemin, première ligne, puis date de création.
    pub fn notes_list(&self, ws: &str) -> rusqlite::Result<Vec<NoteRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, workspace_id, path, side, line_start, line_end, body, source, state, \
             created_at, updated_at, sent_at FROM review_notes WHERE workspace_id = ?1 \
             ORDER BY path, line_start, created_at, id",
        )?;
        let rows = stmt.query_map([ws], |r| {
            Ok(NoteRow {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                path: r.get(2)?,
                side: r.get(3)?,
                line_start: r.get(4)?,
                line_end: r.get(5)?,
                body: r.get(6)?,
                source: r.get(7)?,
                state: r.get(8)?,
                created_at: r.get(9)?,
                updated_at: r.get(10)?,
                sent_at: r.get(11)?,
            })
        })?;
        rows.collect()
    }

    /// Note neuve (`id` vide : un UUIDv7, rendu) ou note existante de l'espace modifiée (chemin, côté,
    /// lignes, corps ; ni l'état ni les dates d'envoi et de création) ; une note inconnue de l'espace :
    /// `QueryReturnedNoRows`. Validée par l'appelant.
    pub fn note_upsert(&self, row: &NoteRow) -> rusqlite::Result<String> {
        if row.id.is_empty() {
            let id = uuid::Uuid::now_v7().to_string();
            self.conn.execute(
                "INSERT INTO review_notes (id, workspace_id, path, side, line_start, line_end, body, \
                 source, state, created_at, updated_at, sent_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                rusqlite::params![
                    id,
                    row.workspace_id,
                    row.path,
                    row.side,
                    row.line_start,
                    row.line_end,
                    row.body,
                    row.source,
                    row.state,
                    row.created_at,
                    row.updated_at,
                    row.sent_at,
                ],
            )?;
            return Ok(id);
        }
        let changed = self.conn.execute(
            "UPDATE review_notes SET path = ?3, side = ?4, line_start = ?5, line_end = ?6, body = ?7, \
             updated_at = ?8 WHERE id = ?1 AND workspace_id = ?2",
            rusqlite::params![
                row.id,
                row.workspace_id,
                row.path,
                row.side,
                row.line_start,
                row.line_end,
                row.body,
                row.updated_at,
            ],
        )?;
        match changed {
            0 => Err(rusqlite::Error::QueryReturnedNoRows),
            _ => Ok(row.id.clone()),
        }
    }

    /// Place pour une note neuve dans `ws` : les plus anciennes résolues partent d'abord ; `false` :
    /// `NOTES_MAX` notes ouvertes ou envoyées.
    pub fn notes_room(&self, ws: &str) -> rusqlite::Result<bool> {
        self.conn.execute(
            "DELETE FROM review_notes WHERE id IN (SELECT id FROM review_notes \
             WHERE workspace_id = ?1 AND state = 'resolved' ORDER BY updated_at, id \
             LIMIT max(0, (SELECT count(*) FROM review_notes WHERE workspace_id = ?1) - ?2 + 1))",
            (ws, NOTES_MAX),
        )?;
        let n: i64 = self.conn.query_row(
            "SELECT count(*) FROM review_notes WHERE workspace_id = ?1",
            [ws],
            |r| r.get(0),
        )?;
        Ok(n < NOTES_MAX)
    }

    pub fn note_delete(&self, ws: &str, id: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "DELETE FROM review_notes WHERE id = ?1 AND workspace_id = ?2",
            (id, ws),
        )?;
        Ok(())
    }

    /// Notes `ids` de l'espace `ws` passées à `state` ; `sent` pose `sent_at`.
    pub fn notes_set_state(
        &self,
        ws: &str,
        ids: &[String],
        state: &str,
        now: i64,
    ) -> rusqlite::Result<()> {
        self.in_transaction(|db| {
            for id in ids {
                db.conn.execute(
                    "UPDATE review_notes SET state = ?3, updated_at = ?4, \
                     sent_at = CASE WHEN ?3 = 'sent' THEN ?4 ELSE sent_at END \
                     WHERE id = ?1 AND workspace_id = ?2",
                    (id, ws, state, now),
                )?;
            }
            Ok(())
        })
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

    fn note(path: &str, line_start: u32, body: &str, created_at: i64) -> NoteRow {
        NoteRow {
            workspace_id: "w".into(),
            path: path.into(),
            side: "new".into(),
            line_start,
            line_end: line_start + 2,
            body: body.into(),
            source: "diff".into(),
            state: "open".into(),
            created_at,
            updated_at: created_at,
            ..Default::default()
        }
    }

    /// Notes créées (UUIDv7), relues dans l'ordre chemin, ligne, création ; modifiée : corps et lignes
    /// changent, état et création restent ; supprimée ; une note d'un autre espace n'est jamais touchée.
    #[test]
    fn notes_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let db = seeded(dir.path());
        let b = db.note_upsert(&note("b.rs", 1, "deux", 2)).unwrap();
        let a2 = db.note_upsert(&note("a.rs", 9, "un tard", 3)).unwrap();
        let a1 = db.note_upsert(&note("a.rs", 9, "un tôt", 1)).unwrap();
        let file = db.note_upsert(&note("a.rs", 0, "fichier", 4)).unwrap();
        assert!(
            uuid::Uuid::parse_str(&b).is_ok_and(|u| u.get_version_num() == 7),
            "{b}"
        );
        let list = db.notes_list("w").unwrap();
        let ids: Vec<&str> = list.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, [&file, &a1, &a2, &b]);
        assert_eq!(
            list[3],
            NoteRow {
                id: b.clone(),
                ..note("b.rs", 1, "deux", 2)
            }
        );
        let edited = NoteRow {
            id: b.clone(),
            line_start: 5,
            line_end: 5,
            body: "deux bis".into(),
            state: "resolved".into(),
            created_at: 99,
            updated_at: 10,
            ..note("b.rs", 1, "x", 2)
        };
        assert_eq!(db.note_upsert(&edited).unwrap(), b);
        let got = db.notes_list("w").unwrap().pop().unwrap();
        assert_eq!(
            (
                got.body.as_str(),
                got.line_start,
                got.line_end,
                got.state.as_str()
            ),
            ("deux bis", 5, 5, "open")
        );
        assert_eq!((got.created_at, got.updated_at), (2, 10));
        // Inconnue de l'espace : refusée, rien de créé.
        let stranger = NoteRow {
            id: "autre".into(),
            ..note("c.rs", 1, "x", 5)
        };
        assert!(matches!(
            db.note_upsert(&stranger),
            Err(rusqlite::Error::QueryReturnedNoRows)
        ));
        assert!(db.notes_list("x").unwrap().is_empty());
        db.note_delete("w", &b).unwrap();
        db.note_delete("autre-espace", &a1).unwrap();
        assert_eq!(db.notes_list("w").unwrap().len(), 3);
    }

    /// `sent` pose `sent_at`, `resolved` le garde ; seules les notes `ids` de l'espace changent.
    #[test]
    fn set_state_marks_sent_at() {
        let dir = tempfile::tempdir().unwrap();
        let db = seeded(dir.path());
        let a = db.note_upsert(&note("a.rs", 1, "a", 1)).unwrap();
        let b = db.note_upsert(&note("b.rs", 1, "b", 1)).unwrap();
        db.notes_set_state("w", std::slice::from_ref(&a), "sent", 50)
            .unwrap();
        db.notes_set_state("autre", std::slice::from_ref(&b), "sent", 50)
            .unwrap();
        let list = db.notes_list("w").unwrap();
        assert_eq!(
            (list[0].state.as_str(), list[0].sent_at, list[0].updated_at),
            ("sent", Some(50), 50)
        );
        assert_eq!((list[1].state.as_str(), list[1].sent_at), ("open", None));
        db.notes_set_state("w", &[a.clone(), b], "resolved", 60)
            .unwrap();
        let list = db.notes_list("w").unwrap();
        assert_eq!(
            (list[0].state.as_str(), list[0].sent_at),
            ("resolved", Some(50))
        );
        assert_eq!(list[1].state, "resolved");
    }

    /// `NOTES_MAX` notes : les résolues les plus anciennes font place ; toutes ouvertes : plus de place.
    #[test]
    fn notes_room_prunes_resolved() {
        let dir = tempfile::tempdir().unwrap();
        let db = seeded(dir.path());
        let mut ids = Vec::new();
        for i in 0..NOTES_MAX {
            ids.push(db.note_upsert(&note("a.rs", 1, "n", i)).unwrap());
        }
        assert!(!db.notes_room("w").unwrap());
        db.notes_set_state("w", &ids[5..7], "resolved", 7).unwrap();
        db.notes_set_state("w", &ids[3..4], "resolved", 3).unwrap();
        assert!(db.notes_room("w").unwrap());
        let left: Vec<String> = db
            .notes_list("w")
            .unwrap()
            .into_iter()
            .map(|n| n.id)
            .collect();
        assert_eq!(left.len() as i64, NOTES_MAX - 1);
        assert!(!left.contains(&ids[3]) && left.contains(&ids[5]));
    }
}
