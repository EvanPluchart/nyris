//! Palette ⌘J par la vraie coquille, sur un faux démon (dispositions, terminaux, suppression).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{Entity, TestAppContext, VisualTestContext};
use nyris_protocol::v1;
use nyris_protocol::v1::request::Method;
use nyris_protocol::v1::response::Result as Reply;
use nyris_runtime::client::Connection;

use super::*;
use crate::daemon_link::tests::in_space;
use crate::menus::AppSettings;
use crate::shell::tests::{frame, inputs, offline_pane, setup};
use crate::sidebar::new_workspace::tests as spaces;
use crate::test_support::NO_REPLY;

thread_local! {
    /// Dernière palette ouverte.
    pub(crate) static OPEN: RefCell<Option<Entity<JumpPalette>>> = const { RefCell::new(None) };
}

const CAPS: [&str; 5] = [
    nyris_protocol::CAP_PROJECT,
    nyris_protocol::CAP_LAYOUT_NAMED,
    nyris_protocol::CAP_LAYOUT_WORKSPACE,
    nyris_protocol::CAP_LAYOUT_TABS,
    nyris_protocol::CAP_WORKTREE,
];

/// Deux onglets dans `w10` : « build » (actif) et « journal ».
const W10: &str = r#"{"v":2,"tabs":[
    {"id":"t-x","tree":{"terminal":"x","active":true},"title":"build"},
    {"id":"t-y","tree":{"terminal":"y","active":true},"title":"journal"}
],"active":"t-x"}"#;

fn jump_keys() -> &'static str {
    if cfg!(target_os = "macos") {
        "cmd-j"
    } else {
        "ctrl-shift-j"
    }
}

/// Faux démon : dispositions `docs` (les autres vides), `silent` jamais servies, terminaux
/// `terminals`, chaque espace propre à la suppression ; les requêtes reçues.
fn fake(
    cx: &mut TestAppContext,
    docs: &[(&str, &str)],
    silent: &'static [&'static str],
    terminals: Vec<v1::TerminalInfo>,
) -> (Arc<Connection>, tempfile::TempDir, spaces::Asked) {
    let docs: HashMap<String, String> = docs
        .iter()
        .map(|(n, j)| ((*n).to_owned(), (*j).to_owned()))
        .collect();
    spaces::fake_with(cx, &CAPS, move |m| match m {
        Method::LayoutGet(get) if silent.contains(&get.name.as_str()) => {
            Some(Reply::Error(v1::Error {
                code: NO_REPLY.into(),
                message: String::new(),
            }))
        }
        Method::LayoutGet(get) => Some(Reply::Layout(v1::Layout {
            tree_json: docs.get(&get.name).cloned().unwrap_or_default(),
            version: 1,
            name: get.name.clone(),
        })),
        Method::LayoutSet(set) => Some(Reply::Layout(v1::Layout {
            tree_json: set.tree_json.clone(),
            version: 2,
            name: set.name.clone(),
        })),
        Method::TerminalList(_) => Some(Reply::Terminals(v1::Terminals {
            items: terminals.clone(),
        })),
        Method::WorkspaceDeleteCheck(_) => Some(Reply::DeleteCheck(v1::DeleteCheck {
            mode: "worktree".into(),
            ..Default::default()
        })),
        _ => None,
    })
}

/// Coquille sur l'espace `space`, branchée au faux démon.
fn shell_on<'a>(
    cx: &'a mut TestAppContext,
    space: &str,
    docs: &[(&str, &str)],
    terminals: Vec<v1::TerminalInfo>,
) -> (
    Entity<Shell>,
    spaces::Asked,
    tempfile::TempDir,
    &'a mut VisualTestContext,
) {
    let (conn, dir, asked) = fake(cx, docs, &[], terminals);
    let (shell, cx) = spaces::shell_on(cx, conn, space);
    (shell, asked, dir, cx)
}

