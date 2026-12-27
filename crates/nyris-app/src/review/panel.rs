//! Panneau « Revue » de la barre de droite (spec J5 §5.14) : la PR (ou MR) de l'espace montré par la
//! fenêtre, ses vérifications (groupées par étape sur GitLab), ses fils non résolus et deux gestes,
//! « Envoyer les échecs au terminal » et « Relancer les échecs ».
//!
//! Lu (`ReviewGet` et `ChecksGet`, une lecture à la fois) à l'ouverture, au changement d'espace, sur
//! « Rafraîchir » et sur `GitChanged{review|checks}` de l'espace ; jamais tant qu'il est caché (un
//! événement le marque à relire, son prochain rendu relit).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Hsla, IntoElement, ParentElement, Render,
    Role, SharedString, Styled, Subscription, Task, WeakEntity, Window, div, prelude::*,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, WindowExt as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::ClientError;
use nyris_ui::zoom::scaled;

use super::{
    ago, error_text, forge_of, now_ms, number, one_line, open_url, state_glyph, state_word,
    workspace_of,
};
use crate::daemon_link::{Link, LinkEvent};
use crate::right_bar::Panel;
use crate::shell::Shell;
use crate::sidebar::trust::{escape_hidden, hidden_text, visible};
use crate::source_control::toast;

/// Fils non résolus montrés.
const THREADS_SHOWN: usize = 3;
/// Lignes de journal demandées (le maximum du démon).
const LOG_LINES: u32 = 150;
/// Échecs envoyés au terminal.
const SENT_MAX: usize = 5;
/// Approbation du dépôt (texte de J5a) : ses PR ne se lisent qu'ensuite.
const TRUST: &str = "Ce dépôt lance des commandes : approuvez-le d'abord pour voir ses PR";
/// Sans hébergeur reconnu.
pub(crate) const NO_FORGE: &str = "Aucun hébergeur reconnu pour origin";

/// Une vérification en échec : `failure`, `cancelled` ou `timed_out`.
pub(crate) fn failed(state: &str) -> bool {
    matches!(state, "failure" | "cancelled" | "timed_out")
}

/// État d'ensemble des vérifications : la pire gagne (échec, puis en cours) ; liste incomplète ou état
/// inconnu : jamais « réussi ».
pub(crate) fn worst(checks: &v1::Checks) -> &'static str {
    let states = || checks.checks.iter().map(|c| c.state.as_str());
    let known = |s: &str| failed(s) || matches!(s, "queued" | "running" | "success" | "skipped");
    if states().any(failed) {
        "failure"
    } else if states().any(|s| matches!(s, "queued" | "running")) {
        "pending"
    } else if checks.truncated || !states().all(known) {
        "partial"
    } else if checks.checks.is_empty() {
        "none"
    } else {
        "success"
    }
}

fn worst_word(worst: &str) -> &'static str {
    match worst {
        "failure" => "en échec",
        "pending" => "en cours",
        "partial" => "liste incomplète",
        "none" => "aucune",
        _ => "réussies",
    }
}

/// État d'une vérification en mots.
pub(crate) fn check_word(state: &str) -> &'static str {
    match state {
        "queued" => "en file",
        "running" => "en cours",
        "success" => "réussie",
        "failure" => "en échec",
        "cancelled" => "annulée",
        "timed_out" => "expirée",
        "skipped" => "ignorée",
        _ => "inconnue",
    }
}

fn check_glyph(state: &str) -> &'static str {
    match state {
        "queued" => "◌",
        "running" => "●",
        "success" => "✓",
        "skipped" => "–",
        s if failed(s) => "✕",
        _ => "?",
    }
}

fn tone(state: &str, cx: &App) -> Hsla {
    let theme = cx.theme();
    match state {
        "success" => theme.success,
        "running" | "queued" | "pending" => theme.info,
        s if failed(s) => theme.danger,
        _ => theme.muted_foreground,
    }
}

/// Durée d'une vérification finie (« 1 min 20 s ») ; vide sinon.
pub(crate) fn duration(c: &v1::Check) -> String {
    if c.started_at <= 0 || c.finished_at < c.started_at {
        return String::new();
    }
    let s = (c.finished_at - c.started_at) / 1000;
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min {} s", s / 60, s % 60),
        _ => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}

/// Ce que le panneau a lu pour un espace.
struct Read {
    space: String,
    number: u32,
    review: Option<Result<v1::Review, String>>,
    checks: Option<Result<v1::Checks, String>>,
}

pub(crate) struct ReviewPanel {
    shell: WeakEntity<Shell>,
    pub(crate) focus: FocusHandle,
    read: Option<Read>,
    /// Un geste (« Rafraîchir », action faite) : relire au prochain rendu.
    stale: bool,
    /// `GitChanged{review}` ou une reconnexion : relire en lecture de fond au prochain rendu.
    event: bool,
    /// `GitChanged{checks}` seul : relire les vérifications seules, en lecture de fond.
    checks_event: bool,
    _read: Task<()>,
    _checks: Task<()>,
    _subs: Vec<Subscription>,
}

