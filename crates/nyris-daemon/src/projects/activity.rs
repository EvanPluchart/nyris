//! Activité et non-lu des espaces (tâche 8).
//!
//! Valeurs et règles d'Orca (MIT), code écrit pour Nyris : frappe datée au plus toutes les 10 s par
//! espace (`sort-stamps.ts`).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use nyris_protocol::v1;
use tokio::sync::broadcast;
use tokio::time::Instant;

use super::{Projects, err, lock};
use crate::db::{WorkspaceRow, now_ms};
use crate::terminals::Activity;

/// Frappe datée au plus à ce rythme par espace (Orca `sort-stamps.ts`).
pub(crate) const ACTIVITY_EVERY: Duration = Duration::from_secs(10);

/// Une frappe à `now` date-t-elle l'espace, dont la dernière date est `last` ?
pub(crate) fn stamp_due(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|last| now.duration_since(last) >= ACTIVITY_EVERY)
}

/// Non-lu de l'espace `ws`, comme une sonnerie (J3 décision 11) : rien s'il est l'espace actif d'un
/// client ; sinon `unread` posé et, s'il était lu, `ProjectsChanged` publié. Vrai si écrit.
pub(crate) fn mark_unread(projects: &Projects, ws: &str) -> bool {
    if lock(&projects.active).values().any(|a| a == ws) {
        return false;
    }
    let written = update(projects, ws, |w| !std::mem::replace(&mut w.unread, true));
    if written {
        projects.changed();
    }
    written
}

/// Non-lu, activité et vivacité des espaces, d'après les événements des terminaux, leur activité et la
/// fin des agents (`finished` : terminal dont l'agent entre en `done` non vu, J6c). `workspace_of` :
/// espace d'un terminal. Lancée par la tâche 6.
pub(crate) async fn run(
    projects: Arc<Projects>,
    mut events: broadcast::Receiver<v1::Event>,
    mut activity: broadcast::Receiver<Activity>,
    mut finished: broadcast::Receiver<String>,
    workspace_of: impl Fn(&str) -> Option<String> + Send + 'static,
) {
    // Dernière frappe datée, par espace.
    let mut stamped: HashMap<String, Instant> = HashMap::new();
    let mut finished_open = true;
    loop {
        tokio::select! {
            event = events.recv() => match event {
                Ok(v1::Event { kind: Some(v1::event::Kind::TerminalBell(bell)) }) => {
                    if let Some(ws) = workspace_of(&bell.terminal_id) {
                        mark_unread(&projects, &ws);
                    }
                }
                // Toujours publiée : le terminal a pu être oublié déjà (C22).
                Ok(v1::Event { kind: Some(v1::event::Kind::TerminalExited(_)) }) => projects.changed(),
                Ok(_) => {}
                // Une sortie a pu être perdue : `live_terminals` relu.
                Err(broadcast::error::RecvError::Lagged(_)) => projects.changed(),
                Err(broadcast::error::RecvError::Closed) => return,
            },
            activity = activity.recv() => match activity {
                // Sans `changed()` : la sortie d'un agent bavard ne remonte rien.
                Ok(Activity::Typed(ws)) => {
                    let now = Instant::now();
                    if stamp_due(stamped.get(&ws).copied(), now) {
                        stamped.insert(ws.clone(), now);
                        update(&projects, &ws, stamp);
                    }
                }
                Ok(Activity::Started(ws)) => {
                    stamped.insert(ws.clone(), Instant::now());
                    update(&projects, &ws, stamp);
                    projects.changed();
                }
                // Un `Started` a pu être perdu : `live_terminals` relu.
                Err(broadcast::error::RecvError::Lagged(_)) => projects.changed(),
                Err(broadcast::error::RecvError::Closed) => return,
            },
            done = finished.recv(), if finished_open => match done {
                Ok(id) => {
                    if let Some(ws) = workspace_of(&id) {
                        mark_unread(&projects, &ws);
                    }
                }
                // Des fins perdues : leur non-lu aussi, faute de mieux (rare : 64 en attente).
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    tracing::warn!(lost = n, "fins d'agents perdues pour le non-lu");
                }
                Err(broadcast::error::RecvError::Closed) => finished_open = false,
            },
        }
    }
}

