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

/// « Marquer comme vu » (menu de l'onglet) : `AgentSeen` des terminaux, sans condition d'état.
pub(crate) fn mark_seen(terminals: Vec<String>, cx: &mut App) {
    let Some(conn) = AgentStates::global(cx).and_then(|m| m.read(cx).conn()) else {
        return;
    };
    if terminals.is_empty() {
        return;
    }
    let send = Tokio::spawn(cx, async move { conn.agent_seen(terminals).await });
    cx.background_spawn(async move {
        if let Ok(Err(e)) = send.await {
            tracing::debug!("AgentSeen : {e}");
        }
    })
    .detach();
}

/// Va au terminal `terminal` (J6c) : l'espace montré (par la fenêtre complète qui le montre, sinon
/// la dernière fenêtre complète active), l'onglet du terminal activé. Faux si son espace est
/// inconnu ou qu'aucune fenêtre ne peut le montrer.
pub(crate) fn reveal_terminal(terminal: &str, cx: &mut App) -> bool {
    let Some(space) =
        AgentStates::global(cx).and_then(|m| m.read(cx).space_of(terminal).map(str::to_owned))
    else {
        return false;
    };
    let tab = crate::windows::space_doc(&space, cx).and_then(|doc| {
        let doc = doc.read(cx);
        doc.doc.as_ref()?.tab_of(terminal).map(str::to_owned)
    });
    match tab {
        Some(tab) => reveal_in_window(space, Some(tab), cx),
        None => reveal_in_window(space, None, cx),
    }
}

/// Terminaux qui ont besoin de vous et dont l'espace est connu, par rang puis du plus récent.
pub(crate) fn needing_you(m: &AgentStates) -> Vec<String> {
    let mut out: Vec<(&String, &v1::AgentState)> = m
        .states()
        .iter()
        .filter(|(id, s)| model::needs_you(s) && m.space_of(id).is_some())
        .collect();
    out.sort_by(|a, b| {
        model::rank(a.1)
            .cmp(&model::rank(b.1))
            .then(b.1.since_ms.cmp(&a.1.since_ms))
            .then(a.0.cmp(b.0))
    });
    out.into_iter().map(|(id, _)| id.clone()).collect()
}

/// Le suivant du dernier terminal montré dans `list`, en boucle, en sautant ceux déjà montrés ; aucun
/// montré : le premier. Tous montrés : le premier après le dernier montré.
pub(crate) fn next_after(list: &[String], shown: &[String]) -> Option<String> {
    if list.is_empty() {
        return None;
    }
    let start = list
        .iter()
        .rposition(|id| shown.contains(id))
        .map_or(0, |i| i + 1);
    (0..list.len())
        .map(|k| &list[(start + k) % list.len()])
        .find(|id| !shown.contains(id))
        .or_else(|| list.get(start % list.len()))
        .cloned()
}

/// « Aller au prochain agent qui a besoin de vous » ; aucun : un toast.
pub(crate) fn go_to_next_needing_you(shown: &[String], cx: &mut App) {
    let list = AgentStates::global(cx)
        .map(|m| needing_you(m.read(cx)))
        .unwrap_or_default();
    match next_after(&list, shown) {
        Some(terminal) if reveal_terminal(&terminal, cx) => {}
        _ => crate::menus::show_toast(
            gpui_kit::component::notification::Notification::info("Aucun agent n'a besoin de vous"),
            cx,
        ),
    }
}

/// Montre l'espace `ws` (`""` : « Hors projet ») au premier plan (clic d'une notification de
/// vérifications).
pub(crate) fn reveal_space(ws: &str, cx: &mut App) -> bool {
    reveal_in_window(ws.to_owned(), None, cx)
}

/// Terminaux que montre la fenêtre active (l'app a le focus) ; vide sinon. Hors d'un rendu de `Shell`.
pub(crate) fn visible_now(cx: &App) -> std::collections::HashSet<String> {
    let Some(active) = cx.active_window() else {
        return Default::default();
    };
    let Some(link) = crate::daemon_link::Link::global(cx) else {
        return Default::default();
    };
    let shells = link.read(cx).shells();
    shells
        .into_iter()
        .find(|(_, h, _)| *h == active)
        .map(|(_, _, shell)| shell.read(cx).shown_terminals(cx).into_iter().collect())
        .unwrap_or_default()
}

