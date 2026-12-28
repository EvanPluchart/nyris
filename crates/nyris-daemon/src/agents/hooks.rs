//! Réception des événements de hooks (J6a, spec §5.3) : jeton du terminal, âge, agents imbriqués, ordre
//! par session, chemins de transcription et lignes écrites par un agent.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use nyris_protocol::v1;

use super::Agents;
use crate::projects;

/// Événement plus vieux : ignoré (dossier d'attente d'un démon resté arrêté).
const MAX_AGE_MS: i64 = 24 * 60 * 60 * 1000;
/// Avance tolérée d'un `stamp_ms` sur l'horloge du démon (même machine : seulement l'écart des lectures).
const MAX_AHEAD_MS: i64 = 60 * 1000;
/// Âge du premier plan lu pour décider d'un changement de session.
const SESSION_FOREGROUND_AGE: Duration = Duration::from_secs(1);

/// Sort d'un événement accepté par le jeton.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Accepted {
    Applied,
    /// Plus ancien que le dernier appliqué de sa session.
    Stale,
    /// Venu d'un agent imbriqué (pid qui n'est pas le premier plan du terminal).
    NotForeground,
    /// Trop vieux.
    Ignored,
}

/// Sessions dont l'ordre est retenu, par terminal.
const SESSIONS_KEPT: usize = 16;

/// Empreinte d'un événement, sans son jeton : deux envois du même événement la partagent.
fn fingerprint(ev: &v1::AgentHookEvent) -> u64 {
    use prost::Message;
    use sha2::{Digest, Sha256};
    let mut ev = ev.clone();
    ev.token.clear();
    let digest = Sha256::digest(ev.encode_to_vec());
    u64::from_be_bytes(digest[..8].try_into().unwrap_or_default())
}

/// Mémoire de réception par terminal.
#[derive(Debug, Default)]
pub(crate) struct Reception {
    /// Dernier `stamp_ms` appliqué par session, et les empreintes des événements appliqués à ce `stamp_ms`.
    last_stamp: HashMap<String, (i64, Vec<u64>)>,
    /// Pids dont un changement de session a été refusé : leurs autres événements le sont aussi.
    nested: HashSet<u32>,
}

/// `path` lexicalement normalisé (sans `.` ni `..`) ; `None` s'il n'est pas absolu ou remonte trop.
fn normalized(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            c => out.push(c),
        }
    }
    Some(out)
}

/// `path` est sous `root` (normalisés tous deux).
fn under(path: &Path, root: &Path) -> bool {
    match (normalized(path), normalized(root)) {
        (Some(p), Some(r)) => p.starts_with(&r) && p != r,
        _ => false,
    }
}

/// Dossiers de configuration où une transcription est acceptée : `~/.claude`, `~/.codex`, et
/// `config_dir` (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`) s'il est sous le dossier personnel.
fn transcript_roots(home: &Path, config_dir: &str) -> Vec<PathBuf> {
    let mut roots = vec![home.join(".claude"), home.join(".codex")];
    let config = Path::new(config_dir);
    if !config_dir.is_empty() && under(config, home) {
        roots.push(config.to_path_buf());
    }
    roots
}

/// `transcript_path` gardé seulement sous un dossier de configuration de compte.
pub(crate) fn transcript_allowed(path: &str, home: &Path, config_dir: &str) -> bool {
    !path.is_empty()
        && !home.as_os_str().is_empty()
        && transcript_roots(home, config_dir)
            .iter()
            .any(|root| under(Path::new(path), root))
}