/// ⌘J : la palette ouverte.
fn open(cx: &mut VisualTestContext) -> Entity<JumpPalette> {
    OPEN.with(|c| c.borrow_mut().take());
    cx.simulate_keystrokes(jump_keys());
    frame(cx);
    OPEN.with(|c| c.borrow().clone()).expect("palette ouverte")
}

/// ⌘J, puis la liste figée (documents lus).
fn open_loaded(cx: &mut VisualTestContext) -> Entity<JumpPalette> {
    let view = open(cx);
    spaces::wait_for(cx, "liste figée", |cx| {
        view.read_with(cx, |v, _| v.candidates.is_some())
    });
    view
}

fn space(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |s, cx| s.current_space(cx))
}

fn selected(view: &Entity<JumpPalette>, cx: &mut VisualTestContext) -> Option<IndexPath> {
    view.read_with(cx, |v, cx| v.state.read(cx).selected_index())
}

/// Cible de la ligne surlignée.
fn target(view: &Entity<JumpPalette>, cx: &mut VisualTestContext) -> Target {
    let at = selected(view, cx).expect("ligne surlignée");
    view.read_with(cx, |v, _| v.rows[at.section][at.row].clone())
}

#[gpui::test]
fn cmd_j_opens_and_enter_activates_space(cx: &mut TestAppContext) {
    let (shell, _asked, _dir, cx) = shell_on(cx, "w2", &[], Vec::new());
    open_loaded(cx);
    assert!(spaces::dialog_open(cx));
    cx.simulate_input("api-y");
    frame(cx);
    cx.simulate_keystrokes("enter");
    frame(cx);
    assert!(!spaces::dialog_open(cx));
    assert_eq!(space(&shell, cx), "api-y");
}

/// « journal » (un onglet de `w10`, aucun espace) : Ctrl-N passe de « Créer » à l'onglet ; Entrée
/// affiche `w10` sur cet onglet, focus dans son panneau actif.
#[gpui::test]
fn tab_row_activates_tab_in_other_space(cx: &mut TestAppContext) {
    let terminals = vec![in_space("x", "w10"), in_space("y", "w10")];
    let (shell, _asked, _dir, cx) = shell_on(cx, "w2", &[("ws:w10", W10)], terminals);
    let view = open_loaded(cx);
    cx.simulate_input("journal");
    frame(cx);
    cx.simulate_keystrokes("ctrl-n");
    frame(cx);
    assert_eq!(
        target(&view, cx),
        Target::Tab {
            space: "w10".into(),
            tab: "t-y".into()
        }
    );
    cx.simulate_keystrokes("enter");
    frame(cx);
    assert_eq!(space(&shell, cx), "w10");
    spaces::wait_for(cx, "panneau de « journal » focalisé", |cx| {
        cx.update(|window, cx| {
            let ws = shell.read(cx).workspace.clone().unwrap();
            let ws = ws.read(cx);
            let active = ws.doc.read(cx).doc.as_ref().and_then(|d| d.active.clone());
            active.as_deref() == Some("t-y")
                && ws
                    .active_view(cx)
                    .is_some_and(|v| v.read(cx).focus_handle().contains_focused(window, cx))
        })
    });
}

/// `w10` supprimé après l'ouverture : son onglet, encore listé, ne fait qu'un toast ; ni espace
/// affiché, ni document écrit.
#[gpui::test]
fn stale_row_only_toasts(cx: &mut TestAppContext) {
    let terminals = vec![in_space("x", "w10"), in_space("y", "w10")];
    let (shell, asked, _dir, cx) = shell_on(cx, "w2", &[("ws:w10", W10)], terminals);
    let view = open_loaded(cx);
    cx.simulate_input("journal");
    frame(cx);
    cx.simulate_keystrokes("ctrl-n");
    frame(cx);
    assert!(matches!(target(&view, cx), Target::Tab { .. }));
    let projects = shell.read_with(cx, |s, _| s.projects.clone());
    projects.update(cx, |m, cx| {
        let mut snap = m.snapshot().cloned().unwrap();
        snap.workspaces.retain(|w| w.id != "w10");
        m.set_snapshot(snap, cx);
    });
    let written = || {
        asked
            .lock()
            .unwrap()
            .iter()
            .filter(|m| matches!(m, Method::LayoutSet(set) if set.name == "ws:w10"))
            .count()
    };
    let before = written();
    let toasts = spaces::toasts(cx);
    cx.simulate_keystrokes("enter");
    frame(cx);
    cx.run_until_parked();
    assert!(!spaces::dialog_open(cx));
    assert_eq!(space(&shell, cx), "w2");
    assert_eq!(spaces::toasts(cx), toasts + 1);
    assert_eq!(written(), before, "document de w10 non écrit");
}

