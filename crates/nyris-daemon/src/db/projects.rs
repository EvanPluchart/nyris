//! Lignes des projets (migrations `0006`, `0007`) : groupes, projets, emplacements (`checkouts`) et espaces.
//!
//! Chaque upsert écrit toutes les colonnes (`ON CONFLICT(id) DO UPDATE`) : la ligne est mise à jour
//! sans être remplacée, ses enfants restent. Les lectures rendent toutes les lignes, par ordre
//! d'insertion.

use rusqlite::{OptionalExtension, Row, ToSql, params};

use super::Db;

/// Empreintes approuvées gardées par emplacement, fichier et sorte (Orca `MAX_APPROVED_ORCA_HOOK_HASHES`).
pub const TRUST_KEPT: usize = 20;

/// Un groupe de projets (table `project_groups`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GroupRow {
    pub id: String,
    pub name: String,
    pub parent_group_id: Option<String>,
    /// Groupe adossé à un dossier.
    pub path: Option<String>,
    /// `manual`, `folder-scan` ou `orca`.
    pub created_from: String,
    /// `None` : devant les autres.
    pub rank: Option<f64>,
    pub tab_order: i64,
    pub collapsed: bool,
    pub color: Option<String>,
    pub hook_settings_json: Option<String>,
    pub orca_id: Option<String>,
    pub imported_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Un projet (table `projects`).
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectRow {
    pub id: String,
    pub name: String,
    /// `git` ou `folder`.
    pub kind: String,
    pub badge_color: String,
    pub icon_json: Option<String>,
    pub group_id: Option<String>,
    /// Rang dans le groupe, ou à la racine sans groupe.
    pub group_rank: Option<f64>,
    pub hidden_at: Option<i64>,
    /// `show` ou `hide`.
    pub external_visibility: String,
    pub agent_trust: Option<String>,
    /// `Repo.id` d'Orca.
    pub orca_id: Option<String>,
    /// `Project.id` d'Orca (`github:…`, `git:…`, `repo:…`).
    pub orca_project_id: Option<String>,
    pub imported_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Valeurs par défaut de la table : worktrees externes masqués.
impl Default for ProjectRow {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            kind: String::new(),
            badge_color: String::new(),
            icon_json: None,
            group_id: None,
            group_rank: None,
            hidden_at: None,
            external_visibility: "hide".to_owned(),
            agent_trust: None,
            orca_id: None,
            orca_project_id: None,
            imported_at: None,
            created_at: 0,
            updated_at: 0,
        }
    }
}

/// L'emplacement d'un projet sur un hôte (table `checkouts`).
#[derive(Debug, Clone, PartialEq)]
pub struct CheckoutRow {
    pub id: String,
    pub project_id: String,
    pub host_id: String,
    pub path: String,
    pub setup_state: String,
    pub setup_method: String,
    pub base_ref: Option<String>,
    pub worktree_root: Option<String>,
    pub git_username: Option<String>,
    pub hook_settings_json: String,
    pub shown_external_paths_json: String,
    /// « Toujours pour ce projet » : scripts du fichier du dépôt approuvés quelle que soit l'empreinte.
    pub always_trusted_at: Option<i64>,
}

/// Valeurs par défaut de la table : les colonnes JSON portent du JSON valide.
impl Default for CheckoutRow {
    fn default() -> Self {
        Self {
            id: String::new(),
            project_id: String::new(),
            host_id: String::new(),
            path: String::new(),
            setup_state: "ready".to_owned(),
            setup_method: String::new(),
            base_ref: None,
            worktree_root: None,
            git_username: None,
            hook_settings_json: "{}".to_owned(),
            shown_external_paths_json: "[]".to_owned(),
            always_trusted_at: None,
        }
    }
}

