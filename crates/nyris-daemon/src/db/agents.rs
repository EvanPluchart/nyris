//! Agents en base (J6a, migration `0011`) : empreinte du jeton d'agent de chaque terminal, lignes écrites
//! par un agent, sessions d'agents (J6b). Les autres tables de J6 n'ont pas de code ici (J6c à J6e).

use rusqlite::{OptionalExtension, Row, params};

use super::Db;

/// Lignes d'agent gardées par espace, les plus récentes.
pub(crate) const AGENT_LINES_MAX: i64 = 200_000;
/// Dépassement toléré avant une purge, qui redescend alors à [`AGENT_LINES_MAX`] : un hook ne paie pas un
/// tri de l'espace à chaque appel.
const AGENT_LINES_SLACK: i64 = 10_000;

/// Une session d'agent (`agent_sessions`, spec §5.7) ; dates en ms depuis l'epoch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SessionRow {
    pub id: String,
    pub terminal_id: String,
    pub workspace_id: Option<String>,
    pub agent: String,
    /// Identifiant chez le fournisseur.
    pub session_id: String,
    pub transcript_path: Option<String>,
    pub cwd: String,
    pub account_id: Option<String>,
    /// Modèle, effort, permission : posés au lancement par Nyris (tâche 8) ; un événement ne remplit qu'une
    /// colonne vide, et jamais la permission.
    pub model: Option<String>,
    pub effort: Option<String>,
    pub permission_mode: Option<String>,
    pub title: Option<String>,
    /// État de l'agent au dernier événement : `idle`, `working`, `blocked`, `done`, `error`.
    pub state: String,
    pub started_at: i64,
    pub last_event_at: i64,
    /// Raison du dernier `SessionEnd`, même s'il n'a pas clos la session.
    pub last_session_end_reason: Option<String>,
    pub ended_at: Option<i64>,
    pub end_reason: Option<String>,
    pub resumed_at: Option<i64>,
    pub resume_count: i64,
}

/// Ce qu'un événement change d'une session ouverte (`Db::session_touch`) ; `None` : inchangé.
#[derive(Debug, Default)]
pub(crate) struct SessionTouch<'a> {
    pub at: i64,
    pub state: Option<&'a str>,
    /// Remplace le titre.
    pub title: Option<&'a str>,
    /// Titre seulement s'il n'y en a aucun (première invite).
    pub first_title: Option<&'a str>,
    /// Modèle et effort : seulement dans une colonne vide (ceux du lancement priment).
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
    pub transcript_path: Option<&'a str>,
    pub end_reason_seen: Option<&'a str>,
}

const SESSION_COLUMNS: &str = "id, terminal_id, workspace_id, agent, session_id, transcript_path, cwd, \
     account_id, model, effort, permission_mode, title, state, started_at, last_event_at, \
     last_session_end_reason, ended_at, end_reason, resumed_at, resume_count";

fn session_row(r: &Row<'_>) -> rusqlite::Result<SessionRow> {
    Ok(SessionRow {
        id: r.get(0)?,
        terminal_id: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
        workspace_id: r.get(2)?,
        agent: r.get(3)?,
        session_id: r.get(4)?,
        transcript_path: r.get(5)?,
        cwd: r.get(6)?,
        account_id: r.get(7)?,
        model: r.get(8)?,
        effort: r.get(9)?,
        permission_mode: r.get(10)?,
        title: r.get(11)?,
        state: r.get(12)?,
        started_at: r.get(13)?,
        last_event_at: r.get(14)?,
        last_session_end_reason: r.get(15)?,
        ended_at: r.get(16)?,
        end_reason: r.get(17)?,
        resumed_at: r.get(18)?,
        resume_count: r.get(19)?,
    })
}

impl Db {
    /// Range une nouvelle session.
    pub(crate) fn session_open(&self, row: &SessionRow) -> rusqlite::Result<()> {
        self.conn.execute(
            &format!(
                "INSERT INTO agent_sessions ({SESSION_COLUMNS}) VALUES \
                 (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)"
            ),
            params![
                row.id,
                row.terminal_id,
                row.workspace_id,
                row.agent,
                row.session_id,
                row.transcript_path,
                row.cwd,
                row.account_id,
                row.model,
                row.effort,
                row.permission_mode,
                row.title,
                row.state,
                row.started_at,
                row.last_event_at,
                row.last_session_end_reason,
                row.ended_at,
                row.end_reason,
                row.resumed_at,
                row.resume_count,
            ],
        )?;
        Ok(())
    }