/// Ctrl-N / Ctrl-P bougent la ligne surlignée (en boucle) ; Tab et Maj-Tab changent le filtre sans
/// quitter le champ.
#[gpui::test]
fn ctrl_n_p_and_tab_filter(cx: &mut TestAppContext) {
    let (_shell, _asked, _dir, cx) = shell_on(cx, "w2", &[], Vec::new());
    let view = open_loaded(cx);
    let rows = view.read_with(cx, |v, _| v.rows.iter().map(Vec::len).sum::<usize>());
    assert!(rows >= 3, "{rows}");
    let row = |n: usize| Some(IndexPath::new(n));
    assert_eq!(selected(&view, cx), row(0));
    cx.simulate_keystrokes("ctrl-n ctrl-n");
    assert_eq!(selected(&view, cx), row(2));
    cx.simulate_keystrokes("ctrl-p ctrl-p ctrl-p");
    let last = view.read_with(cx, |v, _| {
        let s = v.rows.len() - 1;
        IndexPath::new(v.rows[s].len() - 1).section(s)
    });
    assert_eq!(selected(&view, cx), Some(last), "en boucle");
    cx.simulate_keystrokes("tab");
    frame(cx);
    assert_eq!(
        view.read_with(cx, |v, _| v.filter.clone()),
        Filter::Project("p-api".into())
    );
    let chip = view.read_with(cx, |v, _| v.chips().into_iter().find(|c| c.2));
    assert_eq!(chip.map(|c| c.1), Some("api".to_owned()));
    cx.simulate_keystrokes("shift-tab");
    frame(cx);
    assert_eq!(view.read_with(cx, |v, _| v.filter.clone()), Filter::All);
    assert!(spaces::dialog_open(cx));
    cx.simulate_input("x");
    frame(cx);
    assert_eq!(
        view.read_with(cx, |v, _| v.query.clone()),
        "x",
        "champ gardé"
    );
}

/// Ligne de projet : le filtre posé, la saisie vidée, la palette ouverte.
#[gpui::test]
fn narrow_keeps_palette_open(cx: &mut TestAppContext) {
    let (_shell, _asked, _dir, cx) = shell_on(cx, "w2", &[], Vec::new());
    let view = open_loaded(cx);
    cx.simulate_input("orca");
    frame(cx);
    let narrow = Target::Narrow(Filter::Project("p-orca".into()));
    let at = view.read_with(cx, |v, _| {
        v.rows.iter().enumerate().find_map(|(s, rows)| {
            Some(IndexPath::new(rows.iter().position(|t| *t == narrow)?).section(s))
        })
    });
    cx.update(|window, cx| {
        let state = view.read(cx).state.clone();
        state.update(cx, |s, cx| s.set_selected_index(at, window, cx));
    });
    cx.simulate_keystrokes("enter");
    frame(cx);
    assert!(spaces::dialog_open(cx));
    view.read_with(cx, |v, cx| {
        assert_eq!(v.filter, Filter::Project("p-orca".into()));
        assert_eq!(v.query, "");
        assert_eq!(v.state.read(cx).query(cx), "");
    });
}

