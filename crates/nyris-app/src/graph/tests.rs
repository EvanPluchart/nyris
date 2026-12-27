//! Vue `graph` sur un faux démon qui note les requêtes et rend les réponses posées.

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, point, px, size};
use gpui_kit::component::input::InputState;
use nyris_protocol::graph::{SegKind, Segment, encode_segments};
use nyris_protocol::v1::request::Method;
use nyris_protocol::v1::response;

use super::*;
use crate::commands::OpenGitGraph;
use crate::daemon_link::tests::{Fake, in_space, until};
use crate::source_control::tests::{CAPS, toasts};
use crate::windows::tests::{Win, first, frame, launched, show, tabs_json};

/// Feuille de graphe restaurée, espace `lab`.
const LEAF: &str = r#"{"view":"graph","id":"v-1","active":true,"workspace":"lab","filter":{}}"#;

struct G {
    fake: Fake,
    link: Entity<Link>,
    win: Win,
}

/// Fenêtre sur `lab`, dont le document a l'onglet du terminal `l1` et, si `leaf`, celui de cette
/// feuille (actif) ; réponses `(méthode, réponse)` posées avant le lancement, dans l'ordre.
fn graph_fake(
    cx: &mut TestAppContext,
    leaf: Option<&str>,
    replies: Vec<(&str, response::Result)>,
) -> G {
    graph_fake_held(cx, leaf, replies, &[])
}

/// `graph_fake`, les méthodes `held` retenues dès le lancement.
fn graph_fake_held(
    cx: &mut TestAppContext,
    leaf: Option<&str>,
    replies: Vec<(&str, response::Result)>,
    held: &[&str],
) -> G {
    graph_fake_caps(cx, &CAPS, leaf, replies, held, |_| {})
}

/// `graph_fake_held` sur un démon aux capacités `caps`, `setup` fait sur le faux avant le lancement.
fn graph_fake_caps(
    cx: &mut TestAppContext,
    caps: &[&str],
    leaf: Option<&str>,
    replies: Vec<(&str, response::Result)>,
    held: &[&str],
    setup: impl FnOnce(&Fake),
) -> G {
    crate::source_control::TOASTS.with(|t| t.borrow_mut().clear());
    let lab: String = match leaf {
        Some(leaf) => format!(
            r#"{{"v":2,"tabs":[{{"id":"t-l1","tree":{{"terminal":"l1","active":true}}}},
            {{"id":"t-v-1","tree":{leaf}}}],"active":"t-v-1"}}"#
        ),
        None => tabs_json(&["l1"]),
    };
    let api = tabs_json(&["a1"]);
    let fake = Fake::with(
        cx,
        caps,
        &[("ws:lab", &lab), ("ws:api", &api)],
        vec![in_space("l1", "lab"), in_space("a1", "api")],
    );
    setup(&fake);
    for (method, r) in replies {
        fake.reply(method, r);
    }
    (fake.held.lock().unwrap()).extend(held.iter().map(|m| (*m).to_owned()));
    let link = launched(cx, &fake);
    let win = first(cx, &link);
    show(cx, &win, "lab");
    G { fake, link, win }
}

/// Vue de la feuille `v-1`, attendue.
fn view(cx: &mut TestAppContext, g: &G) -> Entity<GraphView> {
    let area = g.win.2.read_with(cx, |s, _| s.workspace.clone().unwrap());
    until(cx, "vue du graphe", |cx| {
        area.read_with(cx, |a, _| a.leaf_views.contains_key("v-1"))
    });
    area.read_with(cx, |a, _| a.leaf_views["v-1"].clone())
        .downcast::<GraphView>()
        .unwrap()
}

fn info(id: &str, ready: u32) -> response::Result {
    response::Result::GraphInfo(v1::GraphInfo {
        graph_id: id.into(),
        generation: 1,
        ready,
        lanes: 1,
        ..Default::default()
    })
}

/// Page de `n` lignes à partir de `from`, sujets « sujet <i> », un couloir.
fn page(id: &str, from: u32, n: u32, ready: u32) -> v1::GraphRows {
    let through = encode_segments(&[Segment {
        kind: SegKind::Through,
        from: 0,
        to: 0,
        color: 0,
    }]);
    v1::GraphRows {
        graph_id: id.into(),
        generation: 1,
        from,
        ready,
        complete: from + n >= ready,
        rows: (from..from + n)
            .map(|i| v1::GraphRow {
                sha: [i.to_be_bytes(); 5].concat(),
                subject: format!("sujet {i}"),
                author: "Ann".into(),
                segments: through.clone(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn rows(id: &str, from: u32, n: u32, ready: u32) -> response::Result {
    response::Result::GraphRows(page(id, from, n, ready))
}

fn refused(code: &str, message: &str) -> response::Result {
    response::Result::Error(v1::Error {
        code: code.into(),
        message: message.into(),
    })
}

fn opens(fake: &Fake) -> usize {
    fake.asked("GitGraphOpen")
}

/// `(graph_id, from)` de chaque `GitGraphRows` envoyé.
fn row_requests(fake: &Fake) -> Vec<(String, u32)> {
    fake.sent(|m| match m {
        Method::GitGraphRows(r) => Some((r.graph_id.clone(), r.from)),
        _ => None,
    })
}

/// Image peinte, fenêtre active, 1200 × 700.
fn painted(cx: &mut TestAppContext, g: &G) -> VisualTestContext {
    let mut vcx = frame(cx, g.win.1);
    vcx.simulate_resize(size(px(1200.), px(700.)));
    vcx.update(|window, _| window.activate_window());
    vcx.run_until_parked();
    frame(cx, g.win.1)
}

fn shown(cx: &mut TestAppContext, g: &G, selector: &str) -> bool {
    let mut vcx = painted(cx, g);
    vcx.debug_bounds(Box::leak(selector.to_owned().into_boxed_str()))
        .is_some()
}

fn loaded(cx: &mut TestAppContext, v: &Entity<GraphView>, ix: u32) {
    until(cx, "ligne lue", |cx| {
        v.read_with(cx, |v, _| v.cache.get(ix).is_some())
    });
}

/// Feuilles `graph` du document de `lab`, avec leurs clés.
fn graph_leaves(cx: &mut TestAppContext, g: &G) -> Vec<Map<String, Value>> {
    leaves_of(cx, g, "graph")
}

/// Feuilles de sorte `kind` du document de `lab`, avec leurs clés.
fn leaves_of(cx: &mut TestAppContext, g: &G, kind: &str) -> Vec<Map<String, Value>> {
    let doc = g.link.read_with(cx, |l, _| {
        l.docs()
            .find(|(n, _)| n.as_ref() == "ws:lab")
            .map(|(_, d)| d.clone())
            .unwrap()
    });
    doc.read_with(cx, |d, _| {
        let doc = d.doc.as_ref().unwrap();
        doc.tabs
            .iter()
            .flat_map(|t| {
                t.tree
                    .leaf_ids()
                    .into_iter()
                    .filter(|l| t.tree.view_kind(l) == Some(kind))
                    .filter_map(|l| t.tree.view_extra(l).cloned())
                    .collect::<Vec<_>>()
            })
            .collect()
    })
}

/// ⌘⇧H deux fois : un seul onglet `graph`, de `lab`, filtre vide ; un espace dossier le refuse.
#[gpui::test]
fn open_graph_reuses_tab(cx: &mut TestAppContext) {
    let g = graph_fake(cx, None, vec![]);
    for _ in 0..2 {
        cx.update(|cx| {
            g.win
                .1
                .update(cx, |_, w, cx| w.dispatch_action(Box::new(OpenGitGraph), cx))
                .unwrap()
        });
        cx.run_until_parked();
    }
    let leaves = graph_leaves(cx, &g);
    assert_eq!(leaves.len(), 1, "{leaves:?}");
    assert_eq!(leaves[0]["workspace"], "lab");
    assert_eq!(leaves[0]["filter"], serde_json::json!({}));
    cx.update(|cx| open_graph_for("notes", cx));
    assert!(toasts().iter().any(|t| t == NOT_GIT), "{:?}", toasts());
}

/// 150 000 lignes prêtes : seules les lignes visibles sont bâties, pages 0 et 300 demandées.
#[gpui::test]
fn uniform_list_builds_visible_rows_only(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 150_000)),
            ("GitGraphRows", rows("g1", 0, 300, 150_000)),
            ("GitGraphRows", rows("g1", 300, 300, 150_000)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 0);
    painted(cx, &g);
    v.update(cx, |v, _| v.built = 0);
    frame(cx, g.win.1);
    let built = v.read_with(cx, |v, _| v.built);
    assert!(built > 0 && built <= 40, "{built} lignes bâties");
    let mut froms: Vec<u32> = row_requests(&g.fake).into_iter().map(|r| r.1).collect();
    froms.sort_unstable();
    froms.dedup();
    assert_eq!(froms, [0, 300]);
}

/// Page retardée : squelette ; la réponse arrivée, le sujet.
#[gpui::test]
fn skeleton_then_content(cx: &mut TestAppContext) {
    let g = graph_fake_held(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 3)),
            ("GitGraphRows", rows("g1", 0, 3, 3)),
        ],
        &["GitGraphRows"],
    );
    let v = view(cx, &g);
    until(cx, "infos", |cx| v.read_with(cx, |v, _| v.info.is_some()));
    until(cx, "page demandée", |_| !row_requests(&g.fake).is_empty());
    assert!(shown(cx, &g, "graph-skeleton-0"));
    assert!(!shown(cx, &g, "graph-subject-0"));
    g.fake.held.lock().unwrap().clear();
    loaded(cx, &v, 0);
    assert!(shown(cx, &g, "graph-subject-0"));
    assert!(!shown(cx, &g, "graph-skeleton-0"));
}

/// `not_found` sur une page : le graphe rouvert, la page redemandée au nouveau graphe, aucun état vide.
#[gpui::test]
fn expired_graph_reopens(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 3)),
            ("GitGraphOpen", info("g2", 3)),
            ("GitGraphRows", refused("not_found", "graph expired")),
            ("GitGraphRows", rows("g2", 0, 3, 3)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 0);
    assert_eq!(opens(&g.fake), 2);
    let asked = row_requests(&g.fake);
    assert_eq!(asked[0], ("g1".into(), 0));
    assert!(asked[1..].contains(&("g2".into(), 0)), "{asked:?}");
    assert!(!shown(cx, &g, "graph-notice"));
}

/// `unknown_method` : « Démon trop ancien : graphe indisponible » et « Redémarrer le démon ».
#[gpui::test]
fn old_daemon_says_so(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![("GitGraphOpen", refused("unknown_method", "unknown method"))],
    );
    let v = view(cx, &g);
    until(cx, "refus", |cx| {
        v.read_with(cx, |v, _| v.state == State::OldDaemon)
    });
    assert_eq!(OLD_DAEMON, "Démon trop ancien : graphe indisponible");
    assert!(shown(cx, &g, "graph-notice"));
    assert!(shown(cx, &g, "graph-restart-daemon"));
}

/// Emplacement non approuvé que Nyris ne sait pas neutraliser : la raison (texte de J5a) et
/// « Réessayer », qui rouvre.
#[gpui::test]
fn unapproved_include_shows_reason(cx: &mut TestAppContext) {
    let message = "unapproved repository sets include.path, which Nyris cannot neutralize";
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![("GitGraphOpen", refused("git_config_unknown", message))],
    );
    let v = view(cx, &g);
    let want = error_text(&ClientError::Daemon(v1::Error {
        code: "git_config_unknown".into(),
        message: message.into(),
    }));
    until(cx, "refus", |cx| {
        v.read_with(cx, |v, _| v.state == State::Failed(want.clone()))
    });
    let mut vcx = painted(cx, &g);
    let retry = vcx.debug_bounds("graph-retry").expect("Réessayer");
    vcx.simulate_click(retry.center(), Modifiers::none());
    vcx.run_until_parked();
    until(cx, "rouvert", |_| opens(&g.fake) == 2);
}

/// Toutes les 60 s, le graphe est rouvert (bail renouvelé).
#[gpui::test]
fn lease_renewed_every_minute(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 0)),
            ("GitGraphOpen", info("g1", 0)),
        ],
    );
    let v = view(cx, &g);
    until(cx, "ouvert", |cx| v.read_with(cx, |v, _| v.info.is_some()));
    assert_eq!(opens(&g.fake), 1);
    cx.executor().advance_clock(LEASE_RENEW);
    until(cx, "bail renouvelé", |_| opens(&g.fake) == 2);
}

/// Une page dont la table des références dépasse la nôtre : le graphe rouvert.
#[gpui::test]
fn refs_len_beyond_table_reopens(cx: &mut TestAppContext) {
    let mut first = v1::GraphInfo {
        graph_id: "g1".into(),
        generation: 1,
        ready: 3,
        lanes: 1,
        ..Default::default()
    };
    first.refs = vec![v1::GraphRef::default(); 3];
    let mut p = page("g1", 0, 3, 3);
    p.refs_len = 5;
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", response::Result::GraphInfo(first.clone())),
            ("GitGraphOpen", response::Result::GraphInfo(first)),
            ("GitGraphRows", response::Result::GraphRows(p)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 0);
    until(cx, "table relue", |_| opens(&g.fake) == 2);
}

/// Zoom à 200 % : ligne peinte à 52 px, couloir à 28 px.
#[gpui::test]
fn graph_rows_scale_with_zoom(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 3)),
            ("GitGraphRows", rows("g1", 0, 3, 3)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 0);
    cx.update(|cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
    let mut vcx = painted(cx, &g);
    let row = vcx.debug_bounds("graph-row-0").unwrap();
    let col = vcx.debug_bounds("graph-col-0").unwrap();
    assert_eq!(row.size.height, px(52.));
    assert_eq!(col.size.width, px(28.));
}

