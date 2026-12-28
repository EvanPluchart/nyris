//! Feuille de vue non terminal (`{"view": "<sorte>", "id"}` : éditeur, diff, chat…) écrite par une
//! version plus récente : la zone la nomme et propose de la fermer, jamais un écran vide. Fermer
//! retire la feuille du document ; aucun terminal n'est en jeu.

use std::rc::Rc;

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, MouseButton, MouseDownEvent, ParentElement, Role, SharedString,
    StatefulInteractiveElement as _, Styled, Window, div, prelude::FluentBuilder as _,
};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::{h_flex, v_flex};
use nyris_ui::split_handle::RING;

use serde_json::{Map, Value};

use crate::commands::ClosePane;
use crate::conflict::ConflictTab;
use crate::diff::DiffTab;
use crate::graph::GraphView;
use crate::review::page::ReviewPage;
use crate::space::SpaceView;
use crate::space_doc::SpaceDoc;
use crate::tab_area::TabArea;
use crate::tab_drag::{DraggedPane, Pressed, Preview, press_pane};
use crate::terminal::header::HEADER_HEIGHT;

/// Nom montré de la sorte `kind` ; inconnue : la sorte, première lettre capitale.
pub(crate) fn kind_label(kind: &str) -> String {
    let known = match kind {
        "chat" => "Chat",
        "editor" => "Éditeur",
        "diff" => "Diff",
        "graph" => "Graphe",
        "conflict" => "Conflit",
        "review" => "Revue",
        crate::space::KIND => crate::space::TITLE,
        "pr" => "PR",
        "browser" => "Navigateur",
        "plugin" => "Plugin",
        other => {
            let mut chars = other.chars();
            return chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect())
                .unwrap_or_default();
        }
    };
    known.to_owned()
}

/// Texte de la place d'une vue de sorte `kind`.
pub(crate) fn slot_text(kind: &str) -> String {
    format!(
        "{} — disponible dans une version plus récente de Nyris",
        kind_label(kind)
    )
}

/// Fabrique des vues (C2, forme figée en J5b T5) : la vue de la feuille `id` de sorte `kind`, de clés
/// `extra`, dans le document `doc` ; `None` pour une sorte que ce client ne sait pas montrer (la place
/// de J4b la nomme). Chaque plan suivant n'ajoute que son bras.
pub(crate) fn make_view(
    kind: &str,
    id: &str,
    extra: &Map<String, Value>,
    doc: &Entity<SpaceDoc>,
    window: &mut Window,
    cx: &mut Context<TabArea>,
) -> Option<AnyView> {
    match kind {
        "graph" => {
            let (leaf, extra, doc) = (id.to_owned(), extra.clone(), doc.clone());
            Some(
                cx.new(|cx| GraphView::new(leaf, &extra, doc, window, cx))
                    .into(),
            )
        }
        "diff" => {
            let (leaf, extra, doc) = (id.to_owned(), extra.clone(), doc.clone());
            Some(cx.new(|cx| DiffTab::new(leaf, &extra, doc, cx)).into())
        }
        "conflict" => {
            let (leaf, extra, doc) = (id.to_owned(), extra.clone(), doc.clone());
            Some(
                cx.new(|cx| ConflictTab::new(leaf, &extra, doc, window, cx))
                    .into(),
            )
        }
        "review" => {
            let (leaf, extra, doc) = (id.to_owned(), extra.clone(), doc.clone());
            Some(
                cx.new(|cx| ReviewPage::new(leaf, &extra, doc, window, cx))
                    .into(),
            )
        }
        crate::space::KIND => Some(cx.new(SpaceView::new).into()),
        _ => None,
    }
}

/// Focus d'une vue à l'ouverture ou à l'activation de son onglet : sa liste, pas sa place (sinon ↓
/// n'y arrive pas) ; `None` : la place.
pub(crate) fn view_focus(view: &AnyView, cx: &App) -> Option<FocusHandle> {
    if let Ok(conflict) = view.clone().downcast::<ConflictTab>() {
        return Some(conflict.read(cx).focus_target(cx));
    }
    if let Ok(page) = view.clone().downcast::<ReviewPage>() {
        return Some(page.read(cx).focus_target());
    }
    if let Ok(space) = view.clone().downcast::<SpaceView>() {
        return Some(space.read(cx).focus.clone());
    }
    let diff = view.clone().downcast::<DiffTab>().ok()?;
    Some(diff.read(cx).focus_target(cx))
}

