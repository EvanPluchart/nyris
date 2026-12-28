//! Machine d'état de l'agent d'un terminal (J6a, spec §5.4) : quatre sources, de la plus forte à la plus
//! faible — hooks, OSC 7501, titre, processus au premier plan.
//!
//! Règles reprises d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`) :
//! `src/main/agent-hooks/server/server-claude-status-rules.ts` (événements → états, ramenés à cinq),
//! `src/main/agent-hooks/server/program-status/hook-precedence.ts` (un hook muet depuis 2 min cède à OSC
//! 7501 sur un état que le programme a quitté), `src/shared/agent-status/title/agent-title-status.ts`
//! (glyphe tournant braille = travaille, `✳` = au repos).

use nyris_protocol::v1;
use nyris_runtime::agents::{AgentDef, find};

use super::status_osc::{StatusReport, clean_notice, report_to_state};

/// Silence des hooks au-delà duquel OSC 7501 reprend la main (`HOOK_SILENCE_BEFORE_PROGRAM_STATUS_FALLBACK_MS`).
pub(crate) const HOOK_SILENCE_MS: i64 = 2 * 60 * 1000;
/// Ligne d'état et notice, en caractères.
const LINE_MAX: usize = 256;

/// Ce qui fait bouger l'état d'un terminal.
#[derive(Debug)]
pub(crate) enum Input {
    Hook(Box<v1::AgentHookEvent>),
    /// Rapport 7501 racine d'un agent du catalogue au premier plan (`def`).
    Status(StatusReport, &'static AgentDef),
    /// Titre du terminal (OSC 0/2).
    Title(String),
    /// OSC 9 ou 777 (titre éventuel, texte), déjà nettoyés.
    Notify(Option<String>, String),
    /// Processus au premier plan : un agent du catalogue, ou rien.
    Foreground(Option<&'static AgentDef>),
    /// OSC 133 A, la sonde disant le shell revenu au premier plan.
    Prompt,
    /// Un client montre le terminal à l'écran (J6c, `AgentSeen`) : un `done` non vu devient `idle`, vu.
    Seen,
}

/// État venu d'une source, et quand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seen {
    status: v1::AgentStatus,
    kind: v1::BlockKind,
    at: i64,
}

/// État de l'agent d'un terminal.
#[derive(Debug, Default)]
pub(crate) struct Tracker {
    agent: Option<&'static str>,
    hook: Option<Seen>,
    /// Dernier événement de hook, même sans changement d'état (silence des hooks).
    hook_at: Option<i64>,
    osc: Option<Seen>,
    title_state: Option<Seen>,
    /// Le processus au premier plan est un agent du catalogue.
    process: bool,
    session_id: String,
    session_title: String,
    line: String,
    notice: String,
    subagents: u32,
    seen: bool,
    /// Heure (`Seen::at`) du dernier `done` vu (J6c) : un `done` de cette heure ou d'avant se rend `idle`.
    seen_at: Option<i64>,
    since_ms: i64,
    /// Dernier état rendu (source comprise), pour dire s'il a changé.
    last: Option<v1::AgentState>,
    /// Un `done` non vu gardé à l'invite : le prochain agent au premier plan repart de rien.
    kept_done: bool,
    /// Raison du dernier `SessionEnd` (la clôture de la session est J6b).
    pub(crate) last_session_end_reason: String,
}

/// État d'un événement de hook (spec §5.4) ; `None` : l'événement ne change pas l'état.
fn hook_state(ev: &v1::AgentHookEvent, seen: bool) -> Option<(v1::AgentStatus, v1::BlockKind)> {
    use v1::{AgentStatus as S, BlockKind as K};
    Some(match ev.event.as_str() {
        "SessionStart" | "Interrupt" | "SessionEnd" => (S::Idle, K::None),
        "UserPromptSubmit" | "PreToolUse" | "PostToolUse" | "PostToolUseFailure"
        | "SubagentStart" | "PostToolBatch" | "ElicitationResult" | "PreCompact"
        | "PreModelRequest" | "PostModelRequest" => (S::Working, K::None),
        "PermissionRequest" => (S::Blocked, K::Permission),
        "Elicitation" => (S::Blocked, K::Question),
        "Notification" => match ev.notification_type.as_str() {
            "permission_prompt" => (S::Blocked, K::Permission),
            "elicitation_dialog" => (S::Blocked, K::Question),
            "idle_prompt" if seen => (S::Idle, K::None),
            "idle_prompt" => (S::Done, K::None),
            _ => return None,
        },
        "Stop" | "PostCompact" => (S::Done, K::None),
        "StopFailure" => (S::Error, K::None),
        _ => return None,
    })
}

/// État d'un titre d'agent : glyphe tournant braille (`⠁`–`⣿`) en tête = travaille, `✳` = au repos.
pub(crate) fn title_state(title: &str) -> Option<v1::AgentStatus> {
    match title.trim_start().chars().next()? {
        '\u{2801}'..='\u{28ff}' => Some(v1::AgentStatus::Working),
        '\u{2733}' => Some(v1::AgentStatus::Idle),
        _ => None,
    }
}

impl Tracker {
    /// Applique `input` ; vrai si l'état rendu a changé.
    pub(crate) fn step(&mut self, input: Input, now_ms: i64) -> bool {
        match input {
            Input::Hook(ev) => self.hook(&ev, now_ms),
            Input::Status(r, def) => {
                // L'agent est celui du premier plan : `app=` ne le renomme pas en un autre.
                self.agent = Some(def.id);
                self.process = true;
                let next = report_to_state(&r);
                // Le même état répété garde son heure d'entrée : seul un changement compte pour le repli.
                let same = self.osc.map(|o| (o.status, o.kind)) == next;
                if !same {
                    self.osc = next.map(|(status, kind)| Seen {
                        status,
                        kind,
                        at: now_ms,
                    });
                }
                if let Some(msg) = r.msg {
                    self.line = clean_notice(&msg, LINE_MAX);
                }
            }
            Input::Title(title) => {
                self.title_state = title_state(&title).map(|status| Seen {
                    status,
                    kind: v1::BlockKind::None,
                    at: now_ms,
                });
            }
            Input::Notify(title, body) => {
                let text = match title {
                    Some(t) if !body.is_empty() => format!("{t} : {body}"),
                    Some(t) => t,
                    None => body,
                };
                let text = clean_notice(&text, LINE_MAX);
                // Au nom de l'agent seulement s'il est au premier plan ; sinon une notification du terminal.
                if self.agent.is_some() && self.process {
                    self.line = text;
                } else {
                    self.notice = text;
                }
            }
            Input::Foreground(Some(def)) => {
                if self.kept_done || self.agent.is_some_and(|a| a != def.id) {
                    // Un autre agent a pris le premier plan : rien de l'ancien ne vaut pour lui.
                    self.clear(false);
                }
                self.agent = Some(def.id);
                self.process = true;
            }
            // Plus d'agent au premier plan : l'état s'efface, sauf tant que les hooks parlent (un agent
            // lancé par un enveloppeur, `node`, n'est pas reconnu à son nom).
            Input::Foreground(None) => {
                let hooks_live = self.hook_at.is_some_and(|at| now_ms - at < HOOK_SILENCE_MS);
                if !hooks_live {
                    self.clear(true);
                }
            }
            Input::Prompt => self.clear(true),
            Input::Seen => self.see(now_ms),
        }
        self.refresh(now_ms)
    }