/// Flèches dans la liste : sélection, écrite dans la feuille (`selected`, sha en hexadécimal).
#[gpui::test]
fn arrows_select_and_write_leaf(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 3)),
            ("GitGraphRows", rows("g1", 0, 3, 3)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 2);
    let mut vcx = painted(cx, &g);
    let focus = v.read_with(&vcx, |v, _| v.focus.clone());
    vcx.update(|window, cx| window.focus(&focus, cx));
    vcx.dispatch_action(SelectNext);
    vcx.dispatch_action(SelectNext);
    vcx.run_until_parked();
    cx.executor().advance_clock(SELECT_WRITE);
    cx.run_until_parked();
    let sha = hex(&[1u32.to_be_bytes(); 5].concat());
    assert_eq!(
        v.read_with(cx, |v, _| v.selected.clone().map(|s| hex(&s))),
        Some(sha.clone())
    );
    let leaves = graph_leaves(cx, &g);
    assert_eq!(leaves[0]["selected"], Value::String(sha));
    vcx.dispatch_action(SelectLast);
    vcx.run_until_parked();
    assert_eq!(v.read_with(cx, |v, _| v.current()), Some(2));
}

#[test]
fn dates_in_french() {
    assert_eq!(relative(1_000, 990), "à l'instant");
    assert_eq!(relative(10_000, 10_000 - 3 * 3_600), "il y a 3 h");
    assert_eq!(relative(0, -2 * 365 * 86_400), "il y a 2 ans");
    assert_eq!(absolute(0, None), "1970-01-01 00:00 UTC");
    assert_eq!(absolute(1_798_303_500, None), "2026-12-26 16:45 UTC");
    // Heure locale : décalée, sans « UTC », et le jour change à minuit local.
    assert_eq!(absolute(1_798_303_500, Some(3_600)), "2026-12-26 17:45");
    assert_eq!(absolute(1_798_303_500, Some(8 * 3_600)), "2026-12-27 00:45");
    assert_eq!(absolute(0, Some(-3_600)), "1969-12-31 23:00");
    assert_eq!(unhex(&hex(&[0, 0xab, 0xff])), Some(vec![0, 0xab, 0xff]));
    assert_eq!(unhex("zz"), None);
}

/// Chemin réel : ⌘⇧H ouvre l'onglet (sa place prend le focus), ↓ atteint la liste du graphe.
#[gpui::test]
fn arrows_reach_graph_after_open(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        None,
        vec![
            ("GitGraphOpen", info("g1", 3)),
            ("GitGraphRows", rows("g1", 0, 3, 3)),
        ],
    );
    let mut vcx = painted(cx, &g);
    vcx.dispatch_action(OpenGitGraph);
    vcx.run_until_parked();
    let area = g.win.2.read_with(cx, |s, _| s.workspace.clone().unwrap());
    until(cx, "vue du graphe", |cx| {
        area.read_with(cx, |a, _| !a.leaf_views.is_empty())
    });
    let v = area
        .read_with(cx, |a, _| a.leaf_views.values().next().cloned().unwrap())
        .downcast::<GraphView>()
        .unwrap();
    loaded(cx, &v, 0);
    let mut vcx = painted(cx, &g);
    vcx.dispatch_action(SelectNext);
    vcx.run_until_parked();
    assert_eq!(v.read_with(cx, |v, _| v.current()), Some(0));
}

/// T5 tour 1 (a) : une page en échec (autre que `not_found`) n'est pas redemandée à chaque image ;
/// ses lignes disent l'échec, puis un nouvel essai part après 2 s.
#[gpui::test]
fn page_error_backs_off(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 3)),
            ("GitGraphRows", refused("git_failed", "boom")),
            ("GitGraphRows", rows("g1", 0, 3, 3)),
        ],
    );
    let v = view(cx, &g);
    until(cx, "page demandée", |_| !row_requests(&g.fake).is_empty());
    for _ in 0..3 {
        painted(cx, &g);
    }
    assert_eq!(row_requests(&g.fake).len(), 1, "redemandée à chaque image");
    assert!(shown(cx, &g, "graph-failed-0"));
    cx.executor().advance_clock(Duration::from_secs(2));
    painted(cx, &g);
    loaded(cx, &v, 0);
    assert_eq!(row_requests(&g.fake).len(), 2);
}

/// T5 tour 1 (b) : les flèches n'écrivent la feuille qu'une fois, après une courte pause.
#[gpui::test]
fn selection_writes_debounced(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 5)),
            ("GitGraphRows", rows("g1", 0, 5, 5)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 4);
    let mut vcx = painted(cx, &g);
    let focus = v.read_with(&vcx, |v, _| v.focus.clone());
    vcx.update(|window, cx| window.focus(&focus, cx));
    for _ in 0..3 {
        vcx.dispatch_action(SelectNext);
    }
    vcx.run_until_parked();
    assert_eq!(v.read_with(cx, |v, _| v.writes), 0, "écrit à chaque touche");
    cx.executor().advance_clock(SELECT_WRITE);
    cx.run_until_parked();
    assert_eq!(v.read_with(cx, |v, _| v.writes), 1);
    let sha = hex(&[2u32.to_be_bytes(); 5].concat());
    assert_eq!(graph_leaves(cx, &g)[0]["selected"], Value::String(sha));
}

/// T5 tour 1 (c) : page coupée par le démon (4 Mio) : sa fin dit « tronqué », jamais redemandée.
#[gpui::test]
fn cut_page_shows_marker(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 5)),
            ("GitGraphRows", rows("g1", 0, 2, 5)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 1);
    for _ in 0..3 {
        painted(cx, &g);
    }
    assert_eq!(row_requests(&g.fake).len(), 1, "page coupée redemandée");
    assert!(shown(cx, &g, "graph-cut-2"));
    assert!(!shown(cx, &g, "graph-skeleton-2"));
}

// T6 : barre d'outils.

/// Page de la génération `generation`, lignes décalées de `shift` (la ligne i porte le sha de i - shift),
/// sujets « g<generation> sujet <i> ».
fn shifted(id: &str, generation: u64, n: u32, shift: u32) -> response::Result {
    let mut p = page(id, 0, n, n);
    p.generation = generation;
    for (i, r) in p.rows.iter_mut().enumerate() {
        let i = i as u32;
        r.sha = [i.saturating_sub(shift).to_be_bytes(); 5].concat();
        r.subject = format!("g{generation} sujet {i}");
    }
    response::Result::GraphRows(p)
}

fn sha(i: u32) -> Vec<u8> {
    [i.to_be_bytes(); 5].concat()
}

fn matches(id: &str, generation: u64, rows: &[u32]) -> response::Result {
    response::Result::GraphMatches(v1::GraphMatches {
        graph_id: id.into(),
        generation,
        rows: rows.to_vec(),
        ..Default::default()
    })
}

/// `(kind, query)` de chaque `GitGraphSearch` envoyé.
fn searches(fake: &Fake) -> Vec<(v1::GraphSearchKind, String)> {
    fake.sent(|m| match m {
        Method::GitGraphSearch(s) => Some((s.kind(), s.query.clone())),
        _ => None,
    })
}

fn graph_opens(fake: &Fake) -> Vec<v1::GraphFilter> {
    fake.sent(|m| match m {
        Method::GitGraphOpen(o) => o.filter.clone(),
        _ => None,
    })
}

fn leaf_with(filter: &str, selected: Option<&[u8]>) -> String {
    let selected = selected.map_or(String::new(), |s| format!(r#","selected":"{}""#, hex(s)));
    format!(
        r#"{{"view":"graph","id":"v-1","active":true,"workspace":"lab","filter":{filter}{selected}}}"#
    )
}

fn type_in(vcx: &mut VisualTestContext, input: &Entity<InputState>, text: &str) {
    let text = text.to_owned();
    vcx.update(|window, cx| input.update(cx, |s, cx| s.set_value(text, window, cx)));
    vcx.update(|window, cx| window.focus(&input.focus_handle(cx), cx));
    vcx.run_until_parked();
}

fn count_text(cx: &mut TestAppContext, v: &Entity<GraphView>) -> Option<String> {
    v.read_with(cx, |v, _| v.bar.count())
}

/// Entrée : `TEXT` envoyé, première correspondance (ligne 2) choisie ; Entrée : la suivante sans
/// relancer ; Maj-Entrée : la précédente, « 1 / 2 ».
#[gpui::test]
fn search_next_prev(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 10)),
            ("GitGraphRows", rows("g1", 0, 10, 10)),
            ("GitGraphSearch", matches("g1", 1, &[2, 5])),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 9);
    let mut vcx = painted(cx, &g);
    let input = v.read_with(&vcx, |v, _| v.bar.input.clone());
    type_in(&mut vcx, &input, "sujet");
    vcx.simulate_keystrokes("enter");
    until(cx, "première", |cx| {
        v.read_with(cx, |v, _| v.current() == Some(2))
    });
    assert_eq!(
        searches(&g.fake),
        [(v1::GraphSearchKind::Text, "sujet".into())]
    );
    assert_eq!(count_text(cx, &v).as_deref(), Some("1 / 2"));
    let mut vcx = frame(cx, g.win.1);
    vcx.simulate_keystrokes("enter");
    until(cx, "suivante", |cx| {
        v.read_with(cx, |v, _| v.current() == Some(5))
    });
    assert_eq!(count_text(cx, &v).as_deref(), Some("2 / 2"));
    let mut vcx = frame(cx, g.win.1);
    vcx.simulate_keystrokes("shift-enter");
    until(cx, "précédente", |cx| {
        v.read_with(cx, |v, _| v.current() == Some(2))
    });
    assert_eq!(count_text(cx, &v).as_deref(), Some("1 / 2"));
    assert_eq!(searches(&g.fake).len(), 1, "relancée sans changement");
    assert!(shown(cx, &g, "graph-search-count"));
}

/// « Chercher dans le code (-S) » : `CODE` ; « Annuler » : `CODE` à requête vide.
#[gpui::test]
fn code_search_cancel(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 3)),
            ("GitGraphRows", rows("g1", 0, 3, 3)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 0);
    let mut vcx = painted(cx, &g);
    let input = v.read_with(&vcx, |v, _| v.bar.input.clone());
    type_in(&mut vcx, &input, "needle");
    g.fake.held.lock().unwrap().insert("GitGraphSearch".into());
    let mut vcx = painted(cx, &g);
    crate::source_control::tests::click(&mut vcx, "graph-code-search");
    until(cx, "-S envoyé", |_| !searches(&g.fake).is_empty());
    let mut vcx = painted(cx, &g);
    crate::source_control::tests::click(&mut vcx, "graph-code-cancel");
    g.fake.held.lock().unwrap().clear();
    let code = v1::GraphSearchKind::Code;
    until(cx, "annulée", |_| {
        searches(&g.fake) == [(code, "needle".into()), (code, String::new())]
    });
    assert!(shown(cx, &g, "graph-code-search"));
}

/// « Premier parent » : `GitGraphOpen { first_parent }`, filtre écrit, sélection retrouvée par `SHA`.
#[gpui::test]
fn filter_change_reopens_and_keeps_selection(cx: &mut TestAppContext) {
    let leaf = leaf_with("{}", Some(&sha(0)));
    let g = graph_fake(
        cx,
        Some(&leaf),
        vec![
            ("GitGraphOpen", info("g1", 3)),
            ("GitGraphOpen", info("g2", 3)),
            ("GitGraphRows", shifted("g1", 1, 3, 0)),
            ("GitGraphRows", shifted("g2", 1, 3, 1)),
            ("GitGraphSearch", matches("g1", 1, &[0])),
            ("GitGraphSearch", matches("g2", 1, &[1])),
            ("GitGraphSearch", matches("g2", 1, &[1])),
        ],
    );
    let v = view(cx, &g);
    until(cx, "sélection restaurée", |cx| {
        v.read_with(cx, |v, _| v.cursor == Some(0))
    });
    // Assez large pour les bascules en ligne (sinon dans « ⋯ »).
    painted_wide(cx, &g, 1600.);
    crate::source_control::tests::click(&mut frame(cx, g.win.1), "graph-first-parent");
    until(cx, "rouvert", |_| graph_opens(&g.fake).len() == 2);
    assert!(graph_opens(&g.fake)[1].first_parent);
    until(cx, "resélectionnée", |cx| {
        v.read_with(cx, |v, _| {
            v.info.as_ref().is_some_and(|i| i.graph_id == "g2") && v.cursor == Some(1)
        })
    });
    let sha0 = hex(&sha(0));
    let asked = searches(&g.fake);
    assert!(
        asked[1..].contains(&(v1::GraphSearchKind::Sha, sha0.clone())),
        "{asked:?}"
    );
    assert_eq!(graph_leaves(cx, &g)[0]["filter"]["first_parent"], true);
    assert_eq!(v.read_with(cx, |v, _| v.selected.clone()), Some(sha(0)));
}

/// Génération 2 où la ligne du haut a glissé de 1 : la liste la suit, aucune page de la 1 gardée.
#[gpui::test]
fn swap_keeps_top_row(cx: &mut TestAppContext) {
    let mut second = v1::GraphInfo {
        graph_id: "g1".into(),
        generation: 2,
        ready: 300,
        lanes: 1,
        ..Default::default()
    };
    second.complete = true;
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 300)),
            ("GitGraphOpen", response::Result::GraphInfo(second)),
            ("GitGraphRows", shifted("g1", 1, 300, 0)),
            ("GitGraphRows", shifted("g1", 2, 300, 1)),
            ("GitGraphSearch", matches("g1", 2, &[11])),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 20);
    v.update(cx, |v, _| {
        v.scroll.scroll_to_item_strict(10, ScrollStrategy::Top)
    });
    painted(cx, &g);
    assert_eq!(v.read_with(cx, |v, _| v.visible.start), 10);
    cx.executor().advance_clock(LEASE_RENEW);
    until(cx, "haut suivi", |cx| {
        painted(cx, &g);
        v.read_with(cx, |v, _| v.visible.start == 11)
    });
    assert_eq!(
        searches(&g.fake),
        [(v1::GraphSearchKind::Sha, hex(&sha(10)))]
    );
    loaded(cx, &v, 11);
    v.read_with(cx, |v, _| {
        assert_eq!(v.cache.generation(), 2);
        assert_eq!(v.cache.get(11).unwrap().subject, "g2 sujet 11");
    });
}

