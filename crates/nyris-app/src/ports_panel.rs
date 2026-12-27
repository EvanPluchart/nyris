//! Panneau « Ports » de la barre de droite (spec J5 §5.17) : les ports à l'écoute attribués aux
//! espaces, groupés par espace (celui de la fenêtre d'abord). Chaque ligne : port, processus, adresse,
//! commande, et son menu ⋯ (ouvrir, copier l'URL, arrêter après confirmation). Le démon tient la
//! liste ; le panneau la relit à l'ouverture et à chaque `UpkeepChanged { ports }`.
//!
//! Nom, commande et adresse sont écrits par le processus : affichés par `hyperlink::display` (table
//! unique `nyris_runtime::hidden`), une seule ligne, coupés par une ellipse.

use std::sync::Arc;

use gpui::{
    App, ClipboardItem, Context, FocusHandle, Role, SharedString, Subscription, Task, WeakEntity,
    Window, div, prelude::*,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::{ClientError, Connection};
use nyris_ui::zoom::scaled;

use crate::daemon_link::{Link, LinkEvent};
use crate::right_bar::Panel;
use crate::shell::Shell;
use crate::sidebar::plan;
use crate::source_control::{confirm, toast};
use crate::terminal::hyperlink::display;

/// Hauteur d'une ligne (deux lignes de texte), à 100 %.
const ROW: f32 = 36.;
/// Hauteur d'un en-tête d'espace, à 100 %.
const HEADER: f32 = 24.;
/// Commande montrée dans la confirmation : coupée au-delà, en caractères.
const COMMAND_SHOWN: usize = 200;

/// `PortKill` refusé, l'identité ne tenant plus (`not_found`).
pub(crate) const GONE: &str = "Le processus a déjà changé : rien n'a été arrêté";

/// URL locale du port : `http://localhost:<port>`.
pub(crate) fn url_of(p: &v1::Port) -> String {
    format!("http://localhost:{}", p.port)
}

/// Nom du processus affiché : caractères cachés échappés ; vide : « processus ».
fn process_of(p: &v1::Port) -> String {
    match display(&p.process) {
        s if s.trim().is_empty() => "processus".into(),
        s => s,
    }
}

/// `text` coupé à `max` caractères, « … » au bout.
fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// Titre de la confirmation : « Arrêter node (PID 4242) ? ».
pub(crate) fn kill_title(p: &v1::Port) -> String {
    format!("Arrêter {} (PID {}) ?", cut(&process_of(p), 64), p.pid)
}

/// Texte de la confirmation : la commande (échappée, coupée), sinon le port.
fn kill_text(p: &v1::Port) -> String {
    match cut(&display(&p.command), COMMAND_SHOWN) {
        c if c.trim().is_empty() => format!("Ce processus écoute sur le port {}.", p.port),
        c => format!("Commande : {c}"),
    }
}

/// Refus du démon pour ce panneau : `PortKill` (`not_found`, `invalid_argument`) et démon sans
/// `workspace.upkeep.v1`, puis les textes de la barre de gauche.
pub(crate) fn error_text(e: &ClientError) -> String {
    let ClientError::Daemon(d) = e else {
        return crate::sidebar::error_text(e);
    };
    match d.code.as_str() {
        "not_found" => GONE.into(),
        "invalid_argument" => {
            "Ce processus ne peut pas être arrêté par Nyris : il n'est rattaché à aucun espace, ou il est protégé"
                .into()
        }
        "unknown_method" => crate::daemon_link::NO_UPKEEP.into(),
        _ => crate::sidebar::error_text(e),
    }
}

/// « Analyse ralentie : prochain essai à 15:32 » tant que le démon recule (`backoff_until`, ms), en heure
/// locale (`offset` : son décalage sur UTC, en secondes) ; décalage inconnu : « … à 14:32 UTC ». `None` sans
/// recul.
pub(crate) fn retry_text(backoff_until: i64, now: i64, offset: Option<i64>) -> Option<String> {
    (backoff_until > now).then(|| {
        let at = backoff_until.div_euclid(1000);
        let s = (at + offset.unwrap_or(0)).rem_euclid(86_400);
        let utc = if offset.is_some() { "" } else { " UTC" };
        format!(
            "Analyse ralentie : prochain essai à {:02}:{:02}{utc}",
            s / 3_600,
            s % 3_600 / 60
        )
    })
}

/// Ports groupés par espace : `current` d'abord, puis dans l'ordre `order` (celui de l'instantané),
/// les espaces inconnus en dernier.
fn groups<'a>(
    items: &'a [v1::Port],
    current: &str,
    order: &[&str],
) -> Vec<(&'a str, Vec<&'a v1::Port>)> {
    let mut out: Vec<(&str, Vec<&v1::Port>)> = Vec::new();
    for p in items {
        match out.iter_mut().find(|(ws, _)| *ws == p.workspace_id) {
            Some((_, list)) => list.push(p),
            None => out.push((&p.workspace_id, vec![p])),
        }
    }
    let rank = |ws: &str| {
        let at = order.iter().position(|o| *o == ws).unwrap_or(usize::MAX);
        (ws != current, at)
    };
    out.sort_by_key(|(ws, _)| rank(ws));
    out
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn conn(cx: &App) -> Option<Arc<Connection>> {
    Link::global(cx)?.read(cx).connection()
}

/// Panneau Ports d'une fenêtre complète.
pub(crate) struct PortsPanel {
    shell: WeakEntity<Shell>,
    /// Le panneau (sa liste nommée « Ports » ou son état) ; la région de la barre lui passe le focus.
    pub(crate) list_focus: FocusHandle,
    /// Dernière liste reçue ; `None` : pas encore lue.
    ports: Option<v1::Ports>,
    /// Refus de la dernière lecture.
    error: Option<String>,
    /// À relire au prochain rendu (ouverture, `UpkeepChanged`, reconnexion).
    needs: bool,
    _subs: Vec<Subscription>,
    _read: Task<()>,
    /// Repeint à l'heure de fin du recul : la note part sans attendre d'évènement.
    _backoff: Option<Task<()>>,
}

impl PortsPanel {
    pub(crate) fn new(
        shell: WeakEntity<Shell>,
        region: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subs = vec![
            // F6, ⌘⇧I et l'ouverture focalisent la région : la liste prend le focus si Ports est montré.
            cx.on_focus(region, window, |p, window, cx| {
                if p.in_bar(cx) {
                    window.focus(&p.list_focus, cx)
                }
            }),
        ];
        if let Some(link) = Link::global(cx) {
            subs.push(cx.subscribe(&link, |p, _, e: &LinkEvent, cx| match e {
                LinkEvent::Connected { .. } => p.stale(cx),
                LinkEvent::Event(v1::Event {
                    kind: Some(v1::event::Kind::UpkeepChanged(c)),
                }) if c.kinds.iter().any(|k| k == "ports") => p.stale(cx),
                _ => {}
            }));
        }
        PortsPanel {
            shell,
            list_focus: cx.focus_handle().tab_stop(true),
            ports: None,
            error: None,
            needs: true,
            _subs: subs,
            _read: Task::ready(()),
            _backoff: None,
        }
    }

    /// Une minuterie, une fois, jusqu'à la fin du recul de la liste reçue ; remplacée à chaque lecture.
    fn expire_backoff(&mut self, cx: &mut Context<Self>) {
        let until = self.ports.as_ref().map_or(0, |p| p.backoff_until);
        let left = until - now_ms();
        self._backoff = (left > 0).then(|| {
            cx.spawn(async move |this, cx| {
                let left = std::time::Duration::from_millis(left.unsigned_abs());
                cx.background_executor().timer(left).await;
                this.update(cx, |p, cx| {
                    if let Some(ports) = p.ports.as_mut().filter(|p| p.backoff_until == until) {
                        ports.backoff_until = 0;
                    }
                    cx.notify();
                })
                .ok();
            })
        });
    }

    /// La barre de droite de la fenêtre montre ce panneau.
    fn in_bar(&self, cx: &App) -> bool {
        let bar = self
            .shell
            .upgrade()
            .and_then(|s| s.read(cx).right_bar.clone());
        bar.is_some_and(|b| b.read(cx).current(cx) == Panel::Ports)
    }

    /// À relire : tout de suite si le panneau est peint, sinon à sa prochaine ouverture.
    pub(crate) fn stale(&mut self, cx: &mut Context<Self>) {
        self.needs = true;
        cx.notify();
    }

    /// `PortsList { "" }` : tous les espaces.
    fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(conn) = conn(cx) else {
            return;
        };
        let task = crate::sidebar::call(cx, async move { conn.ports_list("", false).await });
        self._read = cx.spawn(async move |this, cx| {
            let got = task.await;
            this.update(cx, |p, cx| {
                match got {
                    Ok(ports) => {
                        p.ports = Some(ports);
                        p.error = None;
                        p.expire_backoff(cx);
                    }
                    Err(e) => p.error = Some(error_text(&e)),
                }
                cx.notify();
            })
            .ok();
        });
    }

    /// Espace de la fenêtre ; `""` : aucun.
    fn space(&self, cx: &App) -> String {
        self.shell
            .upgrade()
            .map(|s| s.read(cx).current_space(cx))
            .unwrap_or_default()
    }

    fn row(&self, p: &v1::Port, cx: &Context<Self>) -> gpui::Stateful<gpui::Div> {
        let (muted, hover) = (cx.theme().muted_foreground, cx.theme().secondary_hover);
        let (process, address, command) = (process_of(p), display(&p.address), display(&p.command));
        let aria = [
            format!("Port {}", p.port),
            process.clone(),
            address.clone(),
            command.clone(),
        ]
        .into_iter()
        .filter(|s| !s.trim().is_empty())
        .collect::<Vec<_>>()
        .join(", ");
        let key = format!("ports-row-{}-{}", p.pid, p.port);
        let more = format!("ports-more-{}-{}", p.pid, p.port);
        let (port, panel) = (p.clone(), cx.entity().downgrade());
        h_flex()
            .id(SharedString::from(key.clone()))
            .debug_selector(move || key)
            .role(Role::ListItem)
            .aria_label(aria)
            .h(scaled(ROW, cx))
            .w_full()
            .px(scaled(12., cx))
            .gap(scaled(8., cx))
            .hover(move |el| el.bg(hover))
            .child(
                div()
                    .flex_none()
                    .w(scaled(48., cx))
                    .text_sm()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(format!(":{}", p.port)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .min_w_0()
                            .gap(scaled(6., cx))
                            .text_sm()
                            .child(div().min_w_0().truncate().child(process))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(address),
                            ),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(muted)
                            .child(command),
                    ),
            )
            .child(
                Button::new(SharedString::from(more.clone()))
                    .debug_selector(move || more)
                    .icon(IconName::Ellipsis)
                    .accessibility_label(format!("Actions du port {}", p.port))
                    .ghost()
                    .xsmall()
                    .dropdown_menu(move |menu, _, _| {
                        let (open, copy, kill) = (port.clone(), port.clone(), port.clone());
                        let panel = panel.clone();
                        menu.item(
                            PopupMenuItem::new("Ouvrir dans le navigateur")
                                .on_click(move |_, _, cx| cx.open_url(&url_of(&open))),
                        )
                        .item(
                            PopupMenuItem::new("Copier l'URL").on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(url_of(&copy)))
                            }),
                        )
                        .item(
                            PopupMenuItem::new("Arrêter le processus…").on_click(
                                move |_, window, cx| ask_kill(&kill, panel.clone(), window, cx),
                            ),
                        )
                    }),
            )
    }
}