/// « feature-x », aucun espace : Entrée sur « Créer l'espace » ouvre un seul dialogue, « Nouvel
/// espace », « Nom » rempli.
#[gpui::test]
fn create_row_opens_prefilled_dialog(cx: &mut TestAppContext) {
    let (_shell, _asked, _dir, cx) = shell_on(cx, "w2", &[], Vec::new());
    let view = open_loaded(cx);
    cx.simulate_input("feature-x");
    frame(cx);
    assert_eq!(
        target(&view, cx),
        Target::Create {
            project: Some("p-orca".into()),
            name: "feature-x".into()
        }
    );
    spaces::OPEN.with(|c| c.borrow_mut().take());
    cx.simulate_keystrokes("enter");
    spaces::wait_for(cx, "« Nouvel espace » ouvert", |_| {
        spaces::OPEN.with(|c| c.borrow().is_some())
    });
    let dialog = spaces::OPEN.with(|c| c.borrow().clone()).unwrap();
    dialog.read_with(cx, |v, cx| {
        assert_eq!(v.name.read(cx).value(), "feature-x");
        assert_eq!(v.project_id, "p-orca");
    });
    // Un seul dialogue : Échap une fois.
    cx.simulate_keystrokes("escape");
    frame(cx);
    assert!(!spaces::dialog_open(cx));
}

/// Espace affiché `api-y`, « Ne plus demander » coché, worktree propre : « supprimer » donne la
/// ligne « Supprimer l'espace « api-y »… » ; Entrée ouvre le dialogue de J3c, rien de supprimé.
#[gpui::test]
fn delete_action_opens_delete_dialog(cx: &mut TestAppContext) {
    let (_shell, asked, _dir, cx) = shell_on(cx, "api-y", &[], Vec::new());
    cx.update(|_, cx| {
        let off = serde_json::json!({"confirm_delete": false});
        cx.global_mut::<AppSettings>()
            .settings
            .set_root_value("workspaces", off);
    });
    let view = open_loaded(cx);
    cx.simulate_input("supprimer");
    frame(cx);
    cx.simulate_keystrokes("ctrl-n");
    frame(cx);
    let action = QuickAction::DeleteSpace {
        id: "api-y".into(),
        name: "api-y".into(),
    };
    assert_eq!(action.label(), "Supprimer l'espace « api-y »…");
    assert_eq!(target(&view, cx), Target::Action(action));
    cx.simulate_keystrokes("enter");
    spaces::wait_for(cx, "dialogue de suppression", |cx| {
        cx.debug_bounds("delete-confirm").is_some()
    });
    let deleted = asked
        .lock()
        .unwrap()
        .iter()
        .any(|m| matches!(m, Method::WorkspaceDelete(_)));
    assert!(!deleted);
    cx.simulate_keystrokes("escape");
    frame(cx);
    assert!(!spaces::dialog_open(cx), "un seul dialogue");
}

/// Sous « Nouvel espace », ⌘J ne fait rien.
#[gpui::test]
fn cmd_j_inert_while_dialog_open(cx: &mut TestAppContext) {
    let (_shell, _asked, _dir, cx) = shell_on(cx, "w2", &[], Vec::new());
    spaces::open_by_keys(cx);
    OPEN.with(|c| c.borrow_mut().take());
    cx.simulate_keystrokes(jump_keys());
    frame(cx);
    assert!(OPEN.with(|c| c.borrow().is_none()));
    cx.simulate_keystrokes("escape");
    frame(cx);
    assert!(!spaces::dialog_open(cx));
}

/// Échap (saisie vide) ferme la palette et rend le focus au terminal.
#[gpui::test]
fn escape_restores_focus(cx: &mut TestAppContext) {
    let (shell, cx) = setup(cx, "[]");
    let (pane, _ends) = offline_pane(&shell, &["$"], cx);
    let focus = pane.read_with(cx, |v, _| v.focus_handle().clone());
    open(cx);
    cx.update(|window, _| assert!(!focus.is_focused(window)));
    cx.simulate_keystrokes("escape");
    frame(cx);
    assert!(!spaces::dialog_open(cx));
    cx.update(|window, _| assert!(focus.is_focused(window)));
}