/// La vue porte des modifications non enregistrées : la fermer demande confirmation.
pub(crate) fn view_unsaved(view: &AnyView, cx: &App) -> bool {
    view.clone()
        .downcast::<ConflictTab>()
        .is_ok_and(|t| t.read(cx).unsaved(cx))
}

/// Titre propre d'une vue, tiré de sa seule feuille ; `None` : repli sur `kind_label`.
pub(crate) fn view_title(kind: &str, extra: &Map<String, Value>) -> Option<String> {
    match kind {
        "diff" => Some(crate::diff::model::title(
            &crate::diff::model::spec_from_extra(extra)?,
        )),
        "conflict" => {
            let path = extra.get("path")?.as_str()?;
            let name = path.rsplit('/').next().unwrap_or(path);
            Some(format!(
                "Conflit : {}",
                crate::terminal::hyperlink::display(name)
            ))
        }
        "review" => crate::review::page::title(extra),
        _ => None,
    }
}

/// Place de la vue `id` : sa vue (`view`, pleine taille), sinon un groupe nommé de son texte, avec
/// « Fermer », qui appelle `on_close`. `focus` : la place focalisable (clic, ⌘], Tab), contexte
/// `ViewSlot` ; ⌘W (`ClosePane`) y ferme cette vue, même si une autre feuille est devenue active
/// entre-temps.
pub(crate) fn render_view_slot(
    kind: &str,
    id: &str,
    view: Option<AnyView>,
    focus: Option<FocusHandle>,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let slot = format!("view-slot-{id}");
    let close = format!("view-slot-close-{id}");
    let on_close = Rc::new(on_close);
    let on_key = on_close.clone();
    let ring = cx.theme().ring;
    let ring_px = nyris_ui::zoom::scaled(RING, cx);
    v_flex()
        .id(SharedString::from(slot.clone()))
        .debug_selector(move || slot)
        .key_context("ViewSlot")
        .when_some(focus, |el, focus| {
            el.track_focus(&focus)
                .tab_index(0)
                .focus(move |s| s.border(ring_px).border_color(ring))
        })
        .when(view.is_none(), |el| {
            el.role(Role::Group).aria_label(slot_text(kind))
        })
        .on_action(move |_: &ClosePane, window, cx| on_key(window, cx))
        .size_full()
        .map(|el| match view {
            Some(view) => el.child(view),
            None => el.child(placeholder(kind, close, on_close, cx)),
        })
}

/// Place de J4b : le nom de la sorte et « Fermer ».
fn placeholder(
    kind: &str,
    close: String,
    on_close: Rc<impl Fn(&mut Window, &mut App) + 'static>,
    cx: &App,
) -> impl IntoElement {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_3()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(div().child(slot_text(kind)))
        .child(
            Button::new(SharedString::from(close.clone()))
                .label("Fermer")
                .debug_selector(move || close)
                .on_click(move |_, window, cx| on_close(window, cx)),
        )
}