/// « Arrêter le processus… » : confirmé (nom et PID, échappés), puis `PortKill { pid, start }`.
fn ask_kill(p: &v1::Port, panel: WeakEntity<PortsPanel>, window: &mut Window, cx: &mut App) {
    let (pid, start) = (p.pid, p.start);
    confirm(
        window,
        cx,
        kill_title(p),
        kill_text(p),
        "Arrêter",
        move |_, cx| kill(pid, start, panel.clone(), cx),
    );
}

/// `PortKill` envoyé ; refusé : un toast le dit. La liste est relue dans tous les cas.
fn kill(pid: u32, start: u64, panel: WeakEntity<PortsPanel>, cx: &mut App) {
    let Some(conn) = conn(cx) else {
        crate::terminal::view::offline_hint(cx);
        return;
    };
    let task = crate::sidebar::call(cx, async move { conn.port_kill(pid, start).await });
    cx.spawn(async move |cx| {
        let got = task.await;
        cx.update(|cx| {
            if let Err(e) = got {
                let text = error_text(&e);
                toast(Notification::warning(text.clone()), &text, cx);
            }
            panel.update(cx, |p, cx| p.stale(cx)).ok();
        });
    })
    .detach();
}

fn note(id: &'static str, text: impl Into<SharedString>, cx: &App) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .px(scaled(12., cx))
        .py(scaled(8., cx))
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

impl Render for PortsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.needs) {
            self.reload(cx);
        }
        let ring = cx.theme().ring;
        // Le focus sur le panneau entier : peint aussi en chargement et en erreur (Tab mène ensuite à
        // « Réessayer » ou aux ⋯ des lignes).
        let root = v_flex()
            .id("ports-panel")
            .debug_selector(|| "ports-panel".into())
            .track_focus(&self.list_focus)
            .size_full()
            .min_h_0()
            .border_1()
            .border_color(cx.theme().transparent)
            .focus_visible(move |l| l.border_color(ring));
        let Some(ports) = self.ports.clone() else {
            return match self.error.clone() {
                Some(text) => root.child(note("ports-error", text, cx)).child(
                    div().px(scaled(12., cx)).child(
                        Button::new("ports-retry")
                            .label("Réessayer")
                            .small()
                            .debug_selector(|| "ports-retry".into())
                            .on_click(cx.listener(|p, _, _, cx| p.stale(cx))),
                    ),
                ),
                None => root.child(note("ports-loading", "Chargement…", cx)),
            };
        };
        let current = self.space(cx);
        // Espaces de l'instantané, dans son ordre : identifiant, nom affiché (échappé).
        let spaces: Vec<(String, String)> = Link::global(cx)
            .and_then(|l| {
                let snap = l.read(cx).projects.read(cx).snapshot()?;
                Some(
                    snap.workspaces
                        .iter()
                        .map(|w| (w.id.clone(), display(&plan::label(w))))
                        .collect(),
                )
            })
            .unwrap_or_default();
        let order: Vec<&str> = spaces.iter().map(|(id, _)| id.as_str()).collect();
        let name = |ws: &str| {
            spaces
                .iter()
                .find(|(id, _)| id == ws)
                .map_or_else(|| display(ws), |(_, n)| n.clone())
        };
        let groups = groups(&ports.items, &current, &order);
        let now = now_ms();
        let empty = if !current.is_empty() && groups.first().is_none_or(|(ws, _)| *ws != current) {
            Some("Aucun serveur à l'écoute dans cet espace")
        } else if groups.is_empty() {
            Some("Aucun serveur à l'écoute")
        } else {
            None
        };
        let mut list = v_flex()
            .id("ports-list")
            .debug_selector(|| "ports-list".into())
            .role(Role::List)
            .aria_label("Ports")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        for (ws, items) in groups {
            let key = format!("ports-group-{ws}");
            let label = name(ws);
            let rows: Vec<_> = items.into_iter().map(|p| self.row(p, cx)).collect();
            list = list.child(
                v_flex()
                    .id(SharedString::from(format!("ports-g-{ws}")))
                    .role(Role::Group)
                    .aria_label(label.clone())
                    .child(
                        div()
                            .debug_selector(move || key)
                            .h(scaled(HEADER, cx))
                            .px(scaled(12., cx))
                            .flex()
                            .items_center()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(cx.theme().muted_foreground)
                            .min_w_0()
                            .child(div().min_w_0().truncate().child(label)),
                    )
                    .children(rows),
            );
        }
        let offset = nyris_runtime::clock::utc_offset(ports.backoff_until.div_euclid(1000));
        root.children(
            retry_text(ports.backoff_until, now, offset).map(|t| note("ports-backoff", t, cx)),
        )
        .children(empty.map(|t| note("ports-empty", t, cx)))
        .child(list)
        .when(ports.truncated, |r| {
            r.child(note(
                "ports-truncated",
                "Liste coupée : 1 000 ports au plus sont montrés",
                cx,
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px};
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;

    use super::*;
    use crate::daemon_link::tests::{Fake, J5, in_space, until};
    use crate::right_bar::RightBar;
    use crate::source_control::tests::{clear_toasts, confirms, refused, toasts};
    use crate::windows::tests::{Win, first, frame, launched, show, tabs_json};

    const CAPS: [&str; 6] = [
        J5[0],
        J5[1],
        J5[2],
        J5[3],
        J5[4],
        nyris_protocol::CAP_UPKEEP,
    ];

    fn port(ws: &str, port: u32, pid: u32, process: &str) -> v1::Port {
        v1::Port {
            workspace_id: ws.into(),
            port,
            address: "127.0.0.1".into(),
            pid,
            start: 1_000 + u64::from(pid),
            process: process.into(),
            command: format!("{process} server.js"),
            matched_by: "cwd".into(),
        }
    }

    /// « Modifications » masqué de la bande : un geste qui l'ouvre (« Afficher Modifications », clic sur
    /// « Branche ») l'y remet, au lieu d'ouvrir un autre panneau sans rien dire.
    #[gpui::test]
    fn gesture_unhides_its_panel(cx: &mut TestAppContext) {
        use crate::right_bar::BandPrefs;
        let fake = fake(cx, &CAPS, Vec::new());
        let link = launched(cx, &fake);
        let win = first(cx, &link);
        let hidden = |cx: &mut TestAppContext| {
            cx.update(|cx| {
                let s = &cx.global::<crate::menus::AppSettings>().settings;
                BandPrefs::read(s).hidden
            })
        };
        cx.update(|cx| {
            let s = &mut cx.global_mut::<crate::menus::AppSettings>().settings;
            BandPrefs::read(s).toggled(Panel::Changes).write(s);
        });
        assert_eq!(hidden(cx), ["changes"]);
        bar(cx, &win).update(cx, |b, cx| b.reveal(Panel::Changes, cx));
        assert!(hidden(cx).is_empty());
        let shown = cx.update(|cx| crate::right_bar::effective(Panel::Changes, cx));
        assert_eq!(shown, Panel::Changes);
    }

    /// Faux démon (`lab`, `api`) qui rend `items` à chaque `PortsList`.
    fn fake(cx: &mut TestAppContext, caps: &[&str], items: Vec<v1::Port>) -> Fake {
        let (lab, api) = (tabs_json(&["l1"]), tabs_json(&["a1"]));
        let fake = Fake::with(
            cx,
            caps,
            &[("ws:lab", &lab), ("ws:api", &api)],
            vec![in_space("l1", "lab"), in_space("a1", "api")],
        );
        set_ports(&fake, items);
        fake
    }

    fn set_ports(fake: &Fake, items: Vec<v1::Port>) {
        *fake.answer.lock().unwrap() = Some(Box::new(move |m| match m {
            Method::PortsList(_) => Some(response::Result::Ports(v1::Ports {
                items: items.clone(),
                ..Default::default()
            })),
            _ => None,
        }));
    }

    fn lists(fake: &Fake) -> usize {
        fake.sent(|m| matches!(m, Method::PortsList(_)).then_some(()))
            .len()
    }

    fn bar(cx: &mut TestAppContext, win: &Win) -> Entity<RightBar> {
        win.2.read_with(cx, |s, _| s.right_bar.clone()).unwrap()
    }

    /// Fenêtre lancée sur `space`, barre ouverte sur Ports, liste reçue.
    fn opened(cx: &mut TestAppContext, fake: &Fake, space: &str) -> Win {
        clear_toasts();
        let link = launched(cx, fake);
        let win = first(cx, &link);
        show(cx, &win, space);
        bar(cx, &win).update(cx, |b, cx| b.reveal(Panel::Ports, cx));
        let ports = bar(cx, &win).read_with(cx, |b, _| b.ports.clone());
        until(cx, "ports lus", |cx| {
            frame(cx, win.1);
            ports.read_with(cx, |p, _| p.ports.is_some())
        });
        win
    }

    fn click(vcx: &mut VisualTestContext, selector: &'static str) {
        let b = vcx.debug_bounds(selector).expect(selector);
        vcx.simulate_click(b.center(), Modifiers::none());
        vcx.run_until_parked();
    }

    /// Menu ⋯ de la ligne `row` ouvert, son entrée `item` (rang) choisie au clavier.
    fn menu_item(cx: &mut TestAppContext, win: &Win, more: &'static str, item: usize) {
        let mut vcx = frame(cx, win.1);
        vcx.update(|window, _| window.activate_window());
        click(&mut vcx, more);
        let mut vcx = frame(cx, win.1);
        for _ in 0..=item {
            vcx.simulate_keystrokes("down");
        }
        vcx.simulate_keystrokes("enter");
        vcx.run_until_parked();
    }

    #[test]
    fn url_is_localhost() {
        assert_eq!(
            url_of(&port("lab", 3000, 4242, "node")),
            "http://localhost:3000"
        );
    }

    /// Texte non fiable du processus : caractères cachés échappés dans la confirmation, une ligne ;
    /// commande longue coupée par « … ».
    #[test]
    fn process_name_escaped() {
        let mut p = port("lab", 3000, 4242, "no\u{202e}de\nx");
        p.command = format!("evil\u{200b} {}", "a".repeat(500));
        let title = kill_title(&p);
        assert_eq!(title, "Arrêter no\\u{202e}de\\u{a}x (PID 4242) ?");
        assert!(!title.contains('\n'));
        let text = kill_text(&p);
        assert!(text.starts_with("Commande : evil\\u{200b} a"), "{text}");
        assert!(text.ends_with('…'), "{text}");
        assert_eq!(
            kill_title(&port("lab", 1, 7, "")),
            "Arrêter processus (PID 7) ?"
        );
        // Nom hostile au plafond du démon : titre coupé.
        let long = kill_title(&port("lab", 1, 7, &"\u{202e}".repeat(256)));
        assert!(long.chars().count() < 100 && long.contains('…'), "{long}");
    }

    #[test]
    fn kill_refusals_in_french() {
        let e = |code: &str| {
            ClientError::Daemon(v1::Error {
                code: code.into(),
                message: "process gone".into(),
            })
        };
        assert_eq!(error_text(&e("not_found")), GONE);
        assert!(error_text(&e("invalid_argument")).starts_with("Ce processus ne peut pas"));
        assert_eq!(
            error_text(&e("unknown_method")),
            crate::daemon_link::NO_UPKEEP
        );
    }

    #[test]
    fn retry_text_forms() {
        // 14:32:10 UTC.
        let at = (14 * 3_600 + 32 * 60 + 10) * 1000;
        // Heure locale : UTC+1, puis UTC-5 (veille au soir).
        assert_eq!(
            retry_text(at, at - 60_000, Some(3_600)).as_deref(),
            Some("Analyse ralentie : prochain essai à 15:32")
        );
        assert_eq!(
            retry_text(at, at - 60_000, Some(-15 * 3_600)).as_deref(),
            Some("Analyse ralentie : prochain essai à 23:32")
        );
        // Décalage inconnu (Windows) : UTC, dit.
        assert_eq!(
            retry_text(at, at - 60_000, None).as_deref(),
            Some("Analyse ralentie : prochain essai à 14:32 UTC")
        );
        assert_eq!(retry_text(at, at, Some(0)), None);
        assert_eq!(retry_text(0, at, Some(0)), None);
    }

    /// Deux espaces à l'écoute : celui de la fenêtre (`api`) d'abord, même s'il vient après dans la
    /// réponse.
    #[gpui::test]
    fn grouped_current_first(cx: &mut TestAppContext) {
        let items = vec![port("lab", 3000, 41, "node"), port("api", 5173, 42, "vite")];
        let fake = fake(cx, &CAPS, items);
        let win = opened(cx, &fake, "api");
        let mut vcx = frame(cx, win.1);
        let (api, lab) = (
            vcx.debug_bounds("ports-group-api").expect("api"),
            vcx.debug_bounds("ports-group-lab").expect("lab"),
        );
        assert!(api.top() < lab.top(), "{api:?} {lab:?}");
        assert!(vcx.debug_bounds("ports-row-42-5173").is_some());
        assert!(vcx.debug_bounds("ports-empty").is_none());
    }

    /// Rien dans l'espace de la fenêtre : l'état vide le dit ; une liste coupée le dit aussi.
    #[gpui::test]
    fn empty_and_truncated_are_said(cx: &mut TestAppContext) {
        let fake = fake(cx, &CAPS, vec![port("lab", 3000, 41, "node")]);
        *fake.answer.lock().unwrap() = Some(Box::new(|m| match m {
            Method::PortsList(_) => Some(response::Result::Ports(v1::Ports {
                items: vec![port("lab", 3000, 41, "node")],
                truncated: true,
                ..Default::default()
            })),
            _ => None,
        }));
        let win = opened(cx, &fake, "api");
        let mut vcx = frame(cx, win.1);
        assert!(vcx.debug_bounds("ports-empty").is_some());
        assert!(vcx.debug_bounds("ports-truncated").is_some());
    }

    /// La note de recul part à son heure, sans attendre d'évènement du démon (T6 m3).
    #[gpui::test]
    fn backoff_note_leaves_at_its_time(cx: &mut TestAppContext) {
        let fake = fake(cx, &CAPS, Vec::new());
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let until = now.unwrap().as_millis() as i64 + 60_000;
        *fake.answer.lock().unwrap() = Some(Box::new(move |m| match m {
            Method::PortsList(_) => Some(response::Result::Ports(v1::Ports {
                backoff_until: until,
                ..Default::default()
            })),
            _ => None,
        }));
        let win = opened(cx, &fake, "lab");
        assert!(frame(cx, win.1).debug_bounds("ports-backoff").is_some());
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(61));
        assert!(frame(cx, win.1).debug_bounds("ports-backoff").is_none());
    }

    /// À 200 % : ligne et en-tête au double.
    #[gpui::test]
    fn ports_panel_scales_with_zoom(cx: &mut TestAppContext) {
        let fake = fake(cx, &CAPS, vec![port("lab", 3000, 41, "node")]);
        let win = opened(cx, &fake, "lab");
        let mut vcx = frame(cx, win.1);
        let h = |vcx: &mut VisualTestContext, s: &'static str| {
            vcx.debug_bounds(s).expect(s).size.height
        };
        assert_eq!(h(&mut vcx, "ports-row-41-3000"), px(ROW));
        assert_eq!(h(&mut vcx, "ports-group-lab"), px(HEADER));
        vcx.update(|_, cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        let mut vcx = frame(cx, win.1);
        assert_eq!(h(&mut vcx, "ports-row-41-3000"), px(ROW * 2.));
        assert_eq!(h(&mut vcx, "ports-group-lab"), px(HEADER * 2.));
    }

    /// « Ouvrir dans le navigateur », « Copier l'URL » : l'URL locale du port.
    #[gpui::test]
    fn open_and_copy_url(cx: &mut TestAppContext) {
        let fake = fake(cx, &CAPS, vec![port("lab", 3000, 41, "node")]);
        let win = opened(cx, &fake, "lab");
        menu_item(cx, &win, "ports-more-41-3000", 0);
        assert_eq!(cx.opened_url().as_deref(), Some("http://localhost:3000"));
        menu_item(cx, &win, "ports-more-41-3000", 1);
        let copied = cx.read_from_clipboard().and_then(|c| c.text());
        assert_eq!(copied.as_deref(), Some("http://localhost:3000"));
    }

    /// « Arrêter le processus… » : la confirmation nomme le processus et son PID ; rien n'est envoyé
    /// avant ; confirmé, le faux démon reçoit `PortKill { pid, start }` relevés au scan.
    #[gpui::test]
    fn kill_asks_then_sends_identity(cx: &mut TestAppContext) {
        crate::source_control::CONFIRMS.with(|c| c.borrow_mut().clear());
        let fake = fake(cx, &CAPS, vec![port("lab", 3000, 4242, "node")]);
        let win = opened(cx, &fake, "lab");
        let kills = |fake: &Fake| {
            fake.sent(|m| match m {
                Method::PortKill(k) => Some((k.pid, k.start)),
                _ => None,
            })
        };
        menu_item(cx, &win, "ports-more-4242-3000", 2);
        until(cx, "confirmation", |_| !confirms().is_empty());
        assert_eq!(confirms()[0].0, "Arrêter node (PID 4242) ?");
        assert!(kills(&fake).is_empty(), "rien avant la confirmation");
        let mut vcx = frame(cx, win.1);
        click(&mut vcx, "scm-confirm-ok");
        until(cx, "PortKill reçu", |_| !kills(&fake).is_empty());
        assert_eq!(kills(&fake), [(4242, 1_000 + 4242)]);
    }

    /// Identité périmée (`not_found`) : le toast dit que rien n'a été arrêté.
    #[gpui::test]
    fn kill_refused_toast(cx: &mut TestAppContext) {
        let fake = fake(cx, &CAPS, vec![port("lab", 3000, 4242, "node")]);
        fake.reply("PortKill", refused("not_found", "process gone"));
        let win = opened(cx, &fake, "lab");
        menu_item(cx, &win, "ports-more-4242-3000", 2);
        let mut vcx = frame(cx, win.1);
        click(&mut vcx, "scm-confirm-ok");
        until(cx, "toast", |_| toasts().iter().any(|t| t == GONE));
    }

    /// `UpkeepChanged { ports }` relayé par la liaison : la liste est relue et la nouvelle montrée ;
    /// un autre genre (`space`) ne relit rien.
    #[gpui::test]
    fn refreshes_on_upkeep_changed(cx: &mut TestAppContext) {
        let fake = fake(cx, &CAPS, vec![port("lab", 3000, 41, "node")]);
        let win = opened(cx, &fake, "lab");
        let link = cx.update(|cx| Link::global(cx)).unwrap();
        let before = lists(&fake);
        let emit = |cx: &mut TestAppContext, kind: &str| {
            let event = v1::Event {
                kind: Some(v1::event::Kind::UpkeepChanged(v1::UpkeepChanged {
                    kinds: vec![kind.into()],
                    workspace_ids: vec!["lab".into()],
                    ..Default::default()
                })),
            };
            link.update(cx, |_, cx| cx.emit(LinkEvent::Event(event)));
            frame(cx, win.1);
        };
        emit(cx, "space");
        crate::daemon_link::tests::barrier(cx, &fake.conn);
        assert_eq!(lists(&fake), before, "autre genre : rien");
        set_ports(&fake, vec![port("lab", 8080, 43, "python")]);
        emit(cx, "ports");
        until(cx, "relue", |cx| {
            frame(cx, win.1).debug_bounds("ports-row-43-8080").is_some()
        });
        assert_eq!(lists(&fake), before + 1);
    }
}