/// `ws:api-y` ne répond jamais : ⌘J puis « api » tapé aussitôt vont au champ, rien au terminal,
/// « Chargement… » ; 300 ms plus tard, les lignes de « api », l'espace `api-y` listé sans onglet.
#[gpui::test]
fn slow_doc_never_feeds_the_terminal(cx: &mut TestAppContext) {
    let (conn, _dir, _asked) = fake(cx, &[], &["ws:api-y"], Vec::new());
    let (shell, cx) = setup(cx, "[]");
    let projects = shell.read_with(cx, |s, _| s.projects.clone());
    projects.update(cx, |m, cx| {
        m.set_snapshot(crate::sidebar::plan::fixture(), cx)
    });
    let (_pane, mut ends) = offline_pane(&shell, &["$"], cx);
    cx.update(|_, cx| {
        Link::global(cx)
            .unwrap()
            .update(cx, |l, _| l.set_connection(conn))
    });
    let view = open(cx);
    cx.simulate_input("api");
    frame(cx);
    assert_eq!(inputs(&mut ends), Vec::<Vec<u8>>::new());
    view.read_with(cx, |v, _| {
        assert_eq!(v.query, "api");
        assert_eq!(v.empty_text(), "Chargement…");
        assert!(v.rows.is_empty());
    });
    cx.executor().advance_clock(PALETTE_LOAD_WAIT);
    frame(cx);
    view.read_with(cx, |v, _| {
        let c = v.candidates.as_ref().expect("figée");
        assert!(!v.rows.is_empty());
        assert!(
            v.rows
                .iter()
                .flatten()
                .any(|t| *t == Target::Space("api-y".into())),
            "{:?}",
            v.rows
        );
        assert!(!c.tabs.iter().any(|t| t.space == "api-y"));
    });
    assert_eq!(inputs(&mut ends), Vec::<Vec<u8>>::new());
}

/// Chaque ligne se nomme « <libellé>, <détail> » ; la surlignée est dite sélectionnée.
#[gpui::test]
fn rows_are_labelled(cx: &mut TestAppContext) {
    let terminals = vec![in_space("x", "w10"), in_space("y", "w10")];
    let (_shell, _asked, _dir, cx) = shell_on(cx, "w2", &[("ws:w10", W10)], terminals);
    let view = open_loaded(cx);
    cx.simulate_accessibility_activation();
    frame(cx);
    let expected: Vec<String> = view.read_with(cx, |v, _| {
        let c = v.candidates.as_ref().unwrap();
        model::sections(c, "", &Filter::All, &HashMap::new(), model::Mode::Jump)
            .unwrap()
            .iter()
            .flat_map(|s| s.rows.iter())
            .map(|r| match r.detail.as_str() {
                "" => r.label.clone(),
                detail => format!("{}, {detail}", r.label),
            })
            .collect()
    });
    assert!(
        expected.contains(&"journal, w10".to_owned()),
        "{expected:?}"
    );
    let json = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .unwrap();
    let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
    let options: Vec<&serde_json::Value> = tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .map(|n| &n["aria"])
        .filter(|n| n["role"] == "ListBoxOption")
        .collect();
    for label in &expected {
        assert!(
            options.iter().any(|o| o["label"] == label.as_str()),
            "{label} : {options:#?}"
        );
    }
    let chosen: Vec<_> = options.iter().filter(|o| o["selected"] == true).collect();
    // Une seule ligne sélectionnée, la première : aucun nœud en double.
    assert_eq!(chosen.len(), 1, "{chosen:#?}");
    assert_eq!(chosen[0]["label"], expected[0].as_str());
}

// --- J4c, tâche 7 : « Ouvrir dans une nouvelle fenêtre… » ---

mod new_window {
    use gpui::TestAppContext;

