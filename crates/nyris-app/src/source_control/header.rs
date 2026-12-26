//! En-tête du panneau « Modifications » (spec J5 §5.6) : « main ↑2 ↓1 · origin/main » avec
//! [Récupérer] et [⋯] ; HEAD détachée : badge « Détachée à a1b2c3d » et « Créer une branche ici »
//! (Orca `DetachedHeadBadge.tsx`) ; « Base : origin/main ▾ » (Orca `BaseRefPicker.tsx`).

use gpui::{App, AppContext as _, Context, Entity, Subscription, Window, div, prelude::*};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_ui::zoom::scaled;

use super::{MenuRun, ScPanel, confirm, conn, error_text, ref_kind, ref_op, remote, toast, undo};
use crate::daemon_link::Link;
use crate::sidebar::call;
use crate::sidebar::form::{self, Form, FormView};
use crate::sidebar::picker::{PickItem, open_picker};
use crate::terminal::hyperlink::display;

/// Hauteur de l'en-tête, à 100 %.
pub(crate) const HEADER: f32 = 32.;

/// « Détachée à a1b2c3d ».
pub(crate) fn detached_text(head: &str) -> String {
    format!("Détachée à {}", short(head))
}

/// Les 7 premiers caractères d'un commit.
pub(crate) fn short(head: &str) -> String {
    display(&head.chars().take(7).collect::<String>())
}

/// « ↑2 ↓1 · origin/main » : avance et retard non nuls, puis l'amont.
pub(crate) fn tracking_text(status: &v1::GitStatus) -> String {
    let mut parts = Vec::new();
    if status.ahead > 0 {
        parts.push(format!("↑{}", status.ahead));
    }
    if status.behind > 0 {
        parts.push(format!("↓{}", status.behind));
    }
    let counts = parts.join(" ");
    match (counts.is_empty(), status.upstream.is_empty()) {
        (_, true) => counts,
        (true, false) => display(&status.upstream),
        (false, false) => format!("{counts} · {}", display(&status.upstream)),
    }
}

/// L'espace `space` du dernier instantané et son checkout.
fn place(space: &str, cx: &App) -> Option<(v1::Workspace, Option<v1::Checkout>)> {
    let link = Link::global(cx)?;
    let projects = link.read(cx).projects.read(cx);
    let snap = projects.snapshot()?;
    let ws = snap.workspaces.iter().find(|w| w.id == space)?.clone();
    let checkout = snap
        .projects
        .iter()
        .flat_map(|p| &p.checkouts)
        .find(|c| c.id == ws.checkout_id)
        .cloned();
    Some((ws, checkout))
}

/// Démon qui sait chercher des références et approuver (`CAP_WORKTREE`).
fn worktree_caps(cx: &App) -> bool {
    conn(cx).is_some_and(|c| c.supports(nyris_protocol::CAP_WORKTREE))
}

