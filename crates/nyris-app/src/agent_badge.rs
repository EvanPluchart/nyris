//! Pastille d'état des agents sur les onglets (J6a) : couleur, icône du motif et libellé lu d'un
//! `AgentState`, et le modèle `AgentStates` qui tient l'état de chaque terminal (relu par
//! `AgentStatesGet`), son bandeau et son lancement en attente (J6b, relus par `TerminalList`), à la
//! connexion et à chaque `AgentChanged`.
//!
//! Ordre d'urgence des états d'un onglet à plusieurs panneaux repris d'Orca (MIT, « Copyright (c)
//! 2026 Lovecast Inc. », commit `aa011193`) : `AGENT_LIST_STATUS_RANK` de
//! `src/shared/agent-status/presentation/agent-list-status.ts` (besoin de vous, en échec,
//! travaille, fini, au repos). Valeurs seulement, code écrit pour Nyris.

use std::collections::HashMap;
use std::sync::Arc;

use crate::terminal::model::sanitize_title;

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

/// Rang d'urgence (plus petit : plus urgent), `AGENT_LIST_STATUS_RANK` d'Orca ; un `done` vu compte
/// comme un repos.
fn rank(state: &v1::AgentState) -> u8 {
    match state.status() {
        v1::AgentStatus::Blocked => 0,
        v1::AgentStatus::Error => 1,
        v1::AgentStatus::Working => 2,
        v1::AgentStatus::Done if !state.seen => 3,
        v1::AgentStatus::Done | v1::AgentStatus::Idle => 4,
        v1::AgentStatus::Unspecified => 5,
    }
}

/// Bandeau et lancement en attente d'un terminal (J6b, `TerminalInfo.banner`, `.pending_launch`).
#[derive(Clone, Debug, Default, PartialEq)]
struct Extra {
    banner: Option<v1::AgentBanner>,
    pending_launch: bool,
}

/// Une relecture : une seule en vol ; une demande reçue pendant ce temps en relance une seule autre,
/// à la fin de celle-ci.
#[derive(Default)]
struct Reader {
    reading: Option<Task<()>>,
    again: bool,
}

/// Ce qu'une relecture lit : les états (`AgentStatesGet`, rapide : la pastille suit en moins de
/// 150 ms) ou les bandeaux et attentes (`TerminalList`, que l'inspection des dossiers du démon peut
/// retenir jusqu'à 1 s).
#[derive(Clone, Copy)]
enum Read {
    States,
    Extras,
}