    use super::super::model::{Mode, QuickAction, Target};
    use super::super::{JumpPalette, open_jump_palette};
    use super::OPEN;
    use crate::daemon_link::PALETTE_LOAD_WAIT;
    use crate::windows::tests::{Win, first, frame, in_win, launched, new_win, show, spaces_fake};
    use gpui::Entity;
    use gpui_kit::component::IndexPath;

    fn shown(cx: &mut TestAppContext, win: &Win) -> Option<String> {
        win.2.read_with(cx, |s, cx| s.shown_space(cx))
    }

    fn count(cx: &mut TestAppContext, link: &Entity<crate::daemon_link::Link>) -> usize {
        link.read_with(cx, |l, _| l.shells().len())
    }

    /// ⌘J dans `win`, liste figée.
    fn palette_in(cx: &mut TestAppContext, win: &Win) -> Entity<JumpPalette> {
        OPEN.with(|c| c.borrow_mut().take());
        in_win(cx, win, open_jump_palette);
        frame(cx, win.1);
        cx.executor().advance_clock(PALETTE_LOAD_WAIT);
        cx.run_until_parked();
        let view = OPEN.with(|c| c.borrow().clone()).expect("palette ouverte");
        assert!(view.read_with(cx, |v, _| v.candidates.is_some()), "figée");
        view
    }

    /// Dans `win` : « Ouvrir dans une nouvelle fenêtre… » validée, puis `space` tapé, sa ligne
    /// surlignée et Entrée.
    fn open_in_new_window(cx: &mut TestAppContext, win: &Win, space: &str) {
        let view = palette_in(cx, win);
        cx.update(|cx| {
            win.1
                .update(cx, |_, window, cx| {
                    view.update(cx, |v, cx| {
                        v.confirm(Target::Action(QuickAction::OpenInNewWindow), window, cx)
                    })
                })
                .unwrap()
        });
        view.read_with(cx, |v, cx| {
            assert_eq!(v.mode, Mode::NewWindow);
            assert_eq!(v.state.read(cx).query(cx), "");
        });
        let mut vcx = frame(cx, win.1);
        vcx.simulate_input(space);
        vcx.run_until_parked();
        let row = Target::Space(space.to_owned());
        let at = view.read_with(&vcx, |v, _| {
            v.rows.iter().enumerate().find_map(|(s, rows)| {
                Some(IndexPath::new(rows.iter().position(|t| *t == row)?).section(s))
            })
        });
        assert!(at.is_some(), "ligne de {space}");
        vcx.update(|window, cx| {
            let state = view.read(cx).state.clone();
            state.update(cx, |s, cx| s.set_selected_index(at, window, cx));
        });
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
    }

    /// A sur `lab` ; l'action, puis « api », Entrée : une fenêtre neuve sur `api`, A inchangée.
    #[gpui::test]
    fn palette_opens_space_in_new_window(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        open_in_new_window(cx, &a, "api");
        crate::daemon_link::tests::until(cx, "fenêtre neuve sur api", |cx| {
            count(cx, &link) == 2
                && link
                    .read_with(cx, |l, _| l.shells())
                    .last()
                    .is_some_and(|c| {
                        c.2.read_with(cx, |s, cx| s.shown_space(cx)).as_deref() == Some("api")
                    })
        });
        assert_eq!(shown(cx, &a).as_deref(), Some("lab"));
    }