impl ReviewPanel {
    pub(crate) fn new(
        shell: WeakEntity<Shell>,
        region: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subs = vec![cx.on_focus(region, window, |p: &mut Self, window, cx| {
            if p.shown(cx) {
                window.focus(&p.focus, cx)
            }
        })];
        if let Some(link) = Link::global(cx) {
            subs.push(cx.subscribe(&link, Self::link_event));
        }
        ReviewPanel {
            shell,
            focus: cx.focus_handle(),
            read: None,
            stale: false,
            event: false,
            checks_event: false,
            _read: Task::ready(()),
            _checks: Task::ready(()),
            _subs: subs,
        }
    }

    /// Montré : la barre ouverte sur « Revue ».
    fn shown(&self, cx: &App) -> bool {
        let Some(shell) = self.shell.upgrade() else {
            return false;
        };
        let bar = shell.read(cx).right_bar.clone();
        bar.is_some_and(|b| {
            let b = b.read(cx);
            b.open && crate::right_bar::effective(b.panel, cx) == Panel::Review
        })
    }

    fn space(&self, cx: &App) -> Option<String> {
        let space = self.shell.upgrade()?.read(cx).current_space(cx);
        (!space.is_empty()).then_some(space)
    }

    fn link_event(&mut self, _: Entity<Link>, e: &LinkEvent, cx: &mut Context<Self>) {
        let (review, checks) = match e {
            LinkEvent::Connected { .. } => (true, false),
            LinkEvent::Event(v1::Event {
                kind: Some(v1::event::Kind::GitChanged(c)),
            }) if self
                .read
                .as_ref()
                .is_some_and(|r| r.space == c.workspace_id) =>
            {
                (
                    c.kinds.iter().any(|k| k == "review"),
                    c.kinds.iter().any(|k| k == "checks"),
                )
            }
            _ => (false, false),
        };
        if review || checks {
            self.event |= review;
            self.checks_event |= checks;
            cx.notify();
        }
    }