impl ScPanel {
    /// En-tête : branche (ou badge de HEAD détachée), avance, retard et amont, [Récupérer] [⋯] ; puis
    /// « Créer une branche ici » (détachée) et « Base : … ▾ ».
    pub(crate) fn render_header(
        &self,
        space: &str,
        status: &v1::GitStatus,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (muted, border, badge_bg) = (theme.muted_foreground, theme.border, theme.secondary);
        let (ws, checkout) = place(space, cx).unzip();
        let checkout = checkout.flatten();
        let prefix = checkout
            .as_ref()
            .map(|c| c.git_username.clone())
            .filter(|u| !u.is_empty());
        let name = if status.detached {
            div()
                .id("scm-detached")
                .debug_selector(|| "scm-detached".into())
                .flex_none()
                .px(scaled(6., cx))
                .rounded(scaled(4., cx))
                .bg(badge_bg)
                .text_xs()
                .child(detached_text(&status.head))
        } else {
            let branch = display(&status.branch);
            div()
                .id("scm-branch")
                .debug_selector(|| "scm-branch".into())
                .min_w_0()
                .truncate()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(branch)
                .when_some(prefix, |el, prefix| {
                    let tip = format!("Préfixe de branche : {}", display(&prefix));
                    el.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                })
        };
        let fetch = space.to_owned();
        let header = h_flex()
            .id("scm-header")
            .debug_selector(|| "scm-header".into())
            .flex_none()
            .h(scaled(HEADER, cx))
            .px(scaled(12., cx))
            .gap(scaled(6., cx))
            .border_b_1()
            .border_color(border)
            .text_sm()
            .child(name)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(muted)
                    .child(tracking_text(status)),
            )
            .child(div().flex_1())
            .child(
                Button::new("scm-fetch")
                    .label("Récupérer")
                    .xsmall()
                    .ghost()
                    .disabled(busy)
                    .debug_selector(|| "scm-fetch".into())
                    .on_click(move |_, _, cx| {
                        remote(&fetch, v1::GitRemoteKind::Fetch, false, false, None, cx)
                    }),
            )
            .child(more_menu(space, &status.branch, busy));
        let here = status.detached.then(|| {
            let space = space.to_owned();
            h_flex().px(scaled(12., cx)).pt(scaled(4., cx)).child(
                Button::new("scm-branch-here")
                    .label("Créer une branche ici")
                    .xsmall()
                    .ghost()
                    .disabled(busy)
                    .debug_selector(|| "scm-branch-here".into())
                    .on_click(move |_, window, cx| BranchName::open(&space, window, cx)),
            )
        });
        let base = ws
            .as_ref()
            .map(|w| w.base_ref.clone())
            .filter(|b| !b.is_empty())
            .or_else(|| checkout.as_ref().map(|c| c.base_ref.clone()))
            .filter(|b| !b.is_empty());
        let can_pick = worktree_caps(cx);
        let label = format!(
            "Base : {} ▾",
            base.as_deref().map_or("celle du projet".into(), display)
        );
        let pick = space.to_owned();
        let base_line = h_flex().px(scaled(8., cx)).pt(scaled(2., cx)).child(
            Button::new("scm-base")
                .label(label)
                .xsmall()
                .ghost()
                .disabled(!can_pick)
                .when(!can_pick, |b| {
                    b.tooltip("Choisir la base demande un démon plus récent")
                })
                .debug_selector(|| "scm-base".into())
                .on_click(move |_, window, cx| pick_base(&pick, base.clone(), window, cx)),
        );
        v_flex()
            .flex_none()
            .child(header)
            .children(here)
            .child(base_line)
    }
}

/// Le menu ⋯ de l'en-tête.
fn more_menu(space: &str, branch: &str, busy: bool) -> impl IntoElement + use<> {
    let (space, branch) = (space.to_owned(), display(branch));
    Button::new("scm-more")
        .icon(IconName::Ellipsis)
        .accessibility_label("Plus d'actions git")
        .xsmall()
        .ghost()
        .disabled(busy)
        .debug_selector(|| "scm-more".into())
        .dropdown_menu(move |menu, _, _| {
            let item = |label: &'static str, run: Box<MenuRun>| {
                PopupMenuItem::new(label).on_click(move |_, window, cx| run(window, cx))
            };
            let s = space.clone();
            let remote_item = move |kind| {
                let s = s.clone();
                Box::new(move |_: &mut Window, cx: &mut App| {
                    remote(&s, kind, false, false, None, cx)
                }) as Box<MenuRun>
            };
            let (sf, sb, sr) = (space.clone(), branch.clone(), space.clone());
            let (ss, sp) = (space.clone(), space.clone());
            menu.item(item(
                "Forcer la poussée",
                Box::new(move |window, cx| {
                    let s = sf.clone();
                    confirm(
                        window,
                        cx,
                        format!("Forcer la poussée de {sb} ?"),
                        "Les commits du distant absents ici seront perdus".into(),
                        "Forcer la poussée",
                        move |_, cx| remote(&s, v1::GitRemoteKind::Push, true, false, None, cx),
                    )
                }),
            ))
            .item(item("Synchroniser", remote_item(v1::GitRemoteKind::Sync)))
            .item(item(
                "Publier la branche",
                remote_item(v1::GitRemoteKind::Publish),
            ))
            .item(item(
                "Remiser",
                Box::new(move |_, cx| ref_op(&ss, ref_kind(v1::GitRefKind::StashPush), cx)),
            ))
            .item(item(
                "Restaurer le dernier stash",
                Box::new(move |_, cx| ref_op(&sp, ref_kind(v1::GitRefKind::StashPop), cx)),
            ))
            .item(item(
                "Annuler la dernière action",
                Box::new(move |window, cx| undo(&sr, window, cx)),
            ))
        })
}