/// Un espace de travail (table `workspaces`) : rattaché à un emplacement ou à un groupe, jamais aux
/// deux.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceRow {
    pub id: String,
    pub checkout_id: Option<String>,
    pub group_id: Option<String>,
    pub path: String,
    /// `main`, `worktree` ou `folder`.
    pub kind: String,
    pub instance_id: String,
    /// `nyris`, `orca` ou `external`.
    pub origin: String,
    pub display_name: Option<String>,
    pub display_name_pinned: bool,
    pub comment: String,
    pub pinned: bool,
    pub unread: bool,
    pub status: Option<String>,
    pub manual_order: Option<f64>,
    pub sort_order: i64,
    pub last_activity_at: i64,
    pub created_at: i64,
    pub base_ref: Option<String>,
    pub preserve_branch: bool,
    pub parent_id: Option<String>,
    pub parent_instance_id: Option<String>,
    pub links_json: String,
    /// Dossier disparu (git ne le liste plus).
    pub gone_at: Option<i64>,
    pub extra_json: String,
    pub orca_id: Option<String>,
    pub imported_at: Option<i64>,
    /// `""`, `running`, `succeeded` ou `failed`.
    pub setup_state: String,
    pub setup_terminal_id: Option<String>,
    /// Notifications coupées (J6c) ; seule l'app s'en sert.
    pub muted: bool,
}

/// Valeurs par défaut de la table : les colonnes JSON portent du JSON valide.
impl Default for WorkspaceRow {
    fn default() -> Self {
        Self {
            id: String::new(),
            checkout_id: None,
            group_id: None,
            path: String::new(),
            kind: String::new(),
            instance_id: String::new(),
            origin: String::new(),
            display_name: None,
            display_name_pinned: false,
            comment: String::new(),
            pinned: false,
            unread: false,
            status: None,
            manual_order: None,
            sort_order: 0,
            last_activity_at: 0,
            created_at: 0,
            base_ref: None,
            preserve_branch: false,
            parent_id: None,
            parent_instance_id: None,
            links_json: "[]".to_owned(),
            gone_at: None,
            extra_json: "{}".to_owned(),
            orca_id: None,
            imported_at: None,
            setup_state: String::new(),
            setup_terminal_id: None,
            muted: false,
        }
    }
}

// Colonnes de chaque table, `id` en tête ; l'ordre est celui des lectures (`from_row`) et des
// paramètres des upserts.
const GROUP_COLS: &[&str] = &[
    "id",
    "name",
    "parent_group_id",
    "path",
    "created_from",
    "rank",
    "tab_order",
    "collapsed",
    "color",
    "hook_settings_json",
    "orca_id",
    "imported_at",
    "created_at",
    "updated_at",
];
const PROJECT_COLS: &[&str] = &[
    "id",
    "name",
    "kind",
    "badge_color",
    "icon_json",
    "group_id",
    "group_rank",
    "hidden_at",
    "external_visibility",
    "agent_trust",
    "orca_id",
    "orca_project_id",
    "imported_at",
    "created_at",
    "updated_at",
];
const CHECKOUT_COLS: &[&str] = &[
    "id",
    "project_id",
    "host_id",
    "path",
    "setup_state",
    "setup_method",
    "base_ref",
    "worktree_root",
    "git_username",
    "hook_settings_json",
    "shown_external_paths_json",
    "always_trusted_at",
];
const WORKSPACE_COLS: &[&str] = &[
    "id",
    "checkout_id",
    "group_id",
    "path",
    "kind",
    "instance_id",
    "origin",
    "display_name",
    "display_name_pinned",
    "comment",
    "pinned",
    "unread",
    "status",
    "manual_order",
    "sort_order",
    "last_activity_at",
    "created_at",
    "base_ref",
    "preserve_branch",
    "parent_id",
    "parent_instance_id",
    "links_json",
    "gone_at",
    "extra_json",
    "orca_id",
    "imported_at",
    "setup_state",
    "setup_terminal_id",
    "muted",
];

fn select_sql(table: &str, cols: &[&str]) -> String {
    format!("SELECT {} FROM {table}", cols.join(", "))
}