    /// La PR de l'espace montré : relue si l'espace ou son numéro a changé, ou si un événement l'a
    /// marquée ; rien sans PR.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let pr = self.space(cx).and_then(|space| {
            let n = workspace_of(&space, cx)?.review?.number;
            Some((space, n))
        });
        let Some((space, n)) = pr else {
            self.read = None;
            return;
        };
        let same = self
            .read
            .as_ref()
            .is_some_and(|r| r.space == space && r.number == n);
        if same && !self.stale && !self.event {
            if std::mem::take(&mut self.checks_event) {
                self.reload_checks(space, n, cx);
            }
            return;
        }
        self.reload(space, n, same && !self.stale, cx);
    }

    /// `GitChanged{checks}` seul : `ChecksGet` en lecture de fond, la PR lue gardée.
    fn reload_checks(&mut self, space: String, n: u32, cx: &mut Context<Self>) {
        let conn = Link::global(cx).and_then(|l| l.read(cx).connection());
        let (Some(conn), Some((project, _))) = (conn, forge_of(&space, cx)) else {
            return;
        };
        let req = v1::ChecksGet {
            project_id: project,
            number: n,
            refresh: true,
        };
        let task = crate::sidebar::call(cx, async move {
            Ok::<_, ClientError>(conn.checks_get(req).await)
        });
        self._checks = cx.spawn(async move |this, cx| {
            let Ok(checks) = task.await else {
                return;
            };
            this.update(cx, |p, cx| {
                if let Some(r) = p
                    .read
                    .as_mut()
                    .filter(|r| r.space == space && r.number == n)
                {
                    super::settle(&mut r.checks, checks.map_err(|e| error_text(&e)), true);
                }
                cx.notify();
            })
            .ok();
        });
    }

    /// Relit la PR de l'espace et ses vérifications ; `refresh` : sur un événement, en lecture de fond.
    fn reload(&mut self, space: String, n: u32, refresh: bool, cx: &mut Context<Self>) {
        (self.stale, self.event, self.checks_event) = (false, false, false);
        let keep = self
            .read
            .take()
            .filter(|r| r.space == space && r.number == n);
        self.read = Some(Read {
            space: space.clone(),
            number: n,
            review: keep.as_ref().and_then(|r| r.review.clone()),
            checks: keep.and_then(|r| r.checks),
        });
        let conn = Link::global(cx).and_then(|l| l.read(cx).connection());
        let (Some(conn), Some((project, _))) = (conn, forge_of(&space, cx)) else {
            return;
        };
        let review = v1::ReviewGet {
            workspace_id: space.clone(),
            project_id: project.clone(),
            number: n,
            refresh,
        };
        let checks = v1::ChecksGet {
            project_id: project,
            number: n,
            refresh,
        };
        let task = crate::sidebar::call(cx, async move {
            let review = conn.review_get(review).await;
            let checks = conn.checks_get(checks).await;
            Ok::<_, ClientError>((review, checks))
        });
        self._read = cx.spawn(async move |this, cx| {
            let Ok((review, checks)) = task.await else {
                return;
            };
            this.update(cx, |p, cx| {
                let review = review.map_err(|e| error_text(&e));
                let checks = checks.map_err(|e| error_text(&e));
                if let Some(r) = p
                    .read
                    .as_mut()
                    .filter(|r| r.space == space && r.number == n)
                {
                    super::settle(&mut r.review, review, refresh);
                    super::settle(&mut r.checks, checks, refresh);
                }
                cx.notify();
            })
            .ok();
        });
    }

    /// « Rafraîchir » : `ForgeRefresh` de l'espace (le démon relit l'hébergeur et le dit par
    /// `GitChanged`), puis relu ici.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(space) = self.space(cx) else {
            return;
        };
        let conn = Link::global(cx).and_then(|l| l.read(cx).connection());
        let (Some(conn), Some((project, _))) = (conn, forge_of(&space, cx)) else {
            return crate::terminal::view::offline_hint(cx);
        };
        let req = v1::ForgeRefresh {
            workspace_id: space,
            project_id: project,
        };
        let task = crate::sidebar::call(cx, async move { conn.forge_refresh(req).await });
        cx.spawn(async move |this, cx| {
            let got = task.await;
            this.update(cx, |p, cx| {
                if let Err(e) = got {
                    let text = error_text(&e);
                    toast(Notification::error(text.clone()), &text, cx);
                }
                p.stale = true;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// Après un geste réussi (« Relancer les échecs ») : la vue relit.
pub(crate) type Done = Rc<dyn Fn(&mut App)>;

/// « Relancer les échecs » : les jobs en échec (avec un identifiant) de la PR `number` de `project`,
/// liés à la tête lue (`Checks.head_sha`) ; `done` ensuite si la relance est demandée.
pub(crate) fn rerun(project: &str, number: u32, checks: &v1::Checks, done: Done, cx: &mut App) {
    let ids: Vec<String> = checks
        .checks
        .iter()
        .filter(|c| failed(&c.state) && !c.id.is_empty())
        .map(|c| c.id.clone())
        .collect();
    let Some(conn) = Link::global(cx).and_then(|l| l.read(cx).connection()) else {
        return crate::terminal::view::offline_hint(cx);
    };
    let req = v1::ReviewAction {
        project_id: project.to_owned(),
        number,
        kind: v1::ReviewActionKind::RerunFailed.into(),
        expected_head: checks.head_sha.clone(),
        check_ids: ids,
        ..Default::default()
    };
    let task = crate::sidebar::call(cx, async move { conn.review_action(req).await });
    cx.spawn(async move |cx| {
        let got = task.await;
        cx.update(|cx| {
            let (note, text) = match got {
                Ok(()) => {
                    done(cx);
                    let text = "Relance des échecs demandée".to_owned();
                    (Notification::success(text.clone()), text)
                }
                Err(e) => {
                    let text = error_text(&e);
                    (Notification::error(text.clone()), text)
                }
            };
            toast(note, &text, cx);
        });
    })
    .detach();
}

/// Une ligne de texte discret, à sélecteur.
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

fn section(title: String, cx: &App) -> impl IntoElement {
    div()
        .pt(scaled(10., cx))
        .pb(scaled(4., cx))
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(cx.theme().muted_foreground)
        .child(title)
}

impl Render for ReviewPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow(cx);
        let root = v_flex()
            .id("review-panel")
            .debug_selector(|| "review-panel".into())
            .track_focus(&self.focus)
            .size_full()
            .min_h_0();
        let Some(space) = self.space(cx) else {
            return root.child(note(
                "review-empty",
                "Ouvrez un espace pour voir sa revue",
                cx,
            ));
        };
        let Some((project, forge)) = forge_of(&space, cx) else {
            return root.child(note("review-no-forge", NO_FORGE, cx));
        };
        if forge.state == "git_trust_required" {
            let space = space.clone();
            return root.child(note("review-trust", TRUST, cx)).child(
                div().px(scaled(12., cx)).child(
                    Button::new("review-trust-open")
                        .debug_selector(|| "review-trust-open".into())
                        .label("Voir")
                        .xsmall()
                        .on_click(move |_, window, cx| {
                            crate::source_control::trust_dialog::open(&space, None, window, cx)
                        }),
                ),
            );
        }
        let Some(summary) = workspace_of(&space, cx).and_then(|w| w.review) else {
            let noun = super::create::noun(&forge.provider);
            let (space, project, forge) = (space.clone(), project.clone(), forge.clone());
            return root
                .child(note(
                    "review-no-pr",
                    format!("Aucune {noun} ouverte pour la branche de cet espace"),
                    cx,
                ))
                .child(
                    div().px(scaled(12., cx)).child(
                        Button::new("review-create-open")
                            .debug_selector(|| "review-create-open".into())
                            .label(format!("Créer la {noun}"))
                            .xsmall()
                            .on_click(move |_, window, cx| {
                                super::create::open(&space, &project, &forge, window, cx)
                            }),
                    ),
                );
        };
        let offline = summary.stale || forge.state == "offline";
        let mut body = v_flex()
            .id("review-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(scaled(12., cx))
            .pb(scaled(12., cx))
            .text_sm()
            .when(offline, |b| b.opacity(0.6));
        body = body.child(self.header(&space, &project, &forge, &summary, cx));
        if offline {
            let seen = ago(summary.fetched_at, now_ms());
            body = body.child(
                div()
                    .id("review-offline")
                    .debug_selector(|| "review-offline".into())
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("Vu {seen} — hors ligne")),
            );
        }
        let read = self.read.as_ref();
        let this = cx.entity().downgrade();
        let done: Done = Rc::new(move |cx| {
            this.update(cx, |p, cx| {
                p.stale = true;
                cx.notify();
            })
            .ok();
        });
        let checks = read.and_then(|r| r.checks.as_ref());
        body = body.child(checks_list(
            &project,
            Some(&space),
            checks,
            &summary,
            done,
            cx,
        ));
        body = body.child(threads_el(read, cx));
        root.child(body)
    }
}

impl ReviewPanel {
    fn header(
        &self,
        space: &str,
        project: &str,
        forge: &v1::ForgeRef,
        s: &v1::ReviewSummary,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let host = forge.host.as_str();
        let page = {
            let (space, project, forge) = (space.to_owned(), project.to_owned(), forge.clone());
            let (n, title) = (s.number, s.title.clone());
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                super::page::open_page(&space, &project, &forge, n, &title, cx)
            }
        };
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let review = self
            .read
            .as_ref()
            .and_then(|r| r.review.as_ref())
            .and_then(|r| r.as_ref().ok());
        let branches = review.map(|r| {
            format!(
                "{} ← {}",
                one_line(&r.base, 40),
                one_line(
                    if r.head.is_empty() {
                        &s.head_branch
                    } else {
                        &r.head
                    },
                    40
                )
            )
        });
        let title = format!("{} {}", number(s), one_line(&s.title, 120));
        let state = format!("{} {}", state_glyph(&s.state), state_word(&s.state));
        let (url, host) = (s.url.clone(), host.to_owned());
        v_flex()
            .pt(scaled(8., cx))
            .gap(scaled(4., cx))
            .child(
                div()
                    .id("review-title")
                    .debug_selector(|| "review-title".into())
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                h_flex()
                    .gap(scaled(8., cx))
                    .text_xs()
                    .text_color(muted)
                    .child(state)
                    .children(branches),
            )
            .child(
                h_flex()
                    .gap(scaled(6., cx))
                    .when(!url.is_empty(), |row| {
                        row.child(
                            Button::new("review-browser")
                                .debug_selector(|| "review-browser".into())
                                .label("Ouvrir dans le navigateur")
                                .xsmall()
                                .on_click(move |_, _, cx| {
                                    if !open_url(&url, &host, cx) {
                                        let text =
                                            "Adresse hors de l'hébergeur du projet : rien ouvert";
                                        toast(Notification::warning(text), text, cx);
                                    }
                                }),
                        )
                    })
                    .child(
                        Button::new("review-open-page")
                            .debug_selector(|| "review-open-page".into())
                            .label("Ouvrir la page")
                            .xsmall()
                            .on_click(page),
                    )
                    .child(
                        Button::new("review-refresh")
                            .debug_selector(|| "review-refresh".into())
                            .label("Rafraîchir")
                            .ghost()
                            .xsmall()
                            .on_click(cx.listener(|p, _, _, cx| p.refresh(cx))),
                    ),
            )
    }
}

/// Vérifications de la PR `number` de `project` (lues : `checks`), groupées par étape sur GitLab ;
/// « Envoyer les échecs au terminal » vers l'espace `space` (aucun : pas d'envoi) et « Relancer les
/// échecs » (`done` ensuite). Panneau « Revue » et onglet « Vérifications » de la page.
pub(crate) fn checks_list(
    project: &str,
    space: Option<&str>,
    checks: Option<&Result<v1::Checks, String>>,
    s: &v1::ReviewSummary,
    done: Done,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let mut list = v_flex()
        .id("review-checks")
        .debug_selector(|| "review-checks".into())
        .role(Role::List)
        .aria_label("Vérifications");
    let checks = match checks {
        None => return list.child(section("Vérifications : lecture…".into(), cx)),
        Some(Err(text)) => {
            return list
                .child(section("Vérifications".into(), cx))
                .child(div().text_color(cx.theme().danger).child(text.clone()));
        }
        Some(Ok(checks)) => checks,
    };
    let worst = worst(checks);
    list = list.child(section(
        format!("Vérifications : {}", worst_word(worst)),
        cx,
    ));
    let gitlab = s.provider == "gitlab";
    // GitLab : par étape, dans l'ordre où les étapes apparaissent.
    let mut order: Vec<&v1::Check> = checks.checks.iter().collect();
    if gitlab {
        let mut stages: Vec<&str> = Vec::new();
        for c in &checks.checks {
            if !stages.contains(&c.stage.as_str()) {
                stages.push(c.stage.as_str());
            }
        }
        order.sort_by_key(|c| stages.iter().position(|s| *s == c.stage));
    }
    let mut stage: Option<&str> = None;
    for (i, c) in order.iter().enumerate() {
        if gitlab && stage != Some(c.stage.as_str()) {
            stage = Some(c.stage.as_str());
            let name = if c.stage.is_empty() {
                "Sans étape".to_owned()
            } else {
                one_line(&c.stage, 60)
            };
            list = list.child(
                div()
                    .pt(scaled(4., cx))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(name),
            );
        }
        list = list.child(check_row(project, i, c, cx));
    }
    if checks.truncated {
        list = list.child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("Liste incomplète : d'autres vérifications existent"),
        );
    }
    let failures: Vec<&v1::Check> = checks.checks.iter().filter(|c| failed(&c.state)).collect();
    if failures.is_empty() {
        return list;
    }
    let label = number(s);
    let sent: Vec<(String, String)> = failures
        .iter()
        .take(SENT_MAX)
        .map(|c| (c.name.clone(), c.id.clone()))
        .collect();
    // Sans espace du projet sur la PR, le démon refuse toute action : aucun bouton.
    let rerun_ok = space.is_some() && failures.iter().any(|c| !c.id.is_empty());
    let (project, n, seen) = (project.to_owned(), s.number, checks.clone());
    list.child(
        h_flex()
            .pt(scaled(8., cx))
            .gap(scaled(6., cx))
            .flex_wrap()
            .when_some(space.map(str::to_owned), |row, space| {
                row.child(
                    Button::new("review-send-failures")
                        .debug_selector(|| "review-send-failures".into())
                        .label("Envoyer les échecs au terminal")
                        .xsmall()
                        .on_click(move |_, window, cx| {
                            crate::diff::send::send_failures(
                                &space,
                                &label,
                                sent.clone(),
                                window,
                                cx,
                            )
                        }),
                )
            })
            .when(rerun_ok, |row| {
                row.child(
                    Button::new("review-rerun")
                        .debug_selector(|| "review-rerun".into())
                        .label("Relancer les échecs")
                        .ghost()
                        .xsmall()
                        .on_click(move |_, _, cx| rerun(&project, n, &seen, done.clone(), cx)),
                )
            }),
    )
}

