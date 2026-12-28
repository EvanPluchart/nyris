//! Pastille d'état des agents sur les onglets (J6a) : couleur, icône du motif et libellé lu d'un
//! `AgentState`, et le modèle `AgentStates` qui tient l'état de chaque terminal, relu par
//! `AgentStatesGet` à la connexion et à chaque `AgentChanged`.
//!
//! Ordre d'urgence des états d'un onglet à plusieurs panneaux repris d'Orca (MIT, « Copyright (c)
//! 2026 Lovecast Inc. », commit `aa011193`) : `AGENT_LIST_STATUS_RANK` de
//! `src/shared/agent-status/presentation/agent-list-status.ts` (besoin de vous, en échec,
//! travaille, fini, au repos). Valeurs seulement, code écrit pour Nyris.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Entity, Global, Hsla, SharedString, Task};
use gpui_kit::assets::IconName;
use nyris_protocol::v1;
use nyris_runtime::client::Connection;
use nyris_ui::NyrisTokens;

use crate::gpui_tokio::Tokio;

/// Ce que l'onglet montre de l'agent de son terminal.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Badge {
    pub color: Hsla,
    /// Seconde marque, qui ne repose pas sur la couleur : l'activité pour « travaille », le motif d'un
    /// `blocked`, ou un tour en échec.
    pub icon: Option<IconName>,
    /// Lu après le titre de l'onglet : « api, Claude travaille ».
    pub label: SharedString,
}

/// Nom de l'agent `id` au catalogue ; un identifiant inconnu (démon plus récent) se montre tel quel.
fn agent_name(id: &str) -> &str {
    nyris_runtime::agents::find(id).map_or(id, |def| def.name)
}

/// Pastille de `state` ; `None` sans agent reconnu (seulement un `notice`) ou sans état.
pub(crate) fn badge(state: &v1::AgentState, tokens: &NyrisTokens) -> Option<Badge> {
    if state.agent.is_empty() {
        return None;
    }
    let name = agent_name(&state.agent);
    let (color, icon, what) = match state.status() {
        v1::AgentStatus::Unspecified => return None,
        // Icône d'activité : jamais confondu avec le point non-lu ambre posé à côté.
        v1::AgentStatus::Working => (tokens.agent_working, Some(IconName::Activity), "travaille"),
        v1::AgentStatus::Blocked => match state.kind() {
            v1::BlockKind::Question => (
                tokens.agent_waiting,
                Some(IconName::CircleQuestionMark),
                "attend votre réponse",
            ),
            v1::BlockKind::Auth => (
                tokens.agent_waiting,
                Some(IconName::Key),
                "attend une connexion",
            ),
            // Motif absent : une permission, le cas le plus courant (Orca : `permission` par défaut).
            v1::BlockKind::Permission | v1::BlockKind::None => (
                tokens.agent_waiting,
                Some(IconName::Lock),
                "attend votre permission",
            ),
        },
        v1::AgentStatus::Done if !state.seen => (tokens.agent_done, None, "a fini"),
        v1::AgentStatus::Done | v1::AgentStatus::Idle => (tokens.agent_idle, None, "au repos"),
        v1::AgentStatus::Error => {
            return Some(Badge {
                color: tokens.agent_idle,
                icon: Some(IconName::TriangleAlert),
                label: format!("{name} : tour en échec").into(),
            });
        }
    };
    Some(Badge {
        color,
        icon,
        label: format!("{name} {what}").into(),
    })
}

/// Réglages d'attention du démon (J6c) : machine éveillée, notifications importées d'Orca. Lus par
/// `AttentionGet` à chaque connexion `agent.v1`, `held` suivi par `AwakeChanged` ; tout faux sinon.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct AttentionInfo {
    pub keep_awake: bool,
    pub held: bool,
    pub imported: v1::NotificationDefaults,
}

impl AttentionInfo {
    fn from_reply(a: v1::Attention) -> AttentionInfo {
        AttentionInfo {
            keep_awake: a.keep_awake,
            held: a.awake_held,
            imported: a.imported.unwrap_or_default(),
        }
    }
}