fn info_with(f: impl FnOnce(&mut v1::GraphInfo)) -> response::Result {
    let mut i = v1::GraphInfo {
        graph_id: "g1".into(),
        generation: 1,
        ready: 3,
        lanes: 1,
        complete: true,
        commit_graph: true,
        ..Default::default()
    };
    f(&mut i);
    response::Result::GraphInfo(i)
}

/// Plus de 2 000 pointes cochées : « Graphe lent : 28 228 références », la liste reste là.
#[gpui::test]
fn slow_warning_shown(cx: &mut TestAppContext) {
    let leaf = leaf_with(r#"{"remotes":true}"#, None);
    let g = graph_fake(
        cx,
        Some(&leaf),
        vec![
            (
                "GitGraphOpen",
                info_with(|i| {
                    i.slow = true;
                    i.remote_refs = 28_228;
                    i.tags = 7;
                }),
            ),
            ("GitGraphRows", rows("g1", 0, 3, 3)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 0);
    assert!(shown(cx, &g, "graph-slow"));
    assert!(shown(cx, &g, "graph-subject-0"));
    v.read_with(cx, |v, _| {
        let text = toolbar::slow_text(v.info.as_ref().unwrap(), &v.filter);
        assert_eq!(text, "Graphe lent : 28 228 références");
    });
}

/// Flux coupé par le démon, commits illisibles : une ligne discrète dans la barre, sans bandeau ; rien
/// à dire quand le graphe est entier.
#[gpui::test]
fn partial_history_noted(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            (
                "GitGraphOpen",
                info_with(|i| {
                    i.truncated = true;
                    i.skipped = 3;
                }),
            ),
            ("GitGraphRows", rows("g1", 0, 3, 3)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 0);
    assert!(shown(cx, &g, "graph-partial"));
    // Dite en entier : ni coupée par le bord de la barre, ni sous un autre bandeau.
    let mut vcx = painted(cx, &g);
    let (note, toolbar) = (
        vcx.debug_bounds("graph-partial").unwrap(),
        vcx.debug_bounds("graph-toolbar").unwrap(),
    );
    assert!(note.right() <= toolbar.right(), "{note:?} {toolbar:?}");
    assert!(!shown(cx, &g, "graph-slow"));
    v.update(cx, |v, _| {
        let i = v.info.as_mut().unwrap();
        (i.truncated, i.skipped) = (false, 0);
    });
    assert!(!shown(cx, &g, "graph-partial"));
}

/// Commit-graph absent, flux en cours : « Lecture de l'historique… » et « Accélérer le graphe »,
/// dont le clic envoie `GitRefOp` 22 dans l'espace de la vue.
#[gpui::test]
fn accelerate_button_when_no_commit_graph(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            (
                "GitGraphOpen",
                info_with(|i| {
                    i.commit_graph = false;
                    i.complete = false;
                }),
            ),
            ("GitGraphRows", {
                let mut p = page("g1", 0, 3, 3);
                p.complete = false;
                response::Result::GraphRows(p)
            }),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 0);
    assert!(shown(cx, &g, "graph-reading"));
    let mut vcx = painted(cx, &g);
    crate::source_control::tests::click(&mut vcx, "graph-accelerate");
    let ops = |fake: &Fake| {
        fake.sent(|m| match m {
            Method::GitRefOp(r) => Some((r.workspace_id.clone(), r.kind)),
            _ => None,
        })
    };
    until(cx, "GitRefOp", |_| !ops(&g.fake).is_empty());
    assert_eq!(ops(&g.fake), [("lab".to_owned(), 22)]);
}

/// Filtre d'auteur : « Filtré par auteur : liste sans couloirs », filtre envoyé.
#[gpui::test]
fn author_filter_flat_notice(cx: &mut TestAppContext) {
    let leaf = leaf_with(r#"{"authors":["Ann"]}"#, None);
    let g = graph_fake(
        cx,
        Some(&leaf),
        vec![
            ("GitGraphOpen", info_with(|i| i.flat = true)),
            ("GitGraphRows", rows("g1", 0, 3, 3)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 0);
    assert!(shown(cx, &g, "graph-flat-notice"));
    assert_eq!(graph_opens(&g.fake)[0].authors, ["Ann"]);
    assert_eq!(
        toolbar::FLAT_NOTICE,
        "Filtré par auteur : liste sans couloirs"
    );
}

/// Zoom à 200 % : la barre deux fois plus haute.
#[gpui::test]
fn toolbar_scales_with_zoom(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 3)),
            ("GitGraphRows", rows("g1", 0, 3, 3)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 0);
    let mut vcx = painted(cx, &g);
    let at_100 = vcx
        .debug_bounds("graph-toolbar")
        .expect("barre")
        .size
        .height;
    cx.update(|cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
    let mut vcx = painted(cx, &g);
    let at_200 = vcx.debug_bounds("graph-toolbar").unwrap().size.height;
    assert_eq!(at_100, px(toolbar::TOOLBAR_H));
    assert_eq!(at_200, at_100 * 2.);
}

/// ⌘F (Ctrl-F ailleurs) dans le graphe : le champ prend le focus ; Échap le rend à la liste.
#[gpui::test]
fn find_focuses_field_escape_returns(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 3)),
            ("GitGraphRows", rows("g1", 0, 3, 3)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 0);
    let mut vcx = painted(cx, &g);
    let (focus, input) = v.read_with(&vcx, |v, _| (v.focus.clone(), v.bar.input.clone()));
    vcx.update(|window, cx| window.focus(&focus, cx));
    vcx.dispatch_action(toolbar::GraphFind);
    vcx.run_until_parked();
    let field = vcx.update(|window, cx| input.focus_handle(cx).is_focused(window));
    assert!(field, "champ sans focus");
    type_in(&mut vcx, &input, "sujet");
    vcx.simulate_keystrokes("escape");
    let list = vcx.update(|window, _| focus.is_focused(window));
    assert!(list, "liste sans focus");
}

/// Génération 2 arrivée par une page avant les infos : la sélection n'est pas prise sur la ligne de
/// même indice de la génération 2 ; elle est retrouvée par son sha.
#[gpui::test]
fn page_first_swap_keeps_selection(cx: &mut TestAppContext) {
    let leaf = leaf_with("{}", Some(&sha(5)));
    let mut second = v1::GraphInfo {
        graph_id: "g1".into(),
        generation: 2,
        ready: 10,
        lanes: 1,
        complete: true,
        ..Default::default()
    };
    second.commit_graph = true;
    let g = graph_fake_held(
        cx,
        Some(&leaf),
        vec![
            ("GitGraphOpen", info("g1", 10)),
            ("GitGraphOpen", response::Result::GraphInfo(second)),
            ("GitGraphSearch", matches("g1", 1, &[5])),
            ("GitGraphSearch", matches("g1", 2, &[6])),
            ("GitGraphRows", shifted("g1", 2, 10, 1)),
        ],
        &["GitGraphRows"],
    );
    let v = view(cx, &g);
    until(cx, "sélection restaurée", |cx| {
        v.read_with(cx, |v, _| v.cursor == Some(5))
    });
    g.fake.held.lock().unwrap().clear();
    until(cx, "génération 2", |cx| {
        v.read_with(cx, |v, _| {
            v.info.as_ref().is_some_and(|i| i.generation == 2)
        })
    });
    until(cx, "retrouvée", |cx| {
        v.read_with(cx, |v, _| v.cursor == Some(6))
    });
    let sha5 = (v1::GraphSearchKind::Sha, hex(&sha(5)));
    assert_eq!(searches(&g.fake), [sha5.clone(), sha5]);
    cx.executor().advance_clock(SELECT_WRITE);
    cx.run_until_parked();
    assert_eq!(
        graph_leaves(cx, &g)[0]["selected"],
        Value::String(hex(&sha(5)))
    );
}

// T7 : détail du commit.

/// Détail du commit `ix`, message à trois lignes, signature `N`.
fn commit_detail(ix: u32) -> v1::CommitDetail {
    v1::CommitDetail {
        sha: hex(&sha(ix)),
        author_name: "Ann".into(),
        author_email: "ann@x.org".into(),
        author_time: 1_798_303_500,
        committer_name: "Bob".into(),
        committer_email: "bob@x.org".into(),
        committer_time: 1_798_303_600,
        message: format!("Sujet {ix}\n\nCorps"),
        signature: "N".into(),
        ..Default::default()
    }
}

fn detail_reply(d: v1::CommitDetail) -> response::Result {
    response::Result::CommitDetail(d)
}

/// `(workspace_id, sha)` de chaque `GitCommitGet` envoyé.
fn detail_gets(fake: &Fake) -> Vec<(String, String)> {
    fake.sent(|m| match m {
        Method::GitCommitGet(r) => Some((r.workspace_id.clone(), r.sha.clone())),
        _ => None,
    })
}

/// Sha du détail montré.
fn shown_sha(cx: &mut TestAppContext, v: &Entity<GraphView>) -> Option<String> {
    v.read_with(cx, |v, _| v.detail.shown.as_ref().map(|d| d.sha.clone()))
}

/// Feuille dont la ligne `ix` est déjà choisie (retrouvée par `SHA`) ; réponses du démon à la suite.
fn picked(
    cx: &mut TestAppContext,
    ix: u32,
    mut replies: Vec<(&str, response::Result)>,
) -> (G, Entity<GraphView>) {
    let leaf = leaf_with("{}", Some(&sha(ix)));
    replies.splice(
        0..0,
        [
            ("GitGraphOpen", info("g1", 5)),
            ("GitGraphRows", rows("g1", 0, 5, 5)),
            ("GitGraphSearch", matches("g1", 1, &[ix])),
        ],
    );
    let g = graph_fake(cx, Some(&leaf), replies);
    let v = view(cx, &g);
    until(cx, "sélection retrouvée", |cx| {
        v.read_with(cx, |v, _| v.current() == Some(ix as usize))
    });
    (g, v)
}

/// Deux sélections rapides : un seul `GitCommitGet`, celui du dernier sha, après l'anti-rebond ; sans
/// sélection, un mot, jamais un volet vide.
#[gpui::test]
fn detail_follows_selection(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 5)),
            ("GitGraphRows", rows("g1", 0, 5, 5)),
            ("GitCommitGet", detail_reply(commit_detail(2))),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 4);
    assert!(shown(cx, &g, "graph-detail"));
    assert!(shown(cx, &g, "graph-detail-hint"));
    let mut vcx = painted(cx, &g);
    let focus = v.read_with(&vcx, |v, _| v.focus.clone());
    vcx.update(|window, cx| window.focus(&focus, cx));
    for _ in 0..3 {
        vcx.dispatch_action(SelectNext);
    }
    vcx.run_until_parked();
    assert!(detail_gets(&g.fake).is_empty(), "demandé sans attendre");
    cx.executor().advance_clock(detail::DETAIL_DEBOUNCE);
    until(cx, "détail lu", |cx| shown_sha(cx, &v).is_some());
    assert_eq!(
        detail_gets(&g.fake),
        [("lab".to_owned(), hex(&sha(2)))],
        "un seul, du dernier sha"
    );
    assert_eq!(shown_sha(cx, &v), Some(hex(&sha(2))));
    assert!(shown(cx, &g, "graph-detail-sha"));
    assert!(!shown(cx, &g, "graph-detail-hint"));
}

/// Réponse pour un sha qui n'est plus choisi : jetée.
#[gpui::test]
fn stale_detail_dropped(cx: &mut TestAppContext) {
    let g = graph_fake_held(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 5)),
            ("GitGraphRows", rows("g1", 0, 5, 5)),
            ("GitCommitGet", detail_reply(commit_detail(0))),
            ("GitCommitGet", detail_reply(commit_detail(1))),
        ],
        &["GitCommitGet"],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 4);
    let mut vcx = painted(cx, &g);
    let focus = v.read_with(&vcx, |v, _| v.focus.clone());
    vcx.update(|window, cx| window.focus(&focus, cx));
    vcx.dispatch_action(SelectNext);
    vcx.run_until_parked();
    cx.executor().advance_clock(detail::DETAIL_DEBOUNCE);
    until(cx, "premier détail demandé", |_| {
        detail_gets(&g.fake).len() == 1
    });
    // Le choix change avant la réponse ; le démon répond alors pour l'ancien sha.
    vcx.dispatch_action(SelectNext);
    vcx.run_until_parked();
    g.fake.held.lock().unwrap().clear();
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_millis(400) {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(shown_sha(cx, &v), None, "réponse d'un autre sha montrée");
    assert!(shown(cx, &g, "graph-detail-loading"));
    cx.executor().advance_clock(detail::DETAIL_DEBOUNCE);
    until(cx, "détail du bon sha", |cx| shown_sha(cx, &v).is_some());
    assert_eq!(shown_sha(cx, &v), Some(hex(&sha(1))));
}