/// Ligne de titre de la vue `id` (deux feuilles au moins), comme l'en-tête d'un panneau : son nom,
/// et la poignée de son glisser ; l'appui est noté dans `pressed`, l'appui partagé de sa zone.
pub(crate) fn view_header(kind: &str, id: &str, pressed: &Pressed, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let title: SharedString = kind_label(kind).into();
    let selector = format!("pane-header-{id}");
    let (at_press, pressed) = (pressed.clone(), pressed.clone());
    h_flex()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .h(nyris_ui::zoom::scaled(HEADER_HEIGHT, cx))
        .flex_shrink_0()
        .px_2()
        .text_xs()
        .bg(theme.title_bar)
        .border_b_1()
        .border_color(theme.border)
        .text_color(theme.muted_foreground)
        .child(title.clone())
        .capture_any_mouse_down(move |e: &MouseDownEvent, _, _| {
            if e.button == MouseButton::Left {
                press_pane(&at_press, e.position);
            }
        })
        .on_drag(
            DraggedPane {
                leaf: id.to_owned(),
            },
            move |_, _, _, cx| {
                let (title, pressed) = (title.clone(), pressed.clone());
                cx.new(|_| Preview { title, pressed })
            },
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_title_cases() {
        let extra = |v: serde_json::Value| v.as_object().unwrap().clone();
        let file = extra(serde_json::json!({
            "workspace": "lab", "source": {"kind": "unstaged"}, "path": "src/app.rs"
        }));
        assert_eq!(view_title("diff", &file).as_deref(), Some("Δ app.rs"));
        let all = extra(serde_json::json!({
            "workspace": "lab", "source": {"kind": "unstaged"}, "files": 12
        }));
        assert_eq!(
            view_title("diff", &all).as_deref(),
            Some("Δ Modifications (12 fichiers)")
        );
        assert_eq!(view_title("chat", &file), None);
        assert_eq!(view_title("diff", &Map::new()), None);
    }

    #[test]
    fn conflict_titled_from_leaf() {
        let extra = serde_json::json!({"workspace": "lab", "path": "src/app.rs"});
        let extra = extra.as_object().unwrap();
        assert_eq!(
            view_title("conflict", extra).as_deref(),
            Some("Conflit : app.rs")
        );
        assert_eq!(view_title("conflict", &Map::new()), None);
        assert_eq!(kind_label("conflict"), "Conflit");
    }

    /// « #412 Titre » (GitHub), « !45 » (GitLab, sans `pr_title`), titre échappé et coupé à 80 ; un titre
    /// posé par l'utilisateur passe avant (`tab_title::titles`).
    #[test]
    fn review_titled_from_leaf() {
        let extra = |v: serde_json::Value| v.as_object().unwrap().clone();
        let gh = extra(serde_json::json!({"project": "p-lab", "provider": "github",
            "host": "github.com", "repo": "o/r", "number": 412, "pr_title": "Titre\u{202e}"}));
        assert_eq!(
            view_title("review", &gh).as_deref(),
            Some("#412 Titre\\u{202e}")
        );
        let gl = extra(serde_json::json!({"project": "p-api", "provider": "gitlab",
            "host": "gitlab.com", "repo": "o/r", "number": 45}));
        assert_eq!(view_title("review", &gl).as_deref(), Some("!45"));
        let long = extra(serde_json::json!({"provider": "github", "number": 1,
            "pr_title": "x".repeat(200)}));
        assert_eq!(view_title("review", &long).unwrap().chars().count(), 3 + 80);
        assert_eq!(view_title("review", &Map::new()), None);
        assert_eq!(kind_label("review"), "Revue");
        let input = |title| crate::tab_title::TitleInput {
            title,
            label: None,
            view: Some("review"),
            view_title: view_title("review", &gh),
            pane: None,
            agent: None,
            osc: None,
            cwd: None,
        };
        assert_eq!(
            crate::tab_title::titles(&[input(Some("Ma revue")), input(None)]),
            ["Ma revue", "#412 Titre\\u{202e}"]
        );
    }

    /// L'onglet de la vue `space` s'appelle « Espace disque » (sans le bras, le repli dirait « Space »).
    #[test]
    fn space_tab_titled() {
        assert_eq!(kind_label("space"), "Espace disque");
    }

    #[test]
    fn kind_labels() {
        assert_eq!(kind_label("editor"), "Éditeur");
        assert_eq!(kind_label("notes"), "Notes");
        assert_eq!(kind_label("pr"), "PR");
        assert_eq!(kind_label("éditions"), "Éditions");
        assert_eq!(
            slot_text("editor"),
            "Éditeur — disponible dans une version plus récente de Nyris"
        );
    }
}

/// La coquille sur un faux démon à onglets : la disposition qu'il rend, ses écritures et ses
/// terminaux tués relevés.
#[cfg(test)]
pub(crate) mod daemon_tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use gpui::{Entity, TestAppContext, VisualTestContext};
    use nyris_protocol::v1;
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;
    use nyris_runtime::Paths;
    use nyris_runtime::tabs::{self, Doc};

    use crate::commands::FocusNextPane;
    use crate::gpui_tokio::Tokio;
    use crate::shell::Shell;
    use crate::tab_area::TabArea;

    /// A{a | v-1} (`a` actif), B{v-2} : vues seules.
    const DOC: &str = r#"{"v":2,"tabs":[
        {"id":"A","tree":{"split":"h","children":[{"terminal":"a","active":true},
            {"view":"editor","id":"v-1","state":{"x":1}}]}},
        {"id":"B","tree":{"view":"chat","id":"v-2","active":true}}
    ],"active":"A","mru":["B","A"]}"#;

    /// Bandeau et `pending_launch` de chaque terminal, rendus dans `TerminalList`.
    pub(crate) type Banners = Arc<Mutex<HashMap<String, (Option<v1::AgentBanner>, bool)>>>;

    /// Requêtes notées : `set <json>` (disposition écrite), `kill <terminal>`, `create`, et les
    /// boutons du bandeau d'agent : `resume <terminal>`, `launch-now <terminal>`, `dismiss <terminal>`.
    type Noted = Arc<Mutex<Vec<String>>>;

    pub(crate) struct Fake<'a> {
        pub(crate) shell: Entity<Shell>,
        pub(crate) area: Entity<TabArea>,
        noted: Noted,
        /// Octets reçus par les terminaux (`TerminalInput`), à part : `noted` reste aux dispositions.
        inputs: Noted,
        pub(crate) cx: &'a mut VisualTestContext,
        /// Connexion au faux démon.
        pub(crate) conn: Arc<nyris_runtime::client::Connection>,
        /// États rendus par `AgentStatesGet` (et dans `TerminalList`, `TerminalInfo.agent`), et le
        /// nombre d'`AgentStatesGet` reçus.
        pub(crate) agents: Arc<Mutex<Vec<v1::TerminalAgent>>>,
        pub(crate) agent_reads: Arc<std::sync::atomic::AtomicUsize>,
        /// Bandeau et `pending_launch` rendus dans `TerminalList`, par terminal.
        pub(crate) banners: Banners,
        /// Nombre d'`AgentCatalogGet` reçus.
        pub(crate) catalog_reads: Arc<std::sync::atomic::AtomicUsize>,
        /// Chaque `TerminalCreate` reçu, entier (`agent` compris).
        created: Arc<Mutex<Vec<v1::TerminalCreate>>>,
        _dir: tempfile::TempDir,
    }

    fn setup(cx: &mut TestAppContext) -> Fake<'_> {
        let mut fake = fake(cx, DOC, &["a"]);
        fake.wait("document chargé", |f| {
            f.cx.debug_bounds("view-slot-v-1").is_some()
        });
        fake
    }

    /// La coquille sur un faux démon qui rend la disposition `doc` et les terminaux vivants
    /// `terminals` ; le chargement est lancé, pas attendu.
    pub(crate) fn fake<'a>(
        cx: &'a mut TestAppContext,
        doc: &'static str,
        terminals: &'static [&'static str],
    ) -> Fake<'a> {
        fake_with(
            cx,
            doc,
            terminals,
            &["mux.v1", nyris_protocol::CAP_LAYOUT_TABS],
        )
    }

    /// `fake` sur un démon qui annonce `caps` (sans `layout.tabs.v1` : un vieux démon).
    pub(crate) fn fake_with<'a>(
        cx: &'a mut TestAppContext,
        doc: &'static str,
        terminals: &'static [&'static str],
        caps: &[&str],
    ) -> Fake<'a> {
        cx.update(crate::gpui_tokio::init);
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let noted = Noted::default();
        let log = noted.clone();
        let inputs = Noted::default();
        let typed = inputs.clone();
        let agents: Arc<Mutex<Vec<v1::TerminalAgent>>> = Arc::default();
        let agent_reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (states, reads) = (agents.clone(), agent_reads.clone());
        let banners = Banners::default();
        let extras = banners.clone();
        let catalog_reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let catalogs = catalog_reads.clone();
        let created: Arc<Mutex<Vec<v1::TerminalCreate>>> = Arc::default();
        let creates = created.clone();
        let conn =
            cx.update(|cx| Tokio::handle(cx))
                .block_on(crate::test_support::fake_daemon_answering(
                    paths,
                    caps,
                    move |method| {
                        let layout = |json: &str, version| {
                            response::Result::Layout(v1::Layout {
                                tree_json: json.into(),
                                version,
                                name: String::new(),
                            })
                        };
                        match method {
                            Some(Method::LayoutGet(_)) => layout(doc, 1),
                            Some(Method::LayoutSet(set)) => {
                                let mut log = log.lock().unwrap();
                                log.push(format!("set {}", set.tree_json));
                                layout("", 1 + log.len() as u64)
                            }
                            Some(Method::TerminalList(_)) => {
                                let states = states.lock().unwrap();
                                let extras = extras.lock().unwrap();
                                let extra = |id: &str| extras.get(id).cloned().unwrap_or_default();
                                let agent = |id: &str| {
                                    states
                                        .iter()
                                        .find(|t| t.terminal_id == id)
                                        .and_then(|t| t.state.clone())
                                };
                                response::Result::Terminals(v1::Terminals {
                                    items: terminals
                                        .iter()
                                        .map(|id| v1::TerminalInfo {
                                            terminal_id: (*id).into(),
                                            pid: 1,
                                            agent: agent(id),
                                            banner: extra(id).0,
                                            pending_launch: extra(id).1,
                                            ..Default::default()
                                        })
                                        .collect(),
                                })
                            }
                            Some(Method::AgentResume(r)) => {
                                log.lock()
                                    .unwrap()
                                    .push(format!("resume {}", r.terminal_id));
                                response::Result::Ok(v1::Empty {})
                            }
                            Some(Method::AgentLaunchNow(r)) => {
                                let id = &r.terminal_id;
                                log.lock().unwrap().push(format!("launch-now {id}"));
                                response::Result::Ok(v1::Empty {})
                            }
                            Some(Method::AgentBannerDismiss(r)) => {
                                log.lock()
                                    .unwrap()
                                    .push(format!("dismiss {}", r.terminal_id));
                                response::Result::Ok(v1::Empty {})
                            }
                            Some(Method::TerminalAttach(a)) => {
                                response::Result::TerminalAttached(v1::TerminalAttached {
                                    stream_id: a.stream_id,
                                })
                            }
                            Some(Method::TerminalKill(k)) => {
                                log.lock().unwrap().push(format!("kill {}", k.terminal_id));
                                response::Result::Ok(v1::Empty {})
                            }
                            Some(Method::TerminalInput(i)) => {
                                let bytes = String::from_utf8_lossy(&i.data).into_owned();
                                typed.lock().unwrap().push(bytes);
                                response::Result::Ok(v1::Empty {})
                            }
                            Some(Method::TerminalCreate(c)) => {
                                log.lock().unwrap().push("create".into());
                                creates.lock().unwrap().push(c.clone());
                                response::Result::Ok(v1::Empty {})
                            }
                            Some(Method::AgentCatalogGet(_)) => {
                                catalogs.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                                response::Result::AgentReply(v1::AgentReply {
                                    kind: Some(v1::agent_reply::Kind::Catalog(
                                        crate::agents::tests::catalog(),
                                    )),
                                })
                            }
                            Some(Method::AgentStatesGet(_)) => {
                                reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                                let items = states.lock().unwrap().clone();
                                response::Result::AgentReply(v1::AgentReply {
                                    kind: Some(v1::agent_reply::Kind::States(v1::AgentStates {
                                        items,
                                    })),
                                })
                            }
                            _ => response::Result::Ok(v1::Empty {}),
                        }
                    },
                ));
        let conn = Arc::new(conn);
        let (shell, cx): (Entity<Shell>, _) = crate::shell::tests::setup(cx, "[]");
        let area = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        let load = area.update(cx, |a, cx| {
            a.set_connection(conn.clone(), cx);
            a.doc
                .update(cx, |doc, cx| doc.connected(conn.clone(), true, cx))
        });
        load.detach();
        Fake {
            shell,
            area,
            noted,
            inputs,
            cx,
            conn,
            agents,
            agent_reads,
            banners,
            catalog_reads,
            created,
            _dir: dir,
        }
    }

    impl Fake<'_> {
        pub(crate) fn frame(&mut self) {
            self.cx.update(|window, cx| {
                window.simulate_next_frame(cx);
                window.refresh();
            });
            self.cx.run_until_parked();
        }

        /// Attend `cond` (E/S réelles du faux démon), 10 s au plus.
        pub(crate) fn wait(&mut self, what: &str, mut cond: impl FnMut(&mut Self) -> bool) {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                self.frame();
                if cond(self) {
                    return;
                }
                assert!(Instant::now() < deadline, "jamais : {what}");
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        pub(crate) fn noted(&self) -> Vec<String> {
            self.noted.lock().unwrap().clone()
        }

        /// `TerminalCreate` reçus, dans l'ordre.
        pub(crate) fn created(&self) -> Vec<v1::TerminalCreate> {
            self.created.lock().unwrap().clone()
        }

        /// Octets reçus par les terminaux, une entrée par envoi.
        pub(crate) fn inputs(&self) -> Vec<String> {
            self.inputs.lock().unwrap().clone()
        }

        pub(crate) fn doc(&mut self) -> Doc {
            self.area
                .read_with(self.cx, |a, cx| a.doc.read(cx).doc.clone().unwrap())
        }
    }

    /// A{a}, G{v-g (graph)} : la fabrique bâtit la vue du graphe ; l'onglet s'appelle « Graphe ».
    const GRAPH_DOC: &str = r#"{"v":2,"tabs":[
        {"id":"A","tree":{"terminal":"a","active":true}},
        {"id":"G","tree":{"view":"graph","id":"v-g","active":true,"workspace":"lab","filter":{}}}
    ],"active":"G","mru":["G","A"]}"#;

    #[gpui::test]
    fn graph_tab_titled_graphe(cx: &mut TestAppContext) {
        assert_eq!(super::kind_label("graph"), "Graphe");
        let mut f = fake(cx, GRAPH_DOC, &["a"]);
        f.wait("graphe bâti", |f| {
            f.area
                .read_with(f.cx, |a, _| a.leaf_views.contains_key("v-g"))
        });
        let view = f.area.read_with(f.cx, |a, _| a.leaf_views["v-g"].clone());
        assert!(view.downcast::<crate::graph::GraphView>().is_ok());
        assert_eq!(
            f.area.read_with(f.cx, |a, cx| a.tab_title("G", cx)),
            "Graphe"
        );
    }

    /// A{a}, S{v-s (space)} : la fabrique bâtit la vue « Espace disque », titre de l'onglet compris.
    const SPACE_DOC: &str = r#"{"v":2,"tabs":[
        {"id":"A","tree":{"terminal":"a","active":true}},
        {"id":"S","tree":{"view":"space","id":"v-s","active":true}}
    ],"active":"S","mru":["S","A"]}"#;

    #[gpui::test]
    fn factory_builds_space(cx: &mut TestAppContext) {
        let mut f = fake(cx, SPACE_DOC, &["a"]);
        f.wait("vue bâtie", |f| {
            f.area
                .read_with(f.cx, |a, _| a.leaf_views.contains_key("v-s"))
        });
        let view = f.area.read_with(f.cx, |a, _| a.leaf_views["v-s"].clone());
        assert!(view.downcast::<crate::space::SpaceView>().is_ok());
        assert_eq!(
            f.area.read_with(f.cx, |a, cx| a.tab_title("S", cx)),
            "Espace disque"
        );
    }

    /// A{a | v-3 (diff)}, B{v-2 (chat)} : la fabrique ne bâtit que le diff ; le chat garde la place de
    /// J4b, son texte et « Fermer ».
    const DIFF_DOC: &str = r#"{"v":2,"tabs":[
        {"id":"A","tree":{"split":"h","children":[{"terminal":"a","active":true},
            {"view":"diff","id":"v-3","workspace":"lab","source":{"kind":"unstaged"},"path":"a.rs"}]}},
        {"id":"B","tree":{"view":"chat","id":"v-2","active":true}}
    ],"active":"A","mru":["B","A"]}"#;

    #[gpui::test]
    fn factory_builds_diff_only(cx: &mut TestAppContext) {
        let mut f = fake(cx, DIFF_DOC, &["a"]);
        f.wait("diff bâti", |f| {
            f.area
                .read_with(f.cx, |a, _| a.leaf_views.contains_key("v-3"))
        });
        let view = f.area.read_with(f.cx, |a, _| a.leaf_views["v-3"].clone());
        assert!(view.downcast::<crate::diff::DiffTab>().is_ok());
        let area = f.area.clone();
        area.update_in(f.cx, |a, window, cx| a.activate("B".into(), window, cx));
        f.wait("place du chat", |f| {
            f.cx.debug_bounds("view-slot-close-v-2").is_some()
        });
        assert!(
            !f.area
                .read_with(f.cx, |a, _| a.leaf_views.contains_key("v-2"))
        );
    }

    /// « Fermer » d'une vue : une écriture, A{a} ; aucun terminal tué.
    #[gpui::test]
    fn view_slot_close_removes_leaf_only(cx: &mut TestAppContext) {
        let mut f = setup(cx);
        assert_eq!(
            super::slot_text("editor"),
            "Éditeur — disponible dans une version plus récente de Nyris"
        );
        assert!(
            f.noted().is_empty(),
            "rien d'écrit au chargement : {:?}",
            f.noted()
        );
        let close = f.cx.debug_bounds("view-slot-close-v-1").unwrap();
        f.cx.simulate_click(close.center(), gpui::Modifiers::default());
        f.wait("disposition écrite", |f| !f.noted().is_empty());
        let noted = f.noted();
        assert_eq!(noted.len(), 1, "{noted:?}");
        let written = tabs::parse_doc(noted[0].strip_prefix("set ").unwrap())
            .unwrap()
            .unwrap();
        let a = &written.tab("A").unwrap().tree;
        assert_eq!((a.leaf_ids(), a.active()), (vec!["a"], Some("a")));
        assert_eq!(written.tab("B").unwrap().tree.leaf_ids(), ["v-2"]);
        assert!(f.cx.debug_bounds("view-slot-v-1").is_none());
    }

    /// Fermer l'onglet de vues seules B : une écriture sans lui, aucun terminal tué.
    #[gpui::test]
    fn closing_views_tab_writes_without_kill(cx: &mut TestAppContext) {
        let mut f = setup(cx);
        let area = f.area.clone();
        area.update_in(f.cx, |a, window, cx| a.close_tab("B".into(), window, cx));
        f.wait("disposition écrite", |f| !f.noted().is_empty());
        let noted = f.noted();
        assert_eq!(noted.len(), 1, "{noted:?}");
        let written = tabs::parse_doc(noted[0].strip_prefix("set ").unwrap())
            .unwrap()
            .unwrap();
        let ids: Vec<&str> = written.tabs.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["A"]);
    }

    /// Onglet mixte : en-tête du terminal montré (deux feuilles) ; ⌘] atteint la vue, l'onglet
    /// s'appelle alors « Éditeur ». Onglet de vues seules : montré, nommé, sans panique.
    #[gpui::test]
    fn mixed_tab_headers_focus_title(cx: &mut TestAppContext) {
        let mut f = setup(cx);
        let area = f.area.clone();
        let view = area.read_with(f.cx, |a, _| a.views["a"].clone());
        assert!(view.read_with(f.cx, |v, _| v.multi_pane), "en-tête de a");
        f.cx.update(|window, cx| {
            let handle = view.read(cx).focus_handle().clone();
            window.focus(&handle, cx);
        });
        f.cx.dispatch_action(FocusNextPane);
        f.frame();
        let d = f.doc();
        assert_eq!(d.tab("A").unwrap().tree.active_leaf(), Some("v-1"));
        assert_eq!(
            area.read_with(f.cx, |a, cx| a.tab_title("A", cx)),
            "Éditeur"
        );
        assert_eq!(d.tab("A").unwrap().kind(), "editor");
        area.update_in(f.cx, |a, window, cx| a.activate("B".into(), window, cx));
        f.frame();
        assert!(f.cx.debug_bounds("view-slot-v-2").is_some());
        assert_eq!(area.read_with(f.cx, |a, cx| a.tab_title("B", cx)), "Chat");
        assert!(f.noted().iter().all(|n| !n.starts_with("kill")));
    }
}