/// `path` relatif à `root`, séparé par `/` ; `None` s'il en sort.
pub(crate) fn relative_to(path: &str, root: &Path) -> Option<String> {
    let path = normalized(Path::new(path))?;
    let root = normalized(root)?;
    let rest = path.strip_prefix(&root).ok()?;
    let parts: Vec<String> = rest
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

impl Agents {
    /// Reçoit `ev` : jeton du terminal, âge, agent imbriqué, ordre de la session, chemins ; rangé et
    /// transmis à l'état s'il est appliqué. `now_ms` : horloge du démon.
    pub(crate) async fn accept(
        &self,
        mut ev: v1::AgentHookEvent,
        now_ms: i64,
    ) -> Result<Accepted, v1::Error> {
        let id = ev.terminal_id.clone();
        if !self.terminals.knows(&id) {
            return Err(projects::err(
                "not_an_agent_terminal",
                format!("unknown terminal {id}"),
            ));
        }
        let stored = {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            db.agent_token_hash(&id)
                .map_err(|e| projects::err("db", e.to_string()))?
        };
        match stored {
            Some(hash) if super::token::check(&hash, &ev.token) => {}
            _ => {
                return Err(projects::err(
                    "bad_agent_token",
                    format!("agent token refused for terminal {id}"),
                ));
            }
        }
        // Trop vieux, ou daté de l'avenir (il ferait jeter toute la suite de sa session comme `Stale`).
        if ev.stamp_ms < now_ms - MAX_AGE_MS || ev.stamp_ms > now_ms + MAX_AHEAD_MS {
            return Ok(Accepted::Ignored);
        }
        // Agents imbriqués : un changement de session vient du premier plan du terminal, sinon ce pid est
        // un agent lancé par un autre (outil Bash) ; ses autres événements sont ignorés aussi.
        let session_change = matches!(ev.event.as_str(), "SessionStart" | "SessionEnd");
        if self.is_nested(&id, ev.agent_pid) {
            return Ok(Accepted::NotForeground);
        }
        // Un `StatusLine` qui changerait la session courante (seconde source) passe le même contrôle :
        // l'agent qu'il nomme doit être au premier plan (inconnu : accepté). Son pid est celui du script
        // du `statusLine`, jamais l'agent : ni comparé ni marqué imbriqué.
        if ev.event == "StatusLine" && self.statusline_switches(&id, &ev) {
            let foreground = self.foreground_lookup(&id, SESSION_FOREGROUND_AGE).await;
            let ours = foreground.is_none_or(|(_, def)| def.is_some_and(|d| d.id == ev.agent));
            if !ours {
                return Ok(Accepted::NotForeground);
            }
        }
        if session_change && ev.agent_pid != 0 {
            let foreground = self.foreground_lookup(&id, SESSION_FOREGROUND_AGE).await;
            // Premier plan inconnu (pty-host sans inspection, Windows) : rien à comparer, accepté. Un
            // agent lancé par un enveloppeur (`node` d'un paquet npm, hors catalogue) est l'enfant direct
            // du premier plan ; l'enfant direct d'un agent du catalogue est un agent imbriqué.
            let ours = foreground.is_none_or(|(fg, def)| {
                fg == ev.agent_pid
                    || (def.is_none() && nyris_runtime::proc::parent_pid(ev.agent_pid) == Some(fg))
            });
            if !ours {
                self.mark_nested(&id, ev.agent_pid);
                return Ok(Accepted::NotForeground);
            }
            if ev.event == "SessionStart" {
                // Un nouvel agent au premier plan : d'éventuels pids imbriqués d'avant sont oubliés.
                let mut reception = self.reception.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(r) = reception.get_mut(&id) {
                    r.nested.clear();
                }
            }
        }
        // Les lignes écrites ne dépendent pas de l'ordre : rangées même pour un événement en retard.
        let lines = std::mem::take(&mut ev.lines);
        if !lines.is_empty() {
            self.store_lines(&id, &ev.agent, lines, now_ms);
        }
        let home = PathBuf::from(crate::terminals::home_dir());
        if !transcript_allowed(&ev.transcript_path, &home, &ev.config_dir) {
            ev.transcript_path.clear();
        }
        // Vérifié et appliqué sous le même verrou : deux hooks concurrents de la session ne s'appliquent
        // jamais dans le désordre.
        let mut reception = self.reception.lock().unwrap_or_else(|e| e.into_inner());
        // `StatusLine` (J6b) se lance à côté des hooks, hors de leur ordre : il n'y entre pas.
        if ev.event != "StatusLine" {
            let r = reception.entry(id.clone()).or_default();
            // Doublon (envoi expiré mais reçu, puis rejoué du dossier d'attente) : même empreinte.
            let print = fingerprint(&ev);
            let last = r
                .last_stamp
                .entry(ev.session_id.clone())
                .or_insert((i64::MIN, Vec::new()));
            if ev.stamp_ms < last.0 || (ev.stamp_ms == last.0 && last.1.contains(&print)) {
                return Ok(Accepted::Stale);
            }
            if ev.stamp_ms > last.0 {
                *last = (ev.stamp_ms, Vec::new());
            }
            last.1.push(print);
            // Sessions gardées par terminal : les plus récentes.
            if r.last_stamp.len() > SESSIONS_KEPT {
                let oldest = r
                    .last_stamp
                    .iter()
                    .min_by_key(|(_, (stamp, _))| *stamp)
                    .map(|(k, _)| k.clone());
                if let Some(oldest) = oldest {
                    r.last_stamp.remove(&oldest);
                }
            }
        }
        if ev.event == "StatusLine" && ev.agent == "claude" {
            self.note_claude_version(&ev.version);
        }
        // Session (J6b) : seulement d'un événement appliqué, jamais d'un jeté.
        let session = self.on_session_event(&id, &ev, now_ms);
        self.apply(ev, now_ms, session);
        drop(reception);
        Ok(Accepted::Applied)
    }

    /// `ev` (`StatusLine`) nomme une autre session que la courante de `id` : il en ouvrirait une.
    fn statusline_switches(&self, id: &str, ev: &v1::AgentHookEvent) -> bool {
        if ev.session_id.is_empty() {
            return false;
        }
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        match db.session_current(id) {
            Ok(current) => current.is_none_or(|c| c.session_id != ev.session_id),
            Err(e) => {
                tracing::warn!(error = %e, terminal = id, "base : session d'agent");
                true
            }
        }
    }

    fn is_nested(&self, id: &str, pid: u32) -> bool {
        let reception = self.reception.lock().unwrap_or_else(|e| e.into_inner());
        pid != 0 && reception.get(id).is_some_and(|r| r.nested.contains(&pid))
    }

    fn mark_nested(&self, id: &str, pid: u32) {
        let mut reception = self.reception.lock().unwrap_or_else(|e| e.into_inner());
        reception
            .entry(id.to_owned())
            .or_default()
            .nested
            .insert(pid);
    }

    /// Lignes écrites par un agent : relativisées contre le dossier de l'espace du terminal (hors espace,
    /// ou chemin hors du dossier : jetées), puis rangées.
    fn store_lines(&self, id: &str, agent: &str, lines: Vec<v1::LineHashes>, now_ms: i64) {
        let Some(ws) = self.terminals.workspace_of(id) else {
            return;
        };
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        let root = match db.workspace(&ws) {
            Ok(Some(row)) => PathBuf::from(row.path),
            _ => return,
        };
        for l in lines {
            let Some(rel) = relative_to(&l.path, &root) else {
                continue;
            };
            if let Err(e) = db.agent_lines_add(&ws, &rel, &l.hashes, agent, now_ms) {
                tracing::warn!(error = %e, "base : lignes d'agent");
            }
        }
    }

    /// Oublie tout d'un terminal sorti (ou de son processus perdu) : état et bandeau (publiés s'il y en
    /// avait), réception, premier plan.
    pub(crate) fn forget_terminal(&self, id: &str) {
        self.reception
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id);
        self.foreground.drop_terminal(id);
        self.forget_live_session(id);
        self.forget_launch(id);
        let banner = self
            .banners
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id)
            .is_some();
        let tracked = self
            .trackers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id)
            .is_some();
        if banner || tracked {
            self.mark_changed(id);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::sync::Arc;

    use super::*;

    const T: &str = "01890a5d-ac96-774b-bcce-b302099a8057";
    const NOW: i64 = 10_000_000_000;

    /// Agents avec le terminal `T` vivant, son jeton `[7; 16]` en base.
    fn agents(dir: &Path) -> Arc<Agents> {
        let agents = crate::agents::tests::bare(dir);
        crate::terminals::tests::add_live(&agents.terminals, T);
        let db = agents.db.lock().unwrap();
        db.terminal_insert(T, "/tmp", false).unwrap();
        db.agent_token_set(T, &crate::agents::token::hash(&[7; 16]))
            .unwrap();
        drop(db);
        agents
    }

    fn ev(event: &str, stamp_ms: i64) -> v1::AgentHookEvent {
        v1::AgentHookEvent {
            terminal_id: T.into(),
            token: vec![7; 16],
            agent: "claude".into(),
            event: event.into(),
            session_id: "s".into(),
            stamp_ms,
            ..Default::default()
        }
    }

    fn last(agents: &Agents) -> Option<String> {
        let last = agents.last_event.lock().unwrap();
        last.get(T).map(|e| e.event.clone())
    }

    #[tokio::test]
    async fn token_and_terminal_checked() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        let mut bad = ev("Stop", NOW);
        bad.token = vec![8; 16];
        let e = agents.accept(bad, NOW).await.unwrap_err();
        assert_eq!(e.code, "bad_agent_token");
        let mut other = ev("Stop", NOW);
        other.terminal_id = "01890a5d-ac96-774b-bcce-b302099a8058".into();
        let e = agents.accept(other, NOW).await.unwrap_err();
        assert_eq!(e.code, "not_an_agent_terminal");
        assert_eq!(
            agents.accept(ev("Stop", NOW), NOW).await.unwrap(),
            Accepted::Applied
        );
    }

    /// `PermissionRequest` à t=10 puis `PreToolUse` (asynchrone, en retard) à t=9 : le second est jeté.
    #[tokio::test]
    async fn stale_event_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        let a = agents.accept(ev("PermissionRequest", NOW + 10), NOW).await;
        assert_eq!(a.unwrap(), Accepted::Applied);
        let b = agents.accept(ev("PreToolUse", NOW + 9), NOW).await;
        assert_eq!(b.unwrap(), Accepted::Stale);
        assert_eq!(last(&agents).as_deref(), Some("PermissionRequest"));
        // Une autre session a son propre ordre.
        let mut other = ev("PreToolUse", NOW + 1);
        other.session_id = "autre".into();
        assert_eq!(agents.accept(other, NOW).await.unwrap(), Accepted::Applied);
    }

    /// `SessionStart` d'un pid qui n'est pas le premier plan (`claude -p` lancé par l'outil Bash) :
    /// ignoré, ses autres événements aussi ; la session du terminal ne change pas.
    #[tokio::test]
    async fn nested_agent_session_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        let fg = |_: String| async { Some((100, "claude".to_owned())) };
        agents.foreground.refresh(fg, T).await;
        let mut ours = ev("SessionStart", NOW);
        ours.agent_pid = 100;
        assert_eq!(agents.accept(ours, NOW).await.unwrap(), Accepted::Applied);
        let mut nested = ev("SessionStart", NOW + 1);
        nested.agent_pid = 200;
        nested.session_id = "enfant".into();
        assert_eq!(
            agents.accept(nested, NOW).await.unwrap(),
            Accepted::NotForeground
        );
        let mut follow = ev("Stop", NOW + 2);
        follow.agent_pid = 200;
        follow.session_id = "enfant".into();
        assert_eq!(
            agents.accept(follow, NOW).await.unwrap(),
            Accepted::NotForeground
        );
        assert_eq!(last(&agents).as_deref(), Some("SessionStart"));
    }

    /// `StatusLine` d'une autre session pendant qu'un autre programme (`node`, hors catalogue) est au
    /// premier plan : refusé, la session courante inchangée ; avec `claude` au premier plan : la nouvelle
    /// session s'ouvre. Celui de la session courante passe toujours.
    #[tokio::test]
    async fn statusline_switch_needs_foreground() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        let current = |agents: &Agents| {
            let db = agents.db.lock().unwrap();
            db.session_current(T).unwrap().map(|c| c.session_id)
        };
        let fg = |_: String| async { Some((100, "claude".to_owned())) };
        agents.foreground.refresh(fg, T).await;
        let mut start = ev("SessionStart", NOW);
        start.agent_pid = 100;
        start.session_id = "a".into();
        assert_eq!(agents.accept(start, NOW).await.unwrap(), Accepted::Applied);
        let fg = |_: String| async { Some((300, "node".to_owned())) };
        agents.foreground.refresh(fg, T).await;
        let mut other = ev("StatusLine", NOW + 1);
        other.session_id = "b".into();
        assert_eq!(
            agents.accept(other.clone(), NOW).await.unwrap(),
            Accepted::NotForeground
        );
        assert_eq!(current(&agents).as_deref(), Some("a"));
        let mut same = ev("StatusLine", NOW + 2);
        same.session_id = "a".into();
        assert_eq!(agents.accept(same, NOW).await.unwrap(), Accepted::Applied);
        let fg = |_: String| async { Some((100, "claude".to_owned())) };
        agents.foreground.refresh(fg, T).await;
        assert_eq!(agents.accept(other, NOW).await.unwrap(), Accepted::Applied);
        assert_eq!(current(&agents).as_deref(), Some("b"));
    }

    /// Un `SessionStart` ou un `SessionEnd` refusé (`NotForeground`) ne touche pas la session courante.
    #[tokio::test]
    async fn not_foreground_leaves_session() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        let fg = |_: String| async { Some((100, "claude".to_owned())) };
        agents.foreground.refresh(fg, T).await;
        let mut start = ev("SessionStart", NOW);
        start.agent_pid = 100;
        start.session_id = "a".into();
        agents.accept(start, NOW).await.unwrap();
        let before = agents.db.lock().unwrap().session_current(T).unwrap();
        let mut nested = ev("SessionStart", NOW + 1);
        nested.agent_pid = 200;
        nested.session_id = "enfant".into();
        let mut end = ev("SessionEnd", NOW + 2);
        end.agent_pid = 200;
        end.session_id = "a".into();
        end.reason = "logout".into();
        for e in [nested, end] {
            assert_eq!(
                agents.accept(e, NOW).await.unwrap(),
                Accepted::NotForeground
            );
        }
        let after = agents.db.lock().unwrap().session_current(T).unwrap();
        assert_eq!(after, before);
        assert!(after.is_some());
    }

    /// Agent enfant direct du premier plan (ici : le test, enfant de son parent) : accepté sous un
    /// enveloppeur hors catalogue (`node` d'npm), imbriqué sous un agent du catalogue (`claude`).
    #[tokio::test]
    async fn direct_child_accepted_only_under_a_wrapper() {
        let me = std::process::id();
        let Some(parent) = nyris_runtime::proc::parent_pid(me) else {
            return;
        };
        for (name, want) in [
            ("node", Accepted::Applied),
            ("claude", Accepted::NotForeground),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let agents = agents(dir.path());
            let fg = move |_: String| async move { Some((parent, name.to_owned())) };
            agents.foreground.refresh(fg, T).await;
            let mut start = ev("SessionStart", NOW);
            start.agent_pid = me;
            assert_eq!(agents.accept(start, NOW).await.unwrap(), want, "{name}");
        }
    }

    #[tokio::test]
    async fn transcript_outside_config_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        let mut e = ev("SessionStart", NOW);
        e.transcript_path = "/etc/passwd".into();
        agents.accept(e, NOW).await.unwrap();
        let kept = agents.last_event.lock().unwrap()[T].transcript_path.clone();
        assert_eq!(kept, "");
    }

    /// Daté de plus d'une minute dans l'avenir : ignoré, la suite de la session reste acceptée.
    #[tokio::test]
    async fn future_events_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        let ahead = ev("Stop", NOW + 2 * 60 * 1000);
        assert_eq!(agents.accept(ahead, NOW).await.unwrap(), Accepted::Ignored);
        let next = ev("UserPromptSubmit", NOW);
        assert_eq!(agents.accept(next, NOW).await.unwrap(), Accepted::Applied);
    }

    /// `StatusLine` arrivé avant un hook plus ancien de la session ne le fait pas jeter.
    #[tokio::test]
    async fn status_line_outside_order() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        let line = ev("StatusLine", NOW + 10);
        assert_eq!(agents.accept(line, NOW).await.unwrap(), Accepted::Applied);
        let prompt = ev("UserPromptSubmit", NOW + 9);
        assert_eq!(agents.accept(prompt, NOW).await.unwrap(), Accepted::Applied);
    }

    #[tokio::test]
    async fn old_events_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        let old = ev("Stop", NOW - 25 * 60 * 60 * 1000);
        assert_eq!(agents.accept(old, NOW).await.unwrap(), Accepted::Ignored);
        assert_eq!(last(&agents), None);
    }

    /// Lignes d'un terminal d'espace : chemin dans l'espace rangé relatif, `/etc/passwd` jeté.
    #[tokio::test]
    async fn lines_relativized() {
        use crate::db::{GroupRow, WorkspaceRow};
        let dir = tempfile::tempdir().unwrap();
        let agents = agents(dir.path());
        let root = dir.path().join("espace");
        {
            let db = agents.db.lock().unwrap();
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
                path: root.display().to_string(),
                kind: "folder".into(),
                instance_id: "w-i".into(),
                origin: "nyris".into(),
                ..Default::default()
            })
            .unwrap();
        }
        crate::terminals::tests::set_workspace(&agents.terminals, T, "w");
        let mut e = ev("PostToolUse", NOW);
        e.lines = vec![
            v1::LineHashes {
                path: root.join("src/a.rs").display().to_string(),
                hashes: vec![1, 2],
            },
            v1::LineHashes {
                path: "/etc/passwd".into(),
                hashes: vec![3],
            },
        ];
        agents.accept(e, NOW).await.unwrap();
        let db = agents.db.lock().unwrap();
        let rows = db.agent_lines_of("w").unwrap();
        assert_eq!(rows, vec![("src/a.rs".to_owned(), 2)]);
    }

    #[test]
    fn transcript_rules() {
        let home = Path::new("/home/u");
        assert!(transcript_allowed(
            "/home/u/.claude/projects/x/s.jsonl",
            home,
            ""
        ));
        assert!(transcript_allowed(
            "/home/u/.codex/sessions/s.jsonl",
            home,
            ""
        ));
        assert!(!transcript_allowed("/etc/passwd", home, ""));
        assert!(!transcript_allowed("/home/u/.claude/../.ssh/id", home, ""));
        assert!(!transcript_allowed("relatif/s.jsonl", home, ""));
        assert!(transcript_allowed(
            "/home/u/comptes/a/s.jsonl",
            home,
            "/home/u/comptes/a"
        ));
        // Un dossier de configuration hors du dossier personnel n'ouvre rien.
        assert!(!transcript_allowed("/etc/x", home, "/etc"));
        assert!(!transcript_allowed("/home/u/x", home, "/home/u"));
    }

    #[test]
    fn relative_paths() {
        let root = Path::new("/w/espace");
        assert_eq!(
            relative_to("/w/espace/src/a.rs", root).as_deref(),
            Some("src/a.rs")
        );
        assert_eq!(
            relative_to("/w/espace/./b/../a.rs", root).as_deref(),
            Some("a.rs")
        );
        assert_eq!(relative_to("/etc/passwd", root), None);
        assert_eq!(relative_to("/w/espace/../x", root), None);
        assert_eq!(relative_to("/w/espace", root), None);
        assert_eq!(relative_to("src/a.rs", root), None);
    }
}
