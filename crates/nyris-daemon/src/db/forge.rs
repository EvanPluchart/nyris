//! Hébergeurs en base (J5d) : cache des résumés de PR / MR (`review_cache`) et liens posés sur les espaces
//! (`workspaces.linked_review`, `.linked_issue`, hors de `WorkspaceRow` : son upsert ne les touche pas).

use std::collections::HashMap;

use rusqlite::{OptionalExtension, Row};

use super::Db;

/// Une ligne de `review_cache`. `summary_json` : un `ReviewSummary` en JSON, dont la clé `state` (`draft`,
/// `open`, `merged`, `closed`) sert à `cache_open`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CacheRow {
    pub provider: String,
    pub host: String,
    pub repo: String,
    pub number: u32,
    pub head_branch: String,
    pub head_sha: String,
    pub summary_json: String,
    pub etag: Option<String>,
    pub fetched_at: i64,
}

const CACHE_COLS: &str =
    "provider, host, repo, number, head_branch, head_sha, summary_json, etag, fetched_at";

fn cache_from_row(r: &Row<'_>) -> rusqlite::Result<CacheRow> {
    Ok(CacheRow {
        provider: r.get(0)?,
        host: r.get(1)?,
        repo: r.get(2)?,
        number: r.get(3)?,
        head_branch: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
        head_sha: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
        summary_json: r.get(6)?,
        etag: r.get(7)?,
        fetched_at: r.get(8)?,
    })
}

/// Liens d'un espace : (`linked_review`, `linked_issue`).
pub type Links = (Option<String>, Option<String>);

impl Db {
    /// Écrit (ou remplace) la ligne de `(provider, host, repo, number)`.
    pub fn cache_put(&self, row: &CacheRow) -> rusqlite::Result<()> {
        self.conn.execute(
            &format!("INSERT OR REPLACE INTO review_cache ({CACHE_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"),
            rusqlite::params![
                row.provider,
                row.host,
                row.repo,
                row.number,
                row.head_branch,
                row.head_sha,
                row.summary_json,
                row.etag,
                row.fetched_at,
            ],
        )?;
        Ok(())
    }

    pub fn cache_get(
        &self,
        provider: &str,
        host: &str,
        repo: &str,
        number: u32,
    ) -> rusqlite::Result<Option<CacheRow>> {
        self.conn
            .query_row(
                &format!(
                    "SELECT {CACHE_COLS} FROM review_cache \
                     WHERE provider = ?1 AND host = ?2 AND repo = ?3 AND number = ?4"
                ),
                (provider, host, repo, number),
                cache_from_row,
            )
            .optional()
    }

    /// Lignes de la branche de tête `branch`, la plus récente d'abord : plusieurs PR peuvent la partager
    /// (forks, PR fermée puis rouverte) ; l'appelant choisit.
    pub fn cache_by_branch(
        &self,
        provider: &str,
        host: &str,
        repo: &str,
        branch: &str,
    ) -> rusqlite::Result<Vec<CacheRow>> {
        let sql = format!(
            "SELECT {CACHE_COLS} FROM review_cache \
             WHERE provider = ?1 AND host = ?2 AND repo = ?3 AND head_branch = ?4 \
             ORDER BY fetched_at DESC, number DESC"
        );
        self.conn
            .prepare_cached(&sql)?
            .query_map((provider, host, repo, branch), cache_from_row)?
            .collect()
    }

    /// PR ouvertes (`open` ou `draft` dans `summary_json`) du dépôt, numéro décroissant.
    pub fn cache_open(
        &self,
        provider: &str,
        host: &str,
        repo: &str,
    ) -> rusqlite::Result<Vec<CacheRow>> {
        let sql = format!(
            "SELECT {CACHE_COLS} FROM review_cache \
             WHERE provider = ?1 AND host = ?2 AND repo = ?3 \
             AND json_extract(summary_json, '$.state') IN ('open', 'draft') \
             ORDER BY number DESC"
        );
        self.conn
            .prepare_cached(&sql)?
            .query_map((provider, host, repo), cache_from_row)?
            .collect()
    }

