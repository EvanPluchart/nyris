//! Sessions d'agents (J6b, spec §5.7) : une ligne de `agent_sessions` par session vue (hook ou
//! `statusLine`), close seulement sur une fin choisie par l'utilisateur.
//!
//! Règle reprise d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`) :
//! `src/main/agent-hooks/server/server-pane-exit.ts` (la reprise n'est retirée que pour une sortie choisie
//! par l'utilisateur, jamais pendant l'arrêt du système).

use nyris_protocol::v1;

use super::Agents;
use super::status_osc::clean_notice;
use crate::db::{Db, SessionRow, SessionTouch};

/// Agents du catalogue qui ont des hooks : seuls à avoir des sessions (le `statusLine` est celui de Claude).
pub(crate) const HOOKED: [&str; 2] = ["claude", "codex"];
/// Raisons de `SessionEnd` choisies par l'utilisateur : `/exit` ou Ctrl+D, `/logout`, `/clear`, `/resume`.
const CHOSEN: [&str; 4] = ["prompt_input_exit", "logout", "clear", "resume"];
/// Titre de session, en caractères.
const TITLE_MAX: usize = 256;
/// Motif de fin d'une session remplacée par une autre sans `source` (seconde source, `startup` manquant).
const REPLACED: &str = "replaced";

/// Motif de fin d'une session venu du démon (`agent_sessions.end_reason`) ; un `SessionEnd` choisi
/// (`closes`) range sa raison telle quelle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EndReason {
    /// Invite du shell revenue (OSC 133 A, sonde `IDLE`), PTY vivant.
    Prompt,
    /// Terminal fermé par un client (`TerminalKill`).
    TerminalClosed,
    /// Espace supprimé.
    WorkspaceDeleted,
    /// Espace oublié par Nyris (`WorkspaceForget`, projet ou groupe retiré) : ses fichiers restent, mais
    /// ses terminaux sont fermés et rien ne le reprendrait.
    WorkspaceForgotten,
}

impl EndReason {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            EndReason::Prompt => "prompt",
            EndReason::TerminalClosed => "terminal_closed",
            EndReason::WorkspaceDeleted => "workspace_deleted",
            EndReason::WorkspaceForgotten => "workspace_forgotten",
        }
    }
}

/// Une raison de `SessionEnd` clôt la session : seulement une fin choisie par l'utilisateur ; `other`
/// (SIGTERM, extinction de la machine) la laisse reprenable.
pub(crate) fn closes(reason: &str) -> bool {
    CHOSEN.contains(&reason)
}

/// Session vue vivre dans le shell actuel d'un terminal (mémoire du démon seulement).
#[derive(Debug, Clone)]
pub(crate) struct Live {
    row: String,
    /// Pid du shell du terminal quand la session a parlé : un shell neuf (restauré) en a un autre.
    pid: u32,
    /// Titre venu de `session_title` d'un hook : le nom du `statusLine` ne le remplace plus.
    hook_title: bool,
}

/// État rangé d'un événement de hook (`agent_sessions.state`).
fn state_name(ev: &v1::AgentHookEvent) -> Option<&'static str> {
    use v1::AgentStatus as S;
    let (status, _) = super::state::hook_state(ev, false)?;
    Some(match status {
        S::Unspecified => return None,
        S::Idle => "idle",
        S::Working => "working",
        S::Blocked => "blocked",
        S::Done => "done",
        S::Error => "error",
    })
}

fn some(s: &str) -> Option<&str> {
    (!s.is_empty()).then_some(s)
}

/// Ferme les sessions ouvertes de l'espace `ws` pour `reason`, dans la transaction de sa suppression
/// ou de son oubli (une session close garde son premier motif).
pub(crate) fn close_workspace(
    db: &Db,
    ws: &str,
    at: i64,
    reason: EndReason,
) -> rusqlite::Result<()> {
    for s in db.sessions_open_for_workspace(ws)? {
        db.session_close(&s.id, at, reason.as_str())?;
    }
    Ok(())
}