fn reveal_in_window(space: String, tab: Option<String>, cx: &mut App) -> bool {
    if crate::windows::reveal(&space, tab.as_deref(), cx) {
        return true;
    }
    let Some(link) = crate::daemon_link::Link::global(cx) else {
        return false;
    };
    let target = {
        let l = link.read(cx);
        l.last_full().and_then(|handle| {
            l.shells()
                .into_iter()
                .find(|(_, h, _)| *h == handle)
                .map(|(_, h, shell)| (h, shell))
        })
    };
    let Some((handle, shell)) = target else {
        return false;
    };
    // Différé : l'appelant peut être en train de mettre à jour une fenêtre.
    cx.defer(move |cx| {
        crate::windows::activate(handle, cx);
        handle
            .update(cx, |_, window, cx| {
                shell.update(cx, |s, cx| match tab {
                    Some(tab) => crate::jump::activate_tab(s, &space, tab, window, cx),
                    None => s.activate_workspace(&space, true, window, cx),
                })
            })
            .ok();
    });
    true
}

/// Annonces de la région vivante (spec §5.23) : au plus une fois par minute et par terminal.
#[derive(Default)]
pub(crate) struct Announcer {
    last: std::collections::HashMap<String, std::time::Instant>,
}

/// Délai minimal entre deux annonces d'un même terminal.
const ANNOUNCE_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

impl Announcer {
    /// Le terminal peut-il être annoncé à `now` ? Si oui, l'annonce est notée.
    pub(crate) fn due(&mut self, terminal: &str, now: std::time::Instant) -> bool {
        let due = self
            .last
            .get(terminal)
            .is_none_or(|at| now.duration_since(*at) >= ANNOUNCE_EVERY);
        if due {
            self.last.insert(terminal.to_owned(), now);
        }
        due
    }
}

/// Dernière annonce « a besoin de vous » et son numéro (`Shell` la pose dans sa région vivante, dont
/// l'identifiant change à chaque annonce : une région neuve est lue même si le texte se répète).
#[derive(Default)]
pub(crate) struct Announcement(pub(crate) Option<(u64, gpui::SharedString)>);

impl gpui::Global for Announcement {}

/// Texte de l'annonce : « Claude attend votre permission, espace api ».
pub(crate) fn announce_text(badge_label: &str, space: &str) -> String {
    format!("{badge_label}, espace {space}")
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use nyris_protocol::v1;

    use super::next_after;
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

    /// Terminal dont l'espace est inconnu : faux, rien ne bouge.
    #[gpui::test]
    fn reveal_unknown_is_false(cx: &mut TestAppContext) {
        cx.update(|cx| {
            AgentStates::install(cx);
            assert!(!super::reveal_terminal("inconnu", cx));
        });
    }

    /// Deux `blocked` en 30 s : une annonce ; 61 s plus tard : une seconde ; un autre terminal : la sienne.
    #[test]
    fn announce_once_per_minute() {
        let mut a = super::Announcer::default();
        let t0 = std::time::Instant::now();
        assert!(a.due("t", t0));
        assert!(!a.due("t", t0 + std::time::Duration::from_secs(30)));
        assert!(a.due("u", t0 + std::time::Duration::from_secs(30)));
        assert!(a.due("t", t0 + std::time::Duration::from_secs(61)));
        assert_eq!(
            super::announce_text("Claude attend votre permission", "api"),
            "Claude attend votre permission, espace api"
        );
    }

    #[test]
    fn next_agent_cycles() {
        let list: Vec<String> = ["a", "b", "c"].map(String::from).into();
        assert_eq!(next_after(&list, &[]).as_deref(), Some("a"));
        assert_eq!(next_after(&list, &["b".into()]).as_deref(), Some("c"));
        assert_eq!(next_after(&list, &["c".into()]).as_deref(), Some("a"));
        assert_eq!(next_after(&[], &["c".into()]), None);
        // Deux montrés dans le même onglet : le suivant hors de l'onglet.
        assert_eq!(
            next_after(&list, &["a".into(), "b".into()]).as_deref(),
            Some("c")
        );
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