/// Un parent cliqué : recherche `SHA`, puis il est choisi, et son détail suit.
#[gpui::test]
fn parent_click_selects_parent(cx: &mut TestAppContext) {
    let mut d = commit_detail(1);
    d.parents = vec![hex(&sha(0))];
    let (g, v) = picked(
        cx,
        1,
        vec![
            ("GitCommitGet", detail_reply(d)),
            ("GitGraphSearch", matches("g1", 1, &[0])),
            ("GitCommitGet", detail_reply(commit_detail(0))),
        ],
    );
    cx.executor().advance_clock(detail::DETAIL_DEBOUNCE);
    until(cx, "détail lu", |cx| shown_sha(cx, &v).is_some());
    let mut vcx = painted(cx, &g);
    crate::source_control::tests::click(&mut vcx, "graph-detail-parent-0");
    let sha_search = (v1::GraphSearchKind::Sha, hex(&sha(0)));
    until(cx, "parent cherché", |_| {
        searches(&g.fake).contains(&sha_search)
    });
    until(cx, "parent choisi", |cx| {
        v.read_with(cx, |v, _| {
            v.current() == Some(0) && v.selected == Some(sha(0))
        })
    });
    cx.executor().advance_clock(detail::DETAIL_DEBOUNCE);
    until(cx, "détail du parent", |cx| {
        shown_sha(cx, &v) == Some(hex(&sha(0)))
    });
    assert_eq!(
        detail_gets(&g.fake),
        [
            ("lab".to_owned(), hex(&sha(1))),
            ("lab".to_owned(), hex(&sha(0)))
        ]
    );
}

/// Fichiers (lettre, +/−, renommage, binaire), liste tronquée, parents tronqués, signature non
/// vérifiée d'un emplacement non approuvé, message à trois lignes : tout est dit.
#[gpui::test]
fn files_and_truncation(cx: &mut TestAppContext) {
    let file = |path: &str, old: &str, status: &str, added, deleted, binary| v1::CommitDetailFile {
        path: path.into(),
        old_path: old.into(),
        status: status.into(),
        added,
        deleted,
        binary,
    };
    let mut d = commit_detail(2);
    d.parents = vec![hex(&sha(1))];
    d.parents_truncated = true;
    d.signature = String::new();
    d.files = vec![
        file("src/a.rs", "", "M", 3, 1, false),
        file("src/new.rs", "src/old.rs", "R", 0, 0, false),
        file("logo.png", "", "A", 0, 0, true),
    ];
    d.files_truncated = true;
    let (g, v) = picked(cx, 2, vec![("GitCommitGet", detail_reply(d))]);
    cx.executor().advance_clock(detail::DETAIL_DEBOUNCE);
    until(cx, "détail lu", |cx| shown_sha(cx, &v).is_some());
    for selector in [
        "graph-detail-sha",
        "graph-detail-copy",
        "graph-detail-parent-0",
        "graph-detail-parents-more",
        "graph-detail-signature",
        "graph-detail-message",
        "graph-detail-file-0",
        "graph-detail-file-1",
        "graph-detail-file-2",
        "graph-detail-files-more",
    ] {
        assert!(shown(cx, &g, selector), "{selector} absent");
    }
    assert!(!shown(cx, &g, "graph-detail-file-3"));
    let mut vcx = painted(cx, &g);
    let message = vcx.debug_bounds("graph-detail-message").unwrap();
    assert!(
        message.size.height >= px(3. * 14.),
        "message sur une ligne : {:?}",
        message.size
    );
}

/// Clic sur un fichier du détail : un onglet de diff du commit (`COMMIT`, sha du détail, premier
/// parent) sur ce fichier, ancien nom compris (J5b, branché à la fusion avec J5c).
#[gpui::test]
fn detail_file_opens_commit_diff(cx: &mut TestAppContext) {
    let file = |path: &str, old: &str, status: &str| v1::CommitDetailFile {
        path: path.into(),
        old_path: old.into(),
        status: status.into(),
        ..Default::default()
    };
    let mut d = commit_detail(2);
    d.files = vec![
        file("src/a.rs", "", "M"),
        file("src/new.rs", "src/old.rs", "R"),
    ];
    let (g, v) = picked(cx, 2, vec![("GitCommitGet", detail_reply(d))]);
    cx.executor().advance_clock(detail::DETAIL_DEBOUNCE);
    until(cx, "détail lu", |cx| shown_sha(cx, &v).is_some());
    let mut vcx = painted(cx, &g);
    let row = vcx.debug_bounds("graph-detail-file-1").expect("fichier");
    vcx.simulate_click(row.center(), Modifiers::none());
    vcx.run_until_parked();
    let diffs = leaves_of(cx, &g, "diff");
    assert_eq!(diffs.len(), 1, "{diffs:?}");
    assert_eq!(diffs[0]["workspace"], "lab");
    assert_eq!(
        diffs[0]["source"],
        serde_json::json!({"kind": "commit", "a": hex(&sha(2))})
    );
    assert_eq!(diffs[0]["path"], "src/new.rs");
    assert_eq!(diffs[0]["old_path"], "src/old.rs");
}

/// Clavier : la liste des fichiers du détail prend le focus (arrêt de Tab) ; ↓ y choisit le fichier
/// suivant sans bouger la ligne du graphe, Entrée ouvre son diff.
#[gpui::test]
fn detail_files_keyboard(cx: &mut TestAppContext) {
    let file = |path: &str, old: &str, status: &str| v1::CommitDetailFile {
        path: path.into(),
        old_path: old.into(),
        status: status.into(),
        ..Default::default()
    };
    let mut d = commit_detail(2);
    d.files = vec![
        file("src/a.rs", "", "M"),
        file("src/new.rs", "src/old.rs", "R"),
    ];
    let (g, v) = picked(cx, 2, vec![("GitCommitGet", detail_reply(d))]);
    cx.executor().advance_clock(detail::DETAIL_DEBOUNCE);
    until(cx, "détail lu", |cx| shown_sha(cx, &v).is_some());
    let mut vcx = painted(cx, &g);
    let focus = v.read_with(&vcx, |v, _| v.files_focus.clone());
    assert!(focus.tab_stop, "la liste des fichiers est un arrêt de Tab");
    vcx.update(|window, cx| window.focus(&focus, cx));
    vcx.run_until_parked();
    assert!(shown(cx, &g, "graph-detail-files"));
    let mut vcx = painted(cx, &g);
    vcx.simulate_keystrokes("down down up down enter");
    vcx.run_until_parked();
    assert_eq!(
        v.read_with(cx, |v, _| v.current()),
        Some(2),
        "ligne du graphe"
    );
    let diffs = leaves_of(cx, &g, "diff");
    assert_eq!(diffs.len(), 1, "{diffs:?}");
    assert_eq!(diffs[0]["path"], "src/new.rs");
}

/// Signature connue : une ligne ; `N` : aucune.
#[gpui::test]
fn no_signature_line_without_signature(cx: &mut TestAppContext) {
    let (g, v) = picked(
        cx,
        2,
        vec![("GitCommitGet", detail_reply(commit_detail(2)))],
    );
    cx.executor().advance_clock(detail::DETAIL_DEBOUNCE);
    until(cx, "détail lu", |cx| shown_sha(cx, &v).is_some());
    assert!(shown(cx, &g, "graph-detail-sha"));
    assert!(!shown(cx, &g, "graph-detail-signature"));
    assert!(!shown(cx, &g, "graph-detail-parents-more"));
    assert!(!shown(cx, &g, "graph-detail-files-more"));
}

/// « Copier » : le sha entier au presse-papiers.
#[gpui::test]
fn copy_button_copies_sha(cx: &mut TestAppContext) {
    let (g, v) = picked(
        cx,
        2,
        vec![("GitCommitGet", detail_reply(commit_detail(2)))],
    );
    cx.executor().advance_clock(detail::DETAIL_DEBOUNCE);
    until(cx, "détail lu", |cx| shown_sha(cx, &v).is_some());
    let mut vcx = painted(cx, &g);
    crate::source_control::tests::click(&mut vcx, "graph-detail-copy");
    let copied = cx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(copied, Some(hex(&sha(2))));
}

/// Lecture refusée : la raison et « Réessayer », qui relit sans attendre.
#[gpui::test]
fn detail_error_retries(cx: &mut TestAppContext) {
    let (g, v) = picked(
        cx,
        2,
        vec![
            ("GitCommitGet", refused("git_failed", "boom")),
            ("GitCommitGet", detail_reply(commit_detail(2))),
        ],
    );
    cx.executor().advance_clock(detail::DETAIL_DEBOUNCE);
    until(cx, "refus", |cx| {
        v.read_with(cx, |v, _| v.detail.error.is_some())
    });
    assert!(shown(cx, &g, "graph-detail-error"));
    let mut vcx = painted(cx, &g);
    crate::source_control::tests::click(&mut vcx, "graph-detail-retry");
    until(cx, "relu", |cx| shown_sha(cx, &v).is_some());
    assert_eq!(detail_gets(&g.fake).len(), 2);
    assert!(!shown(cx, &g, "graph-detail-error"));
}

/// Image à `width` px, fenêtre active, 700 de haut ; deux images : la mesure de la vue, puis la mise
/// en page qui en dépend.
fn painted_wide(cx: &mut TestAppContext, g: &G, width: f32) {
    for _ in 0..2 {
        let mut vcx = frame(cx, g.win.1);
        vcx.simulate_resize(size(px(width), px(700.)));
        vcx.update(|window, _| window.activate_window());
        vcx.run_until_parked();
    }
    frame(cx, g.win.1);
}

/// À 100 %, une vue large met le volet à droite ; à 200 %, 1 800 px ne font plus que 900 : il reste
/// sous la liste.
#[gpui::test]
fn detail_split_scales_with_zoom(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 3)),
            ("GitGraphRows", rows("g1", 0, 3, 3)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 0);
    painted_wide(cx, &g, 1800.);
    let mut vcx = frame(cx, g.win.1);
    let (list, pane) = (
        vcx.debug_bounds("graph-list").expect("liste"),
        vcx.debug_bounds("graph-detail").expect("volet"),
    );
    assert!(pane.left() >= list.right(), "{list:?} {pane:?}");
    cx.update(|cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
    painted_wide(cx, &g, 1800.);
    let mut vcx = frame(cx, g.win.1);
    let (list, pane) = (
        vcx.debug_bounds("graph-list").unwrap(),
        vcx.debug_bounds("graph-detail").unwrap(),
    );
    assert!(pane.top() >= list.bottom(), "{list:?} {pane:?}");
    assert_eq!(pane.left(), list.left());
    // Volet sous la liste à 200 % : sa hauteur par défaut (300) est doublée.
    assert!(pane.size.height >= px(2. * 180.), "{pane:?}");
}

/// Poignée tirée bien au-delà de chaque bord : la liste et le volet gardent 180 px (à 100 %).
#[gpui::test]
fn detail_resize_keeps_both_sides(cx: &mut TestAppContext) {
    use gpui::{MouseButton, MouseMoveEvent};
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 3)),
            ("GitGraphRows", rows("g1", 0, 3, 3)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 0);
    painted_wide(cx, &g, 1000.);
    let mut vcx = frame(cx, g.win.1);
    let handle = vcx.debug_bounds("graph-detail-resize").expect("poignée");
    let grab = handle.center();
    vcx.simulate_mouse_down(grab, MouseButton::Left, Modifiers::none());
    for dy in [px(-4.), px(-3000.)] {
        vcx.simulate_event(MouseMoveEvent {
            position: point(grab.x, grab.y + dy),
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::none(),
        });
        vcx.run_until_parked();
    }
    let mut vcx = frame(cx, g.win.1);
    let (list, pane) = (
        vcx.debug_bounds("graph-list").unwrap(),
        vcx.debug_bounds("graph-detail").unwrap(),
    );
    assert!(list.size.height >= px(179.), "liste écrasée : {list:?}");
    assert!(pane.size.height > px(300.), "volet pas agrandi : {pane:?}");
    vcx.simulate_event(MouseMoveEvent {
        position: point(grab.x, grab.y + px(3000.)),
        pressed_button: Some(MouseButton::Left),
        modifiers: Modifiers::none(),
    });
    vcx.run_until_parked();
    let mut vcx = frame(cx, g.win.1);
    let pane = vcx.debug_bounds("graph-detail").unwrap();
    assert!(pane.size.height >= px(179.), "volet écrasé : {pane:?}");
    assert!(pane.size.height <= px(181.), "volet pas réduit : {pane:?}");
    vcx.simulate_mouse_up(grab, MouseButton::Left, Modifiers::none());
}

// Tâche 8 : menus, actions, ⌘Z.

/// Table des références de `menu_fake` : `main` (extraite dans `lab`), `x` (extraite nulle part), `v1`,
/// `origin/main`, `stash@{1}`.
fn menu_refs() -> Vec<v1::GraphRef> {
    use v1::GraphRefKind as K;
    let r = |name: &str, kind: K, ws: &str| v1::GraphRef {
        name: name.into(),
        kind: kind.into(),
        workspace_id: ws.into(),
        ..Default::default()
    };
    vec![
        r("refs/heads/main", K::Local, "lab"),
        r("refs/heads/x", K::Local, ""),
        r("refs/tags/v1", K::Tag, ""),
        r("refs/remotes/origin/main", K::Remote, ""),
        v1::GraphRef {
            label: "stash@{1}: On main: wip".into(),
            ..r("stash@{1}", K::Stash, "")
        },
    ]
}