impl Agents {
    /// Session de `terminal` après l'événement appliqué `ev` (identifiant, titre ; vides : aucune
    /// ouverte) ; `None` : l'événement ne concerne pas les sessions, ou la base a échoué. Appelé par
    /// `accept` seulement (sous la barrière d'écriture de la requête, ou par le dossier d'attente, arrêté
    /// avant elle).
    ///
    /// - `SessionStart` d'une autre session que la courante : l'ancienne close (motif : sa `source`,
    ///   `clear` ou `fork`), une nouvelle ligne ; même identifiant (`resume`, `compact`) : touchée.
    /// - `StatusLine` d'un autre identifiant : même traitement (seconde source, hooks coupés), sauf pour
    ///   une session déjà close dans ce terminal (`statusLine` en retard).
    /// - Les autres événements ne touchent que la session courante de même identifiant ; `SessionEnd`
    ///   range sa raison et ne clôt que sur une fin choisie (`closes`).
    pub(crate) fn on_session_event(
        &self,
        terminal: &str,
        ev: &v1::AgentHookEvent,
        now_ms: i64,
    ) -> Option<(String, String)> {
        if !HOOKED.contains(&ev.agent.as_str()) || ev.session_id.is_empty() {
            return None;
        }
        // Ordre des verrous : terminaux (carte, métadonnées) avant la base, jamais l'inverse
        // (`Terminals::forget` et `note_exit` prennent la base sous les leurs). Tout ce qui vient des
        // terminaux est lu avant `self.db`.
        let pid = self.terminals.shell_of(terminal).map_or(0, |(pid, _)| pid);
        let workspace = self.terminals.workspace_of(terminal);
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        match self.session_step(&db, terminal, ev, now_ms, (pid, workspace)) {
            Ok(current) => Some(
                current
                    .map(|c| (c.session_id, c.title.unwrap_or_default()))
                    .unwrap_or_default(),
            ),
            Err(e) => {
                tracing::warn!(error = %e, terminal, "base : session d'agent");
                None
            }
        }
    }

    fn session_step(
        &self,
        db: &Db,
        terminal: &str,
        ev: &v1::AgentHookEvent,
        now_ms: i64,
        (pid, workspace): (u32, Option<String>),
    ) -> rusqlite::Result<Option<SessionRow>> {
        let line = ev.event == "StatusLine";
        let current = db.session_current(terminal)?;
        let mut live = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let hook_title_before = current
            .as_ref()
            .and_then(|c| live.get(terminal).filter(|l| l.row == c.id))
            .is_some_and(|l| l.hook_title);
        // Titre : `session_title` d'un hook, sinon le nom du `statusLine` (porté par le même champ),
        // sinon la première invite.
        let title = clean_notice(&ev.session_title, TITLE_MAX);
        let hook_title = !line && !title.is_empty();
        let prompt_title = clean_notice(&ev.prompt_title, TITLE_MAX);
        // Un agent secondaire (`agent_id`) a son propre modèle : jamais pris. L'effort d'un hook est celui
        // d'un outil ou d'une skill : seul celui du `statusLine` compte. La permission rapportée n'est
        // jamais prise (spec §5.7).
        let nested = !ev.agent_id.is_empty();
        let model = some(&ev.model).filter(|_| !nested);
        let effort = some(&ev.effort).filter(|_| line && !nested);
        let same = current
            .as_ref()
            .is_some_and(|c| c.session_id == ev.session_id);
        if !same {
            let opens = ev.event == "SessionStart" || line;
            if !opens || (line && db.session_was_closed(terminal, &ev.session_id)?) {
                return Ok(current);
            }
            // `SessionStart` en retard (dossier d'attente rejoué) d'une session déjà close après lui :
            // il ne la rouvre pas.
            if !line
                && db
                    .session_last_ended(terminal, &ev.session_id)?
                    .is_some_and(|ended| ev.stamp_ms <= ended)
            {
                return Ok(current);
            }
            let reason = match some(&ev.source) {
                Some(source) if !line => source,
                _ => REPLACED,
            };
            // Agent lancé par Nyris sans identifiant choisi (Codex) : ses choix du lancement priment.
            let chosen = self.take_chosen(terminal, &ev.agent).unwrap_or_default();
            let row = SessionRow {
                id: uuid::Uuid::now_v7().to_string(),
                terminal_id: terminal.to_owned(),
                workspace_id: workspace,
                agent: ev.agent.clone(),
                session_id: ev.session_id.clone(),
                transcript_path: some(&ev.transcript_path).map(str::to_owned),
                cwd: ev.cwd.clone(),
                model: chosen.model.or(model.map(str::to_owned)),
                effort: chosen.effort.or(effort.map(str::to_owned)),
                permission_mode: chosen.permission.map(str::to_owned),
                title: some(&title).or(some(&prompt_title)).map(str::to_owned),
                state: state_name(ev).unwrap_or("idle").to_owned(),
                started_at: now_ms,
                last_event_at: now_ms,
                ..Default::default()
            };
            db.session_replace(current.as_ref().map(|old| (old.id.as_str(), reason)), &row)?;
            live.insert(
                terminal.to_owned(),
                Live {
                    row: row.id.clone(),
                    pid,
                    hook_title,
                },
            );
            return Ok(Some(row));
        }
        let Some(current) = current else {
            return Ok(None);
        };
        let replace_title = hook_title || (line && !title.is_empty() && !hook_title_before);
        let end = (ev.event == "SessionEnd").then_some(ev.reason.as_str());
        db.session_touch(
            &current.id,
            &SessionTouch {
                at: now_ms,
                state: state_name(ev),
                title: replace_title.then_some(title.as_str()),
                first_title: some(&prompt_title),
                model,
                effort,
                transcript_path: some(&ev.transcript_path),
                end_reason_seen: end,
            },
        )?;
        if let Some(reason) = end.filter(|r| closes(r)) {
            db.session_close(&current.id, now_ms, reason)?;
            live.remove(terminal);
        } else {
            live.insert(
                terminal.to_owned(),
                Live {
                    row: current.id.clone(),
                    pid,
                    hook_title: hook_title_before || hook_title,
                },
            );
        }
        db.session_current(terminal)
    }