fn check_row(project: &str, i: usize, c: &v1::Check, cx: &App) -> impl IntoElement {
    let name = one_line(&c.name, 80);
    let word = check_word(&c.state);
    let took = duration(c);
    let label = match took.is_empty() {
        true => format!("{name}, {word}"),
        false => format!("{name}, {word}, {took}"),
    };
    let sel = format!("review-check-{i}");
    let log = (!c.id.is_empty()).then(|| (c.id.clone(), name.clone()));
    let project = project.to_owned();
    let (ring, hover) = (cx.theme().ring, cx.theme().secondary_hover);
    h_flex()
        .id(SharedString::from(sel.clone()))
        .debug_selector(move || sel)
        .role(Role::ListItem)
        .aria_label(label)
        .gap(scaled(6., cx))
        .py(scaled(2., cx))
        .rounded_sm()
        .border_1()
        .border_color(gpui::transparent_black())
        .child(
            div()
                .flex_none()
                .text_color(tone(&c.state, cx))
                .child(check_glyph(&c.state)),
        )
        .child(div().flex_1().min_w_0().truncate().child(name))
        .child(
            div()
                .flex_none()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(if took.is_empty() {
                    word.to_owned()
                } else {
                    format!("{word} · {took}")
                }),
        )
        .when_some(log, |row, (id, name)| {
            row.tab_index(0)
                .cursor_pointer()
                .focus_visible(move |r| r.border_color(ring))
                .hover(move |r| r.bg(hover))
                .on_click(move |_, window, cx| open_log(&project, &id, &name, window, cx))
        })
}