fn stamp(w: &mut WorkspaceRow) -> bool {
    w.last_activity_at = now_ms();
    true
}

/// Applique `f` à l'espace `id` et l'écrit si `f` rend vrai. Espace inconnu (oublié entre-temps) ou
/// base en échec : rien, faux.
fn update(projects: &Projects, id: &str, f: impl FnOnce(&mut WorkspaceRow) -> bool) -> bool {
    let db = projects.db();
    let result = db.workspace(id).and_then(|row| match row {
        Some(mut w) => {
            let write = f(&mut w);
            if write {
                db.workspace_upsert(&w)?;
            }
            Ok(write)
        }
        None => Ok(false),
    });
    result.unwrap_or_else(|e| {
        tracing::error!(workspace_id = id, error = %e, "base : activité de l'espace");
        false
    })
}

fn db_err(e: rusqlite::Error) -> v1::Error {
    err("db", e.to_string())
}

impl Projects {
    /// `WorkspaceActivate` : l'espace `workspace_id` devient l'espace actif de la connexion `conn` et le
    /// dernier actif du démon (`meta.active_workspace`), lu et daté ; `""` revient à `main`.
    /// `alive` : la connexion `conn` est encore là. Lu sous le verrou de `active`, que `disconnected`
    /// prend après sa fermeture : une activation achevée après le départ du client n'y laisse rien.
    pub(crate) fn activate(
        &self,
        conn: u64,
        workspace_id: &str,
        alive: impl Fn() -> bool,
    ) -> Result<(), v1::Error> {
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
            let mut active = lock(&self.active);
            if alive() {
                active.insert(conn, workspace_id.into());
            }
        }
        // L'instantané change dans les deux cas (`active_workspace_id`).
        self.changed();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use crate::db::{GroupRow, WorkspaceRow};
    use crate::projects::Projects;
    use crate::projects::tests::projects_in;
    use crate::terminals::Activity;
    use nyris_protocol::v1;
    use tokio::sync::broadcast;
    use tokio::task::JoinHandle;
    use tokio::time::{Instant, timeout};

    use super::{ACTIVITY_EVERY, run, stamp_due};