/// « Garder la machine éveillée pendant que les agents travaillent » (macOS) : réglage du démon basculé
/// (`AwakeSet`), réponse posée ; refus ou démon sans `agent.v1` : un toast.
#[cfg(target_os = "macos")]
pub(crate) fn toggle_keep_awake(cx: &mut App) {
    let Some(model) = AgentStates::global(cx) else {
        return;
    };
    let (conn, enabled) = {
        let m = model.read(cx);
        (m.conn(), !m.attention().keep_awake)
    };
    let Some(conn) = conn else {
        crate::menus::show_toast(
            gpui_kit::component::notification::Notification::warning(
                "Le démon ne gère pas encore les agents.",
            ),
            cx,
        );
        return;
    };
    let set = Tokio::spawn(cx, async move { conn.awake_set(enabled).await });
    cx.spawn(async move |cx| {
        let result = set.await;
        cx.update(|cx| match result {
            // « Tenu » ne vient que d'`AwakeChanged` : la réponse précède la réaction de l'éveil.
            Ok(Ok(a)) => model.update(cx, |m, cx| {
                let a = AttentionInfo {
                    held: m.attention().held,
                    ..AttentionInfo::from_reply(a)
                };
                m.set_attention(a, cx)
            }),
            Ok(Err(e)) => crate::menus::show_toast(
                gpui_kit::component::notification::Notification::error(e.to_string())
                    .title("Machine éveillée"),
                cx,
            ),
            Err(e) => tracing::warn!("machine éveillée : {e}"),
        });
    })
    .detach();
}

/// États des agents de l'app, par terminal ; vide si le démon n'annonce pas `agent.v1` ou hors
/// ligne. Une relecture en vol à la fois : un `AgentChanged` reçu pendant ce temps en demande une
/// seule autre, à la fin de celle-ci.
pub(crate) struct AgentStates {
    conn: Option<Arc<Connection>>,
    states: HashMap<String, v1::AgentState>,
    reading: Option<Task<()>>,
    again: bool,
    /// Réglages d'attention (J6c).
    attention: AttentionInfo,
    attention_read: Option<Task<()>>,
    /// Couples (terminal, `since_ms`) déjà annoncés « vus » (J6c, `attention::sync_seen`).
    seen_sent: HashSet<(String, i64)>,
    /// Espace de chaque terminal (J6c), relu par `TerminalList` quand un terminal inconnu paraît.
    spaces: HashMap<String, String>,
    /// Première relecture faite depuis la connexion (J6c : seules les transitions vues ensuite
    /// notifient).
    synced: bool,
}

struct AgentStatesHandle(Entity<AgentStates>);

impl Global for AgentStatesHandle {}

impl AgentStates {
    /// Le modèle de l'app, créé au premier appel.
    pub(crate) fn install(cx: &mut App) -> Entity<AgentStates> {
        if let Some(states) = Self::global(cx) {
            return states;
        }
        let states = cx.new(|_| AgentStates {
            conn: None,
            states: HashMap::new(),
            reading: None,
            again: false,
            attention: AttentionInfo::default(),
            attention_read: None,
            seen_sent: HashSet::new(),
            spaces: HashMap::new(),
            synced: false,
        });
        cx.set_global(AgentStatesHandle(states.clone()));
        states
    }

    /// Le modèle de l'app ; `None` avant `install` (tests sans liaison).
    pub(crate) fn global(cx: &App) -> Option<Entity<AgentStates>> {
        cx.try_global::<AgentStatesHandle>().map(|h| h.0.clone())
    }

    /// État de l'agent du terminal `id`.
    #[cfg(test)]
    pub(crate) fn get(&self, id: &str) -> Option<&v1::AgentState> {
        self.states.get(id)
    }