    fn hook(&mut self, ev: &v1::AgentHookEvent, now_ms: i64) {
        self.kept_done = false;
        if let Some(def) = find(&ev.agent) {
            self.agent = Some(def.id);
        }
        // `statusLine` (toutes les 15 s) ne dit rien de l'état : il ne retient ni le repli sur OSC 7501
        // après 2 min de silence des hooks, ni l'effacement à la sortie de l'agent.
        if ev.event != "StatusLine" {
            self.hook_at = Some(now_ms);
        }
        if !ev.session_id.is_empty() && ev.event != "StatusLine" {
            if ev.session_id != self.session_id {
                self.session_title.clear();
            }
            self.session_id.clone_from(&ev.session_id);
        }
        if !ev.session_title.is_empty() {
            self.session_title = clean_notice(&ev.session_title, LINE_MAX);
        }
        match ev.event.as_str() {
            "SubagentStart" => self.subagents += 1,
            "SubagentStop" => self.subagents = self.subagents.saturating_sub(1),
            "SessionStart" | "SessionEnd" => self.subagents = 0,
            _ => {}
        }
        if ev.event == "SessionEnd" {
            self.last_session_end_reason.clone_from(&ev.reason);
        }
        if !ev.message.is_empty() {
            self.line = clean_notice(&ev.message, LINE_MAX);
        }
        // `PreToolUse` est asynchrone et peut arriver après le `PermissionRequest` de la même commande, au
        // même `stamp_ms` ou plus tard : il ne lève pas un `blocked`. `PostToolUse`, `PostToolBatch`,
        // `ElicitationResult`, `UserPromptSubmit`, `Stop`, `Interrupt` et `SessionEnd` le lèvent.
        let keep_blocked = ev.event == "PreToolUse"
            && self
                .hook
                .is_some_and(|h| h.status == v1::AgentStatus::Blocked);
        if let Some((status, kind)) = hook_state(ev, self.seen).filter(|_| !keep_blocked) {
            if status == v1::AgentStatus::Working {
                self.line.clear();
            }
            self.hook = Some(Seen {
                status,
                kind,
                at: now_ms,
            });
        }
    }