    /// Liens de l'espace `id` ; espace inconnu : aucun.
    pub fn workspace_links(&self, id: &str) -> rusqlite::Result<Links> {
        Ok(self
            .conn
            .query_row(
                "SELECT linked_review, linked_issue FROM workspaces WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .unwrap_or_default())
    }

    /// Liens de tous les espaces qui en ont un (instantané).
    pub fn workspace_links_all(&self) -> rusqlite::Result<HashMap<String, Links>> {
        self.conn
            .prepare_cached(
                "SELECT id, linked_review, linked_issue FROM workspaces \
                 WHERE linked_review IS NOT NULL OR linked_issue IS NOT NULL",
            )?
            .query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
            .collect()
    }

    /// Pose les deux liens de l'espace `id` (`None` : délié).
    pub fn set_links(
        &self,
        id: &str,
        review: Option<&str>,
        issue: Option<&str>,
    ) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE workspaces SET linked_review = ?2, linked_issue = ?3 WHERE id = ?1",
            (id, review, issue),
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(number: u32, branch: &str, state: &str, fetched_at: i64) -> CacheRow {
        CacheRow {
            provider: "github".into(),
            host: "github.com".into(),
            repo: "o/r".into(),
            number,
            head_branch: branch.into(),
            head_sha: "a".repeat(40),
            summary_json: format!(r#"{{"number":{number},"state":"{state}"}}"#),
            etag: Some(format!("W/\"{number}\"")),
            fetched_at,
        }
    }

    /// Écrite, relue telle quelle, remplacée par la même clé ; une autre clé reste absente.
    #[test]
    fn cache_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::open(&dir.path().join("nyris.db")).unwrap();
        let first = row(412, "feat", "open", 1);
        db.cache_put(&first).unwrap();
        assert_eq!(
            db.cache_get("github", "github.com", "o/r", 412).unwrap(),
            Some(first.clone())
        );
        let again = CacheRow {
            etag: None,
            fetched_at: 2,
            ..row(412, "feat", "merged", 2)
        };
        db.cache_put(&again).unwrap();
        assert_eq!(
            db.cache_get("github", "github.com", "o/r", 412).unwrap(),
            Some(again)
        );
        assert_eq!(
            db.cache_get("gitlab", "github.com", "o/r", 412).unwrap(),
            None
        );
        assert_eq!(
            db.cache_get("github", "github.com", "o/x", 412).unwrap(),
            None
        );
        assert_eq!(
            db.cache_get("github", "github.com", "o/r", 413).unwrap(),
            None
        );
        // Ouvertes : `open` et `draft`, numéro décroissant ; ni fusionnée ni fermée ni autre dépôt.
        for r in [
            row(7, "a", "draft", 1),
            row(9, "b", "open", 1),
            row(8, "c", "closed", 1),
            CacheRow {
                repo: "o/x".into(),
                ..row(10, "d", "open", 1)
            },
        ] {
            db.cache_put(&r).unwrap();
        }
        let open: Vec<u32> = db
            .cache_open("github", "github.com", "o/r")
            .unwrap()
            .iter()
            .map(|r| r.number)
            .collect();
        assert_eq!(open, [9, 7]);
    }

    /// Toutes les PR de la branche, la plus récente d'abord ; ni une autre branche ni un autre dépôt.
    #[test]
    fn cache_by_branch() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::open(&dir.path().join("nyris.db")).unwrap();
        for r in [
            row(1, "feat", "closed", 10),
            row(2, "feat", "open", 20),
            row(3, "other", "open", 30),
            CacheRow {
                host: "ghe.example".into(),
                ..row(4, "feat", "open", 40)
            },
        ] {
            db.cache_put(&r).unwrap();
        }
        let found: Vec<u32> = db
            .cache_by_branch("github", "github.com", "o/r", "feat")
            .unwrap()
            .iter()
            .map(|r| r.number)
            .collect();
        assert_eq!(found, [2, 1]);
        assert!(
            db.cache_by_branch("github", "github.com", "o/r", "none")
                .unwrap()
                .is_empty()
        );
    }
}