    /// A passée par `api`, sur `lab` ; `lab` choisi : il part dans une fenêtre neuve, A revient à
    /// `api`.
    #[gpui::test]
    fn palette_new_window_on_current_space_moves_it(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "api");
        show(cx, &a, "lab");
        open_in_new_window(cx, &a, "lab");
        crate::daemon_link::tests::until(cx, "lab dans une fenêtre neuve", |cx| {
            count(cx, &link) == 2
                && link
                    .read_with(cx, |l, _| l.shells())
                    .last()
                    .is_some_and(|c| {
                        c.2.read_with(cx, |s, cx| s.shown_space(cx)).as_deref() == Some("lab")
                    })
        });
        assert_eq!(shown(cx, &a).as_deref(), Some("api"));
    }

    /// `api` montré par B ; choisi depuis A : B passe devant, aucune fenêtre de plus.
    #[gpui::test]
    fn palette_new_window_on_space_elsewhere_focuses(cx: &mut TestAppContext) {
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        let b = new_win(cx, &link);
        show(cx, &b, "api");
        let before = crate::windows::ACTIVATED.with(|n| n.get());
        open_in_new_window(cx, &a, "api");
        cx.run_until_parked();
        assert_eq!(count(cx, &link), 2, "aucune fenêtre de plus");
        assert!(
            crate::windows::ACTIVATED.with(|n| n.get()) > before,
            "B devant"
        );
        assert_eq!(cx.update(|cx| cx.active_window()), Some(b.1));
        assert_eq!(shown(cx, &a).as_deref(), Some("lab"));
        assert_eq!(shown(cx, &b).as_deref(), Some("api"));
    }
}

/// L'action, puis Échap, puis ⌘J : champ vide, mode `Jump`, ses sections (« Onglets récents »
/// d'abord).
#[gpui::test]
fn escape_resets_new_window_mode(cx: &mut TestAppContext) {
    let terminals = vec![in_space("x", "w10"), in_space("y", "w10")];
    let (_shell, _asked, _dir, cx) = shell_on(cx, "w2", &[("ws:w10", W10)], terminals);
    let view = open_loaded(cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.confirm(Target::Action(QuickAction::OpenInNewWindow), window, cx)
        })
    });
    frame(cx);
    assert!(spaces::dialog_open(cx));
    assert_eq!(view.read_with(cx, |v, _| v.mode), model::Mode::NewWindow);
    cx.simulate_keystrokes("escape");
    frame(cx);
    assert!(!spaces::dialog_open(cx));
    let view = open_loaded(cx);
    view.read_with(cx, |v, cx| {
        assert_eq!(v.mode, model::Mode::Jump);
        assert_eq!(v.state.read(cx).query(cx), "");
        let c = v.candidates.as_ref().unwrap();
        let kinds: Vec<Kind> = model::sections(c, &v.query, &v.filter, &v.shown, v.mode)
            .unwrap()
            .iter()
            .map(|s| s.kind)
            .collect();
        assert_eq!(kinds.first(), Some(&Kind::RecentTabs), "{kinds:?}");
    });
}

/// J6c : un terminal de `w10` qui a besoin de vous en tête ; Entrée affiche `w10` sur son onglet.
#[gpui::test]
fn enter_on_need_row_reveals_tab(cx: &mut TestAppContext) {
    let terminals = vec![in_space("x", "w10"), in_space("y", "w10")];
    let (shell, _asked, _dir, cx) = shell_on(cx, "w2", &[("ws:w10", W10)], terminals);
    let agents = cx.update(|_, cx| crate::agent_badge::AgentStates::install(cx));
    agents.update(cx, |m, cx| {
        m.set_space("y", "w10");
        m.set(
            "y",
            nyris_protocol::v1::AgentState {
                agent: "claude".into(),
                status: nyris_protocol::v1::AgentStatus::Blocked as i32,
                ..Default::default()
            },
            cx,
        );
    });
    let view = open_loaded(cx);
    frame(cx);
    assert_eq!(
        target(&view, cx),
        Target::Tab {
            space: "w10".into(),
            tab: "t-y".into()
        }
    );
    cx.simulate_keystrokes("enter");
    frame(cx);
    assert_eq!(space(&shell, cx), "w10");
    spaces::wait_for(cx, "onglet du terminal actif", |cx| {
        cx.update(|_, cx| {
            let ws = shell.read(cx).workspace.clone().unwrap();
            let doc = ws.read(cx).doc.read(cx);
            doc.doc.as_ref().and_then(|d| d.active.clone()).as_deref() == Some("t-y")
        })
    });
}