    /// Clôt `old` (identifiant de ligne, motif) s'il est donné et range `row`, dans une seule transaction :
    /// jamais une ancienne session close sans la nouvelle, ni deux sessions ouvertes.
    pub(crate) fn session_replace(
        &self,
        old: Option<(&str, &str)>,
        row: &SessionRow,
    ) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        if let Some((id, reason)) = old {
            self.session_close(id, row.started_at, reason)?;
        }
        self.session_open(row)?;
        tx.commit()
    }

    /// Session `id` reprise à `at` : `resumed_at` posé, `resume_count` + 1.
    pub(crate) fn session_resumed(&self, id: &str, at: i64) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE agent_sessions SET resumed_at = ?2, resume_count = resume_count + 1 WHERE id = ?1",
            params![id, at],
        )?;
        Ok(())
    }

    /// Applique `touch` à la session `id` si elle est ouverte ; vrai si elle l'était.
    pub(crate) fn session_touch(
        &self,
        id: &str,
        touch: &SessionTouch<'_>,
    ) -> rusqlite::Result<bool> {
        let n = self.conn.execute(
            "UPDATE agent_sessions SET last_event_at = max(last_event_at, ?2), \
             state = COALESCE(?3, state), title = COALESCE(?4, title, ?5), \
             model = COALESCE(model, ?6), effort = COALESCE(effort, ?7), \
             transcript_path = COALESCE(?8, transcript_path), \
             last_session_end_reason = COALESCE(?9, last_session_end_reason) \
             WHERE id = ?1 AND ended_at IS NULL",
            params![
                id,
                touch.at,
                touch.state,
                touch.title,
                touch.first_title,
                touch.model,
                touch.effort,
                touch.transcript_path,
                touch.end_reason_seen,
            ],
        )?;
        Ok(n > 0)
    }

    /// Clôt la session `id` à `at` pour `reason` ; vrai si elle était ouverte (une session close le reste,
    /// avec son premier motif).
    pub(crate) fn session_close(&self, id: &str, at: i64, reason: &str) -> rusqlite::Result<bool> {
        let n = self.conn.execute(
            "UPDATE agent_sessions SET ended_at = ?2, end_reason = ?3 WHERE id = ?1 AND ended_at IS NULL",
            params![id, at, reason],
        )?;
        Ok(n > 0)
    }

    /// Dernière session ouverte du terminal `terminal_id`.
    pub(crate) fn session_current(
        &self,
        terminal_id: &str,
    ) -> rusqlite::Result<Option<SessionRow>> {
        self.conn
            .query_row(
                &format!(
                    "SELECT {SESSION_COLUMNS} FROM agent_sessions \
                     WHERE terminal_id = ?1 AND ended_at IS NULL \
                     ORDER BY started_at DESC, rowid DESC LIMIT 1"
                ),
                [terminal_id],
                session_row,
            )
            .optional()
    }

    /// Le terminal a une session close d'identifiant `session_id`.
    pub(crate) fn session_was_closed(
        &self,
        terminal_id: &str,
        session_id: &str,
    ) -> rusqlite::Result<bool> {
        self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM agent_sessions WHERE terminal_id = ?1 AND session_id = ?2 \
             AND ended_at IS NOT NULL)",
            params![terminal_id, session_id],
            |r| r.get(0),
        )
    }

    /// Dernière fin (`ended_at`) d'une ligne close de la session `session_id` dans `terminal_id`.
    pub(crate) fn session_last_ended(
        &self,
        terminal_id: &str,
        session_id: &str,
    ) -> rusqlite::Result<Option<i64>> {
        self.conn.query_row(
            "SELECT max(ended_at) FROM agent_sessions WHERE terminal_id = ?1 AND session_id = ?2",
            params![terminal_id, session_id],
            |r| r.get(0),
        )
    }

    /// Sessions ouvertes de l'espace `ws`, des plus anciennes aux plus récentes.
    pub(crate) fn sessions_open_for_workspace(
        &self,
        ws: &str,
    ) -> rusqlite::Result<Vec<SessionRow>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {SESSION_COLUMNS} FROM agent_sessions WHERE workspace_id = ?1 AND ended_at IS NULL \
             ORDER BY started_at, rowid"
        ))?;
        let rows = stmt.query_map([ws], session_row)?;
        rows.collect()
    }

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