    /// `done` non vu montré à l'écran : vu, rendu `idle` (spec §5.4 « Vu »). Les sources ne sont pas
    /// réécrites : `seen_at` retient l'heure du `done` vu, et seul un `done` plus récent (un nouveau tour)
    /// redevient « non vu » ; un rapport 7501 `done` répété reste vu. Un `done` gardé après le départ de
    /// l'agent s'efface tout à fait : il n'attendait plus que d'être vu. Tout autre état : rien.
    /// Renvoi à J6b : quand `resumed_at` (« relancé ») sera rempli, `AgentSeen` devra l'effacer aussi,
    /// quel que soit l'état (l'app l'envoie déjà pour un terminal relancé montré).
    fn see(&mut self, now_ms: i64) {
        let unseen_done = self
            .last
            .as_ref()
            .is_some_and(|s| s.status == v1::AgentStatus::Done as i32 && !s.seen);
        if !unseen_done {
            return;
        }
        if self.kept_done {
            self.clear(false);
            return;
        }
        if let Some((s, _)) = self.effective(now_ms)
            && s.status == v1::AgentStatus::Done
        {
            self.seen_at = Some(s.at);
        }
    }

    /// Fin de l'état (invite revenue, agent parti) : tout s'efface, sauf un `done` non vu si `keep_done`.
    fn clear(&mut self, keep_done: bool) {
        let done = self
            .last
            .as_ref()
            .is_some_and(|s| s.status == v1::AgentStatus::Done as i32 && !s.seen);
        let (agent, session, title) = (
            self.agent,
            std::mem::take(&mut self.session_id),
            std::mem::take(&mut self.session_title),
        );
        let notice = std::mem::take(&mut self.notice);
        let since = self.since_ms;
        let last = self.last.take();
        *self = Tracker {
            notice,
            last,
            ..Tracker::default()
        };
        if keep_done && done {
            self.agent = agent;
            self.session_id = session;
            self.session_title = title;
            self.hook = Some(Seen {
                status: v1::AgentStatus::Done,
                kind: v1::BlockKind::None,
                at: since,
            });
            self.since_ms = since;
            self.kept_done = true;
        }
    }

