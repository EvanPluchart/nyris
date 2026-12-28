//! Attention des agents (J6c, spec §5.8) : « vu », et ce qui dit à l'utilisateur quel agent a besoin
//! de lui. Le modèle pur est dans `model`.

pub(crate) mod model;

use gpui::{App, AppContext as _};
use nyris_protocol::v1;

use crate::agent_badge::AgentStates;
use crate::gpui_tokio::Tokio;

/// États des agents des terminaux de l'espace `ws`.
pub(crate) fn space_states<'a>(m: &'a AgentStates, ws: &'a str) -> Vec<&'a v1::AgentState> {
    let mut out: Vec<(&String, &v1::AgentState)> = m
        .states()
        .iter()
        .filter(|(id, s)| model::is_agent(s) && m.space_of(id) == Some(ws))
        .collect();
    out.sort_by(|a, b| a.0.cmp(b.0));
    out.into_iter().map(|(_, s)| s).collect()
}

/// Comptes par rang des agents de l'espace `ws`.
pub(crate) fn space_counts(m: &AgentStates, ws: &str) -> model::Counts {
    model::counts(space_states(m, ws).into_iter())
}

/// Le terminal montré doit être annoncé « vu » : `done` non vu, ou « relancé » (`resumed_at`, J6b).
fn wants_seen(s: &v1::AgentState) -> bool {
    model::is_agent(s) && ((s.status() == v1::AgentStatus::Done && !s.seen) || s.resumed_at != 0)
}

/// Un état veut être annoncé « vu » : sans lui, rien à chercher au rendu.
pub(crate) fn any_wants_seen(cx: &App) -> bool {
    AgentStates::global(cx).is_some_and(|m| m.read(cx).states().values().any(wants_seen))
}