#[cfg(test)]
impl Db {
    /// Toutes les sessions du terminal `terminal_id`, par ordre d'ouverture.
    pub(crate) fn sessions_of(&self, terminal_id: &str) -> rusqlite::Result<Vec<SessionRow>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {SESSION_COLUMNS} FROM agent_sessions WHERE terminal_id = ?1 ORDER BY started_at, rowid"
        ))?;
        let rows = stmt.query_map([terminal_id], session_row)?;
        rows.collect()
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

    /// Session rangée puis relue à l'identique ; touchée (titre, modèle et effort seulement dans une
    /// colonne vide, première invite seulement sans titre) ; close une fois, avec son premier motif ;
    /// une session close n'est plus touchée ni courante.
    #[test]
    fn session_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let db = with_workspaces(dir.path(), &["w"]);
        let row = SessionRow {
            id: "r1".into(),
            terminal_id: "t".into(),
            workspace_id: Some("w".into()),
            agent: "claude".into(),
            session_id: "s".into(),
            transcript_path: Some("/h/.claude/s.jsonl".into()),
            cwd: "/w".into(),
            account_id: None,
            model: Some("opus".into()),
            effort: None,
            permission_mode: Some("acceptEdits".into()),
            title: None,
            state: "idle".into(),
            started_at: 10,
            last_event_at: 10,
            last_session_end_reason: None,
            ended_at: None,
            end_reason: None,
            resumed_at: Some(5),
            resume_count: 1,
        };
        db.session_open(&row).unwrap();
        assert_eq!(db.session_current("t").unwrap(), Some(row.clone()));
        assert_eq!(db.session_current("autre").unwrap(), None);
        let touched = db
            .session_touch(
                "r1",
                &SessionTouch {
                    at: 20,
                    state: Some("working"),
                    first_title: Some("Invite"),
                    model: Some("haiku"),
                    effort: Some("high"),
                    end_reason_seen: Some("other"),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(touched);
        let got = db.session_current("t").unwrap().unwrap();
        assert_eq!(
            (
                got.state.as_str(),
                got.title.as_deref(),
                got.model.as_deref(),
                got.effort.as_deref(),
                got.last_event_at,
                got.last_session_end_reason.as_deref(),
            ),
            (
                "working",
                Some("Invite"),
                Some("opus"),
                Some("high"),
                20,
                Some("other")
            )
        );
        let touch = SessionTouch {
            at: 15,
            title: Some("Titre"),
            first_title: Some("Autre invite"),
            ..Default::default()
        };
        assert!(db.session_touch("r1", &touch).unwrap());
        let got = db.session_current("t").unwrap().unwrap();
        assert_eq!(
            (got.title.as_deref(), got.last_event_at),
            (Some("Titre"), 20)
        );
        assert_eq!(db.sessions_open_for_workspace("w").unwrap().len(), 1);
        assert!(!db.session_was_closed("t", "s").unwrap());
        assert!(db.session_close("r1", 30, "prompt").unwrap());
        assert!(!db.session_close("r1", 40, "terminal_closed").unwrap());
        assert!(!db.session_touch("r1", &touch).unwrap());
        assert!(db.session_was_closed("t", "s").unwrap());
        assert_eq!(db.session_current("t").unwrap(), None);
        assert!(db.sessions_open_for_workspace("w").unwrap().is_empty());
        let (ended, reason): (Option<i64>, Option<String>) = db
            .conn
            .query_row(
                "SELECT ended_at, end_reason FROM agent_sessions WHERE id = 'r1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((ended, reason.as_deref()), (Some(30), Some("prompt")));
    }
}