    /// État effectif et sa source, selon la précédence.
    fn effective(&self, now_ms: i64) -> Option<(Seen, v1::StateSource)> {
        use v1::StateSource as Src;
        if let Some(hook) = self.hook {
            let silent = self.hook_at.is_none_or(|at| now_ms - at >= HOOK_SILENCE_MS);
            // Le programme a quitté l'état des hooks, qui se taisent depuis 2 min : OSC 7501 le dit.
            if let Some(osc) = self.osc
                && silent
                && osc.at > hook.at
                && osc.status != hook.status
            {
                return Some((osc, Src::Osc));
            }
            return Some((hook, Src::Hook));
        }
        if let Some(osc) = self.osc {
            return Some((osc, Src::Osc));
        }
        if let Some(title) = self.title_state
            && self.agent.is_some()
        {
            return Some((title, Src::Title));
        }
        self.process.then_some((
            Seen {
                status: v1::AgentStatus::Idle,
                kind: v1::BlockKind::None,
                at: 0,
            },
            Src::Process,
        ))
    }

    /// Recalcule l'état rendu ; vrai s'il a changé.
    fn refresh(&mut self, now_ms: i64) -> bool {
        let next = self.compute(now_ms);
        let changed = next != self.last;
        self.last = next;
        changed
    }

    fn compute(&mut self, now_ms: i64) -> Option<v1::AgentState> {
        let Some(agent) = self.agent else {
            return (!self.notice.is_empty()).then(|| v1::AgentState {
                notice: self.notice.clone(),
                ..Default::default()
            });
        };
        let (mut seen, source) = self.effective(now_ms)?;
        // Un `done` déjà vu (J6c) : `idle`, vu.
        let masked =
            seen.status == v1::AgentStatus::Done && self.seen_at.is_some_and(|at| seen.at <= at);
        if masked {
            seen.status = v1::AgentStatus::Idle;
        }
        let previous = self.last.as_ref().map(|s| s.status);
        if previous != Some(seen.status as i32) {
            self.since_ms = now_ms;
            // « Vu » ne vaut que pour le tour vu : tout autre changement d'état le remet à faux.
            self.seen = masked;
        }
        Some(v1::AgentState {
            agent: agent.to_owned(),
            status: seen.status as i32,
            kind: seen.kind as i32,
            line: self.line.clone(),
            session_id: self.session_id.clone(),
            title: self.session_title.clone(),
            resumed_at: 0,
            seen: self.seen,
            source: source as i32,
            subagents: self.subagents,
            since_ms: self.since_ms,
            notice: self.notice.clone(),
        })
    }

    /// État rendu ; `None` : ni agent ni notification.
    pub(crate) fn state(&self) -> Option<v1::AgentState> {
        self.last.clone()
    }

    /// Un hook se tait depuis `HOOK_SILENCE_MS` : l'état peut changer sans entrée (repli sur 7501).
    pub(crate) fn tick(&mut self, now_ms: i64) -> bool {
        self.refresh(now_ms)
    }
}

#[cfg(test)]
mod tests {
    use v1::{AgentStatus as S, BlockKind as K};

    use super::*;

    fn hook(event: &str) -> Input {
        hook_with(event, "")
    }

    fn hook_with(event: &str, notification: &str) -> Input {
        Input::Hook(Box::new(v1::AgentHookEvent {
            agent: "claude".into(),
            event: event.into(),
            session_id: "s".into(),
            notification_type: notification.into(),
            ..Default::default()
        }))
    }

    fn status(t: &Tracker) -> Option<(S, K)> {
        t.state().map(|s| (s.status(), s.kind()))
    }

    fn osc(state: &str, kind: Option<&str>) -> Input {
        let r = StatusReport {
            state: state.into(),
            kind: kind.map(str::to_owned),
            ..Default::default()
        };
        Input::Status(r, find("claude").unwrap())
    }