/// « Base : … ▾ » : les références du projet (`RefSearch`, 25 au plus, la base par défaut en tête),
/// dans le sélecteur filtrable de la barre ; le choix écrit `WorkspaceUpdate { base_ref }`.
// ponytail: une recherche vide, filtrée sur place ; relancer `RefSearch` à la frappe si 25 ne
// suffisent pas.
fn pick_base(space: &str, current: Option<String>, window: &mut Window, cx: &mut App) {
    let (Some(conn), Some((ws, _))) = (conn(cx), place(space, cx)) else {
        crate::terminal::view::offline_hint(cx);
        return;
    };
    let project = ws.project_id.clone();
    let task = call(cx, async move { conn.ref_search(&project, "").await });
    let space = space.to_owned();
    window
        .spawn(cx, async move |cx| {
            let got = task.await;
            cx.update(|window, cx| match got {
                Ok(refs) => {
                    let items = refs
                        .iter()
                        .map(|r| PickItem {
                            id: r.name.clone(),
                            label: display(&r.name),
                            detail: if r.is_default { "par défaut" } else { "" }.into(),
                            checked: current.as_deref() == Some(r.name.as_str()),
                            color: None,
                        })
                        .collect();
                    open_picker(window, cx, "Base de l'espace", items, move |name, _, cx| {
                        set_base(&space, name, cx)
                    });
                }
                Err(e) => {
                    let text = error_text(&e);
                    toast(Notification::error(text.clone()), &text, cx);
                }
            })
            .ok();
        })
        .detach();
}

fn set_base(space: &str, name: &str, cx: &mut App) {
    let Some(conn) = conn(cx) else {
        crate::terminal::view::offline_hint(cx);
        return;
    };
    let req = v1::WorkspaceUpdate {
        workspace_id: space.to_owned(),
        base_ref: Some(name.to_owned()),
        ..Default::default()
    };
    crate::sidebar::menu::request(cx, async move { conn.workspace_update(req).await }, |_| {});
}

/// « Créer une branche ici » : un nom, puis `GitRefOp { BRANCH_CREATE, checkout }` ; vide refusé.
struct BranchName {
    space: String,
    name: Entity<InputState>,
    form: Form,
    /// Le champ prend le focus à la première image.
    focus: bool,
    _sub: Subscription,
}

impl BranchName {
    fn open(space: &str, window: &mut Window, cx: &mut App) {
        let space = space.to_owned();
        let view = cx.new(|cx| {
            let input = cx.new(|cx| InputState::new(window, cx));
            let sub = cx.subscribe_in(&input, window, |v: &mut Self, _, e, window, cx| match e {
                InputEvent::PressEnter { .. } => v.submit(window, cx),
                InputEvent::Change => {
                    v.form.error = None;
                    cx.notify();
                }
                _ => {}
            });
            BranchName {
                space,
                name: input,
                form: Form::default(),
                focus: true,
                _sub: sub,
            }
        });
        let spec = form::Spec {
            id: "scm-branch-name",
            title: "Créer une branche ici".into(),
            submit: "Créer",
        };
        form::show(spec, view, window, cx);
    }
}

impl FormView for BranchName {
    fn form(&mut self) -> &mut Form {
        &mut self.form
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.blocked() {
            return;
        }
        let name = self.name.read(cx).value().trim().to_owned();
        if name.is_empty() {
            self.form.error = Some("Nom de branche vide".into());
            return cx.notify();
        }
        self.form.close(window, cx);
        let req = v1::GitRefOp {
            kind: v1::GitRefKind::BranchCreate as i32,
            name,
            checkout: true,
            ..Default::default()
        };
        ref_op(&self.space, req, cx);
    }
}