fn threads_el(read: Option<&Read>, cx: &App) -> impl IntoElement {
    let list = v_flex()
        .id("review-threads")
        .debug_selector(|| "review-threads".into());
    let review = match read.and_then(|r| r.review.as_ref()) {
        None => return list,
        Some(Err(text)) => {
            return list
                .child(section("Fils de discussion".into(), cx))
                .child(div().text_color(cx.theme().danger).child(text.clone()));
        }
        Some(Ok(review)) => review,
    };
    let open: Vec<&v1::ReviewThread> = review.threads.iter().filter(|t| !t.resolved).collect();
    let title = match open.len() {
        0 => "Aucun fil non résolu".to_owned(),
        1 => "1 fil non résolu".to_owned(),
        n => format!("{n} fils non résolus"),
    };
    let mut list = list.child(section(title, cx));
    for (i, t) in open.iter().take(THREADS_SHOWN).enumerate() {
        let first = t.comments.first();
        let author = first.map_or(String::new(), |c| one_line(&c.author, 40));
        let body = first.map_or(String::new(), |c| one_line(&c.body, 100));
        let place = match (t.path.is_empty(), t.line) {
            (true, _) => "Conversation".to_owned(),
            (false, 0) => one_line(&t.path, 60),
            (false, l) => format!("{}:{l}", one_line(&t.path, 60)),
        };
        let sel = format!("review-thread-{i}");
        list = list.child(
            v_flex()
                .id(SharedString::from(sel.clone()))
                .debug_selector(move || sel)
                .py(scaled(2., cx))
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("{place} — {author}")),
                )
                .child(div().truncate().child(body)),
        );
    }
    list
}

/// Fin du journal d'une vérification.
struct LogView {
    log: Option<Result<v1::CheckLog, String>>,
    _read: Task<()>,
}