/// Graphe de `lab` (sur `main`) de 5 lignes, la ligne `ix` choisie : la 2 porte `main`, `x`, `v1` et
/// `origin/main`, la 3 `stash@{1}`.
fn menu_fake(cx: &mut TestAppContext, ix: u32) -> (G, Entity<GraphView>) {
    crate::source_control::tests::clear_toasts();
    crate::source_control::CONFIRMS.with(|c| c.borrow_mut().clear());
    let mut p = page("g1", 0, 5, 5);
    p.rows[2].refs = vec![0, 1, 2, 3];
    p.rows[3].refs = vec![4];
    let replies = vec![
        (
            "GitGraphOpen",
            info_with(|i| {
                i.ready = 5;
                i.refs = menu_refs();
            }),
        ),
        ("GitGraphRows", response::Result::GraphRows(p)),
    ];
    let g = graph_fake(cx, Some(&leaf_with("{}", Some(&sha(ix)))), replies);
    let mut snap = crate::sidebar::plan::fixture();
    for w in &mut snap.workspaces {
        if w.id == "lab" {
            w.branch = "main".into();
        }
    }
    let projects = g.link.read_with(cx, |l, _| l.projects.clone());
    projects.update(cx, |m, cx| m.take_snapshot(snap, cx));
    let v = view(cx, &g);
    until(cx, "ligne choisie lue", |cx| {
        v.read_with(cx, |v, _| {
            v.current() == Some(ix as usize) && v.cache.get(ix).is_some()
        })
    });
    (g, v)
}

/// Geste de l'entrée `path` (« Parent › Entrée ») du menu de la ligne choisie.
fn act_of(cx: &mut TestAppContext, v: &Entity<GraphView>, path: &str) -> actions::Act {
    fn find(entries: &[actions::Entry], path: &str) -> Option<actions::Act> {
        entries.iter().find_map(|e| match e {
            actions::Entry::Item(label, act) => (label == path).then(|| act.clone()),
            actions::Entry::Sub(label, sub) => {
                find(sub, path.strip_prefix(label)?.strip_prefix(" › ")?)
            }
        })
    }
    let entries = cx.update(|cx| v.read(cx).menu_entries(cx));
    find(&entries, path).unwrap_or_else(|| panic!("{path} : {:?}", actions::flat(&entries)))
}

fn run_act(cx: &mut TestAppContext, g: &G, v: &Entity<GraphView>, act: actions::Act) {
    let mut vcx = painted(cx, g);
    let weak = v.downgrade();
    vcx.update(|window, cx| menu::run(weak, act, window, cx));
    vcx.run_until_parked();
}

fn ref_ops(fake: &Fake) -> Vec<v1::GitRefOp> {
    fake.sent(|m| match m {
        Method::GitRefOp(r) => Some(r.clone()),
        _ => None,
    })
}

/// Menu d'un commit : ses entrées dans l'ordre de la spec §5.11, puis un sous-menu par étiquette ;
/// aucune « Comparer avec la copie de travail » ; « Pousser » masqué pour `x`, extraite nulle part. Une
/// ligne de stash : ses entrées seules, « Supprimer » hors de la tête masqué.
#[gpui::test]
fn context_menu_entries(cx: &mut TestAppContext) {
    let (g, v) = menu_fake(cx, 2);
    let entries = cx.update(|cx| v.read(cx).menu_entries(cx));
    let reset = "Réinitialiser la branche courante ici";
    assert_eq!(
        actions::flat(&entries),
        [
            "Extraire".to_owned(),
            "Créer une branche ici".into(),
            "Créer un tag".into(),
            "Cherry-pick".into(),
            "Revert".into(),
            format!("{reset} › Douce"),
            format!("{reset} › Mixte"),
            format!("{reset} › Dure"),
            "Rebaser la branche courante ici".into(),
            "Fusionner dans la branche courante".into(),
            "Créer un espace ici".into(),
            "Copier le sha".into(),
            "Copier le message".into(),
            "⎇ main › Extraire".into(),
            "⎇ main › Renommer".into(),
            "⎇ main › Supprimer".into(),
            "⎇ main › Pousser".into(),
            "⎇ x › Extraire".into(),
            "⎇ x › Renommer".into(),
            "⎇ x › Supprimer".into(),
            "◇ v1 › Extraire".into(),
            "◇ v1 › Supprimer".into(),
            "☁ origin/main › Créer une branche locale qui suit origin/main".into(),
        ]
    );
    assert!(
        !actions::flat(&entries)
            .iter()
            .any(|e| e.contains("Comparer"))
    );
    v.update(cx, |v, cx| v.choose(3, cx));
    let entries = cx.update(|cx| v.read(cx).menu_entries(cx));
    assert_eq!(
        actions::flat(&entries),
        ["Appliquer", "Restaurer", "Voir le diff"]
    );
    // Le sha de la ligne vue, pas un rang qui glisse.
    assert_eq!(
        act_of(cx, &v, "Restaurer"),
        actions::Act::Do(actions::GraphAction::StashPop(hex(&sha(3))))
    );
    // « Voir le diff » : le diff combiné du stash contre sa base (premier parent), en onglet.
    let act = act_of(cx, &v, "Voir le diff");
    assert_eq!(act, actions::Act::Diff(hex(&sha(3))));
    run_act(cx, &g, &v, act);
    let diffs = leaves_of(cx, &g, "diff");
    assert_eq!(diffs.len(), 1, "{diffs:?}");
    assert_eq!(
        diffs[0]["source"],
        serde_json::json!({"kind": "commit", "a": hex(&sha(3))})
    );
    assert!(!diffs[0].contains_key("path"), "{diffs:?}");
}

/// Cherry-pick au clavier (Maj-F10, 4e entrée) : `GitRefOp CHERRY_PICK` du sha de la ligne dans `lab` ;
/// journalisé, le toast « Annuler : Cherry-pick de a1b2c3d » ; ⌘Z : `GitUndo { dry_run }` de ce même
/// espace.
#[gpui::test]
fn cherry_pick_then_cmd_z(cx: &mut TestAppContext) {
    let (g, _v) = menu_fake(cx, 2);
    g.fake.reply(
        "GitUndo",
        response::Result::UndoPlan(v1::UndoPlan {
            label: "Cherry-pick de a1b2c3d".into(),
            ..Default::default()
        }),
    );
    let mut vcx = painted(cx, &g);
    vcx.simulate_keystrokes("shift-f10");
    let mut vcx = frame(cx, g.win.1);
    vcx.simulate_keystrokes("down down down down enter");
    until(cx, "cherry-pick envoyé", |_| ref_ops(&g.fake).len() == 1);
    let op = &ref_ops(&g.fake)[0];
    assert_eq!(op.kind(), v1::GitRefKind::CherryPick);
    assert_eq!(
        (op.workspace_id.as_str(), op.target.clone()),
        ("lab", hex(&sha(2)))
    );
    let result = v1::OperationResult {
        journaled: Some(true),
        ..Default::default()
    };
    crate::source_control::tests::done_with(
        cx,
        &g.link,
        "op-1",
        v1::operation_done::Outcome::Result(result),
    );
    until(cx, "toast", |_| {
        toasts().contains(&"Annuler : Cherry-pick de a1b2c3d".to_owned())
    });
    let undos = |fake: &Fake| {
        fake.sent(|m| match m {
            Method::GitUndo(u) => Some((u.workspace_id.clone(), u.dry_run)),
            _ => None,
        })
    };
    assert_eq!(undos(&g.fake).len(), 1, "le toast a lu le libellé");
    let mut vcx = painted(cx, &g);
    vcx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-z"
    } else {
        "ctrl-z"
    });
    until(cx, "⌘Z", |_| undos(&g.fake).len() == 2);
    assert_eq!(undos(&g.fake)[1], ("lab".to_owned(), true));
}

/// Supprimer une branche : confirmé ; refusé « not fully merged », une seconde confirmation, puis
/// `force`.
#[gpui::test]
fn unmerged_delete_asks_twice(cx: &mut TestAppContext) {
    use crate::source_control::tests::{click, confirms, done};
    let (g, v) = menu_fake(cx, 2);
    let act = act_of(cx, &v, "⎇ x › Supprimer");
    run_act(cx, &g, &v, act);
    until(cx, "confirmation", |_| confirms().len() == 1);
    assert_eq!(
        confirms()[0],
        (
            "Supprimer la branche x ?".to_owned(),
            "On peut annuler.".to_owned()
        )
    );
    assert!(ref_ops(&g.fake).is_empty(), "rien avant la confirmation");
    click(&mut frame(cx, g.win.1), "scm-confirm-ok");
    until(cx, "supprimer", |_| ref_ops(&g.fake).len() == 1);
    let first = ref_ops(&g.fake)[0].clone();
    assert_eq!(
        (first.kind(), first.name.as_str(), first.force),
        (v1::GitRefKind::BranchDelete, "refs/heads/x", false)
    );
    let unmerged = v1::Error {
        code: "git_failed".into(),
        message: "error: the branch 'x' is not fully merged".into(),
    };
    done(cx, &g.link, "op-1", Some(unmerged));
    until(cx, "seconde confirmation", |_| confirms().len() == 2);
    assert_eq!(
        confirms()[1],
        (
            "x n'est pas fusionnée : la supprimer quand même ?".to_owned(),
            "On peut annuler.".to_owned()
        )
    );
    click(&mut frame(cx, g.win.1), "scm-confirm-ok");
    until(cx, "forcé", |_| ref_ops(&g.fake).len() == 2);
    assert!(ref_ops(&g.fake)[1].force);
}

/// « Créer un espace ici » : le dialogue de J3c, base préremplie avec le sha de la ligne.
#[gpui::test]
fn create_workspace_here_prefills_base(cx: &mut TestAppContext) {
    use crate::sidebar::new_workspace::tests::OPEN;
    OPEN.with(|c| c.borrow_mut().take());
    let (g, v) = menu_fake(cx, 2);
    let act = act_of(cx, &v, "Créer un espace ici");
    run_act(cx, &g, &v, act);
    until(cx, "dialogue", |_| OPEN.with(|c| c.borrow().is_some()));
    let dialog = OPEN.with(|c| c.borrow().clone()).unwrap();
    let base = dialog.read_with(cx, |d, _| d.request().base_ref);
    assert_eq!(base, hex(&sha(2)));
}