fn upsert_sql(table: &str, cols: &[&str]) -> String {
    let marks: Vec<String> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
    let set: Vec<String> = cols[1..]
        .iter()
        .map(|c| format!("{c} = excluded.{c}"))
        .collect();
    format!(
        "INSERT INTO {table} ({}) VALUES ({}) ON CONFLICT(id) DO UPDATE SET {}",
        cols.join(", "),
        marks.join(", "),
        set.join(", ")
    )
}

fn group_from_row(r: &Row<'_>) -> rusqlite::Result<GroupRow> {
    Ok(GroupRow {
        id: r.get(0)?,
        name: r.get(1)?,
        parent_group_id: r.get(2)?,
        path: r.get(3)?,
        created_from: r.get(4)?,
        rank: r.get(5)?,
        tab_order: r.get(6)?,
        collapsed: r.get(7)?,
        color: r.get(8)?,
        hook_settings_json: r.get(9)?,
        orca_id: r.get(10)?,
        imported_at: r.get(11)?,
        created_at: r.get(12)?,
        updated_at: r.get(13)?,
    })
}

fn project_from_row(r: &Row<'_>) -> rusqlite::Result<ProjectRow> {
    Ok(ProjectRow {
        id: r.get(0)?,
        name: r.get(1)?,
        kind: r.get(2)?,
        badge_color: r.get(3)?,
        icon_json: r.get(4)?,
        group_id: r.get(5)?,
        group_rank: r.get(6)?,
        hidden_at: r.get(7)?,
        external_visibility: r.get(8)?,
        agent_trust: r.get(9)?,
        orca_id: r.get(10)?,
        orca_project_id: r.get(11)?,
        imported_at: r.get(12)?,
        created_at: r.get(13)?,
        updated_at: r.get(14)?,
    })
}

fn checkout_from_row(r: &Row<'_>) -> rusqlite::Result<CheckoutRow> {
    Ok(CheckoutRow {
        id: r.get(0)?,
        project_id: r.get(1)?,
        host_id: r.get(2)?,
        path: r.get(3)?,
        setup_state: r.get(4)?,
        setup_method: r.get(5)?,
        base_ref: r.get(6)?,
        worktree_root: r.get(7)?,
        git_username: r.get(8)?,
        hook_settings_json: r.get(9)?,
        shown_external_paths_json: r.get(10)?,
        always_trusted_at: r.get(11)?,
    })
}

fn workspace_from_row(r: &Row<'_>) -> rusqlite::Result<WorkspaceRow> {
    Ok(WorkspaceRow {
        id: r.get(0)?,
        checkout_id: r.get(1)?,
        group_id: r.get(2)?,
        path: r.get(3)?,
        kind: r.get(4)?,
        instance_id: r.get(5)?,
        origin: r.get(6)?,
        display_name: r.get(7)?,
        display_name_pinned: r.get(8)?,
        comment: r.get(9)?,
        pinned: r.get(10)?,
        unread: r.get(11)?,
        status: r.get(12)?,
        manual_order: r.get(13)?,
        sort_order: r.get(14)?,
        last_activity_at: r.get(15)?,
        created_at: r.get(16)?,
        base_ref: r.get(17)?,
        preserve_branch: r.get(18)?,
        parent_id: r.get(19)?,
        parent_instance_id: r.get(20)?,
        links_json: r.get(21)?,
        gone_at: r.get(22)?,
        extra_json: r.get(23)?,
        orca_id: r.get(24)?,
        imported_at: r.get(25)?,
        setup_state: r.get(26)?,
        setup_terminal_id: r.get(27)?,
        muted: r.get(28)?,
    })
}