    /// Ligne de la session courante de `id` (sonde de l'invite : seule celle-là pourra être close).
    pub(crate) fn current_row(&self, id: &str) -> Option<String> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        db.session_current(id)
            .inspect_err(|e| tracing::warn!(error = %e, terminal = id, "base : session d'agent"))
            .ok()
            .flatten()
            .map(|c| c.id)
    }

    /// L'invite du shell de `id` est revenue (OSC 133 A, sonde `IDLE`) : la session `row`, courante au
    /// moment de la sonde, close (`prompt`) si elle l'est encore (une session ouverte entre-temps ne l'est
    /// pas). Un shell neuf (terminal restauré après la perte de son PTY) ne clôt que la session vue vivre
    /// en lui : celle d'avant attend sa reprise (tâche 7).
    pub(crate) async fn prompt_returned(&self, id: &str, row: Option<String>) {
        let Some(row) = row else {
            return;
        };
        let Some((pid, reborn)) = self.terminals.shell_of(id) else {
            return;
        };
        let seen_here = {
            let live = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            live.get(id).is_some_and(|l| l.pid == pid && l.row == row)
        };
        if reborn && !seen_here {
            return;
        }
        self.close_current(id, EndReason::Prompt, Some(&row)).await;
    }

    /// Le terminal `id` a été fermé par un client : sa session courante close (`terminal_closed`).
    pub(crate) async fn terminal_closed(&self, id: &str) {
        self.close_current(id, EndReason::TerminalClosed, None)
            .await;
    }

    /// Clôt la session courante de `id` sous la barrière d'écriture, seulement si c'est la ligne `only`
    /// quand elle est donnée ; arrêt commencé : rien (la session reste reprenable).
    async fn close_current(&self, id: &str, reason: EndReason, only: Option<&str>) {
        let Ok(_entered) = self.writes.enter().await else {
            return;
        };
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        let closed = db.session_current(id).and_then(|current| match current {
            Some(c) if only.is_none_or(|row| row == c.id) => {
                let mut live = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
                if live.get(id).is_some_and(|l| l.row == c.id) {
                    live.remove(id);
                }
                db.session_close(&c.id, crate::db::now_ms(), reason.as_str())
            }
            _ => Ok(false),
        });
        if let Err(e) = closed {
            tracing::warn!(error = %e, terminal = id, "base : fin de session d'agent");
        }
    }

    /// La session courante de `id` est tenue pour vivre dans le shell actuel : reprise dont l'agent tourne
    /// encore au bout du garde-fou, ou dont la commande a été lancée par le shell (OSC 133 C), même hooks
    /// et `statusLine` coupés. Le retour vérifié à l'invite la clôturera.
    pub(crate) fn mark_live(&self, id: &str) {
        // Terminaux, puis base, puis sessions (ordre des verrous).
        let Some((pid, _)) = self.terminals.shell_of(id) else {
            return;
        };
        let Some(row) = self.current_row(id) else {
            return;
        };
        let mut live = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let hook_title = live.get(id).is_some_and(|l| l.row == row && l.hook_title);
        live.insert(
            id.to_owned(),
            Live {
                row,
                pid,
                hook_title,
            },
        );
    }

    /// Un terminal oublié : sa session n'est plus vue vivre dans un shell.
    pub(crate) fn forget_live_session(&self, id: &str) {
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id);
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::sync::Arc;

    use super::*;

    const T: &str = "01890a5d-ac96-774b-bcce-b302099a8057";
    const NOW: i64 = 10_000_000_000;

    fn agents(dir: &std::path::Path) -> Arc<Agents> {
        let agents = crate::agents::tests::bare(dir);
        crate::terminals::tests::add_live(&agents.terminals, T);
        let db = agents.db.lock().unwrap();
        db.terminal_insert(T, "/tmp", false).unwrap();
        db.agent_token_set(T, &crate::agents::token::hash(&[7; 16]))
            .unwrap();
        drop(db);
        agents
    }

    fn ev(event: &str, session: &str, stamp_ms: i64) -> v1::AgentHookEvent {
        v1::AgentHookEvent {
            terminal_id: T.into(),
            token: vec![7; 16],
            agent: "claude".into(),
            event: event.into(),
            session_id: session.into(),
            stamp_ms,
            ..Default::default()
        }
    }

    fn current(agents: &Agents) -> Option<SessionRow> {
        agents.db.lock().unwrap().session_current(T).unwrap()
    }

    /// Toutes les lignes du terminal, par ordre d'ouverture.
    fn rows(agents: &Agents) -> Vec<SessionRow> {
        agents.db.lock().unwrap().sessions_of(T).unwrap()
    }

    /// Ligne de la session `sid`.
    fn row(agents: &Agents, sid: &str) -> SessionRow {
        rows(agents)
            .into_iter()
            .find(|r| r.session_id == sid)
            .unwrap()
    }

    async fn send(agents: &Agents, e: v1::AgentHookEvent) {
        let how = agents.accept(e, NOW).await.unwrap();
        assert_eq!(how, crate::agents::hooks::Accepted::Applied);
    }

    /// `SessionEnd{other}` : ouverte, raison rangée ; chaque raison choisie : close, motif = raison.
    #[tokio::test]
    async fn chosen_reasons_only() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        send(&agents, ev("SessionStart", "s0", NOW)).await;
        let mut end = ev("SessionEnd", "s0", NOW + 1);
        end.reason = "other".into();
        send(&agents, end).await;
        let c = current(&agents).expect("ouverte après other");
        assert_eq!(c.last_session_end_reason.as_deref(), Some("other"));
        assert!(!closes("other") && !closes(""));
        for (i, reason) in CHOSEN.iter().enumerate() {
            let s = format!("s{}", i + 1);
            let at = NOW + 10 * (i as i64 + 1);
            send(&agents, ev("SessionStart", &s, at)).await;
            let mut end = ev("SessionEnd", &s, at + 1);
            end.reason = (*reason).into();
            send(&agents, end).await;
            assert_eq!(current(&agents), None, "{reason}");
            let r = row(&agents, &s);
            assert!(r.ended_at.is_some());
            assert_eq!(r.end_reason.as_deref(), Some(*reason));
        }
        // L'état n'a plus de session.
        assert_eq!(agents.state_of(T).unwrap().session_id, "");
    }

    /// `/clear` : `SessionEnd{clear}` puis `SessionStart{clear}` d'un nouvel identifiant : deux lignes, la
    /// première close ; sans `SessionEnd` (`fork`) : l'ancienne close au motif de la source. Même
    /// identifiant (`compact`) : la même ligne.
    #[tokio::test]
    async fn clear_opens_new_session() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        send(&agents, ev("SessionStart", "a", NOW)).await;
        let first = current(&agents).unwrap();
        let mut end = ev("SessionEnd", "a", NOW + 1);
        end.reason = "clear".into();
        send(&agents, end).await;
        let mut start = ev("SessionStart", "b", NOW + 2);
        start.source = "clear".into();
        send(&agents, start).await;
        let second = current(&agents).unwrap();
        assert_ne!(first.id, second.id);
        assert_eq!(second.session_id, "b");
        assert_eq!(agents.state_of(T).unwrap().session_id, "b");
        let mut compact = ev("SessionStart", "b", NOW + 3);
        compact.source = "compact".into();
        send(&agents, compact).await;
        assert_eq!(current(&agents).unwrap().id, second.id);
        let mut fork = ev("SessionStart", "c", NOW + 4);
        fork.source = "fork".into();
        send(&agents, fork).await;
        let all = rows(&agents);
        let open: Vec<&str> = all
            .iter()
            .filter(|r| r.ended_at.is_none())
            .map(|r| r.session_id.as_str())
            .collect();
        assert_eq!((all.len(), open), (3, vec!["c"]));
        assert_eq!(row(&agents, "a").end_reason.as_deref(), Some("clear"));
        assert_eq!(row(&agents, "b").end_reason.as_deref(), Some("fork"));
    }

    /// Pas de hook : un `StatusLine` d'un nouvel identifiant ouvre une ligne, et clôt l'ancienne ; un
    /// `StatusLine` en retard d'une session close ne la rouvre pas ; un autre événement d'une session
    /// inconnue n'en ouvre pas.
    #[tokio::test]
    async fn statusline_second_source() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        send(&agents, ev("UserPromptSubmit", "x", NOW)).await;
        assert_eq!(current(&agents), None);
        send(&agents, ev("StatusLine", "a", NOW + 1)).await;
        let a = current(&agents).unwrap();
        assert_eq!((a.session_id.as_str(), a.agent.as_str()), ("a", "claude"));
        send(&agents, ev("StatusLine", "a", NOW + 2)).await;
        assert_eq!(current(&agents).unwrap().id, a.id, "même session");
        send(&agents, ev("StatusLine", "b", NOW + 3)).await;
        let b = current(&agents).unwrap();
        assert_eq!(b.session_id, "b");
        send(&agents, ev("StatusLine", "a", NOW + 4)).await;
        assert_eq!(current(&agents).unwrap().id, b.id, "a close, pas rouverte");
        assert_eq!(rows(&agents).len(), 2);
        assert_eq!(row(&agents, "a").end_reason.as_deref(), Some(REPLACED));
    }

    /// Événement d'un agent secondaire (`agent_id`) : modèle et effort inchangés ; ceux du lancement ne
    /// sont jamais écrasés ; l'effort d'un hook n'est pas pris, celui du `statusLine` l'est ; la
    /// permission rapportée jamais.
    #[tokio::test]
    async fn nested_event_not_used_for_model() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        let mut start = ev("SessionStart", "s", NOW);
        start.permission_mode = "bypassPermissions".into();
        send(&agents, start).await;
        let mut sub = ev("PreToolUse", "s", NOW + 1);
        sub.agent_id = "a1".into();
        sub.model = "claude-haiku".into();
        sub.effort = "low".into();
        send(&agents, sub).await;
        let mut tool = ev("PostToolUse", "s", NOW + 2);
        tool.effort = "max".into();
        send(&agents, tool).await;
        let c = current(&agents).unwrap();
        assert_eq!((c.model, c.effort, c.permission_mode), (None, None, None));
        let mut line = ev("StatusLine", "s", NOW + 3);
        line.model = "claude-opus".into();
        line.effort = "high".into();
        send(&agents, line).await;
        let c = current(&agents).unwrap();
        assert_eq!(
            (c.model.as_deref(), c.effort.as_deref()),
            (Some("claude-opus"), Some("high"))
        );
        // Colonnes du lancement (tâche 8) : jamais écrasées.
        let mut line = ev("StatusLine", "s", NOW + 4);
        line.model = "claude-sonnet".into();
        line.effort = "low".into();
        send(&agents, line).await;
        let c = current(&agents).unwrap();
        assert_eq!(
            (c.model.as_deref(), c.effort.as_deref()),
            (Some("claude-opus"), Some("high"))
        );
    }

    /// Première invite, puis nom du `statusLine`, puis `session_title` d'un hook ; ensuite un nom du
    /// `statusLine` ne le remplace plus, ni une invite.
    #[tokio::test]
    async fn title_precedence() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        send(&agents, ev("SessionStart", "s", NOW)).await;
        let title = |agents: &Agents| current(agents).unwrap().title;
        let mut prompt = ev("UserPromptSubmit", "s", NOW + 1);
        prompt.prompt_title = "Corrige le test".into();
        send(&agents, prompt).await;
        assert_eq!(title(&agents).as_deref(), Some("Corrige le test"));
        let mut again = ev("UserPromptSubmit", "s", NOW + 2);
        again.prompt_title = "Autre chose".into();
        send(&agents, again).await;
        assert_eq!(title(&agents).as_deref(), Some("Corrige le test"));
        let mut line = ev("StatusLine", "s", NOW + 3);
        line.session_title = "Nom du statusLine".into();
        send(&agents, line).await;
        assert_eq!(title(&agents).as_deref(), Some("Nom du statusLine"));
        let mut hook = ev("Stop", "s", NOW + 4);
        hook.session_title = "Titre\u{202e} du hook".into();
        send(&agents, hook).await;
        assert_eq!(title(&agents).as_deref(), Some("Titre du hook"));
        assert_eq!(agents.state_of(T).unwrap().title, "Titre du hook");
        let mut line = ev("StatusLine", "s", NOW + 5);
        line.session_title = "Nom plus tard".into();
        send(&agents, line).await;
        assert_eq!(title(&agents).as_deref(), Some("Titre du hook"));
    }

    /// Événements jetés (imbriqué, trop vieux, en retard) : la session n'est pas touchée ; un agent sans
    /// hooks n'en a pas.
    #[tokio::test]
    async fn dropped_events_never_touch_session() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        send(&agents, ev("SessionStart", "s", NOW + 10)).await;
        let before = current(&agents).unwrap();
        let mut late = ev("SessionEnd", "s", NOW + 5);
        late.reason = "logout".into();
        let how = agents.accept(late, NOW).await.unwrap();
        assert_eq!(how, crate::agents::hooks::Accepted::Stale);
        let old = ev("SessionStart", "vieux", NOW - 25 * 60 * 60 * 1000);
        agents.accept(old, NOW).await.unwrap();
        assert_eq!(current(&agents), Some(before));
        let mut omp = ev("SessionStart", "o", NOW + 11);
        omp.agent = "omp".into();
        assert_eq!(agents.on_session_event(T, &omp, NOW), None);
    }

    /// Invite revenue : close (`prompt`) ; fermeture par un client : `terminal_closed`. Shell neuf
    /// (restauré) : la session d'avant reste ouverte, celle vue dans ce shell se clôt.
    #[tokio::test]
    async fn prompt_and_kill_close() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        let why = |agents: &Agents, sid: &str| row(agents, sid).end_reason;
        send(&agents, ev("SessionStart", "a", NOW)).await;
        agents.prompt_returned(T, agents.current_row(T)).await;
        assert_eq!(why(&agents, "a").as_deref(), Some("prompt"));
        send(&agents, ev("SessionStart", "b", NOW + 1)).await;
        agents.terminal_closed(T).await;
        assert_eq!(why(&agents, "b").as_deref(), Some("terminal_closed"));
        // Session d'un shell perdu, terminal restauré avec un shell neuf.
        send(&agents, ev("SessionStart", "c", NOW + 2)).await;
        crate::terminals::tests::set_shell(&agents.terminals, T, 42, true);
        agents.prompt_returned(T, agents.current_row(T)).await;
        assert_eq!(
            current(&agents).unwrap().session_id,
            "c",
            "attend sa reprise"
        );
        send(&agents, ev("UserPromptSubmit", "c", NOW + 3)).await;
        agents.prompt_returned(T, agents.current_row(T)).await;
        assert_eq!(why(&agents, "c").as_deref(), Some("prompt"));
    }

    /// Une session ouverte entre le repère de l'invite et la fin de sa sonde n'est pas close par lui :
    /// seule la ligne courante à l'arrivée du repère l'est.
    #[tokio::test]
    async fn prompt_closes_only_row_seen_at_probe() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        send(&agents, ev("SessionStart", "a", NOW)).await;
        let seen = agents.current_row(T);
        let mut end = ev("SessionEnd", "a", NOW + 1);
        end.reason = "prompt_input_exit".into();
        send(&agents, end).await;
        send(&agents, ev("SessionStart", "b", NOW + 2)).await;
        agents.prompt_returned(T, seen).await;
        assert_eq!(current(&agents).unwrap().session_id, "b");
        assert_eq!(
            row(&agents, "a").end_reason.as_deref(),
            Some("prompt_input_exit")
        );
    }

    /// Terminal restauré avec un shell neuf, session reprise qui y parle : le balayage des 10 s garde
    /// son état et la session vue vivre, et un retour à l'invite sans `SessionEnd` choisi la clôt ; une
    /// fois sorti, le balayage l'oublie.
    #[tokio::test]
    async fn sweep_keeps_reborn_terminal() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        crate::terminals::tests::set_shell(&agents.terminals, T, 42, true);
        send(&agents, ev("SessionStart", "c", NOW)).await;
        assert!(agents.state_of(T).is_some());
        agents.sweep();
        assert!(agents.state_of(T).is_some(), "état gardé");
        agents.prompt_returned(T, agents.current_row(T)).await;
        assert_eq!(row(&agents, "c").end_reason.as_deref(), Some("prompt"));
        send(&agents, ev("SessionStart", "d", NOW + 1)).await;
        crate::terminals::tests::set_exit(&agents.terminals, T, 0);
        agents.sweep();
        assert!(agents.state_of(T).is_none(), "sorti : oublié");
    }

    /// Session reprise dans un shell neuf, hooks coupés : l'invite ne la clôt pas tant qu'elle n'a pas
    /// été vue y vivre ; marquée vivante (garde-fou passé, ou commande lancée), l'invite la clôt.
    #[tokio::test]
    async fn resumed_session_marked_live_closes_at_prompt() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        crate::terminals::tests::set_shell(&agents.terminals, T, 42, true);
        send(&agents, ev("SessionStart", "r", NOW)).await;
        // Restauré : shell neuf, la session n'y a jamais parlé.
        crate::terminals::tests::set_shell(&agents.terminals, T, 43, true);
        agents.prompt_returned(T, agents.current_row(T)).await;
        assert_eq!(row(&agents, "r").end_reason, None, "pas vue dans ce shell");
        agents.mark_live(T);
        agents.prompt_returned(T, agents.current_row(T)).await;
        assert_eq!(row(&agents, "r").end_reason.as_deref(), Some("prompt"));
    }

    /// `SessionStart` en retard d'une session close après lui (dossier d'attente rejoué) : ignoré ; un
    /// `SessionStart` postérieur à la fin (`/resume` de la même session) la rouvre.
    #[tokio::test]
    async fn late_session_start_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        send(&agents, ev("SessionStart", "a", NOW)).await;
        // Close à l'invite, à l'heure du démon (bien après `NOW`).
        agents.prompt_returned(T, agents.current_row(T)).await;
        let ended = row(&agents, "a").ended_at.unwrap();
        assert!(ended > NOW + 1);
        // Reçu (appliqué à l'état) mais estampillé avant la fin : ne rouvre rien.
        send(&agents, ev("SessionStart", "a", NOW + 1)).await;
        assert_eq!(current(&agents), None);
        assert_eq!(rows(&agents).len(), 1);
        let later = ended + 10;
        let how = agents.accept(ev("SessionStart", "a", later), later).await;
        assert_eq!(how.unwrap(), crate::agents::hooks::Accepted::Applied);
        assert_eq!(current(&agents).unwrap().session_id, "a");
        assert_eq!(rows(&agents).len(), 2);
    }

    /// Barrière fermée (arrêt du démon) : une invite ne clôt rien.
    #[tokio::test]
    async fn closed_gate_closes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        send(&agents, ev("SessionStart", "a", NOW)).await;
        agents.writes.close().await;
        agents.prompt_returned(T, agents.current_row(T)).await;
        assert!(current(&agents).is_some());
    }
}