/// Extraire une branche distante : le démon refuse (`remote_only_branch`) ; le toast propose « Créer une
/// branche locale », qui la crée, extraite, sur la distante (elle la suit).
#[gpui::test]
fn remote_only_offers_local_branch(cx: &mut TestAppContext) {
    let (g, v) = menu_fake(cx, 2);
    g.fake.reply(
        "GitRefOp",
        refused(
            "remote_only_branch",
            "origin/main exists only on the remote",
        ),
    );
    let act = actions::Act::Do(actions::GraphAction::CheckoutRef(
        "refs/remotes/origin/main".into(),
    ));
    run_act(cx, &g, &v, act);
    until(cx, "toast", |_| {
        toasts()
            .iter()
            .any(|t| t.ends_with("[Créer une branche locale]"))
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(500));
    crate::source_control::tests::click(&mut frame(cx, g.win.1), "track-remote");
    until(cx, "branche créée", |_| ref_ops(&g.fake).len() == 2);
    let track = &ref_ops(&g.fake)[1];
    assert_eq!(
        (
            track.kind(),
            track.name.as_str(),
            track.target.as_str(),
            track.checkout
        ),
        (
            v1::GitRefKind::BranchCreate,
            "main",
            "refs/remotes/origin/main",
            true
        )
    );
}

// ---- T5–T7 tour 2 ----

/// I1 : graphe expiré (`not_found`) et réouverture refusée : la page attend (2 s, doublé) au lieu de
/// boucler, le refus est dit en français avec « Réessayer », qui rouvre aussitôt.
#[gpui::test]
fn expired_graph_reopen_failure_backs_off(cx: &mut TestAppContext) {
    let mut replies = vec![("GitGraphOpen", info("g1", 3))];
    for _ in 0..20 {
        replies.push(("GitGraphRows", refused("not_found", "graph expired")));
        replies.push((
            "GitGraphOpen",
            refused("git_config_unknown", "include.path"),
        ));
    }
    let g = graph_fake(cx, Some(LEAF), replies);
    let v = view(cx, &g);
    until(cx, "page demandée", |_| !row_requests(&g.fake).is_empty());
    for _ in 0..3 {
        painted(cx, &g);
    }
    assert_eq!(row_requests(&g.fake).len(), 1, "page redemandée sans délai");
    assert_eq!(opens(&g.fake), 2, "réouverture en boucle");
    let mut vcx = painted(cx, &g);
    assert!(
        vcx.debug_bounds("graph-reopen-error").is_some(),
        "refus de la réouverture tu"
    );
    let said = v
        .read_with(cx, |v, _| v.reopen_error.clone())
        .unwrap_or_default();
    assert!(
        said.contains("approuvez-le d'abord"),
        "refus pas en clair : {said}"
    );
    cx.executor().advance_clock(Duration::from_secs(2));
    for _ in 0..3 {
        painted(cx, &g);
    }
    assert_eq!(
        row_requests(&g.fake).len(),
        2,
        "pas de nouvel essai après 2 s"
    );
    assert_eq!(opens(&g.fake), 3);
    let mut vcx = painted(cx, &g);
    let retry = vcx.debug_bounds("graph-reopen-retry").expect("Réessayer");
    vcx.simulate_click(retry.center(), Modifiers::none());
    vcx.run_until_parked();
    // Rouvert, la page redemandée aussitôt : encore expirée, elle rouvre une fois puis attend.
    assert_eq!(
        (opens(&g.fake), row_requests(&g.fake).len()),
        (5, 3),
        "Réessayer ne rouvre pas"
    );
    for _ in 0..3 {
        painted(cx, &g);
    }
    assert_eq!((opens(&g.fake), row_requests(&g.fake).len()), (5, 3));
}

/// Bornes de `selector` dans la dernière image, s'il est peint.
fn bounds_of(cx: &mut TestAppContext, g: &G, selector: &str) -> Option<gpui::Bounds<gpui::Pixels>> {
    frame(cx, g.win.1).debug_bounds(Box::leak(selector.to_owned().into_boxed_str()))
}

/// I2 : la barre se replie sous la largeur qu'il lui faut, rien n'y est coupé : d'abord le compte
/// court, puis les bascules dans « ⋯ ». À 1 200 et 900 px, tout ce qui est peint tient dans la barre.
#[gpui::test]
fn toolbar_degrades_when_narrow(cx: &mut TestAppContext) {
    let wide_info = response::Result::GraphInfo(v1::GraphInfo {
        graph_id: "g1".into(),
        generation: 1,
        ready: 12_345,
        remote_refs: 12_345,
        tags: 6_789,
        lanes: 1,
        ..Default::default()
    });
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", wide_info),
            ("GitGraphRows", rows("g1", 0, 3, 12_345)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 0);
    // Le compte (à droite) est la limite : une commande coupée par son groupe finirait au-delà.
    let controls = [
        "graph-search-count",
        "graph-code-search",
        "graph-branches",
        "graph-authors",
        "graph-remotes",
        "graph-tags",
        "graph-first-parent",
        "graph-date-order",
        "graph-more",
    ];
    for width in [1920., 1200., 900.] {
        painted_wide(cx, &g, width);
        let bar = bounds_of(cx, &g, "graph-toolbar").expect("barre");
        let count = bounds_of(cx, &g, "graph-count").expect("compte absent");
        assert!(
            count.right() <= bar.right() + px(0.5),
            "{width} px : compte coupé"
        );
        for id in controls {
            if let Some(b) = bounds_of(cx, &g, id) {
                assert!(
                    b.right() <= count.left() + px(0.5),
                    "{width} px : {id} coupé ({:?} > {:?})",
                    b.right(),
                    count.left()
                );
            }
        }
        let inline = bounds_of(cx, &g, "graph-date-order").is_some();
        let folded = bounds_of(cx, &g, "graph-more").is_some();
        assert!(
            inline != folded,
            "{width} px : bascules en ligne {inline}, « ⋯ » {folded}"
        );
        if width == 1920. {
            assert!(inline, "large : bascules repliées");
        }
        if width == 900. {
            assert!(folded, "étroit : bascules en ligne");
        }
    }
}

/// Fusion pieuvre de 512 parents (plafond du démon) : 16 boutons, puis « … et plus de 496 autres ».
#[gpui::test]
fn octopus_parents_capped(cx: &mut TestAppContext) {
    let mut d = commit_detail(2);
    d.parents = (0..512u32).map(|i| hex(&sha(i))).collect();
    d.parents_truncated = true;
    let (g, v) = picked(cx, 2, vec![("GitCommitGet", detail_reply(d))]);
    cx.executor().advance_clock(detail::DETAIL_DEBOUNCE);
    until(cx, "détail lu", |cx| shown_sha(cx, &v).is_some());
    assert!(shown(cx, &g, "graph-detail-parent-15"));
    assert!(
        !shown(cx, &g, "graph-detail-parent-16"),
        "plus de 16 boutons"
    );
    assert!(shown(cx, &g, "graph-detail-parents-more"));
    assert_eq!(
        detail::parents_more(512, true).as_deref(),
        Some("… et plus de 496 autres")
    );
    assert_eq!(
        detail::parents_more(17, false).as_deref(),
        Some("… et 1 autre")
    );
    assert_eq!(
        detail::parents_more(20, false).as_deref(),
        Some("… et 4 autres")
    );
    assert_eq!(detail::parents_more(16, false), None);
    assert_eq!(
        detail::parents_more(3, true).as_deref(),
        Some("… et d'autres parents")
    );
}

/// Clic droit sur une autre ligne que la choisie : le menu est celui de la ligne cliquée, jamais
/// de l'ancienne sélection.
#[gpui::test]
fn right_click_acts_on_clicked_row(cx: &mut TestAppContext) {
    let (g, v) = menu_fake(cx, 1);
    let mut vcx = painted(cx, &g);
    let at = vcx
        .debug_bounds("graph-subject-2")
        .expect("ligne 2")
        .center();
    vcx.simulate_event(gpui::MouseDownEvent {
        position: at,
        button: gpui::MouseButton::Right,
        modifiers: Modifiers::none(),
        click_count: 1,
        first_mouse: false,
    });
    vcx.simulate_event(gpui::MouseUpEvent {
        position: at,
        button: gpui::MouseButton::Right,
        modifiers: Modifiers::none(),
        click_count: 1,
    });
    vcx.run_until_parked();
    assert_eq!(v.read_with(cx, |v, _| v.current()), Some(2));
    let mut vcx = frame(cx, g.win.1);
    vcx.simulate_keystrokes("down down down down enter");
    until(cx, "cherry-pick envoyé", |_| ref_ops(&g.fake).len() == 1);
    assert_eq!(
        ref_ops(&g.fake)[0].target,
        hex(&sha(2)),
        "sélection d'avant"
    );
}

// Tâche 9 : glisser-déposer.

/// Graphe de `lab` (sur `main`) de 5 lignes, la 0 choisie : la 1 porte `feat` (extraite nulle part), la
/// 3 `main` (extraite dans `lab`), la 4 le tag `v1`.
fn drag_fake(cx: &mut TestAppContext) -> (G, Entity<GraphView>) {
    use v1::GraphRefKind as K;
    crate::source_control::tests::clear_toasts();
    crate::source_control::CONFIRMS.with(|c| c.borrow_mut().clear());
    let r = |name: &str, kind: K, ws: &str| v1::GraphRef {
        name: name.into(),
        kind: kind.into(),
        workspace_id: ws.into(),
        ..Default::default()
    };
    let refs = vec![
        r("refs/heads/main", K::Local, "lab"),
        r("refs/heads/feat", K::Local, ""),
        r("refs/tags/v1", K::Tag, ""),
    ];
    let mut p = page("g1", 0, 5, 5);
    p.rows[1].refs = vec![1];
    p.rows[3].refs = vec![0];
    p.rows[4].refs = vec![2];
    let replies = vec![
        (
            "GitGraphOpen",
            info_with(|i| {
                i.ready = 5;
                i.refs = refs;
            }),
        ),
        ("GitGraphRows", response::Result::GraphRows(p)),
    ];
    let g = graph_fake(cx, Some(&leaf_with("{}", Some(&sha(0)))), replies);
    let mut snap = crate::sidebar::plan::fixture();
    for w in &mut snap.workspaces {
        if w.id == "lab" {
            w.branch = "main".into();
        }
    }
    let projects = g.link.read_with(cx, |l, _| l.projects.clone());
    projects.update(cx, |m, cx| m.take_snapshot(snap, cx));
    let v = view(cx, &g);
    until(cx, "lignes lues", |cx| {
        v.read_with(cx, |v, _| {
            v.current() == Some(0) && (0..5).all(|i| v.cache.get(i).is_some())
        })
    });
    (g, v)
}

fn center_of(cx: &mut TestAppContext, g: &G, selector: &str) -> gpui::Point<gpui::Pixels> {
    bounds_of(cx, g, selector)
        .unwrap_or_else(|| panic!("{selector} absent"))
        .center()
}

/// Glisser à la souris du centre de `from` jusqu'à `to`, bouton gauche tenu : un premier mouvement de
/// 4 px (gpui part à 2 px), puis la cible, puis on lâche.
fn drag_to(cx: &mut TestAppContext, g: &G, from: &str, to: gpui::Point<gpui::Pixels>) {
    let start = center_of(cx, g, from);
    let mut vcx = frame(cx, g.win.1);
    let none = Modifiers::none();
    vcx.simulate_mouse_down(start, MouseButton::Left, none);
    vcx.simulate_mouse_move(start + point(px(4.), px(0.)), MouseButton::Left, none);
    let mut vcx = frame(cx, g.win.1);
    vcx.simulate_mouse_move(to, MouseButton::Left, none);
    let mut vcx = frame(cx, g.win.1);
    vcx.simulate_mouse_up(to, MouseButton::Left, none);
    frame(cx, g.win.1);
}

fn previews(fake: &Fake) -> Vec<v1::GitMergePreview> {
    fake.sent(|m| match m {
        Method::GitMergePreview(p) => Some(p.clone()),
        _ => None,
    })
}

fn drop_state(cx: &mut TestAppContext, v: &Entity<GraphView>) -> Option<(Vec<String>, String)> {
    v.read_with(cx, |v, _| {
        (v.drop.as_ref()).map(|d| (d.choices.clone(), d.preview.clone()))
    })
}

/// `feat` glissée de plus de 20 px sur la ligne de `main` : le menu, « Calcul de l'aperçu… » puis
/// l'aperçu (`ours` : la ligne visée, `theirs` : `feat`, les sha vus) ; aucune `GitRefOp`. « Annuler » :
/// le menu se ferme, rien n'est envoyé.
#[gpui::test]
fn drag_opens_menu_never_acts(cx: &mut TestAppContext) {
    let (g, v) = drag_fake(cx);
    painted(cx, &g);
    let statuses = g.fake.asked("GitStatusGet");
    g.fake.held.lock().unwrap().insert("GitMergePreview".into());
    g.fake.reply(
        "GitMergePreview",
        response::Result::MergePreview(v1::MergePreview {
            clean: true,
            ..Default::default()
        }),
    );
    let from = center_of(cx, &g, "graph-label-1-0");
    let to = center_of(cx, &g, "graph-subject-3");
    assert!((to - from).magnitude() >= 20., "plus de 20 px");
    drag_to(cx, &g, "graph-label-1-0", to);
    until(cx, "aperçu demandé", |_| previews(&g.fake).len() == 1);
    assert_eq!(
        drop_state(cx, &v),
        Some((
            vec![
                "Fusionner feat dans main".to_owned(),
                "Rebaser feat sur main".into(),
                "Annuler".into()
            ],
            "Calcul de l'aperçu…".into()
        ))
    );
    assert!(shown(cx, &g, "graph-drop-preview"), "aperçu dans le menu");
    let p = &previews(&g.fake)[0];
    assert_eq!(
        (p.workspace_id.as_str(), p.ours.clone(), p.theirs.clone()),
        ("lab", hex(&sha(3)), hex(&sha(1)))
    );
    g.fake.held.lock().unwrap().clear();
    until(cx, "aperçu reçu", |cx| {
        drop_state(cx, &v).is_some_and(|(_, p)| p == "Sans conflit")
    });
    assert!(ref_ops(&g.fake).is_empty(), "rien sans un choix");
    let mut vcx = painted(cx, &g);
    vcx.simulate_keystrokes("down down down enter");
    until(cx, "menu fermé", |cx| drop_state(cx, &v).is_none());
    frame(cx, g.win.1);
    assert!(ref_ops(&g.fake).is_empty(), "« Annuler » : rien");
    assert_eq!(g.fake.asked("GitStatusGet"), statuses, "aucun plan");
}

/// Un glisser de moins de 12 px : un clic sur la ligne de l'étiquette, ni menu ni aperçu.
#[gpui::test]
fn drag_under_12px_is_click(cx: &mut TestAppContext) {
    let (g, v) = drag_fake(cx);
    painted(cx, &g);
    let from = center_of(cx, &g, "graph-label-1-0");
    drag_to(cx, &g, "graph-label-1-0", from + point(px(8.), px(0.)));
    until(cx, "ligne choisie", |cx| {
        v.read_with(cx, |v, _| v.current() == Some(1))
    });
    assert_eq!(drop_state(cx, &v), None);
    assert!(previews(&g.fake).is_empty());
    assert!(ref_ops(&g.fake).is_empty());
}

/// Aperçu refusé : « Aperçu indisponible : configuration locale non approuvée », ou « Aperçu
/// indisponible » pour un délai dépassé. Sur une ligne sans branche locale : rebaser sur son sha.
#[gpui::test]
fn preview_unavailable_text(cx: &mut TestAppContext) {
    let (g, v) = drag_fake(cx);
    painted(cx, &g);
    g.fake.reply(
        "GitMergePreview",
        refused(
            "merge_preview_unavailable",
            "Preview unavailable: local configuration not approved",
        ),
    );
    let to = center_of(cx, &g, "graph-subject-3");
    drag_to(cx, &g, "graph-label-1-0", to);
    until(cx, "refus dit", |cx| {
        drop_state(cx, &v)
            .is_some_and(|(_, p)| p == "Aperçu indisponible : configuration locale non approuvée")
    });
    let mut vcx = painted(cx, &g);
    vcx.simulate_keystrokes("escape");
    until(cx, "menu fermé", |cx| drop_state(cx, &v).is_none());
    g.fake.reply(
        "GitMergePreview",
        refused(
            "merge_preview_unavailable",
            "Preview unavailable: timed out",
        ),
    );
    let to = center_of(cx, &g, "graph-subject-4");
    drag_to(cx, &g, "graph-label-1-0", to);
    until(cx, "délai dit", |cx| {
        drop_state(cx, &v).is_some_and(|(_, p)| p == "Aperçu indisponible")
    });
    let (choices, _) = drop_state(cx, &v).unwrap();
    assert_eq!(
        choices,
        [
            format!("Rebaser feat sur {}", &hex(&sha(4))[..7]),
            "Annuler".to_owned()
        ]
    );
    assert!(ref_ops(&g.fake).is_empty());
}

/// « Fusionner feat dans main » (déposée sur l'étiquette `main`) : le plan de la tâche 8, la fusion du
/// sha vu de `feat` dans `lab`, où `main` est extraite.
#[gpui::test]
fn choose_merge_runs_plan(cx: &mut TestAppContext) {
    let (g, v) = drag_fake(cx);
    painted(cx, &g);
    g.fake.reply(
        "GitMergePreview",
        response::Result::MergePreview(v1::MergePreview {
            clean: false,
            conflicted: vec!["a".into(), "b".into(), "c".into()],
            truncated: false,
        }),
    );
    let statuses = g.fake.asked("GitStatusGet");
    let to = center_of(cx, &g, "graph-label-3-0");
    drag_to(cx, &g, "graph-label-1-0", to);
    until(cx, "aperçu", |cx| {
        drop_state(cx, &v).is_some_and(|(_, p)| p == "3 fichiers en conflit probable")
    });
    assert!(ref_ops(&g.fake).is_empty());
    let mut vcx = painted(cx, &g);
    vcx.simulate_keystrokes("down enter");
    until(cx, "fusion envoyée", |_| ref_ops(&g.fake).len() == 1);
    let op = &ref_ops(&g.fake)[0];
    assert_eq!(
        (op.kind(), op.workspace_id.as_str(), op.target.clone()),
        (v1::GitRefKind::Merge, "lab", hex(&sha(1)))
    );
    assert_eq!(
        g.fake.asked("GitStatusGet"),
        statuses + 1,
        "espace relu avant le plan"
    );
}

// T10 : accessibilité.

/// Lecteur d'écran : la liste « Graphe git, N commits », une option nommée par ligne bâtie, une seule
/// choisie et suivie (descendant actif) ; la colonne des couloirs sans nœud ; le détail, une région
/// nommée par son sha court ; les commandes de la barre, des libellés entiers.
#[gpui::test]
fn graph_accessibility_tree(cx: &mut TestAppContext) {
    use crate::test_support::{a11y_role, a11y_tree};
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 5)),
            ("GitGraphRows", rows("g1", 0, 5, 5)),
            ("GitCommitGet", detail_reply(commit_detail(1))),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 4);
    let mut vcx = painted(cx, &g);
    let focus = v.read_with(&vcx, |v, _| v.focus.clone());
    vcx.update(|window, cx| window.focus(&focus, cx));
    vcx.dispatch_action(SelectNext);
    vcx.dispatch_action(SelectNext);
    vcx.run_until_parked();
    cx.executor().advance_clock(detail::DETAIL_DEBOUNCE);
    until(cx, "détail lu", |cx| shown_sha(cx, &v).is_some());
    // Assez large pour que la barre montre ses bascules.
    painted_wide(cx, &g, 1800.);
    let mut vcx = frame(cx, g.win.1);
    vcx.simulate_accessibility_activation();
    painted_wide(cx, &g, 1800.);
    let mut vcx = frame(cx, g.win.1);
    let (nodes, _) = a11y_tree(&mut vcx);
    // La liste du graphe, puis celle des fichiers du détail (vide ici).
    let lists = a11y_role(&nodes, "ListBox");
    assert_eq!(lists.len(), 2, "{lists:?}");
    assert_eq!(lists[0]["label"], "Graphe git, 5 commits");
    assert_eq!(lists[1]["label"], "Fichiers du commit");
    let options = a11y_role(&nodes, "ListBoxOption");
    assert_eq!(options.len(), 5, "{options:?}");
    let chosen: Vec<_> = options.iter().filter(|o| o["selected"] == true).collect();
    assert_eq!(chosen.len(), 1, "{options:?}");
    let label = chosen[0]["label"].as_str().unwrap();
    assert!(label.starts_with("sujet 1, Ann, il y a "), "{label}");
    let json = vcx
        .update(|window, _| window.debug_a11y_tree_json())
        .unwrap();
    let tree: Value = serde_json::from_str(&json).unwrap();
    let chosen_key = nodes
        .iter()
        .find(|(_, n)| n["aria"]["role"] == "ListBoxOption" && n["aria"]["selected"] == true)
        .map(|(k, _)| k.clone());
    assert_eq!(
        tree["active_descendant_focus"].as_str(),
        chosen_key.as_deref(),
        "descendant actif"
    );
    assert!(
        !json.contains("graph-col"),
        "la colonne des couloirs a un nœud"
    );
    let region = a11y_role(&nodes, "Region");
    assert!(
        region
            .iter()
            .any(|r| r["label"] == "Détail du commit 0000000"),
        "{region:?}"
    );
    let buttons: Vec<&str> = a11y_role(&nodes, "Button")
        .iter()
        .filter_map(|b| b["label"].as_str())
        .collect();
    for want in [
        "Chercher dans le code",
        "Filtrer par branche",
        "Filtrer par auteur",
        "Montrer les branches distantes (0)",
        "Montrer les tags (0)",
        "Premier parent seulement",
        "Trier par date",
        "Copier le sha",
    ] {
        assert!(buttons.contains(&want), "« {want} » absent : {buttons:?}");
    }
}