    /// Une ligne par ligne de la table §5.4.
    #[test]
    fn hook_table() {
        let cases: &[(&str, &str, S, K)] = &[
            ("SessionStart", "", S::Idle, K::None),
            ("UserPromptSubmit", "", S::Working, K::None),
            ("PreToolUse", "", S::Working, K::None),
            ("PostToolUse", "", S::Working, K::None),
            ("SubagentStart", "", S::Working, K::None),
            ("PermissionRequest", "", S::Blocked, K::Permission),
            ("PostToolBatch", "", S::Working, K::None),
            (
                "Notification",
                "permission_prompt",
                S::Blocked,
                K::Permission,
            ),
            ("Elicitation", "", S::Blocked, K::Question),
            ("ElicitationResult", "", S::Working, K::None),
            ("Notification", "idle_prompt", S::Done, K::None),
            ("UserPromptSubmit", "", S::Working, K::None),
            ("Stop", "", S::Done, K::None),
            ("UserPromptSubmit", "", S::Working, K::None),
            ("PostCompact", "", S::Done, K::None),
            ("StopFailure", "", S::Error, K::None),
            ("Interrupt", "", S::Idle, K::None),
            ("PreCompact", "", S::Working, K::None),
            ("SessionEnd", "", S::Idle, K::None),
        ];
        let mut t = Tracker::default();
        for (i, (event, note, want, kind)) in cases.iter().enumerate() {
            t.step(hook_with(event, note), i as i64);
            assert_eq!(status(&t), Some((*want, *kind)), "{event} {note}");
            assert_eq!(t.state().unwrap().source(), v1::StateSource::Hook);
        }
        // `PostToolBatch` libère un `blocked` (Claude a refusé lui-même).
        t.step(hook("PermissionRequest"), 100);
        t.step(hook("PostToolBatch"), 101);
        assert_eq!(status(&t), Some((S::Working, K::None)));
        // Agents secondaires comptés.
        t.step(hook("SubagentStart"), 102);
        t.step(hook("SubagentStart"), 103);
        t.step(hook("SubagentStop"), 104);
        assert_eq!(t.state().unwrap().subagents, 1);
        assert_eq!(t.state().unwrap().agent, "claude");
    }

    /// `PreToolUse` reçu après le `PermissionRequest` de la même commande (même horodatage ou plus tard) :
    /// reste `blocked` ; `PostToolUse` (outil approuvé) le lève, comme `Stop` ou `UserPromptSubmit`.
    #[test]
    fn pre_tool_use_keeps_blocked() {
        for lift in [
            "PostToolUse",
            "UserPromptSubmit",
            "Stop",
            "Interrupt",
            "SessionEnd",
        ] {
            let mut t = Tracker::default();
            t.step(hook("UserPromptSubmit"), 0);
            t.step(hook("PermissionRequest"), 10);
            t.step(hook("PreToolUse"), 10);
            assert_eq!(status(&t), Some((S::Blocked, K::Permission)), "même ms");
            t.step(hook("PreToolUse"), 12);
            assert_eq!(status(&t), Some((S::Blocked, K::Permission)), "plus tard");
            t.step(hook(lift), 13);
            assert_ne!(status(&t).map(|s| s.0), Some(S::Blocked), "{lift}");
        }
        // Hors `blocked`, `PreToolUse` mène toujours à `working`.
        let mut t = Tracker::default();
        t.step(hook("Stop"), 0);
        t.step(hook("PreToolUse"), 1);
        assert_eq!(status(&t), Some((S::Working, K::None)));
    }

    /// `blocked` par hook puis rapport 7501 `working` : reste `blocked` ; après 2 min de silence des hooks
    /// et un rapport `working` : `working`.
    #[test]
    fn hooks_beat_osc() {
        let mut t = Tracker::default();
        t.step(hook("PermissionRequest"), 0);
        t.step(osc("working", None), 1_000);
        assert_eq!(status(&t), Some((S::Blocked, K::Permission)));
        assert!(t.step(osc("working", None), HOOK_SILENCE_MS + 1));
        assert_eq!(status(&t), Some((S::Working, K::None)));
        assert_eq!(t.state().unwrap().source(), v1::StateSource::Osc);
        // Un hook reparle : il reprend la main.
        t.step(hook("Stop"), HOOK_SILENCE_MS + 2);
        assert_eq!(status(&t), Some((S::Done, K::None)));
    }