    const WAIT: Duration = Duration::from_secs(5);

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
        projects.activate(3, "w", || true).unwrap();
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
            projects.activate(3, "nope", || true).unwrap_err().code,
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
        projects.activate(3, "w", || true).unwrap();
        projects.activate(4, "w", || true).unwrap();
        let mut events = projects.events();
        projects.activate(3, "", || true).unwrap();
        assert_eq!(projects.db().meta_get("active_workspace").unwrap(), None);
        let active = projects.active.lock().unwrap().clone();
        assert_eq!(active.keys().collect::<Vec<_>>(), [&4]);
        assert!(changed(&mut events));
    }

    /// `run` sur ses propres canaux ; `ProjectsChanged` se lit sur `projects.events()`. Lâcher l'un des
    /// émetteurs rendus arrête `run` une fois ses messages lus : la tâche rendue se joint alors.
    fn spawn_run(
        projects: &Arc<Projects>,
    ) -> (
        broadcast::Sender<v1::Event>,
        broadcast::Sender<Activity>,
        JoinHandle<()>,
    ) {
        let (events, activity, _finished, task) = spawn_run_finished(projects);
        (events, activity, task)
    }

    /// `spawn_run` avec l'émetteur des fins d'agents.
    fn spawn_run_finished(
        projects: &Arc<Projects>,
    ) -> (
        broadcast::Sender<v1::Event>,
        broadcast::Sender<Activity>,
        broadcast::Sender<String>,
        JoinHandle<()>,
    ) {
        let (events, events_rx) = broadcast::channel(16);
        let (activity, activity_rx) = broadcast::channel(16);
        let (finished, finished_rx) = broadcast::channel(16);
        let workspace_of = |id: &str| match id {
            "t" => Some("w".to_string()),
            "t2" => Some("w2".to_string()),
            _ => None,
        };
        let task = tokio::spawn(run(
            projects.clone(),
            events_rx,
            activity_rx,
            finished_rx,
            workspace_of,
        ));
        (events, activity, finished, task)
    }

    /// Fin d'agent dans `terminal`, puis la sortie témoin ; `run` arrêté et joint : rend les révisions.
    async fn finish(projects: &Arc<Projects>, terminal: &str) -> Vec<u64> {
        let mut changes = projects.events();
        let (events, _activity, finished, task) = spawn_run_finished(projects);
        finished.send(terminal.into()).unwrap();
        // La fin est lue avant le témoin : le témoin attend qu'elle ait pris effet.
        let deadline = tokio::time::Instant::now() + WAIT;
        while !finished.is_empty() && tokio::time::Instant::now() < deadline {
            tokio::task::yield_now().await;
        }
        assert!(finished.is_empty(), "fin jamais lue");
        events.send(exited("t")).unwrap();
        drop(events);
        timeout(WAIT, task).await.unwrap().unwrap();
        revisions(&mut changes)
    }

    #[tokio::test]
    async fn agent_done_in_inactive_workspace_sets_unread() {
        let dir = tempfile::tempdir().unwrap();
        let projects = two_read(dir.path());
        projects.activate(1, "w2", || true).unwrap();
        let base = projects.revision();
        assert_eq!(finish(&projects, "t").await, [base + 1, base + 2]);
        assert!(unread(&projects, "w"));
        assert!(!unread(&projects, "w2"));
    }

    #[tokio::test]
    async fn done_in_active_workspace_stays_read() {
        let dir = tempfile::tempdir().unwrap();
        let projects = two_read(dir.path());
        projects.activate(1, "w", || true).unwrap();
        let base = projects.revision();
        assert_eq!(finish(&projects, "t").await, [base + 1]);
        assert!(!unread(&projects, "w"));
    }

    /// `mark_unread` directement : écrit une fois, puis rien (déjà non lu).
    #[test]
    fn mark_unread_once() {
        let dir = tempfile::tempdir().unwrap();
        let projects = two_read(dir.path());
        assert!(super::mark_unread(&projects, "w"));
        assert!(!super::mark_unread(&projects, "w"));
        assert!(unread(&projects, "w"));
    }

    /// `seeded` plus `w2`, les deux lus.
    fn two_read(dir: &std::path::Path) -> Arc<Projects> {
        let projects = seeded(dir);
        {
            let db = projects.db();
            let mut w = db.workspace("w").unwrap().unwrap();
            w.unread = false;
            db.workspace_upsert(&w).unwrap();
            w.id = "w2".into();
            w.instance_id = "i2".into();
            w.path = "/y".into();
            db.workspace_upsert(&w).unwrap();
        }
        projects
    }

    fn bell(id: &str) -> v1::Event {
        let bell = v1::TerminalBell {
            terminal_id: id.into(),
        };
        v1::Event {
            kind: Some(v1::event::Kind::TerminalBell(bell)),
        }
    }

    fn exited(id: &str) -> v1::Event {
        let exited = v1::TerminalExited {
            terminal_id: id.into(),
            code: Some(0),
        };
        v1::Event {
            kind: Some(v1::event::Kind::TerminalExited(exited)),
        }
    }

    /// Révisions des `ProjectsChanged` reçus jusqu'ici.
    fn revisions(events: &mut broadcast::Receiver<v1::Event>) -> Vec<u64> {
        let mut out = Vec::new();
        while let Ok(event) = events.try_recv() {
            if let Some(v1::event::Kind::ProjectsChanged(c)) = event.kind {
                out.push(c.revision);
            }
        }
        out
    }

    /// Prochain `ProjectsChanged`.
    async fn next_changed(events: &mut broadcast::Receiver<v1::Event>) -> u64 {
        timeout(WAIT, async {
            loop {
                if let Some(v1::event::Kind::ProjectsChanged(c)) = events.recv().await.unwrap().kind
                {
                    return c.revision;
                }
            }
        })
        .await
        .expect("ProjectsChanged attendu")
    }

    fn unread(projects: &Projects, id: &str) -> bool {
        projects.db().workspace(id).unwrap().unwrap().unread
    }

    /// Cloche, puis la sortie témoin (C11) ; `run` arrêté et joint : rend les révisions publiées.
    async fn ring(projects: &Arc<Projects>, terminal: &str) -> Vec<u64> {
        let mut changes = projects.events();
        let (events, _activity, task) = spawn_run(projects);
        events.send(bell(terminal)).unwrap();
        events.send(exited("t")).unwrap();
        drop(events);
        timeout(WAIT, task).await.unwrap().unwrap();
        revisions(&mut changes)
    }

    #[tokio::test]
    async fn bell_in_inactive_workspace_sets_unread() {
        let dir = tempfile::tempdir().unwrap();
        let projects = two_read(dir.path());
        // `w2` actif ailleurs : `w` reste inactif.
        projects.activate(1, "w2", || true).unwrap();
        let base = projects.revision();
        assert_eq!(ring(&projects, "t").await, [base + 1, base + 2]);
        assert!(unread(&projects, "w"));
        assert!(!unread(&projects, "w2"));
    }

    #[tokio::test]
    async fn bell_in_active_workspace_stays_read() {
        let dir = tempfile::tempdir().unwrap();
        let projects = two_read(dir.path());
        projects.activate(1, "w", || true).unwrap();
        let base = projects.revision();
        // Seul le témoin publie.
        assert_eq!(ring(&projects, "t").await, [base + 1]);
        assert!(!unread(&projects, "w"));
    }

    #[tokio::test]
    async fn bell_outside_workspaces_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let projects = two_read(dir.path());
        let base = projects.revision();
        assert_eq!(ring(&projects, "hors").await, [base + 1]);
        assert!(!unread(&projects, "w"));
        assert!(!unread(&projects, "w2"));
    }

    /// Frappes dans `w` : datées au plus toutes les 10 s, jamais publiées. Témoin : `Started` de `w2`.
    #[tokio::test(start_paused = true)]
    async fn typing_stamps_activity_at_most_every_10s() {
        let dir = tempfile::tempdir().unwrap();
        let projects = two_read(dir.path());
        let mut changes = projects.events();
        let (_events, activity, task) = spawn_run(&projects);
        let activity_at = || {
            projects
                .db()
                .workspace("w")
                .unwrap()
                .unwrap()
                .last_activity_at
        };
        let reset = || {
            let db = projects.db();
            let mut w = db.workspace("w").unwrap().unwrap();
            w.last_activity_at = 1;
            db.workspace_upsert(&w).unwrap();
        };
        let mut changes_seen = Vec::new();
        for (after, stamped) in [(0, true), (2, false), (8, true), (2, false)] {
            reset();
            tokio::time::advance(Duration::from_secs(after)).await;
            activity.send(Activity::Typed("w".into())).unwrap();
            activity.send(Activity::Started("w2".into())).unwrap();
            changes_seen.push(next_changed(&mut changes).await);
            assert_eq!(activity_at() > 1, stamped, "{after} s plus tard");
        }
        drop(activity);
        timeout(WAIT, task).await.unwrap().unwrap();
        changes_seen.extend(revisions(&mut changes));
        // Un `ProjectsChanged` par témoin, aucun pour les frappes.
        assert_eq!(changes_seen, [1, 2, 3, 4]);
    }

    #[tokio::test]
    async fn start_and_exit_publish_projects_changed() {
        let dir = tempfile::tempdir().unwrap();
        let projects = two_read(dir.path());
        let mut changes = projects.events();
        let (events, activity, task) = spawn_run(&projects);
        activity.send(Activity::Started("w".into())).unwrap();
        assert_eq!(next_changed(&mut changes).await, 1);
        assert!(
            projects
                .db()
                .workspace("w")
                .unwrap()
                .unwrap()
                .last_activity_at
                > 1
        );
        // Sortie publiée même d'un terminal déjà oublié (C22).
        events.send(exited("oublié")).unwrap();
        assert_eq!(next_changed(&mut changes).await, 2);
        drop(events);
        timeout(WAIT, task).await.unwrap().unwrap();
    }

    #[test]
    fn stamp_due_every_10s() {
        let t0 = Instant::now();
        assert!(stamp_due(None, t0));
        assert!(!stamp_due(Some(t0), t0));
        assert!(!stamp_due(
            Some(t0),
            t0 + ACTIVITY_EVERY - Duration::from_millis(1)
        ));
        assert!(stamp_due(Some(t0), t0 + ACTIVITY_EVERY));
    }
}