// T10 : bancs de l'app.

/// Page de `n` lignes de 94 couloirs (largeur du dépôt synthétique de 150 000 commits), une étiquette
/// sur une ligne sur dix.
fn wide_page(n: u32) -> v1::GraphRows {
    let segments = encode_segments(
        &(0..94u16)
            .map(|l| Segment {
                kind: if l == 0 {
                    SegKind::IntoNode
                } else {
                    SegKind::Through
                },
                from: l,
                to: l,
                color: (l % 8) as u8,
            })
            .collect::<Vec<_>>(),
    );
    let mut p = page("g1", 0, n, n);
    for (i, r) in p.rows.iter_mut().enumerate() {
        r.segments = segments.clone();
        r.parents = vec![i as u32 + 1, i as u32 + 7];
        r.subject = format!("Corrige graphe : changement synthétique numéro {i}");
        r.refs = if i % 10 == 0 { vec![0] } else { vec![] };
    }
    p
}

/// Banc (spec J5 §5.21) : `row_shapes` de 60 lignes, puis la fenêtre entière redessinée avec 60 lignes
/// du graphe visibles (rien en cache) ; cible 4 ms. Médianes sur 21 images.
/// `#[gpui::test]` met le texte en forme avec le `NoopTextSystem` : chiffres planchers ; la variante
/// `_coretext` (macOS) passe par CoreText.
#[gpui::test]
#[ignore = "banc : chiffres au rapport, jamais en CI"]
fn bench_paint_60_rows(cx: &mut TestAppContext) {
    paint_60_rows(cx);
}

/// `bench_paint_60_rows`, texte mis en forme par CoreText.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "banc : chiffres au rapport, jamais en CI"]
fn bench_paint_60_rows_coretext() {
    crate::test_support::with_platform_text(paint_60_rows);
}

fn paint_60_rows(cx: &mut TestAppContext) {
    let info = info_with(|i| {
        i.ready = 300;
        i.complete = true;
        i.lanes = 94;
        i.refs = vec![v1::GraphRef {
            name: "refs/heads/main".into(),
            kind: v1::GraphRefKind::Local.into(),
            label: "main".into(),
            ..Default::default()
        }];
    });
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info),
            ("GitGraphRows", response::Result::GraphRows(wide_page(300))),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 299);
    // 60 lignes de 26 px, barre et onglets compris ; le détail à droite.
    for _ in 0..2 {
        let mut vcx = frame(cx, g.win.1);
        vcx.simulate_resize(size(px(1800.), px(1800.)));
        vcx.update(|window, _| window.activate_window());
        vcx.run_until_parked();
    }
    frame(cx, g.win.1);
    let rows: Vec<cache::Row> = v.read_with(cx, |v, _| {
        (0..60).map(|i| v.cache.get(i).unwrap().clone()).collect()
    });
    let mut shapes: Vec<_> = (0..21)
        .map(|_| {
            let start = std::time::Instant::now();
            for r in &rows {
                std::hint::black_box(row_shapes(r));
            }
            start.elapsed()
        })
        .collect();
    shapes.sort();
    let mut vcx = frame(cx, g.win.1);
    v.update(&mut vcx, |v, _| v.built = 0);
    let mut times: Vec<_> = (0..21)
        .map(|_| {
            vcx.update(|window, cx| {
                window.refresh();
                let start = std::time::Instant::now();
                window.draw(cx).clear(cx);
                start.elapsed()
            })
        })
        .collect();
    times.sort();
    let built = v.read_with(&vcx, |v, _| v.built) / 21;
    eprintln!(
        "BANC bench_paint_60_rows : row_shapes de 60 lignes {:?}, fenêtre {:?} ({built} lignes bâties par image)",
        shapes[10], times[10]
    );
    assert!(built >= 60, "{built} lignes visibles");
}

// T10 : bout en bout, démon réel.

/// Commit `mark` de `branch` sur `from`, daté `at` (secondes depuis 1 600 000 000), qui écrit `file`.
#[cfg(unix)]
fn commit_with_file(
    branch: &str,
    mark: u32,
    from: &str,
    at: u32,
    subject: &str,
    file: &str,
) -> String {
    format!(
        "commit refs/heads/{branch}\nmark :{mark}\ncommitter Nyris Test <nyris@example.invalid> {} +0000\n\
         data {}\n{subject}\nfrom {from}\nM 100644 inline {file}\ndata 2\n{mark}\n\n",
        1_600_000_000 + at,
        subject.len()
    )
}

/// Vue du graphe ouverte dans l'espace montré.
#[cfg(unix)]
fn real_graph(h: &mut crate::test_support::Harness) -> Option<Entity<GraphView>> {
    let area = h.ws();
    area.read_with(h.cx, |a, _| {
        a.leaf_views
            .values()
            .find_map(|v| v.clone().downcast::<GraphView>().ok())
    })
}

/// Sujets des lignes lues, dans l'ordre, et le nombre de parents de chacune.
#[cfg(unix)]
fn real_rows(h: &mut crate::test_support::Harness, v: &Entity<GraphView>) -> Vec<(String, usize)> {
    v.read_with(h.cx, |v, _| {
        let ready = v.info.as_ref().map_or(0, |i| i.ready);
        (0..ready)
            .map_while(|i| v.cache.get(i))
            .map(|r| (r.subject.clone(), r.parents.len()))
            .collect()
    })
}

/// Usage d'un jour, app au démon réel (git isolé) : dépôt à trois branches (`main`, `feat`, `topic`) et un
/// espace lié sur `topic`. ⌘⇧H : les lignes ; recherche « Ajoute f » : la ligne de `feat` choisie ;
/// cherry-pick par le menu (Maj-F10) : une ligne neuve en haut après `GitChanged{graph}` ; ⌘Z, plan
/// confirmé : l'historique revient ; `topic` glissée sur la ligne de `main` : menu, « Sans conflit »,
/// « Fusionner » : un commit de fusion en haut.
#[cfg(unix)]
#[gpui::test]
fn graph_daily_use(cx: &mut TestAppContext) {
    use crate::source_control::tests::{click, confirms};
    use crate::test_support::{fast_import, git_repo, init, open_shell, sh_git, wait};
    let dir = tempfile::tempdir().unwrap();
    let repo = git_repo(dir.path());
    let mut stream = commit_with_file("main", 1, "main", 0, "Ajoute a", "a.txt");
    stream += &commit_with_file("feat", 2, ":1", 60, "Ajoute f", "f.txt");
    stream += &commit_with_file("topic", 3, ":1", 120, "Ajoute t", "t.txt");
    stream += &commit_with_file("main", 4, ":1", 180, "Change a", "a.txt");
    fast_import(&repo, &stream);
    sh_git(&repo, &["reset", "-q", "--hard"]);
    let linked = dir.path().join("lie");
    sh_git(
        &repo,
        &["worktree", "add", "-q", linked.to_str().unwrap(), "topic"],
    );
    crate::source_control::CONFIRMS.with(|c| c.borrow_mut().clear());
    let Some((daemon, conn)) = init(cx) else {
        return;
    };
    let (mut h, shell) = open_shell(cx, daemon, conn);
    wait(&mut h, "premier panneau", |h| h.panes().len() == 1);
    let (conn, path) = (h.conn.clone(), repo.display().to_string());
    h.block(async move { conn.project_add(&path, false).await })
        .unwrap();
    let main_ws = |h: &mut crate::test_support::Harness| {
        let snap = shell.read_with(h.cx, |s, cx| s.projects.read(cx).snapshot().cloned());
        let snap = snap?;
        let main = snap.workspaces.iter().find(|w| w.kind == "main")?.clone();
        let linked = (snap.workspaces.iter())
            .filter(|w| w.checkout_id == main.checkout_id)
            .count();
        (linked == 2).then_some(main.id)
    };
    wait(&mut h, "espace principal et espace lié", |h| {
        main_ws(h).is_some()
    });
    let id = main_ws(&mut h).unwrap();
    shell.update_in(h.cx, |s, w, cx| s.activate_workspace(&id, true, w, cx));
    // Montré, son document lu : ⌘⇧H y ajoute l'onglet.
    wait(&mut h, "espace montré", |h| {
        shell.read_with(h.cx, |s, cx| s.shown_space(cx)) == Some(id.clone())
            && h.doc().read_with(h.cx, |d, _| d.doc.is_some())
    });
    // ⌘⇧H (macOS seulement, par la spec) ; ailleurs la commande de la palette.
    if cfg!(target_os = "macos") {
        h.cx.simulate_keystrokes("cmd-shift-h");
    } else {
        h.cx.dispatch_action(OpenGitGraph);
    }
    wait(&mut h, "vue du graphe", |h| real_graph(h).is_some());
    let v = real_graph(&mut h).unwrap();
    let subjects = |h: &mut crate::test_support::Harness| {
        real_rows(h, &v)
            .into_iter()
            .map(|r| r.0)
            .collect::<Vec<_>>()
    };
    wait(&mut h, "cinq lignes", |h| subjects(h).len() == 5);
    assert!(h.cx.debug_bounds("graph-row-4").is_some(), "lignes peintes");
    let before = subjects(&mut h);
    assert_eq!(before[0], "Change a", "{before:?}");
    // Recherche.
    let input = v.read_with(h.cx, |v, _| v.bar.input.clone());
    type_in(h.cx, &input, "Ajoute f");
    h.cx.simulate_keystrokes("enter");
    let feat = before.iter().position(|s| s == "Ajoute f").unwrap();
    wait(&mut h, "ligne trouvée choisie", |h| {
        v.read_with(h.cx, |v, _| v.current() == Some(feat))
    });
    assert_eq!(
        v.read_with(h.cx, |v, _| v.bar.count()).as_deref(),
        Some("1 / 1")
    );
    // Cherry-pick par le menu de la ligne (4e entrée).
    let focus = v.read_with(h.cx, |v, _| v.focus.clone());
    h.cx.update(|window, cx| window.focus(&focus, cx));
    crate::test_support::frame(h.cx);
    h.cx.simulate_keystrokes("shift-f10");
    crate::test_support::frame(h.cx);
    h.cx.simulate_keystrokes("down down down down enter");
    wait(&mut h, "ligne neuve en haut", |h| {
        let s = subjects(h);
        s.len() == 6 && s[0] == "Ajoute f"
    });
    // ⌘Z : plan montré, confirmé ; l'historique d'avant revient.
    h.cx.update(|window, cx| window.focus(&focus, cx));
    crate::test_support::frame(h.cx);
    h.cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-z"
    } else {
        "ctrl-z"
    });
    wait(&mut h, "plan d'annulation", |h| {
        !confirms().is_empty() && h.cx.debug_bounds("scm-confirm-ok").is_some()
    });
    click(h.cx, "scm-confirm-ok");
    wait(&mut h, "historique revenu", |h| subjects(h) == before);
    // Fusion par glisser-déposer : `topic` sur la ligne de `main`.
    let topic = v.read_with(h.cx, |v, _| {
        let table = &v.info.as_ref().unwrap().refs;
        let row = (0..5)
            .find(|&i| v.cache.get(i).unwrap().subject == "Ajoute t")
            .unwrap();
        let (shown, _) = labels::labels(
            &v.cache.get(row).unwrap().refs,
            table,
            &v.space,
            &v.reviews,
            labels::MAX,
        );
        let k = shown.iter().position(|l| l.text == "topic").unwrap();
        format!("graph-label-{row}-{k}")
    });
    let topic: &'static str = topic.leak();
    let from = h.cx.debug_bounds(topic).expect(topic).center();
    let to = h.cx.debug_bounds("graph-subject-0").unwrap().center();
    assert!((to - from).magnitude() >= 20., "plus de 12 px : un glisser");
    let none = Modifiers::none();
    h.cx.simulate_mouse_down(from, MouseButton::Left, none);
    h.cx.simulate_mouse_move(from + point(px(4.), px(0.)), MouseButton::Left, none);
    crate::test_support::frame(h.cx);
    h.cx.simulate_mouse_move(to, MouseButton::Left, none);
    crate::test_support::frame(h.cx);
    h.cx.simulate_mouse_up(to, MouseButton::Left, none);
    wait(&mut h, "menu et aperçu « Sans conflit »", |h| {
        v.read_with(h.cx, |v, _| {
            v.drop.as_ref().is_some_and(|d| d.preview == "Sans conflit")
        })
    });
    let choices = v.read_with(h.cx, |v, _| v.drop.as_ref().unwrap().choices.clone());
    assert_eq!(choices[0], "Fusionner topic dans main", "{choices:?}");
    h.cx.simulate_keystrokes("down enter");
    wait(&mut h, "commit de fusion en haut", |h| {
        let rows = real_rows(h, &v);
        rows.len() == 6 && rows[0].1 == 2
    });
}