impl Render for LogView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let body = v_flex()
            .id("review-log")
            .debug_selector(|| "review-log".into())
            .max_h(scaled(420., cx))
            .overflow_y_scroll()
            .text_xs();
        match &self.log {
            None => body.child(div().text_color(theme.muted_foreground).child("Lecture…")),
            Some(Err(text)) => body.child(div().text_color(theme.danger).child(text.clone())),
            // Texte de l'hébergeur : caractères cachés échappés (table commune).
            Some(Ok(log)) => body.child(
                div()
                    .id("review-log-text")
                    .debug_selector(|| "review-log-text".into())
                    .font_family(theme.mono_font_family.clone())
                    .whitespace_normal()
                    .child(log_text(log)),
            ),
        }
    }
}

/// Fin du journal du job `id` (vérification `name`) du projet `project`, dans un dialogue.
fn open_log(project: &str, id: &str, name: &str, window: &mut Window, cx: &mut App) {
    let Some(conn) = Link::global(cx).and_then(|l| l.read(cx).connection()) else {
        return crate::terminal::view::offline_hint(cx);
    };
    let req = v1::CheckLogGet {
        project_id: project.to_owned(),
        check_id: id.to_owned(),
        tail_lines: LOG_LINES,
    };
    let view = cx.new(|cx| {
        let task = crate::sidebar::call(cx, async move { conn.check_log_get(req).await });
        LogView {
            log: None,
            _read: cx.spawn(async move |this, cx| {
                let got = task.await;
                this.update(cx, |v: &mut LogView, cx| {
                    v.log = Some(got.map_err(|e| error_text(&e)));
                    cx.notify();
                })
                .ok();
            }),
        }
    });
    let title = format!("Journal : {name}");
    window.open_dialog(cx, move |dialog, _, cx| {
        dialog
            .title(title.clone())
            .keyboard(true)
            .w(scaled(640., cx))
            .child(view.clone())
            .footer(
                DialogFooter::new().child(
                    Button::new("review-log-close")
                        .debug_selector(|| "review-log-close".into())
                        .label("Fermer")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                ),
            )
    });
}

/// Corps de l'aperçu : le texte, caractères cachés échappés (`trust::visible`), et l'avis de leur
/// nombre.
pub(crate) fn preview_body(text: &str) -> (String, Option<String>) {
    let (shown, hidden) = visible(text);
    (shown, hidden_text(hidden))
}

/// Avis de l'aperçu.
pub(crate) const PREVIEW_NOTE: &str =
    "Texte écrit par d'autres sur l'hébergeur : relisez-le avant de l'envoyer.";

/// Aperçu d'un envoi de texte de l'hébergeur (échecs d'une PR venue d'un fork, fils et commentaires) : le texte exact, caractères cachés
/// montrés, et « Envoyer » ou « Annuler ».
pub(crate) fn preview(
    text: String,
    send: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let (shown, notice) = preview_body(&text);
    let send = std::rc::Rc::new(send);
    window.open_dialog(cx, move |dialog, _, cx| {
        let theme = cx.theme();
        let send = send.clone();
        dialog
            .title("Texte exact envoyé au terminal")
            .keyboard(true)
            .w(scaled(640., cx))
            .child(
                v_flex()
                    .gap(scaled(6., cx))
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(PREVIEW_NOTE),
                    )
                    .children(notice.clone().map(|n| {
                        div()
                            .id("review-preview-hidden")
                            .debug_selector(|| "review-preview-hidden".into())
                            .text_sm()
                            .text_color(theme.warning)
                            .child(n)
                    }))
                    .child(
                        div()
                            .id("review-preview-text")
                            .debug_selector(|| "review-preview-text".into())
                            .max_h(scaled(360., cx))
                            .overflow_y_scroll()
                            .text_xs()
                            .font_family(theme.mono_font_family.clone())
                            .child(shown.clone()),
                    ),
            )
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("review-preview-cancel")
                            .debug_selector(|| "review-preview-cancel".into())
                            .label("Annuler")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("review-preview-send")
                            .debug_selector(|| "review-preview-send".into())
                            .label("Envoyer")
                            .primary()
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                send(window, cx);
                            }),
                    ),
            )
    });
}