    /// `StatusLine` ne compte pas comme un hook qui parle : après 2 min sans autre hook, un rapport 7501
    /// reprend la main.
    #[test]
    fn status_line_is_not_hook_activity() {
        let mut t = Tracker::default();
        t.step(hook("PermissionRequest"), 0);
        t.step(hook("StatusLine"), HOOK_SILENCE_MS);
        t.step(osc("working", None), HOOK_SILENCE_MS + 1);
        assert_eq!(status(&t), Some((S::Working, K::None)));
        assert_eq!(t.state().unwrap().source(), v1::StateSource::Osc);
    }

    /// `blocked` par hook, puis `working` répété par 7501 pendant plus de 2 min (Claude, question
    /// ouverte) : reste `blocked`.
    #[test]
    fn repeated_osc_does_not_override() {
        let mut t = Tracker::default();
        t.step(osc("working", None), 0);
        t.step(hook("PermissionRequest"), 10);
        for at in [1_000, 60_000, HOOK_SILENCE_MS + 100] {
            t.step(osc("working", None), at);
        }
        assert_eq!(status(&t), Some((S::Blocked, K::Permission)));
    }

    /// Plus d'agent au premier plan alors que les hooks parlent : l'état reste.
    #[test]
    fn hooks_survive_unknown_foreground() {
        let mut t = Tracker::default();
        t.step(hook("UserPromptSubmit"), 0);
        t.step(Input::Foreground(None), 1_000);
        assert_eq!(status(&t), Some((S::Working, K::None)));
        t.step(Input::Foreground(None), HOOK_SILENCE_MS + 1);
        assert_eq!(t.state(), None);
    }

    #[test]
    fn osc_alone_and_kinds() {
        let mut t = Tracker::default();
        t.step(osc("blocked", Some("auth")), 0);
        assert_eq!(status(&t), Some((S::Blocked, K::Auth)));
        t.step(osc("clear", None), 1);
        assert_eq!(status(&t), Some((S::Idle, K::None)), "processus seul");
        assert_eq!(t.state().unwrap().source(), v1::StateSource::Process);
    }

    #[test]
    fn title_only_without_other_sources() {
        let mut t = Tracker::default();
        // Sans agent reconnu, un titre ne dit rien.
        t.step(Input::Title("⠂ Claude".into()), 0);
        assert_eq!(t.state(), None);
        t.step(Input::Foreground(find("claude")), 1);
        assert_eq!(status(&t), Some((S::Working, K::None)));
        assert_eq!(t.state().unwrap().source(), v1::StateSource::Title);
        t.step(Input::Title("✳ Claude".into()), 2);
        assert_eq!(status(&t), Some((S::Idle, K::None)));
        // 7501 l'emporte sur le titre.
        t.step(osc("done", None), 3);
        assert_eq!(status(&t), Some((S::Done, K::None)));
        t.step(Input::Title("⠂ Claude".into()), 4);
        assert_eq!(status(&t), Some((S::Done, K::None)));
    }

    #[test]
    fn process_only_names_agent() {
        let mut t = Tracker::default();
        assert!(t.step(Input::Foreground(find("codex")), 0));
        let s = t.state().unwrap();
        assert_eq!(
            (s.agent.as_str(), s.status(), s.source()),
            ("codex", S::Idle, v1::StateSource::Process)
        );
        assert!(t.step(Input::Foreground(None), 1));
        assert_eq!(t.state(), None);
    }

    /// `Stop` puis l'invite revenue : `done` reste (non vu) ; la sortie du shell l'efface.
    #[test]
    fn done_kept_until_seen() {
        let mut t = Tracker::default();
        t.step(hook("UserPromptSubmit"), 0);
        t.step(hook("Stop"), 1);
        t.step(Input::Prompt, 2);
        let s = t.state().unwrap();
        assert_eq!(
            (s.status(), s.seen, s.session_id.as_str()),
            (S::Done, false, "s")
        );
        t.step(hook("UserPromptSubmit"), 3);
        assert_eq!(status(&t), Some((S::Working, K::None)));
        t.step(Input::Prompt, 4);
        assert_eq!(t.state(), None, "un état autre que done s'efface");
        // Un `done` gardé : le prochain agent au premier plan repart de rien.
        t.step(hook("Stop"), 5);
        t.step(Input::Prompt, 6);
        t.step(Input::Foreground(find("claude")), 7);
        assert_eq!(status(&t), Some((S::Idle, K::None)));
    }

