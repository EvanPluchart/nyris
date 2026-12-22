//! Activité et non-lu des espaces (tâche 8).
#![cfg_attr(not(test), expect(dead_code, reason = "câblé par la tâche 6"))]

use nyris_protocol::v1;

use super::{Projects, err, lock};
use crate::db::now_ms;

fn db_err(e: rusqlite::Error) -> v1::Error {
    err("db", e.to_string())
}

impl Projects {
    /// `WorkspaceActivate` : l'espace `workspace_id` devient l'espace actif de la connexion `conn` et le
    /// dernier actif du démon (`meta.active_workspace`), lu et daté ; `""` revient à `main`.
    pub(crate) fn activate(&self, conn: u64, workspace_id: &str) -> Result<(), v1::Error> {
        if workspace_id.is_empty() {
            self.db()
                .meta_set("active_workspace", None)
                .map_err(db_err)?;
            lock(&self.active).remove(&conn);
        } else {
            {
                let db = self.db();
                let mut ws = db.workspace(workspace_id).map_err(db_err)?.ok_or_else(|| {
                    err(
                        "unknown_workspace",
                        format!("unknown workspace: {workspace_id}"),
                    )
                })?;
                ws.unread = false;
                ws.last_activity_at = now_ms();
                db.workspace_upsert(&ws).map_err(db_err)?;
                db.meta_set("active_workspace", Some(workspace_id))
                    .map_err(db_err)?;
            }
            lock(&self.active).insert(conn, workspace_id.into());
        }
        // L'instantané change dans les deux cas (`active_workspace_id`).
        self.changed();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::db::{GroupRow, WorkspaceRow};
    use crate::projects::tests::projects_in;
    use nyris_protocol::v1;

    /// Espace dossier `w`, non lu, d'activité 1.
    fn seeded(dir: &std::path::Path) -> std::sync::Arc<crate::projects::Projects> {
        let projects = projects_in(dir);
        let db = projects.db();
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
            path: "/x".into(),
            kind: "folder".into(),
            instance_id: "i".into(),
            origin: "nyris".into(),
            unread: true,
            last_activity_at: 1,
            ..Default::default()
        })
        .unwrap();
        drop(db);
        projects
    }

    fn changed(events: &mut tokio::sync::broadcast::Receiver<v1::Event>) -> bool {
        matches!(
            events.try_recv().map(|e| e.kind),
            Ok(Some(v1::event::Kind::ProjectsChanged(_)))
        )
    }

    #[test]
    fn activate_sets_meta_and_clears_unread() {
        let dir = tempfile::tempdir().unwrap();
        let projects = seeded(dir.path());
        let mut events = projects.events();
        projects.activate(3, "w").unwrap();
        let w = projects.db().workspace("w").unwrap().unwrap();
        assert!(!w.unread);
        assert!(w.last_activity_at > 1);
        assert_eq!(
            projects
                .db()
                .meta_get("active_workspace")
                .unwrap()
                .as_deref(),
            Some("w")
        );
        assert_eq!(
            projects.active.lock().unwrap().get(&3).map(String::as_str),
            Some("w")
        );
        assert!(changed(&mut events));
    }

    #[test]
    fn activate_unknown_refused() {
        let dir = tempfile::tempdir().unwrap();
        let projects = seeded(dir.path());
        let mut events = projects.events();
        assert_eq!(
            projects.activate(3, "nope").unwrap_err().code,
            "unknown_workspace"
        );
        assert_eq!(projects.db().meta_get("active_workspace").unwrap(), None);
        assert!(projects.active.lock().unwrap().is_empty());
        assert!(events.try_recv().is_err());
    }

    #[test]
    fn activate_empty_returns_to_main() {
        let dir = tempfile::tempdir().unwrap();
        let projects = seeded(dir.path());
        projects.activate(3, "w").unwrap();
        projects.activate(4, "w").unwrap();
        let mut events = projects.events();
        projects.activate(3, "").unwrap();
        assert_eq!(projects.db().meta_get("active_workspace").unwrap(), None);
        let active = projects.active.lock().unwrap().clone();
        assert_eq!(active.keys().collect::<Vec<_>>(), [&4]);
        assert!(changed(&mut events));
    }
}