/// Texte du journal montré : caractères cachés échappés, « [début coupé] » devant un début manquant.
pub(crate) fn log_text(log: &v1::CheckLog) -> String {
    let (text, _) = escape_hidden(&log.text);
    match log.truncated {
        true => format!("[début coupé]\n{text}"),
        false => text,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use gpui::{Modifiers, TestAppContext, VisualTestContext, px};
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;

    use super::*;
    use crate::daemon_link::tests::{Fake, until};
    use crate::source_control::tests::set_snapshot;
    use crate::windows::tests::{Win, first, frame, launched, show};

    pub(crate) const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    pub(crate) fn summary(fork: bool) -> v1::ReviewSummary {
        v1::ReviewSummary {
            provider: "github".into(),
            number: 412,
            title: "Ajoute la détection des hôtes".into(),
            state: "open".into(),
            checks: "failure".into(),
            url: "https://github.com/o/r/pull/412".into(),
            head_branch: "feat".into(),
            fork,
            ..Default::default()
        }
    }

    pub(crate) fn check(id: &str, name: &str, state: &str, stage: &str) -> v1::Check {
        v1::Check {
            id: id.into(),
            name: name.into(),
            state: state.into(),
            stage: stage.into(),
            ..Default::default()
        }
    }

    /// Faux démon `forge.v1` : `lab` porte la PR #412 (`fork`), dont la relecture rend quatre fils non
    /// résolus (et un résolu) et trois vérifications (réussie, en échec avec job, en cours).
    pub(crate) fn review_fake(cx: &mut TestAppContext, fork: bool) -> Fake {
        let fake = crate::review::tests::forge_fake(cx, "ok", "ok");
        set_snapshot(&fake, |snap| {
            for w in &mut snap.workspaces {
                if w.id == "lab" {
                    w.review = Some(summary(fork));
                }
            }
        });
        let thread = |i: u32, resolved: bool| v1::ReviewThread {
            id: format!("t{i}"),
            path: "src/app.rs".into(),
            line: i,
            resolved,
            comments: vec![v1::ReviewComment {
                author: "ana".into(),
                body: format!("remarque {i}"),
                ..Default::default()
            }],
            ..Default::default()
        };
        let review = v1::Review {
            summary: Some(summary(fork)),
            base: "main".into(),
            head: "feat".into(),
            head_sha: HEAD.into(),
            threads: vec![
                thread(1, true),
                thread(2, false),
                thread(3, false),
                thread(4, false),
                thread(5, false),
            ],
            ..Default::default()
        };
        fake.reply("ReviewGet", response::Result::Review(Box::new(review)));
        let mut build = check("10", "build", "success", "");
        (build.started_at, build.finished_at) = (1_000, 81_000);
        let checks = v1::Checks {
            checks: vec![
                build,
                check("11", "test", "failure", ""),
                check("", "lint", "running", ""),
            ],
            head_sha: HEAD.into(),
            truncated: false,
        };
        fake.reply("ChecksGet", response::Result::Checks(checks));
        fake
    }

    /// Fenêtre sur `lab`, barre de droite ouverte sur « Revue ».
    pub(crate) fn opened(cx: &mut TestAppContext, fake: &Fake) -> Win {
        let link = launched(cx, fake);
        let win = first(cx, &link);
        show(cx, &win, "lab");
        let bar = win.2.read_with(cx, |s, _| s.right_bar.clone()).unwrap();
        bar.update(cx, |b, cx| b.reveal(Panel::Review, cx));
        cx.run_until_parked();
        win
    }

    pub(crate) fn painted(cx: &mut TestAppContext, win: &Win, selector: &'static str) -> bool {
        frame(cx, win.1).debug_bounds(selector).is_some()
    }

    pub(crate) fn click(cx: &mut TestAppContext, win: &Win, selector: &'static str) {
        let mut vcx: VisualTestContext = frame(cx, win.1);
        let at = vcx.debug_bounds(selector).expect(selector).center();
        vcx.simulate_click(at, Modifiers::none());
        vcx.run_until_parked();
    }

    #[test]
    fn worst_state_and_durations() {
        let of = |states: &[&str], truncated| v1::Checks {
            checks: states.iter().map(|s| check("1", "c", s, "")).collect(),
            truncated,
            ..Default::default()
        };
        assert_eq!(
            worst(&of(&["success", "failure", "running"], false)),
            "failure"
        );
        assert_eq!(worst(&of(&["success", "timed_out"], false)), "failure");
        assert_eq!(worst(&of(&["success", "queued"], false)), "pending");
        assert_eq!(worst(&of(&["success", "skipped"], false)), "success");
        assert_eq!(worst(&of(&["success"], true)), "partial", "jamais réussi");
        assert_eq!(worst(&of(&[], false)), "none");
        assert_eq!(
            worst(&of(&["success", "bizarre"], false)),
            "partial",
            "état inconnu : jamais réussi"
        );
        let mut c = check("1", "c", "success", "");
        (c.started_at, c.finished_at) = (1_000, 81_000);
        assert_eq!(duration(&c), "1 min 20 s");
        c.finished_at = 0;
        assert_eq!(duration(&c), "");
        let log = v1::CheckLog {
            text: "erreur\u{202e}x\nfin".into(),
            truncated: true,
            ..Default::default()
        };
        assert_eq!(log_text(&log), "[début coupé]\nerreur\\u{202e}x\nfin");
    }

    /// Panneau ouvert : `ReviewGet` (espace, projet, numéro) et `ChecksGet` lus une fois ; trois
    /// vérifications, les trois premiers fils non résolus ; `ChecksGet` seul relu sur
    /// `GitChanged{checks}` de l'espace, pas sur celui d'un autre espace ni sur `status` ; `ReviewGet`
    /// relu en lecture de fond (`refresh`) sur `GitChanged{review}`.
    #[gpui::test]
    fn panel_lists_checks_and_threads(cx: &mut TestAppContext) {
        let fake = review_fake(cx, false);
        let win = opened(cx, &fake);
        until(cx, "vérifications peintes", |cx| {
            painted(cx, &win, "review-check-2")
        });
        let got = fake.sent(|m| match m {
            Method::ReviewGet(r) => Some((r.workspace_id.clone(), r.project_id.clone(), r.number)),
            _ => None,
        });
        assert_eq!(got, [("lab".to_owned(), "p-lab".to_owned(), 412)]);
        assert_eq!(fake.asked("ChecksGet"), 1);
        for sel in [
            "review-thread-0",
            "review-thread-2",
            "review-send-failures",
            "review-rerun",
        ] {
            assert!(painted(cx, &win, sel), "{sel}");
        }
        assert!(!painted(cx, &win, "review-thread-3"), "trois fils au plus");
        let link = win.2.read_with(cx, |s, _| s.link.clone());
        let changed = |cx: &mut TestAppContext, space: &str, kind: &str| {
            let event = v1::Event {
                kind: Some(v1::event::Kind::GitChanged(v1::GitChanged {
                    workspace_id: space.into(),
                    kinds: vec![kind.into()],
                    ..Default::default()
                })),
            };
            link.update(cx, |_, cx| cx.emit(LinkEvent::Event(event)));
            frame(cx, win.1);
            cx.run_until_parked();
        };
        changed(cx, "api", "checks");
        changed(cx, "lab", "status");
        assert_eq!(fake.asked("ChecksGet"), 1);
        changed(cx, "lab", "checks");
        until(cx, "relu", |_| fake.asked("ChecksGet") == 2);
        assert_eq!(fake.asked("ReviewGet"), 1, "vérifications seules relues");
        changed(cx, "lab", "review");
        until(cx, "PR relue", |_| fake.asked("ReviewGet") == 2);
        let refresh = fake.sent(|m| match m {
            Method::ReviewGet(r) => Some(r.refresh),
            _ => None,
        });
        assert_eq!(refresh, [false, true], "relecture sur événement : de fond");
    }

    /// Clic sur une vérification à job : `CheckLogGet` (projet, job, 150 lignes), son journal dans un
    /// dialogue en texte à chasse fixe.
    #[gpui::test]
    fn log_popover_tail(cx: &mut TestAppContext) {
        let fake = review_fake(cx, false);
        fake.reply(
            "CheckLogGet",
            response::Result::CheckLog(v1::CheckLog {
                check_id: "11".into(),
                text: "erreur\nfin".into(),
                truncated: true,
            }),
        );
        let win = opened(cx, &fake);
        until(cx, "vérifications peintes", |cx| {
            painted(cx, &win, "review-check-1")
        });
        click(cx, &win, "review-check-1");
        until(cx, "journal peint", |cx| {
            painted(cx, &win, "review-log-text")
        });
        let got = fake.sent(|m| match m {
            Method::CheckLogGet(r) => {
                Some((r.project_id.clone(), r.check_id.clone(), r.tail_lines))
            }
            _ => None,
        });
        assert_eq!(got, [("p-lab".to_owned(), "11".to_owned(), 150)]);
        // Sans job (statut de commit) : rien à lire.
        click(cx, &win, "review-log-close");
        click(cx, &win, "review-check-2");
        assert_eq!(fake.asked("CheckLogGet"), 1);
    }

    /// Projet sans hébergeur : « Aucun hébergeur reconnu pour origin », rien de lu ; l'onglet
    /// « Revue » reste (le démon sait les hébergeurs).
    #[gpui::test]
    fn no_forge_empty_state(cx: &mut TestAppContext) {
        let fake = review_fake(cx, false);
        set_snapshot(&fake, |snap| {
            for p in &mut snap.projects {
                p.forge = None;
            }
        });
        let win = opened(cx, &fake);
        until(cx, "état vide", |cx| painted(cx, &win, "review-no-forge"));
        assert!(painted(cx, &win, "right-bar-tab-review"));
        assert_eq!(fake.asked("ReviewGet"), 0);
    }

    /// Démon sans `forge.v1` (J5c) : pas d'onglet « Revue » dans la bande.
    #[gpui::test]
    fn old_daemon_hides_review_tab(cx: &mut TestAppContext) {
        let old = crate::source_control::tests::git_fake(cx);
        let link = launched(cx, &old);
        let win = first(cx, &link);
        let bar = win.2.read_with(cx, |s, _| s.right_bar.clone()).unwrap();
        bar.update(cx, |b, cx| b.toggle(cx));
        cx.run_until_parked();
        assert!(painted(cx, &win, "right-bar-tab-changes"));
        assert!(!painted(cx, &win, "right-bar-tab-review"), "démon J5c");
        // Ruling c2 : l'état des hébergeurs le dit, sans toast.
        assert!(painted(cx, &win, "status-forge-old"));
    }

    /// Marges du panneau au zoom de l'interface : 12 px à 100 %, 24 px à 200 %.
    #[gpui::test]
    fn review_panel_scales_with_zoom(cx: &mut TestAppContext) {
        let fake = review_fake(cx, false);
        let win = opened(cx, &fake);
        until(cx, "titre peint", |cx| painted(cx, &win, "review-title"));
        let inset = |cx: &mut TestAppContext| {
            let mut vcx = frame(cx, win.1);
            let panel = vcx.debug_bounds("review-panel").unwrap();
            let title = vcx.debug_bounds("review-title").unwrap();
            title.origin.x - panel.origin.x
        };
        assert_eq!(inset(cx), px(12.));
        cx.update(|cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        assert_eq!(inset(cx), px(24.));
    }
}