    /// `Stop` puis vu : `idle`, `seen` ; un nouveau `Stop` redevient `done` non vu ; vu sur `working` : rien.
    #[test]
    fn seen_turns_done_idle() {
        let mut t = Tracker::default();
        t.step(hook("UserPromptSubmit"), 0);
        assert!(!t.step(Input::Seen, 1), "working reste working");
        assert_eq!(status(&t), Some((S::Working, K::None)));
        t.step(hook("Stop"), 2);
        assert!(t.step(Input::Seen, 3));
        let s = t.state().unwrap();
        assert_eq!((s.status(), s.seen), (S::Idle, true));
        assert!(!t.step(Input::Seen, 4), "déjà vu");
        // `idle_prompt` d'un tour vu : reste `idle`.
        t.step(hook_with("Notification", "idle_prompt"), 5);
        assert_eq!(status(&t), Some((S::Idle, K::None)));
        t.step(hook("UserPromptSubmit"), 6);
        t.step(hook("Stop"), 7);
        let s = t.state().unwrap();
        assert_eq!((s.status(), s.seen), (S::Done, false));
        // Le tour suivant n'est plus « vu ».
        t.step(hook("UserPromptSubmit"), 8);
        assert!(!t.state().unwrap().seen);
        // Par 7501 aussi ; un rapport `done` répété reste vu.
        let mut t = Tracker::default();
        t.step(osc("done", None), 0);
        assert!(t.step(Input::Seen, 1));
        assert_eq!(status(&t), Some((S::Idle, K::None)));
        assert!(!t.step(osc("done", None), 2));
        assert!(!t.step(osc("done", None), HOOK_SILENCE_MS + 3));
        let s = t.state().unwrap();
        assert_eq!((s.status(), s.seen), (S::Idle, true));
        t.step(osc("working", None), HOOK_SILENCE_MS + 4);
        t.step(osc("done", None), HOOK_SILENCE_MS + 5);
        let s = t.state().unwrap();
        assert_eq!((s.status(), s.seen), (S::Done, false));
    }

    /// Hooks muets depuis 2 min, `done` vu : un rapport 7501 `done` répété ne refait pas un `done` non vu.
    #[test]
    fn seen_survives_osc_repeat_after_silent_hooks() {
        let mut t = Tracker::default();
        t.step(osc("done", None), 0);
        t.step(hook("Stop"), 1);
        t.step(Input::Seen, 2);
        for at in [HOOK_SILENCE_MS + 10, HOOK_SILENCE_MS + 20] {
            t.step(osc("done", None), at);
            assert_eq!(status(&t), Some((S::Idle, K::None)));
        }
    }

    /// Un `done` gardé à l'invite, une fois vu, s'efface.
    #[test]
    fn seen_clears_kept_done() {
        let mut t = Tracker::default();
        t.step(hook("Stop"), 0);
        t.step(Input::Prompt, 1);
        assert_eq!(status(&t), Some((S::Done, K::None)));
        assert!(t.step(Input::Seen, 2));
        assert_eq!(t.state(), None);
    }

    #[test]
    fn notify_goes_to_line_or_notice() {
        let mut t = Tracker::default();
        t.step(Input::Notify(None, "construit".into()), 0);
        let s = t.state().unwrap();
        assert_eq!((s.agent.as_str(), s.notice.as_str()), ("", "construit"));
        t.step(Input::Foreground(find("claude")), 1);
        t.step(Input::Notify(Some("Claude".into()), "fini".into()), 2);
        assert_eq!(t.state().unwrap().line, "Claude : fini");
    }

    #[test]
    fn title_glyphs() {
        assert_eq!(title_state("⠋ travail"), Some(S::Working));
        assert_eq!(title_state("⣿"), Some(S::Working));
        assert_eq!(title_state("✳ Claude"), Some(S::Idle));
        assert_eq!(title_state("zsh"), None);
        assert_eq!(title_state("\u{2800}"), None, "blanc braille");
    }
}