    /// État le plus urgent parmi les terminaux `ids` (les panneaux d'un onglet) qui ont un agent.
    pub(crate) fn most_urgent<'a>(
        &self,
        ids: impl IntoIterator<Item = &'a str>,
    ) -> Option<&v1::AgentState> {
        ids.into_iter()
            .filter_map(|id| self.states.get(id))
            .filter(|s| !s.agent.is_empty())
            .min_by_key(|s| crate::attention::model::rank(s))
    }

    /// Nouvelle connexion : relue si elle annonce `agent.v1` (états et réglages d'attention), sinon
    /// tout s'efface et rien n'est demandé.
    pub(crate) fn connected(&mut self, conn: Arc<Connection>, cx: &mut Context<Self>) {
        self.disconnected(cx);
        if conn.supports(nyris_protocol::CAP_AGENT) {
            self.conn = Some(conn);
            self.refresh(cx);
            self.read_attention(cx);
        }
    }

    /// Réglages d'attention (J6c).
    pub(crate) fn attention(&self) -> &AttentionInfo {
        &self.attention
    }

    /// Espace du terminal `id` (`""` : hors projet) ; `None` : inconnu.
    pub(crate) fn space_of(&self, terminal: &str) -> Option<&str> {
        self.spaces.get(terminal).map(String::as_str)
    }

    /// Table terminal → espace reprise d'un `TerminalList` (sonnerie d'un terminal sans agent).
    pub(crate) fn set_spaces(&mut self, list: Vec<v1::TerminalInfo>) {
        self.spaces = list
            .into_iter()
            .map(|t| (t.terminal_id, t.workspace_id))
            .collect();
    }

    /// Première relecture faite depuis la connexion (J6c : seules les transitions vues ensuite
    /// notifient).
    pub(crate) fn synced(&self) -> bool {
        self.synced
    }

    /// Tous les états, par terminal.
    pub(crate) fn states(&self) -> &HashMap<String, v1::AgentState> {
        &self.states
    }

    /// État de l'agent du terminal `id`.
    pub(crate) fn state(&self, id: &str) -> Option<&v1::AgentState> {
        self.states.get(id)
    }

    /// Marque l'état actuel de `id` annoncé « vu » ; faux s'il l'était déjà.
    pub(crate) fn mark_seen_sent(&mut self, id: &str) -> bool {
        let Some(since) = self.states.get(id).map(|s| s.since_ms) else {
            return false;
        };
        self.seen_sent.insert((id.to_owned(), since))
    }

    /// Connexion `agent.v1` en cours (écritures de J6c).
    pub(crate) fn conn(&self) -> Option<Arc<Connection>> {
        self.conn.clone()
    }

    /// `AttentionGet` ; un démon J6a qui ne la connaît pas : tout reste faux, sans bruit.
    fn read_attention(&mut self, cx: &mut Context<Self>) {
        let Some(conn) = self.conn.clone() else {
            return;
        };
        let read = {
            let conn = conn.clone();
            Tokio::spawn(cx, async move { conn.attention().await })
        };
        self.attention_read = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |me, cx| {
                if !me.conn.as_ref().is_some_and(|c| Arc::ptr_eq(c, &conn)) {
                    return;
                }
                match read {
                    Ok(Ok(a)) => me.set_attention(AttentionInfo::from_reply(a), cx),
                    Ok(Err(e)) => tracing::debug!("réglages d'attention : {e}"),
                    Err(e) => tracing::warn!("réglages d'attention : {e}"),
                }
            })
            .ok();
        }));
    }

    /// Réglages d'attention posés (réponse d'`AttentionGet` ou d'`AwakeSet`).
    pub(crate) fn set_attention(&mut self, a: AttentionInfo, cx: &mut Context<Self>) {
        if a != self.attention {
            self.attention = a;
            cx.notify();
        }
    }

    /// Connexion perdue : plus de pastille (un état gardé mentirait), relecture en vol lâchée.
    pub(crate) fn disconnected(&mut self, cx: &mut Context<Self>) {
        self.conn = None;
        self.reading = None;
        self.again = false;
        self.attention_read = None;
        self.seen_sent.clear();
        self.spaces.clear();
        // Les observateurs (notifications) apprennent la coupure même sans état à effacer.
        if std::mem::replace(&mut self.synced, false) {
            cx.notify();
        }
        if self.attention != AttentionInfo::default() {
            self.attention = AttentionInfo::default();
            cx.notify();
        }
        if !self.states.is_empty() {
            self.states.clear();
            cx.notify();
        }
    }

    /// `AgentChanged` relu, `AwakeChanged` suivi ; tout autre événement ignoré.
    pub(crate) fn on_event(&mut self, event: &v1::Event, cx: &mut Context<Self>) {
        match &event.kind {
            Some(v1::event::Kind::AgentChanged(_)) => self.refresh(cx),
            Some(v1::event::Kind::AwakeChanged(a)) => {
                let a = AttentionInfo {
                    held: a.held,
                    ..self.attention.clone()
                };
                self.set_attention(a, cx);
            }
            _ => {}
        }
    }

    /// Relecture de tous les états (`AgentStatesGet`).
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(conn) = self.conn.clone() else {
            return;
        };
        if self.reading.is_some() {
            self.again = true;
            return;
        }
        // Un terminal dont l'espace est inconnu : `TerminalList` (qui porte `workspace_id`) relu aussi.
        let known: HashSet<String> = self.spaces.keys().cloned().collect();
        let read = {
            let conn = conn.clone();
            Tokio::spawn(cx, async move {
                let items = conn.agent_states().await?;
                // Un échec garde la table précédente : les états, eux, passent.
                let list = if items.iter().any(|t| !known.contains(&t.terminal_id)) {
                    conn.terminal_list().await.ok()
                } else {
                    None
                };
                Ok::<_, nyris_runtime::client::ClientError>((items, list))
            })
        };
        self.reading = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |me, cx| {
                // Connexion remplacée entre-temps : sa réponse ne vaut plus.
                if !me.conn.as_ref().is_some_and(|c| Arc::ptr_eq(c, &conn)) {
                    return;
                }
                me.reading = None;
                match read {
                    Ok(Ok((items, list))) => {
                        if let Some(list) = list {
                            me.spaces = list
                                .into_iter()
                                .map(|t| (t.terminal_id, t.workspace_id))
                                .collect();
                        }
                        let first = !std::mem::replace(&mut me.synced, true);
                        if first {
                            cx.notify();
                        }
                        let states: HashMap<_, _> = items
                            .into_iter()
                            .filter_map(|t| Some((t.terminal_id, t.state?)))
                            .collect();
                        if states != me.states {
                            // Un état changé peut être annoncé « vu » de nouveau.
                            me.seen_sent.retain(|(id, since)| {
                                states.get(id).is_some_and(|s| s.since_ms == *since)
                            });
                            me.states = states;
                            cx.notify();
                        }
                    }
                    Ok(Err(e)) => tracing::warn!("états des agents : {e}"),
                    Err(e) => tracing::warn!("états des agents : {e}"),
                }
                if std::mem::take(&mut me.again) {
                    me.refresh(cx);
                }
            })
            .ok();
        }));
    }

    /// Espace d'un terminal posé sans démon (tests).
    #[cfg(test)]
    pub(crate) fn set_space(&mut self, terminal: &str, space: &str) {
        self.spaces.insert(terminal.to_owned(), space.to_owned());
    }

    /// États posés sans démon (tests).
    #[cfg(test)]
    pub(crate) fn set(&mut self, id: &str, state: v1::AgentState, cx: &mut Context<Self>) {
        self.states.insert(id.to_owned(), state);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use nyris_ui::ThemeChoice;

    /// Connexion `agent.v1` : `AttentionGet` lu, `AwakeChanged` suivi ; déconnexion : tout faux.
    #[gpui::test]
    fn attention_read_at_connection(cx: &mut TestAppContext) {
        use crate::daemon_link::tests::{Fake, J5};
        let caps: Vec<&str> = J5
            .iter()
            .copied()
            .chain([nyris_protocol::CAP_AGENT])
            .collect();
        let fake = Fake::with(cx, &caps, &[], Vec::new());
        fake.reply(
            "AttentionGet",
            v1::response::Result::Attention(v1::Attention {
                keep_awake: true,
                awake_held: false,
                imported: Some(v1::NotificationDefaults {
                    dock_badge: Some(true),
                    ..Default::default()
                }),
            }),
        );
        let model = cx.update(AgentStates::install);
        let conn = fake.conn.clone();
        model.update(cx, |m, cx| m.connected(conn, cx));
        crate::daemon_link::tests::until(cx, "réglages lus", |cx| {
            model.read_with(cx, |m, _| m.attention().keep_awake)
        });
        let held = v1::Event {
            kind: Some(v1::event::Kind::AwakeChanged(v1::AwakeChanged {
                held: true,
            })),
        };
        model.update(cx, |m, cx| m.on_event(&held, cx));
        let a = model.read_with(cx, |m, _| m.attention().clone());
        assert!(a.keep_awake && a.held);
        assert_eq!(a.imported.dock_badge, Some(true));
        model.update(cx, |m, cx| m.disconnected(cx));
        assert_eq!(
            model.read_with(cx, |m, _| m.attention().clone()),
            AttentionInfo::default()
        );
    }

    fn state(status: v1::AgentStatus, kind: v1::BlockKind, seen: bool) -> v1::AgentState {
        v1::AgentState {
            agent: "claude".into(),
            status: status as i32,
            kind: kind as i32,
            seen,
            ..Default::default()
        }
    }

    /// Chaque statut et motif : couleur, icône, libellé exact.
    #[gpui::test]
    fn badge_mapping(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        // Le watcher des thèmes (FSEvents sous macOS) réveille sa tâche depuis son propre thread.
        cx.executor().allow_parking();
        cx.update(|cx| nyris_ui::init(cx, ThemeChoice::Dark, &dir.path().join("themes")));
        cx.run_until_parked();
        let t = cx.update(|cx| nyris_ui::tokens(cx).clone());
        use v1::AgentStatus as S;
        use v1::BlockKind as K;
        let cases = [
            (
                S::Working,
                K::None,
                false,
                t.agent_working,
                Some(IconName::Activity),
                "Claude travaille",
            ),
            (
                S::Blocked,
                K::Permission,
                false,
                t.agent_waiting,
                Some(IconName::Lock),
                "Claude attend votre permission",
            ),
            (
                S::Blocked,
                K::Question,
                false,
                t.agent_waiting,
                Some(IconName::CircleQuestionMark),
                "Claude attend votre réponse",
            ),
            (
                S::Blocked,
                K::Auth,
                false,
                t.agent_waiting,
                Some(IconName::Key),
                "Claude attend une connexion",
            ),
            (S::Done, K::None, false, t.agent_done, None, "Claude a fini"),
            (
                S::Done,
                K::None,
                true,
                t.agent_idle,
                None,
                "Claude au repos",
            ),
            (
                S::Idle,
                K::None,
                false,
                t.agent_idle,
                None,
                "Claude au repos",
            ),
            (
                S::Error,
                K::None,
                false,
                t.agent_idle,
                Some(IconName::TriangleAlert),
                "Claude : tour en échec",
            ),
        ];
        for (status, kind, seen, color, icon, label) in cases {
            let b = badge(&state(status, kind, seen), &t).unwrap();
            assert_eq!(b.color, color, "{label}");
            assert_eq!(b.icon, icon, "{label}");
            assert_eq!(b.label.as_ref(), label);
        }
        let mut codex = state(S::Working, K::None, false);
        codex.agent = "codex".into();
        assert_eq!(badge(&codex, &t).unwrap().label.as_ref(), "Codex travaille");
        // Notice seule (aucun agent), état absent : aucune pastille.
        let notice = v1::AgentState {
            notice: "build fini".into(),
            ..Default::default()
        };
        assert_eq!(badge(&notice, &t), None);
        assert_eq!(badge(&state(S::Unspecified, K::None, false), &t), None);
    }

    /// Onglet à plusieurs panneaux : le plus urgent l'emporte ; un terminal sans agent ne compte pas.
    #[gpui::test]
    fn most_urgent_pane_wins(cx: &mut TestAppContext) {
        let states = cx.update(AgentStates::install);
        states.update(cx, |s, cx| {
            s.set(
                "a",
                state(v1::AgentStatus::Working, v1::BlockKind::None, false),
                cx,
            );
            s.set(
                "b",
                state(v1::AgentStatus::Blocked, v1::BlockKind::Question, false),
                cx,
            );
            s.set("c", v1::AgentState::default(), cx);
        });
        states.read_with(cx, |s, _| {
            let ab = s.most_urgent(["a", "b"]).unwrap();
            assert_eq!(ab.status(), v1::AgentStatus::Blocked);
            assert_eq!(
                s.most_urgent(["c", "a"]).unwrap().status(),
                v1::AgentStatus::Working
            );
            assert!(s.most_urgent(["c", "z"]).is_none());
        });
    }
}