// Vague de corrections de la revue finale.

/// Un auteur choisi : les suggestions viennent du graphe sans filtre d'auteur (sinon seul l'auteur
/// choisi y figure, et aucun second ne peut s'ajouter).
#[gpui::test]
fn second_author_suggested(cx: &mut TestAppContext) {
    let leaf = leaf_with(r#"{"authors":["Ann"]}"#, None);
    let g = graph_fake(
        cx,
        Some(&leaf),
        vec![
            ("GitGraphOpen", info_with(|i| i.flat = true)),
            ("GitGraphRows", rows("g1", 0, 3, 3)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 0);
    g.fake.reply("GitGraphOpen", info("g0", 3));
    g.fake.reply(
        "GitGraphSearch",
        response::Result::GraphMatches(v1::GraphMatches {
            graph_id: "g0".into(),
            generation: 1,
            authors: vec!["Ann".into(), "Bob".into()],
            ..Default::default()
        }),
    );
    let mut vcx = painted(cx, &g);
    let input = v.read_with(&vcx, |v, _| v.bar.author_input.clone());
    vcx.update(|window, cx| input.update(cx, |s, cx| s.set_value("o", window, cx)));
    v.update(cx, |v, cx| v.suggest_authors(cx));
    until(cx, "Bob proposé", |cx| {
        v.read_with(cx, |v, _| v.bar.proposals == ["Bob"])
    });
    let searched = g.fake.sent(|m| match m {
        Method::GitGraphSearch(s) => Some(s.graph_id.clone()),
        _ => None,
    });
    assert_eq!(searched, ["g0"]);
    let opens = graph_opens(&g.fake);
    assert!(
        opens.iter().any(|f| f.authors.is_empty()),
        "graphe sans filtre d'auteur ouvert : {opens:?}"
    );
}

/// ⌘⇧H avant que le document de l'espace soit chargé : un toast le dit, aucun onglet.
#[gpui::test]
fn open_graph_before_doc_says_so(cx: &mut TestAppContext) {
    let g = graph_fake(cx, None, vec![]);
    cx.update(|cx| open_graph_for("api", cx));
    assert!(toasts().iter().any(|t| t == NOT_READY), "{:?}", toasts());
    assert!(graph_leaves(cx, &g).is_empty());
    assert_eq!(opens(&g.fake), 0);
}

/// Recherche sur un graphe expiré chez le démon : rouvert sans bruit, jamais « Dossier introuvable ».
#[gpui::test]
fn expired_search_reopens_quietly(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 3)),
            ("GitGraphRows", rows("g1", 0, 3, 3)),
            ("GitGraphSearch", refused("not_found", "graph expired")),
            ("GitGraphOpen", info("g2", 3)),
            ("GitGraphRows", rows("g2", 0, 3, 3)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 0);
    let mut vcx = painted(cx, &g);
    let input = v.read_with(&vcx, |v, _| v.bar.input.clone());
    type_in(&mut vcx, &input, "sujet");
    vcx.simulate_keystrokes("enter");
    until(cx, "recherche envoyée", |_| !searches(&g.fake).is_empty());
    until(cx, "rouvert", |_| opens(&g.fake) == 2);
    assert!(toasts().is_empty(), "{:?}", toasts());
}

/// Démon relancé : un graphe prêt est rouvert tout de suite (son identifiant est mort), sans attendre
/// le bail.
#[gpui::test]
fn reconnect_reopens_ready_graph(cx: &mut TestAppContext) {
    let g = graph_fake(
        cx,
        Some(LEAF),
        vec![
            ("GitGraphOpen", info("g1", 3)),
            ("GitGraphRows", rows("g1", 0, 3, 3)),
        ],
    );
    let v = view(cx, &g);
    loaded(cx, &v, 0);
    let before = opens(&g.fake);
    g.link
        .update(cx, |_, cx| cx.emit(LinkEvent::Connected { focus: false }));
    until(cx, "rouvert", |_| opens(&g.fake) > before);
}

// J5d tâche 12 : PR sur le graphe.

/// Graphe restauré de `lab` (projet `p-lab`, GitHub, distant `origin`) chez un démon `forge.v1` : la
/// ligne 0 porte `feat`, tête de la PR #412 du cache ; la 1, `fx`, tête d'une PR de fork (#77).
fn pr_fake(cx: &mut TestAppContext) -> (G, Entity<GraphView>) {
    use v1::GraphRefKind as K;
    let mut p = page("g1", 0, 3, 3);
    p.rows[0].refs = vec![0];
    p.rows[1].refs = vec![1];
    let local = |name: &str| v1::GraphRef {
        name: name.into(),
        kind: K::Local.into(),
        ..Default::default()
    };
    let pr = |number: u32, head: &str, fork: bool| v1::ReviewSummary {
        provider: "github".into(),
        number,
        title: format!("Titre\u{202e} {number}"),
        state: "open".into(),
        head_branch: head.into(),
        fork,
        ..Default::default()
    };
    let state = v1::ForgeState {
        open_reviews: vec![pr(412, "feat", false), pr(77, "fx", true)],
        ..Default::default()
    };
    let replies = vec![
        (
            "GitGraphOpen",
            info_with(|i| i.refs = vec![local("refs/heads/feat"), local("refs/heads/fx")]),
        ),
        ("GitGraphRows", response::Result::GraphRows(p)),
        ("ForgeStatus", response::Result::ForgeState(state)),
    ];
    let g = graph_fake_caps(
        cx,
        &crate::review::tests::FORGE_CAPS,
        Some(LEAF),
        replies,
        &[],
        |fake| crate::review::tests::set_forges(fake, "ok", "ok"),
    );
    let v = view(cx, &g);
    loaded(cx, &v, 1);
    painted(cx, &g);
    until(cx, "PR lues", |cx| {
        v.read_with(cx, |v, _| !v.reviews.open.is_empty())
    });
    (g, v)
}

/// PR du cache, lues une fois (`ForgeStatus { cached }`, jamais la forme qui détecte ou sonde) pour toute
/// la vue : « #412 » sur `feat`, rien sur la tête du fork ; la ligne lue la dit. `GitChanged{review}` de
/// l'emplacement : relues une fois ; d'un autre emplacement : non.
#[gpui::test]
fn pr_badge_from_cached_list(cx: &mut TestAppContext) {
    let (g, v) = pr_fake(cx);
    let asked = || {
        g.fake.sent(|m| match m {
            Method::ForgeStatus(s) => Some((s.project_id.clone(), s.cached)),
            _ => None,
        })
    };
    assert_eq!(asked(), [("p-lab".to_owned(), true)]);
    let mut vcx = painted(cx, &g);
    assert!(
        vcx.debug_bounds("graph-pr-0-0").is_some(),
        "pastille de feat"
    );
    assert!(vcx.debug_bounds("graph-pr-1-0").is_none(), "tête de fork");
    assert_eq!(asked().len(), 1, "jamais par ligne ni par image");
    let checkout = v.read_with(cx, |v, cx| v.checkout(cx)).unwrap();
    for (id, more) in [("autre", 0), (checkout.as_str(), 1)] {
        let event = v1::Event {
            kind: Some(v1::event::Kind::GitChanged(v1::GitChanged {
                workspace_id: "lab".into(),
                checkout_id: id.into(),
                kinds: vec!["review".into()],
            })),
        };
        g.link.update(cx, |_, cx| cx.emit(LinkEvent::Event(event)));
        painted(cx, &g);
        cx.run_until_parked();
        assert_eq!(asked().len(), 1 + more, "{id}");
    }
    assert_eq!(g.fake.asked("ForgeStatus"), 2);
}

/// Lecture des PR refusée (démon relancé…) : les pastilles d'avant restent, et une relecture repart
/// après `REVIEWS_RETRY` (jamais en boucle à chaque image).
#[gpui::test]
fn refused_reviews_read_retried(cx: &mut TestAppContext) {
    let (g, v) = pr_fake(cx);
    g.fake.reply(
        "ForgeStatus",
        crate::source_control::tests::refused("db", "busy"),
    );
    let checkout = v.read_with(cx, |v, cx| v.checkout(cx)).unwrap();
    let event = v1::Event {
        kind: Some(v1::event::Kind::GitChanged(v1::GitChanged {
            workspace_id: "lab".into(),
            checkout_id: checkout,
            kinds: vec!["review".into()],
        })),
    };
    g.link.update(cx, |_, cx| cx.emit(LinkEvent::Event(event)));
    painted(cx, &g);
    cx.run_until_parked();
    painted(cx, &g);
    assert_eq!(
        g.fake.asked("ForgeStatus"),
        2,
        "refusée, pas relancée aussitôt"
    );
    assert!(
        v.read_with(cx, |v, _| !v.reviews.open.is_empty()),
        "pastilles gardées"
    );
    cx.executor().advance_clock(super::REVIEWS_RETRY);
    cx.run_until_parked();
    painted(cx, &g);
    cx.run_until_parked();
    assert_eq!(g.fake.asked("ForgeStatus"), 3, "relue");
}

/// Pastille à 200 % : sa hauteur doublée (`zoom::scaled`).
#[gpui::test]
fn pr_badge_scales_with_zoom(cx: &mut TestAppContext) {
    let (g, _v) = pr_fake(cx);
    let mut vcx = painted(cx, &g);
    let at_100 = vcx.debug_bounds("graph-pr-0-0").expect("pastille").size;
    cx.update(|cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
    let mut vcx = painted(cx, &g);
    let at_200 = vcx.debug_bounds("graph-pr-0-0").unwrap().size;
    assert_eq!(at_100.height, px(PR_BADGE_H));
    assert_eq!(at_200.height, at_100.height * 2.);
}

/// « Ouvrir la PR #412 » du menu de l'étiquette : la page de la PR (vue `review`) dans le document de
/// l'espace, lue aussitôt (un geste).
#[gpui::test]
fn label_menu_opens_review_page(cx: &mut TestAppContext) {
    let (g, v) = pr_fake(cx);
    v.update(cx, |v, cx| {
        v.select(0, cx);
    });
    let act = act_of(cx, &v, "⎇ feat › Ouvrir la PR #412");
    run_act(cx, &g, &v, act);
    until(cx, "page de PR", |cx| {
        leaves_of(cx, &g, "review")
            .iter()
            .any(|e| e.get("number") == Some(&Value::from(412)))
    });
}