impl Db {
    fn all<T>(
        &self,
        table: &str,
        cols: &[&str],
        from_row: fn(&Row<'_>) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<Vec<T>> {
        let sql = format!("{} ORDER BY rowid", select_sql(table, cols));
        self.conn.prepare(&sql)?.query_map([], from_row)?.collect()
    }

    fn upsert(&self, table: &str, cols: &[&str], values: &[&dyn ToSql]) -> rusqlite::Result<()> {
        debug_assert_eq!(cols.len(), values.len(), "{table}");
        self.conn.execute(&upsert_sql(table, cols), values)?;
        Ok(())
    }

    fn delete(&self, table: &str, id: &str) -> rusqlite::Result<()> {
        self.conn
            .execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?;
        Ok(())
    }

    pub fn groups(&self) -> rusqlite::Result<Vec<GroupRow>> {
        self.all("project_groups", GROUP_COLS, group_from_row)
    }

    pub fn projects(&self) -> rusqlite::Result<Vec<ProjectRow>> {
        self.all("projects", PROJECT_COLS, project_from_row)
    }

    pub fn checkouts(&self) -> rusqlite::Result<Vec<CheckoutRow>> {
        self.all("checkouts", CHECKOUT_COLS, checkout_from_row)
    }

    /// Tous les espaces, disparus (`gone_at`) compris.
    pub fn workspaces(&self) -> rusqlite::Result<Vec<WorkspaceRow>> {
        self.all("workspaces", WORKSPACE_COLS, workspace_from_row)
    }

    pub fn workspace(&self, id: &str) -> rusqlite::Result<Option<WorkspaceRow>> {
        let sql = format!("{} WHERE id = ?1", select_sql("workspaces", WORKSPACE_COLS));
        self.conn
            .query_row(&sql, [id], workspace_from_row)
            .optional()
    }

    /// Noms retirés de l'emplacement (jamais réutilisés) et nombre de paliers de créatures épuisés.
    // ponytail: `exhausted_tiers` n'est jamais incrémenté (pas de compactage) : la liste grandit d'un nom
    // par espace supprimé ; compacter un palier entier (environ 550 noms) si elle devient lourde.
    pub fn retired(&self, checkout_id: &str) -> rusqlite::Result<(Vec<String>, u32)> {
        let row = self
            .conn
            .query_row(
                "SELECT names_json, exhausted_tiers FROM retired_names WHERE checkout_id = ?1",
                [checkout_id],
                |r| Ok((r.get::<_, String>(0)?, r.get(1)?)),
            )
            .optional()?;
        Ok(row.map_or_else(Default::default, |(json, tiers)| {
            (serde_json::from_str(&json).unwrap_or_default(), tiers)
        }))
    }

    /// Retire `name` de l'emplacement : un nom généré n'est jamais repris. Déjà retiré (casse ignorée) :
    /// rien.
    pub fn retire(&self, checkout_id: &str, name: &str) -> rusqlite::Result<()> {
        let (mut names, _) = self.retired(checkout_id)?;
        if names
            .iter()
            .any(|n| n.to_lowercase() == name.to_lowercase())
        {
            return Ok(());
        }
        names.push(name.to_owned());
        let json = serde_json::to_string(&names).unwrap_or_else(|_| "[]".into());
        self.conn.execute(
            "INSERT INTO retired_names (checkout_id, names_json) VALUES (?1, ?2) \
             ON CONFLICT(checkout_id) DO UPDATE SET names_json = excluded.names_json",
            [checkout_id, &json],
        )?;
        Ok(())
    }

    /// Empreintes approuvées des scripts `kind` du fichier `file`, plus récente d'abord.
    pub fn trust_hashes(
        &self,
        checkout_id: &str,
        file: &str,
        kind: &str,
    ) -> rusqlite::Result<Vec<String>> {
        self.conn
            .prepare(
                "SELECT hash FROM hook_trust WHERE checkout_id = ?1 AND file = ?2 AND kind = ?3 \
                 ORDER BY approved_at DESC, rowid DESC",
            )?
            .query_map([checkout_id, file, kind], |r| r.get(0))?
            .collect()
    }

    /// Approuve `hash` à `at`, et ne garde avec elle que les plus récentes de `(checkout_id, file, kind)`,
    /// `TRUST_KEPT` en tout. Elle reste toujours, même datée d'avant les autres (horloge reculée).
    pub fn trust_add(
        &self,
        checkout_id: &str,
        file: &str,
        kind: &str,
        hash: &str,
        at: i64,
    ) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO hook_trust (checkout_id, file, kind, hash, approved_at) \
             VALUES (?1, ?2, ?3, ?4, ?5) \
             ON CONFLICT DO UPDATE SET approved_at = excluded.approved_at",
            params![checkout_id, file, kind, hash, at],
        )?;
        self.conn.execute(
            &format!(
                "DELETE FROM hook_trust WHERE checkout_id = ?1 AND file = ?2 AND kind = ?3 \
                 AND hash <> ?4 AND rowid NOT IN (SELECT rowid FROM hook_trust \
                 WHERE checkout_id = ?1 AND file = ?2 AND kind = ?3 AND hash <> ?4 \
                 ORDER BY approved_at DESC, rowid DESC LIMIT {})",
                TRUST_KEPT - 1
            ),
            [checkout_id, file, kind, hash],
        )?;
        Ok(())
    }

    /// « Toujours pour ce projet » posé à `at`, ou retiré.
    pub fn set_always_trusted(&self, checkout_id: &str, at: Option<i64>) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE checkouts SET always_trusted_at = ?2 WHERE id = ?1",
            params![checkout_id, at],
        )?;
        Ok(())
    }

    /// État et terminal de setup de l'espace `id` ; faux s'il n'existe plus.
    pub fn workspace_set_setup(
        &self,
        id: &str,
        state: &str,
        terminal_id: Option<&str>,
    ) -> rusqlite::Result<bool> {
        let n = self.conn.execute(
            "UPDATE workspaces SET setup_state = ?2, setup_terminal_id = ?3 WHERE id = ?1",
            params![id, state, terminal_id],
        )?;
        Ok(n > 0)
    }

    /// Terminaux des setups `running`.
    pub fn setups_running(&self) -> rusqlite::Result<Vec<String>> {
        self.conn
            .prepare(
                "SELECT coalesce(setup_terminal_id, '') FROM workspaces \
                 WHERE setup_state = 'running'",
            )?
            .query_map([], |r| r.get(0))?
            .collect()
    }

    /// Fin du setup lancé dans `terminal_id` ; faux si aucun n'y tourne (déjà noté, relancé ailleurs).
    pub fn setup_settle(&self, terminal_id: &str, state: &str) -> rusqlite::Result<bool> {
        let n = self.conn.execute(
            "UPDATE workspaces SET setup_state = ?2 \
             WHERE coalesce(setup_terminal_id, '') = ?1 AND setup_state = 'running'",
            [terminal_id, state],
        )?;
        Ok(n > 0)
    }

    /// Setups `running` dont le terminal a une sortie notée (démon mort avant d'en tirer l'état) : code 0,
    /// `succeeded`, sinon `failed`. Au démarrage, avant la restauration, qui oublie les terminaux sortis.
    pub fn setups_settle_exited(&self) -> rusqlite::Result<usize> {
        self.conn.execute(
            "UPDATE workspaces SET setup_state = iif(t.exit_code = 0, 'succeeded', 'failed') \
             FROM terminals t WHERE t.id = setup_terminal_id AND t.exited_at IS NOT NULL \
             AND setup_state = 'running'",
            [],
        )
    }

    pub fn group_upsert(&self, g: &GroupRow) -> rusqlite::Result<()> {
        self.upsert(
            "project_groups",
            GROUP_COLS,
            params![
                g.id,
                g.name,
                g.parent_group_id,
                g.path,
                g.created_from,
                g.rank,
                g.tab_order,
                g.collapsed,
                g.color,
                g.hook_settings_json,
                g.orca_id,
                g.imported_at,
                g.created_at,
                g.updated_at,
            ],
        )
    }

    pub fn project_upsert(&self, p: &ProjectRow) -> rusqlite::Result<()> {
        self.upsert(
            "projects",
            PROJECT_COLS,
            params![
                p.id,
                p.name,
                p.kind,
                p.badge_color,
                p.icon_json,
                p.group_id,
                p.group_rank,
                p.hidden_at,
                p.external_visibility,
                p.agent_trust,
                p.orca_id,
                p.orca_project_id,
                p.imported_at,
                p.created_at,
                p.updated_at,
            ],
        )
    }

    pub fn checkout_upsert(&self, c: &CheckoutRow) -> rusqlite::Result<()> {
        self.upsert(
            "checkouts",
            CHECKOUT_COLS,
            params![
                c.id,
                c.project_id,
                c.host_id,
                c.path,
                c.setup_state,
                c.setup_method,
                c.base_ref,
                c.worktree_root,
                c.git_username,
                c.hook_settings_json,
                c.shown_external_paths_json,
                c.always_trusted_at,
            ],
        )
    }

    pub fn workspace_upsert(&self, w: &WorkspaceRow) -> rusqlite::Result<()> {
        self.upsert(
            "workspaces",
            WORKSPACE_COLS,
            params![
                w.id,
                w.checkout_id,
                w.group_id,
                w.path,
                w.kind,
                w.instance_id,
                w.origin,
                w.display_name,
                w.display_name_pinned,
                w.comment,
                w.pinned,
                w.unread,
                w.status,
                w.manual_order,
                w.sort_order,
                w.last_activity_at,
                w.created_at,
                w.base_ref,
                w.preserve_branch,
                w.parent_id,
                w.parent_instance_id,
                w.links_json,
                w.gone_at,
                w.extra_json,
                w.orca_id,
                w.imported_at,
                w.setup_state,
                w.setup_terminal_id,
                w.muted,
            ],
        )
    }

    /// Ses sous-groupes et ses projets reviennent à la racine ; ses espaces dossiers partent avec lui.
    pub fn group_delete(&self, id: &str) -> rusqlite::Result<()> {
        self.delete("project_groups", id)
    }

    /// Ses emplacements et leurs espaces partent avec lui.
    pub fn project_delete(&self, id: &str) -> rusqlite::Result<()> {
        self.delete("projects", id)
    }

    /// Ses enfants (`parent_id`) deviennent orphelins.
    pub fn workspace_delete(&self, id: &str) -> rusqlite::Result<()> {
        self.delete("workspaces", id)
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    /// Base de J3b (migrations 1 à 6) avec un espace : la 7 s'applique, setup vide, rien d'approuvé,
    /// tables de confiance et de noms retirés vides.
    #[test]
    fn migration_0007_applies_on_0006_base() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nyris.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY)")
            .unwrap();
        for &(version, sql) in super::super::MIGRATIONS.iter().filter(|(v, _)| *v <= 6) {
            conn.execute_batch(sql).unwrap();
            conn.execute(
                "INSERT INTO schema_migrations (version) VALUES (?1)",
                [version],
            )
            .unwrap();
        }
        conn.execute_batch(
            "INSERT INTO projects (id, name, kind, badge_color, created_at, updated_at)
               VALUES ('p', 'p', 'git', '', 1, 1);
             INSERT INTO checkouts (id, project_id, host_id, path, setup_method)
               VALUES ('c', 'p', 'local', '/r/p', '');
             INSERT INTO workspaces (id, checkout_id, path, kind, instance_id, origin,
               last_activity_at, created_at)
               VALUES ('w', 'c', '/r/p', 'main', 'i', 'nyris', 1, 1);",
        )
        .unwrap();
        drop(conn);

        let db = crate::db::open(&path).unwrap();
        let ws = db.workspace("w").unwrap().unwrap();
        assert_eq!(ws.setup_state, "");
        assert_eq!(ws.setup_terminal_id, None);
        assert_eq!(db.checkouts().unwrap()[0].always_trusted_at, None);
        for table in ["hook_trust", "retired_names"] {
            let n: i64 = db
                .conn()
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 0, "{table}");
        }
        // Lu et écrit par les upserts existants.
        let mut ws = ws;
        ws.setup_state = "running".into();
        ws.setup_terminal_id = Some("t".into());
        db.workspace_upsert(&ws).unwrap();
        assert_eq!(db.workspace("w").unwrap().unwrap(), ws);
        let mut co = db.checkouts().unwrap().remove(0);
        co.always_trusted_at = Some(5);
        db.checkout_upsert(&co).unwrap();
        assert_eq!(db.checkouts().unwrap()[0], co);
    }

    /// J6c : sourdine écrite et relue ; défaut faux (colonne de la migration `0011`).
    #[test]
    fn muted_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::open(&dir.path().join("nyris.db")).unwrap();
        db.group_upsert(&super::GroupRow {
            id: "g".into(),
            name: "G".into(),
            created_from: "manual".into(),
            ..Default::default()
        })
        .unwrap();
        let mut w = super::WorkspaceRow {
            id: "w".into(),
            group_id: Some("g".into()),
            path: "/x".into(),
            kind: "folder".into(),
            instance_id: "i".into(),
            origin: "nyris".into(),
            ..Default::default()
        };
        db.workspace_upsert(&w).unwrap();
        assert!(!db.workspace("w").unwrap().unwrap().muted);
        w.muted = true;
        db.workspace_upsert(&w).unwrap();
        assert!(db.workspace("w").unwrap().unwrap().muted);
        assert!(db.workspaces().unwrap()[0].muted);
    }

    #[test]
    fn trust_keeps_twenty_newest() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::open(&dir.path().join("nyris.db")).unwrap();
        db.conn()
            .execute_batch(
                "INSERT INTO projects (id, name, kind, badge_color, created_at, updated_at)
                   VALUES ('p', 'p', 'git', '', 1, 1);
                 INSERT INTO checkouts (id, project_id, host_id, path, setup_method)
                   VALUES ('c', 'p', 'local', '/r/p', '');",
            )
            .unwrap();
        let hashes = || db.trust_hashes("c", "orca.yaml", "setup").unwrap();
        db.trust_add("c", "nyris.yaml", "setup", "autre", 0)
            .unwrap();
        for i in 0..22 {
            db.trust_add("c", "orca.yaml", "setup", &format!("h{i}"), i)
                .unwrap();
        }
        let want: Vec<String> = (2..22).rev().map(|i| format!("h{i}")).collect();
        assert_eq!(hashes(), want);
        // Réapprouvée : en tête, rien d'autre ne part.
        db.trust_add("c", "orca.yaml", "setup", "h5", 50).unwrap();
        assert_eq!((hashes().len(), hashes()[0].as_str()), (20, "h5"));
        // Horloge reculée : l'approbation donnée à l'instant vaut quand même.
        db.trust_add("c", "orca.yaml", "setup", "vieux", -1)
            .unwrap();
        assert!(hashes().contains(&"vieux".to_owned()));
        assert_eq!(hashes().len(), super::TRUST_KEPT);
        assert_eq!(
            db.trust_hashes("c", "nyris.yaml", "setup").unwrap(),
            ["autre"]
        );
    }

    #[test]
    fn retire_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::open(&dir.path().join("nyris.db")).unwrap();
        db.conn()
            .execute_batch(
                "INSERT INTO projects (id, name, kind, badge_color, created_at, updated_at)
                   VALUES ('p', 'p', 'git', '', 1, 1);
                 INSERT INTO checkouts (id, project_id, host_id, path, setup_method)
                   VALUES ('c', 'p', 'local', '/r/p', '');",
            )
            .unwrap();
        for name in ["nautilus", "Nautilus", "coral-2", "nautilus"] {
            db.retire("c", name).unwrap();
        }
        let want = (vec!["nautilus".to_owned(), "coral-2".to_owned()], 0);
        assert_eq!(db.retired("c").unwrap(), want);
    }
}