impl Render for BranchName {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.focus) {
            self.name.update(cx, |i, cx| i.focus(window, cx));
        }
        v_flex()
            .key_context("ProjectDialog")
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Nom de la nouvelle branche"),
            )
            .child(Input::new(&self.name).aria_label("Nom de la nouvelle branche"))
            .children(self.form.error_el("scm-branch-name", cx))
    }
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, px};
    use nyris_protocol::v1;
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;

    use super::super::tests::{click, git_fake, opened, painted, set_status};
    use super::*;
    use crate::daemon_link::tests::until;
    use crate::windows::tests::frame;

    /// HEAD détachée : le badge ; « Créer une branche ici », un nom, Entrée : `GitRefOp {
    /// BRANCH_CREATE, name, checkout }`.
    #[gpui::test]
    fn detached_badge_and_branch_here(cx: &mut TestAppContext) {
        assert_eq!(detached_text("a1b2c3d4e5f6"), "Détachée à a1b2c3d");
        let status = v1::GitStatus {
            branch: "main".into(),
            ahead: 2,
            behind: 1,
            upstream: "origin/main".into(),
            ..Default::default()
        };
        assert_eq!(tracking_text(&status), "↑2 ↓1 · origin/main");
        let status = v1::GitStatus {
            upstream: "origin/main".into(),
            ..Default::default()
        };
        assert_eq!(tracking_text(&status), "origin/main");

        let fake = git_fake(cx);
        let mut status = set_status(&fake, Vec::new());
        status.branch.clear();
        status.detached = true;
        status.head = "a1b2c3d4e5f6".into();
        fake.statuses.lock().unwrap().insert("lab".into(), status);
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        assert!(vcx.debug_bounds("scm-detached").is_some());
        click(&mut vcx, "scm-branch-here");
        let mut vcx = frame(cx, o.win.1);
        vcx.simulate_input("fix");
        vcx.simulate_keystrokes("enter");
        let creates = |fake: &crate::daemon_link::tests::Fake| {
            fake.sent(|m| match m {
                Method::GitRefOp(r) => Some((r.kind, r.name.clone(), r.checkout)),
                _ => None,
            })
        };
        until(cx, "branche créée", |_| !creates(&fake).is_empty());
        assert_eq!(
            creates(&fake),
            [(v1::GitRefKind::BranchCreate as i32, "fix".to_owned(), true)]
        );
    }

    /// « Base : … ▾ » : les références du projet (`RefSearch`), filtrées ; le choix écrit
    /// `WorkspaceUpdate { base_ref }` de l'espace.
    #[gpui::test]
    fn base_picker_writes_base_ref(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        set_status(&fake, Vec::new());
        let refs = ["origin/main", "origin/dev", "feature"].map(|name| v1::Ref {
            name: name.into(),
            remote: name.starts_with("origin/"),
            is_default: name == "origin/main",
        });
        fake.reply(
            "RefSearch",
            response::Result::RefList(v1::RefList {
                refs: refs.to_vec(),
            }),
        );
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        click(&mut vcx, "scm-base");
        until(cx, "références lues", |_| fake.asked("RefSearch") == 1);
        let mut vcx = frame(cx, o.win.1);
        assert!(
            vcx.debug_bounds("sidebar-picker").is_some(),
            "sélecteur ouvert"
        );
        vcx.simulate_input("dev");
        vcx.simulate_keystrokes("enter");
        let updates = |fake: &crate::daemon_link::tests::Fake| {
            fake.sent(|m| match m {
                Method::WorkspaceUpdate(u) => Some((u.workspace_id.clone(), u.base_ref.clone())),
                _ => None,
            })
        };
        until(cx, "base écrite", |_| !updates(&fake).is_empty());
        assert_eq!(
            updates(&fake),
            [("lab".to_owned(), Some("origin/dev".to_owned()))]
        );
    }

    /// Zoom 200 % : l'en-tête double.
    #[gpui::test]
    fn header_scales_with_zoom(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        set_status(&fake, Vec::new());
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        let h = |vcx: &mut gpui::VisualTestContext| {
            vcx.debug_bounds("scm-header")
                .expect("en-tête peint")
                .size
                .height
        };
        assert_eq!(h(&mut vcx), px(HEADER));
        vcx.update(|_, cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        let mut vcx = frame(cx, o.win.1);
        assert_eq!(h(&mut vcx), px(HEADER * 2.));
    }
}