/// `visible` : terminaux montrés par une fenêtre au premier plan (onglet affiché, flottant montré).
/// Ceux dont l'état veut être vu sont annoncés par `AgentSeen` (spec §5.4 « Vu »), une fois par état
/// (`(terminal, since_ms)`) : une erreur, démon J6a sans la requête 100 compris, est tue et le couple
/// reste marqué — jamais un envoi par image.
pub(crate) fn sync_seen(visible: &[String], cx: &mut App) {
    let Some(model) = AgentStates::global(cx) else {
        return;
    };
    let (conn, ids) = model.update(cx, |m, _| {
        let Some(conn) = m.conn() else {
            return (None, Vec::new());
        };
        let wanted: Vec<&String> = visible
            .iter()
            .filter(|id| m.state(id).is_some_and(wants_seen))
            .collect();
        let ids: Vec<String> = wanted
            .into_iter()
            .filter(|id| m.mark_seen_sent(id))
            .cloned()
            .collect();
        (Some(conn), ids)
    });
    let (Some(conn), false) = (conn, ids.is_empty()) else {
        return;
    };
    let send = Tokio::spawn(cx, async move { conn.agent_seen(ids).await });
    cx.background_spawn(async move {
        match send.await {
            Ok(Err(e)) => tracing::debug!("AgentSeen : {e}"),
            Err(e) => tracing::debug!("AgentSeen : {e}"),
            Ok(Ok(())) => {}
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use nyris_protocol::v1;

    use crate::agent_badge::AgentStates;
    use crate::view_slot::daemon_tests::{Fake, fake_with};

    /// A{a | b} actif, B{c} caché.
    const DOC: &str = r#"{"v":2,"tabs":[
        {"id":"A","tree":{"split":"h","children":[{"terminal":"a","active":true},
            {"terminal":"b"}]}},
        {"id":"B","tree":{"terminal":"c","active":true}}
    ],"active":"A","mru":["A","B"]}"#;

    const CAPS: [&str; 3] = [
        "mux.v1",
        nyris_protocol::CAP_LAYOUT_TABS,
        nyris_protocol::CAP_AGENT,
    ];

    fn agent(id: &str, status: v1::AgentStatus, resumed_at: i64) -> v1::TerminalAgent {
        v1::TerminalAgent {
            terminal_id: id.into(),
            state: Some(v1::AgentState {
                agent: "claude".into(),
                status: status as i32,
                since_ms: 7,
                resumed_at,
                ..Default::default()
            }),
        }
    }

    /// Faux démon `agent.v1` sur `DOC`, la fenêtre active ; `agents` rendus par `AgentStatesGet`.
    fn harness(cx: &mut TestAppContext, agents: Vec<v1::TerminalAgent>) -> Fake<'_> {
        let mut f = fake_with(cx, DOC, &["a", "b", "c"], &CAPS);
        f.wait("onglets montrés", |f| f.cx.debug_bounds("tab-1").is_some());
        f.cx.update(|window, _| window.activate_window());
        *f.agents.lock().unwrap() = agents;
        f
    }

    fn connect(f: &mut Fake<'_>) {
        let states = f.cx.update(|_, cx| AgentStates::global(cx).unwrap());
        let conn = f.conn.clone();
        states.update(f.cx, |s, cx| s.connected(conn, cx));
    }

    fn seen(f: &Fake<'_>) -> Vec<String> {
        f.noted()
            .into_iter()
            .filter(|n| n.starts_with("seen "))
            .collect()
    }

    /// Onglet actif à deux panneaux, l'un `done` non vu : une requête 100 avec ce seul terminal ;
    /// d'autres rendus n'en envoient aucune autre.
    #[gpui::test]
    fn visible_done_sends_seen_once(cx: &mut TestAppContext) {
        let mut f = harness(
            cx,
            vec![
                agent("a", v1::AgentStatus::Done, 0),
                agent("b", v1::AgentStatus::Working, 0),
            ],
        );
        connect(&mut f);
        f.wait("vu envoyé", |f| !seen(f).is_empty());
        for _ in 0..3 {
            f.frame();
        }
        assert_eq!(seen(&f), ["seen a"]);
    }

    /// Un nouveau `done` (autre `since_ms`) du même terminal est annoncé de nouveau.
    #[gpui::test]
    fn new_done_is_seen_again(cx: &mut TestAppContext) {
        let mut f = harness(cx, vec![agent("a", v1::AgentStatus::Done, 0)]);
        connect(&mut f);
        f.wait("premier vu", |f| seen(f) == ["seen a"]);
        let mut again = agent("a", v1::AgentStatus::Done, 0);
        again.state.as_mut().unwrap().since_ms = 8;
        *f.agents.lock().unwrap() = vec![again];
        let states = f.cx.update(|_, cx| AgentStates::global(cx).unwrap());
        let changed = v1::Event {
            kind: Some(v1::event::Kind::AgentChanged(v1::AgentChanged {
                terminal_ids: vec!["a".into()],
            })),
        };
        states.update(f.cx, |s, cx| s.on_event(&changed, cx));
        f.wait("second vu", |f| seen(f) == ["seen a", "seen a"]);
    }

    /// Agent `working` dans l'onglet caché : « ◌ » en tête du titre ; passé `blocked` : « ● » ; parti : rien.
    #[gpui::test]
    fn working_agent_marks_title(cx: &mut TestAppContext) {
        let mut f = harness(cx, vec![agent("c", v1::AgentStatus::Working, 0)]);
        connect(&mut f);
        let title = |f: &mut Fake<'_>| f.shell.read_with(f.cx, |s, _| s.window_title.clone());
        f.wait("◌", |f| title(f).starts_with("◌ "));
        let states = f.cx.update(|_, cx| AgentStates::global(cx).unwrap());
        let changed = v1::Event {
            kind: Some(v1::event::Kind::AgentChanged(v1::AgentChanged {
                terminal_ids: vec!["c".into()],
            })),
        };
        *f.agents.lock().unwrap() = vec![agent("c", v1::AgentStatus::Blocked, 0)];
        states.update(f.cx, |s, cx| s.on_event(&changed, cx));
        f.wait("●", |f| title(f).starts_with("● "));
        f.agents.lock().unwrap().clear();
        states.update(f.cx, |s, cx| s.on_event(&changed, cx));
        f.wait("sans marque", |f| {
            let t = title(f);
            !t.starts_with("● ") && !t.starts_with("◌ ")
        });
    }

    /// Onglet caché `done` : rien.
    #[gpui::test]
    fn hidden_tab_not_seen(cx: &mut TestAppContext) {
        let mut f = harness(cx, vec![agent("c", v1::AgentStatus::Done, 0)]);
        connect(&mut f);
        f.wait("états lus", |f| {
            f.cx.update(|_, cx| {
                AgentStates::global(cx)
                    .unwrap()
                    .read(cx)
                    .state("c")
                    .is_some()
            })
        });
        for _ in 0..3 {
            f.frame();
        }
        assert!(seen(&f).is_empty());
    }

    /// Fenêtre inactive : rien ; réactivée : vu.
    #[gpui::test]
    fn inactive_window_not_seen(cx: &mut TestAppContext) {
        let mut f = harness(cx, vec![agent("a", v1::AgentStatus::Done, 0)]);
        f.cx.deactivate_window();
        connect(&mut f);
        f.wait("états lus", |f| {
            f.cx.update(|_, cx| {
                AgentStates::global(cx)
                    .unwrap()
                    .read(cx)
                    .state("a")
                    .is_some()
            })
        });
        for _ in 0..3 {
            f.frame();
        }
        assert!(seen(&f).is_empty());
        f.cx.update(|window, _| window.activate_window());
        f.wait("vu une fois active", |f| seen(f) == ["seen a"]);
    }

    /// Terminal « relancé » montré : vu aussi (efface `resumed_at`, J6b).
    #[gpui::test]
    fn resumed_visible_sends_seen(cx: &mut TestAppContext) {
        let mut f = harness(cx, vec![agent("b", v1::AgentStatus::Idle, 42)]);
        connect(&mut f);
        f.wait("vu envoyé", |f| seen(f) == ["seen b"]);
    }
}