/// États des agents de l'app, par terminal ; vide si le démon n'annonce pas `agent.v1` ou hors
/// ligne. Chaque `AgentChanged` (le démon en publie un à chaque changement de bandeau) lance deux
/// relectures indépendantes, appliquées chacune à sa réponse : les états, puis bandeaux et attentes.
pub(crate) struct AgentStates {
    conn: Option<Arc<Connection>>,
    states: HashMap<String, v1::AgentState>,
    /// Terminaux qui ont un bandeau ou un lancement en attente.
    extras: HashMap<String, Extra>,
    /// Titre de session de chaque agent qui en a un, nettoyé (titre d'onglet, `tab_title`).
    titles: Arc<HashMap<String, String>>,
    states_read: Reader,
    extras_read: Reader,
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
            extras: HashMap::new(),
            titles: Arc::default(),
            states_read: Reader::default(),
            extras_read: Reader::default(),
        });
        cx.set_global(AgentStatesHandle(states.clone()));
        states
    }

    /// Le modèle de l'app ; `None` avant `install` (tests sans liaison).
    pub(crate) fn global(cx: &App) -> Option<Entity<AgentStates>> {
        cx.try_global::<AgentStatesHandle>().map(|h| h.0.clone())
    }

    /// État de l'agent du terminal `id`.
    pub(crate) fn get(&self, id: &str) -> Option<&v1::AgentState> {
        self.states.get(id)
    }

    /// Bandeau posé par le démon sur le terminal `id`.
    pub(crate) fn banner(&self, id: &str) -> Option<&v1::AgentBanner> {
        self.extras.get(id)?.banner.as_ref()
    }

    /// Une commande d'agent attend l'invite ou le setup dans le terminal `id`.
    pub(crate) fn pending_launch(&self, id: &str) -> bool {
        self.extras.get(id).is_some_and(|e| e.pending_launch)
    }

    /// Titres de session des agents, par terminal (partagés : copiés sans frais par les documents).
    pub(crate) fn titles(&self) -> Arc<HashMap<String, String>> {
        self.titles.clone()
    }

    /// État le plus urgent parmi les terminaux `ids` (les panneaux d'un onglet) qui ont un agent.
    pub(crate) fn most_urgent<'a>(
        &self,
        ids: impl IntoIterator<Item = &'a str>,
    ) -> Option<&v1::AgentState> {
        ids.into_iter()
            .filter_map(|id| self.states.get(id))
            .filter(|s| !s.agent.is_empty())
            .min_by_key(|s| rank(s))
    }

    /// Nouvelle connexion : relue si elle annonce `agent.v1`, sinon tout s'efface et rien n'est
    /// demandé.
    pub(crate) fn connected(&mut self, conn: Arc<Connection>, cx: &mut Context<Self>) {
        self.disconnected(cx);
        if conn.supports(nyris_protocol::CAP_AGENT) {
            self.conn = Some(conn);
            self.refresh(cx);
        }
    }

    /// Connexion perdue : plus de pastille (un état gardé mentirait), relecture en vol lâchée.
    pub(crate) fn disconnected(&mut self, cx: &mut Context<Self>) {
        self.conn = None;
        self.states_read = Reader::default();
        self.extras_read = Reader::default();
        if !self.states.is_empty() || !self.extras.is_empty() {
            self.states.clear();
            self.extras.clear();
            self.titles = Arc::default();
            cx.notify();
        }
    }

    /// `AgentChanged` relu ; tout autre événement ignoré.
    pub(crate) fn on_event(&mut self, event: &v1::Event, cx: &mut Context<Self>) {
        if matches!(event.kind, Some(v1::event::Kind::AgentChanged(_))) {
            self.refresh(cx);
        }
    }

    /// Relecture des états et, à part, des bandeaux et attentes.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.reread(Read::States, cx);
        self.reread(Read::Extras, cx);
    }

    fn reader(&mut self, what: Read) -> &mut Reader {
        match what {
            Read::States => &mut self.states_read,
            Read::Extras => &mut self.extras_read,
        }
    }

    /// Relecture `what` ; une déjà en vol : une autre à sa fin.
    fn reread(&mut self, what: Read, cx: &mut Context<Self>) {
        let Some(conn) = self.conn.clone() else {
            return;
        };
        let reader = self.reader(what);
        if reader.reading.is_some() {
            reader.again = true;
            return;
        }
        let c = conn.clone();
        let task = match what {
            Read::States => {
                let read = Tokio::spawn(cx, async move { c.agent_states().await });
                cx.spawn(async move |this, cx| {
                    let read = read.await;
                    this.update(cx, |me, cx| {
                        if me.answered(what, &conn) {
                            match read {
                                Ok(Ok(items)) => me.read_states(items, cx),
                                Ok(Err(e)) => tracing::warn!("états des agents : {e}"),
                                Err(e) => tracing::warn!("états des agents : {e}"),
                            }
                            me.again(what, cx);
                        }
                    })
                    .ok();
                })
            }
            Read::Extras => {
                let read = Tokio::spawn(cx, async move { c.terminal_list().await });
                cx.spawn(async move |this, cx| {
                    let read = read.await;
                    this.update(cx, |me, cx| {
                        if me.answered(what, &conn) {
                            match read {
                                Ok(Ok(items)) => me.read_extras(items, cx),
                                Ok(Err(e)) => tracing::warn!("bandeaux des agents : {e}"),
                                Err(e) => tracing::warn!("bandeaux des agents : {e}"),
                            }
                            me.again(what, cx);
                        }
                    })
                    .ok();
                })
            }
        };
        self.reader(what).reading = Some(task);
    }

    /// Réponse de la relecture `what` arrivée sur `conn` : vaut si la connexion est toujours celle-ci
    /// (sinon elle ne vaut plus) ; la relecture n'est plus en vol.
    fn answered(&mut self, what: Read, conn: &Arc<Connection>) -> bool {
        if !self.conn.as_ref().is_some_and(|c| Arc::ptr_eq(c, conn)) {
            return false;
        }
        self.reader(what).reading = None;
        true
    }

    /// Demandée pendant le vol : relancée une fois.
    fn again(&mut self, what: Read, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.reader(what).again) {
            self.reread(what, cx);
        }
    }

    /// États relus : rendu seulement s'ils ont changé.
    fn read_states(&mut self, items: Vec<v1::TerminalAgent>, cx: &mut Context<Self>) {
        let states: HashMap<_, _> = items
            .into_iter()
            .filter_map(|t| Some((t.terminal_id, t.state?)))
            .collect();
        if states != self.states {
            self.states = states;
            self.retitle();
            cx.notify();
        }
    }

    /// Terminaux relus : seuls bandeaux et attentes en sont pris ; rendu s'ils ont changé.
    fn read_extras(&mut self, items: Vec<v1::TerminalInfo>, cx: &mut Context<Self>) {
        let extras: HashMap<_, _> = items
            .into_iter()
            .map(|t| {
                let extra = Extra {
                    banner: t.banner,
                    pending_launch: t.pending_launch,
                };
                (t.terminal_id, extra)
            })
            .filter(|(_, e)| *e != Extra::default())
            .collect();
        if extras != self.extras {
            self.extras = extras;
            cx.notify();
        }
    }

    /// Titres de session recalculés depuis les états (nouvel `Arc` seulement s'ils changent).
    fn retitle(&mut self) {
        let titles: HashMap<String, String> = self
            .states
            .iter()
            .filter(|(_, s)| !s.agent.is_empty())
            .map(|(id, s)| (id.clone(), sanitize_title(&s.title)))
            .filter(|(_, t)| !t.trim().is_empty())
            .collect();
        if *self.titles != titles {
            self.titles = Arc::new(titles);
        }
    }

    /// États posés sans démon (tests).
    #[cfg(test)]
    pub(crate) fn set(&mut self, id: &str, state: v1::AgentState, cx: &mut Context<Self>) {
        self.states.insert(id.to_owned(), state);
        self.retitle();
        cx.notify();
    }

    /// Bandeau et attente posés sans démon (tests).
    #[cfg(test)]
    pub(crate) fn set_extra(
        &mut self,
        id: &str,
        banner: Option<v1::AgentBanner>,
        pending_launch: bool,
        cx: &mut Context<Self>,
    ) {
        let extra = Extra {
            banner,
            pending_launch,
        };
        match extra == Extra::default() {
            true => self.extras.remove(id),
            false => self.extras.insert(id.to_owned(), extra),
        };
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use nyris_ui::ThemeChoice;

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
