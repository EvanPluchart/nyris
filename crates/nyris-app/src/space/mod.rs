//! Vue « Espace disque » (spec J5 §5.18) : chaque espace et la place qu'il prend, triés par taille. Le
//! démon mesure (`SpaceScan`) et tient le relevé (`SpaceReportGet`) ; la vue le relit à l'ouverture, à
//! chaque `UpkeepChanged { space }` et à la reconnexion. Une taille incomplète est un minimum (« ≥ ») ;
//! une taille inconnue ou périmée n'est jamais montrée comme vraie (« — »).
//!
//! Noms, branches et chemins viennent du dépôt : affichés par `hyperlink::display` (table unique
//! `nyris_runtime::hidden`), une ligne, coupés par une ellipse.

pub(crate) mod cleanup_dialog;
pub(crate) mod rules_dialog;

use std::collections::HashSet;
use std::sync::Arc;

use gpui::{
    AnyWindowHandle, App, Context, Entity, FocusHandle, Role, SharedString, Subscription, Task,
    UniformListScrollHandle, Window, div, prelude::*, uniform_list,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Root, Sizable as _, WindowExt as _};
use gpui_kit::component::{h_flex, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::Connection;
use nyris_runtime::layout::Node;
use nyris_runtime::tabs::{Tab, tab_id_for};
use nyris_ui::zoom::scaled;
use serde_json::Map;

use crate::daemon_link::{Link, LinkEvent};
use crate::shell::Shell;
use crate::sidebar::{call, menu, plan};
use crate::source_control::toast;
use crate::terminal::hyperlink::display;

/// Sorte de la feuille et titre de son onglet.
pub(crate) const KIND: &str = "space";
pub(crate) const TITLE: &str = "Espace disque";
/// Démon sans `workspace.upkeep.v1`.
pub(crate) const OLD_DAEMON: &str = "Démon trop ancien : espace disque indisponible";

/// Hauteur d'une ligne, à 100 %.
const ROW: f32 = 28.;
/// Colonnes à 100 % (le nom prend le reste).
const CHECK_W: f32 = 28.;
const PROJECT_W: f32 = 120.;
const BRANCH_W: f32 = 140.;
const PR_W: f32 = 56.;
const ACTIVITY_W: f32 = 104.;
const SIZE_W: f32 = 88.;
const RECLAIM_W: f32 = 96.;

/// `b` octets en unités françaises (base 1 024) : « 812 o », « 1,5 Ko », « 12,4 Go », « 812 Mo ».
pub(crate) fn format_bytes(b: u64) -> String {
    const UNITS: [&str; 5] = ["o", "Ko", "Mo", "Go", "To"];
    if b < 1024 {
        return format!("{b} o");
    }
    let (mut v, mut unit) = (b as f64, 0);
    while v >= 1024. && unit < UNITS.len() - 1 {
        v /= 1024.;
        unit += 1;
    }
    let n = if v >= 100. {
        format!("{v:.0}")
    } else {
        let one = format!("{v:.1}");
        one.strip_suffix(".0").unwrap_or(&one).replace('.', ",")
    };
    format!("{n} {}", UNITS[unit])
}

/// Taille d'une ligne du relevé : « ≥ » devant un minimum (mesure interrompue ou plafonnée), « — » sans
/// mesure (jamais mesurée, ou en échec sans mesure d'avant).
pub(crate) fn size_text(e: Option<&v1::SpaceEntry>) -> String {
    match e {
        None => "—".into(),
        Some(e) if e.incomplete && e.scanned_at == 0 => "—".into(),
        Some(e) if e.incomplete => format!("≥ {}", format_bytes(e.bytes)),
        Some(e) => format_bytes(e.bytes),
    }
}

/// Récupérable : connu seulement d'une mesure entière (le démon n'en compte pas d'autre).
fn reclaimable_text(e: Option<&v1::SpaceEntry>) -> String {
    match e {
        Some(e) if !e.incomplete => format_bytes(e.reclaimable_bytes),
        _ => "—".into(),
    }
}

/// « Espaces : 12,4 Go », somme des `disk_bytes` connus des espaces vivants ; « ≥ » si un espace n'a pas
/// de taille (pas encore mesuré, ou mesure incomplète) ; `None` si aucun n'en a.
pub(crate) fn disk_text(snap: &v1::ProjectSnapshot) -> Option<String> {
    let live = snap.workspaces.iter().filter(|w| w.gone_at.is_none());
    let (mut sum, mut known, mut missing) = (0u64, false, false);
    for w in live {
        match w.disk_bytes {
            Some(b) => {
                sum = sum.saturating_add(b);
                known = true;
            }
            None => missing = true,
        }
    }
    let ge = if missing { "≥ " } else { "" };
    known.then(|| format!("Espaces : {ge}{}", format_bytes(sum)))
}

/// Un espace qui se supprime par le dialogue de J3c : un worktree qui n'est pas la racine de son projet
/// (le principal et les dossiers n'ont pas de case).
pub(crate) fn deletable(w: &v1::Workspace, snap: &v1::ProjectSnapshot) -> bool {
    w.kind == "worktree" && w.gone_at.is_none() && !menu::is_project_root(w, snap)
}

/// Une ligne de la table, textes déjà échappés.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) project: String,
    pub(crate) branch: String,
    /// `○ #412` (état, numéro) quand la revue en cache (J5d) est là ; vide sinon.
    pub(crate) pr: String,
    /// Sa lecture : « PR #412 ouverte », périmée dite ; vide sans revue.
    pub(crate) pr_label: String,
    pub(crate) activity: String,
    pub(crate) size: String,
    pub(crate) reclaimable: String,
    pub(crate) deletable: bool,
    /// Clé de tri : taille connue (incomplète comprise), octets.
    sort: (bool, u64),
}

/// Lignes des espaces vivants de `snap`, tailles de `report`, triées par taille décroissante (inconnues
/// en dernier, puis par nom) ; `now` en ms.
pub(crate) fn rows(
    snap: &v1::ProjectSnapshot,
    report: Option<&v1::SpaceReport>,
    now: i64,
) -> Vec<Row> {
    let entry = |id: &str| report.and_then(|r| r.items.iter().find(|e| e.workspace_id == id));
    let mut out: Vec<Row> = snap
        .workspaces
        .iter()
        .filter(|w| w.gone_at.is_none())
        .map(|w| {
            let e = entry(&w.id);
            let project = match snap.projects.iter().find(|p| p.id == w.project_id) {
                Some(p) => display(&p.name),
                None if w.kind == "folder" => "Dossier".into(),
                None => "—".into(),
            };
            let branch = match (w.branch.as_str(), w.kind.as_str()) {
                (_, "folder") => String::new(),
                ("", _) => crate::source_control::header::short(&w.head),
                (b, _) => display(b),
            };
            let activity = match w.last_activity_at {
                t if t <= 0 => "—".into(),
                t => crate::graph::relative(now.div_euclid(1000), t.div_euclid(1000)),
            };
            let known = e.filter(|e| !(e.incomplete && e.scanned_at == 0));
            let (pr, pr_label) = w.review.as_ref().map_or_else(Default::default, |r| {
                let stale = if r.stale {
                    " (état en cache, non relu)"
                } else {
                    ""
                };
                let glyph = crate::review::state_glyph(&r.state);
                let text = crate::review::summary_text(r);
                (
                    format!("{glyph} {}", crate::review::number(r)),
                    text + stale,
                )
            });
            Row {
                id: w.id.clone(),
                name: display(&plan::label(w)),
                project,
                branch,
                pr,
                pr_label,
                activity,
                size: size_text(e),
                reclaimable: reclaimable_text(e),
                deletable: deletable(w, snap),
                sort: (known.is_some(), known.map_or(0, |e| e.bytes)),
            }
        })
        .collect();
    out.sort_by(|a, b| b.sort.cmp(&a.sort).then_with(|| a.name.cmp(&b.name)));
    out
}

/// « Mesure en cours : 3 / 12 » de l'opération `space_scan`, ou son échec.
fn scan_text(op: &v1::Operation) -> String {
    match &op.error {
        Some(e) => format!(
            "Mesure en échec : {}",
            crate::sidebar::pending::error_text("space_scan", e)
        ),
        None if op.phase.is_empty() => "Mesure en cours…".into(),
        None => format!("Mesure en cours : {}", display(&op.phase)),
    }
}

pub(crate) fn conn(cx: &App) -> Option<Arc<Connection>> {
    Link::global(cx)?.read(cx).connection()
}

/// Connexion d'un démon `workspace.upkeep.v1` ; sinon un toast le dit.
pub(crate) fn upkeep_conn(cx: &mut App) -> Option<Arc<Connection>> {
    let Some(conn) = conn(cx) else {
        crate::terminal::view::offline_hint(cx);
        return None;
    };
    if !conn.supports(nyris_protocol::CAP_UPKEEP) {
        toast(Notification::warning(OLD_DAEMON), OLD_DAEMON, cx);
        return None;
    }
    Some(conn)
}

/// Coquille de la fenêtre `handle`.
pub(crate) fn shell_of(handle: AnyWindowHandle, cx: &App) -> Option<Entity<Shell>> {
    let link = Link::global(cx)?;
    let shells = link.read(cx).shells();
    shells
        .into_iter()
        .find(|(_, h, _)| *h == handle)
        .map(|(.., s)| s)
}

/// Un onglet « Espace disque » dans l'espace montré par `shell`, activé ; il y est déjà : activé à la
/// place. Espace pas encore chargé : dit, rien d'ouvert.
pub(crate) fn open_space(shell: &Shell, _: &mut Window, cx: &mut App) {
    let not_ready = crate::graph::NOT_READY;
    let Some(doc) = shell
        .workspace
        .as_ref()
        .map(|a| a.read(cx).doc.clone())
        .filter(|d| d.read(cx).doc.is_some())
    else {
        return toast(Notification::info(not_ready), not_ready, cx);
    };
    doc.update(cx, |sd, cx| {
        let Some(d) = &sd.doc else {
            return;
        };
        let same = d.tabs.iter().find_map(|t| {
            (t.tree.leaf_ids().into_iter()).find(|l| t.tree.view_kind(l) == Some(KIND))
        });
        if let Some(leaf) = same.map(str::to_owned) {
            return sd.activate_pane(&leaf, cx);
        }
        if !d.can_add_tab() {
            let text = "200 onglets au plus";
            return toast(Notification::warning(text), text, cx);
        }
        // Fin aléatoire d'un UUIDv7 : ses 12 premiers chiffres sont l'horodatage.
        let uuid = uuid::Uuid::now_v7().simple().to_string();
        let leaf = format!("v-{}", &uuid[20..]);
        let node = Node::View {
            view: KIND.into(),
            id: leaf.clone(),
            active: true,
            extra: Map::new(),
        };
        sd.update(cx, |d| {
            d.insert_tab(Tab::new(tab_id_for(&leaf), node), true);
            true
        });
    });
}

/// La vue d'une feuille `space`.
pub(crate) struct SpaceView {
    /// La vue entière (tableau ou son état) : ⌘], F6 et l'ouverture de l'onglet la focalisent.
    pub(crate) focus: FocusHandle,
    report: Option<v1::SpaceReport>,
    error: Option<String>,
    /// À relire au prochain rendu (ouverture, `UpkeepChanged { space }`, reconnexion).
    needs: bool,
    /// Espaces cochés.
    pub(crate) checked: HashSet<String>,
    /// « Supprimer… » : espaces qui attendent leur dialogue de J3c, un à la fois.
    queue: Vec<String>,
    /// Tant que la file n'est pas vide : la racine de la fenêtre, notifiée à chaque dialogue fermé, avance
    /// la file (vue cachée comprise).
    _queue: Option<Subscription>,
    scroll: UniformListScrollHandle,
    _subs: Vec<Subscription>,
    _read: Task<()>,
}

impl SpaceView {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let mut subs = Vec::new();
        if let Some(link) = Link::global(cx) {
            subs.push(cx.subscribe(&link, |v, _, e: &LinkEvent, cx| match e {
                LinkEvent::Connected { .. } => v.stale(cx),
                LinkEvent::Event(v1::Event {
                    kind: Some(v1::event::Kind::UpkeepChanged(c)),
                }) if c.kinds.iter().any(|k| k == "space") => v.stale(cx),
                _ => {}
            }));
            // Instantané changé (tailles, noms, opération de mesure) : repeint.
            let projects = link.read(cx).projects.clone();
            subs.push(cx.observe(&projects, |_, _, cx| cx.notify()));
        }
        SpaceView {
            focus: cx.focus_handle().tab_stop(true),
            report: None,
            error: None,
            needs: true,
            checked: HashSet::new(),
            queue: Vec::new(),
            _queue: None,
            scroll: UniformListScrollHandle::new(),
            _subs: subs,
            _read: Task::ready(()),
        }
    }

    fn stale(&mut self, cx: &mut Context<Self>) {
        self.needs = true;
        cx.notify();
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(conn) = conn(cx) else {
            return;
        };
        if !conn.supports(nyris_protocol::CAP_UPKEEP) {
            self.error = Some(OLD_DAEMON.into());
            return;
        }
        let task = call(cx, async move { conn.space_report_get().await });
        self._read = cx.spawn(async move |this, cx| {
            let got = task.await;
            this.update(cx, |v, cx| {
                match got {
                    Ok(report) => {
                        v.report = Some(report);
                        v.error = None;
                    }
                    Err(e) => v.error = Some(crate::sidebar::error_text(&e)),
                }
                cx.notify();
            })
            .ok();
        });
    }

    /// « Mesurer » : tous les espaces.
    fn scan(&mut self, cx: &mut Context<Self>) {
        let Some(conn) = upkeep_conn(cx) else {
            return;
        };
        let task = call(cx, async move { conn.space_scan(Vec::new()).await });
        cx.spawn(async move |_, cx| {
            if let Err(e) = task.await {
                let text = crate::sidebar::error_text(&e);
                cx.update(|cx| toast(Notification::warning(text.clone()), &text, cx));
            }
        })
        .detach();
    }

    /// « Annuler » une mesure en cours, ou « Fermer » une mesure en échec.
    fn cancel_scan(op_id: String, cx: &mut App) {
        let Some(conn) = conn(cx) else {
            return;
        };
        call(cx, async move { conn.operation_cancel(&op_id).await }).detach();
    }

    /// « Supprimer… » : chaque espace coché, dans l'ordre de la table, par le dialogue de J3c ; le suivant
    /// s'ouvre à la fermeture du précédent (racine de la fenêtre observée).
    fn delete_checked(&mut self, rows: &[Row], window: &mut Window, cx: &mut Context<Self>) {
        self.queue = rows
            .iter()
            .filter(|r| r.deletable && self.checked.contains(&r.id))
            .map(|r| r.id.clone())
            .rev()
            .collect();
        self.checked.clear();
        if let Some(root) = window.root::<Root>().flatten() {
            self._queue =
                Some(cx.observe_in(&root, window, |v, _, window, cx| v.next_delete(window, cx)));
        }
        self.next_delete(window, cx);
        cx.notify();
    }

    /// Le prochain espace de la file, une fois aucun dialogue ouvert (celui du précédent fermé) ; un espace
    /// qui n'ouvre pas de dialogue (parti, déjà en suppression) est passé. La file vide, la racine n'est plus
    /// observée.
    fn next_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        let Some(shell) = shell_of(window.window_handle(), cx) else {
            return;
        };
        while let Some(id) = self.queue.pop() {
            shell.update(cx, |s, cx| {
                crate::sidebar::delete::delete_workspace(s, &id, true, window, cx)
            });
            if window.has_active_dialog(cx) {
                return;
            }
        }
        self._queue = None;
    }

    fn row_el(&self, r: &Row, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (muted, hover) = (theme.muted_foreground, theme.secondary_hover);
        let key = format!("space-row-{}", r.id);
        let pr = match r.pr_label.as_str() {
            "" => String::new(),
            label => format!(", {label}"),
        };
        let aria = format!(
            "{}, {}{pr}, {}, taille {}, récupérable {}",
            r.name, r.project, r.activity, r.size, r.reclaimable
        );
        let cell = |w: f32, text: String| {
            div()
                .flex_none()
                .w(scaled(w, cx))
                .min_w_0()
                .truncate()
                .child(text)
        };
        let check: gpui::AnyElement = if r.deletable {
            let id = r.id.clone();
            Checkbox::new(SharedString::from(format!("space-check-{}", r.id)))
                .checked(self.checked.contains(&r.id))
                .accessibility_label(format!("Choisir {}", r.name))
                .on_click(cx.listener(move |v, on: &bool, _, cx| {
                    if *on {
                        v.checked.insert(id.clone());
                    } else {
                        v.checked.remove(&id);
                    }
                    cx.notify();
                }))
                .into_any_element()
        } else {
            div().into_any_element()
        };
        h_flex()
            .id(SharedString::from(key.clone()))
            .debug_selector(move || key)
            .role(Role::ListItem)
            .aria_label(aria)
            .h(scaled(ROW, cx))
            .w_full()
            .px(scaled(8., cx))
            .gap(scaled(8., cx))
            .text_sm()
            .hover(move |el| el.bg(hover))
            .child(div().flex_none().w(scaled(CHECK_W, cx)).child(check))
            .child(div().flex_1().min_w_0().truncate().child(r.name.clone()))
            .child(cell(PROJECT_W, r.project.clone()).text_color(muted))
            .child(cell(BRANCH_W, r.branch.clone()).text_color(muted))
            .child(cell(PR_W, r.pr.clone()).text_color(muted))
            .child(cell(ACTIVITY_W, r.activity.clone()).text_color(muted))
            .child(cell(SIZE_W, r.size.clone()).text_right())
            .child(cell(RECLAIM_W, r.reclaimable.clone()).text_right())
    }

    fn header_el(cx: &App) -> impl IntoElement {
        let cell = |w: f32, text: &'static str| {
            div()
                .flex_none()
                .w(scaled(w, cx))
                .min_w_0()
                .truncate()
                .child(text)
        };
        h_flex()
            .debug_selector(|| "space-header".into())
            .h(scaled(ROW, cx))
            .px(scaled(8., cx))
            .gap(scaled(8., cx))
            .text_xs()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(cx.theme().muted_foreground)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().flex_none().w(scaled(CHECK_W, cx)))
            .child(div().flex_1().min_w_0().child("Espace"))
            .child(cell(PROJECT_W, "Projet"))
            .child(cell(BRANCH_W, "Branche"))
            .child(cell(PR_W, "PR"))
            .child(cell(ACTIVITY_W, "Dernière activité"))
            .child(cell(SIZE_W, "Taille").text_right())
            .child(cell(RECLAIM_W, "Récupérable").text_right())
    }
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

impl Render for SpaceView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.needs) {
            self.reload(cx);
        }
        let ring = cx.theme().ring;
        let root = v_flex()
            .id("space-view")
            .debug_selector(|| "space-view".into())
            .role(Role::Group)
            .aria_label(TITLE)
            .track_focus(&self.focus)
            .size_full()
            .min_h_0()
            .border_1()
            .border_color(cx.theme().transparent)
            .focus_visible(move |el| el.border_color(ring));
        let snap = Link::global(cx).and_then(|l| l.read(cx).projects.read(cx).snapshot().cloned());
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64);
        let rows = snap
            .as_ref()
            .map(|s| rows(s, self.report.as_ref(), now))
            .unwrap_or_default();
        let scan = snap.as_ref().and_then(|s| {
            s.operations
                .iter()
                .find(|o| o.kind == "space_scan")
                .cloned()
        });
        let measuring = scan.as_ref().is_some_and(|o| o.error.is_none());
        let picked = rows
            .iter()
            .filter(|r| r.deletable && self.checked.contains(&r.id))
            .count();
        let delete_label = match picked {
            0 => "Supprimer…".to_owned(),
            n => format!("Supprimer ({n})…"),
        };
        let all = rows.clone();
        let toolbar = h_flex()
            .id("space-toolbar")
            .flex_none()
            .gap(scaled(6., cx))
            .px(scaled(8., cx))
            .py(scaled(6., cx))
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                Button::new("space-scan")
                    .label("Mesurer")
                    .small()
                    .disabled(measuring)
                    .debug_selector(|| "space-scan".into())
                    .on_click(cx.listener(|v, _, _, cx| v.scan(cx))),
            )
            .child(
                Button::new("space-delete")
                    .label(delete_label)
                    .small()
                    .danger()
                    .disabled(picked == 0)
                    .debug_selector(|| "space-delete".into())
                    .on_click(
                        cx.listener(move |v, _, window, cx| v.delete_checked(&all, window, cx)),
                    ),
            )
            .child(
                Button::new("space-preview")
                    .label("Aperçu du nettoyage…")
                    .small()
                    .debug_selector(|| "space-preview".into())
                    .on_click(|_, window, cx| cleanup_dialog::preview_now(window, cx)),
            )
            .child(
                Button::new("space-rules")
                    .label("Règles…")
                    .small()
                    .debug_selector(|| "space-rules".into())
                    .on_click(|_, window, cx| rules_dialog::open_from_daemon(window, cx)),
            );
        let progress = scan.map(|op| {
            let op_id = op.op_id.clone();
            let label = if op.error.is_some() {
                "Fermer"
            } else {
                "Annuler"
            };
            h_flex()
                .id("space-progress")
                .debug_selector(|| "space-progress".into())
                .role(Role::Status)
                .aria_label(scan_text(&op))
                .gap(scaled(8., cx))
                .px(scaled(12., cx))
                .py(scaled(6., cx))
                .text_sm()
                .child(div().min_w_0().truncate().child(scan_text(&op)))
                .child(
                    Button::new("space-progress-cancel")
                        .label(label)
                        .xsmall()
                        .debug_selector(|| "space-progress-cancel".into())
                        .on_click(move |_, _, cx| SpaceView::cancel_scan(op_id.clone(), cx)),
                )
        });
        let root = root.child(toolbar).children(progress);
        if self.report.is_none() {
            return match self.error.clone() {
                Some(text) => root.child(note("space-error", text, cx)).child(
                    div().px(scaled(12., cx)).child(
                        Button::new("space-retry")
                            .label("Réessayer")
                            .small()
                            .debug_selector(|| "space-retry".into())
                            .on_click(cx.listener(|v, _, _, cx| v.stale(cx))),
                    ),
                ),
                None => root.child(note("space-loading", "Chargement…", cx)),
            };
        }
        if rows.is_empty() {
            return root.child(note("space-empty", "Aucun espace", cx));
        }
        let count = rows.len();
        let list = uniform_list(
            "space-table",
            count,
            cx.processor(move |v, range: std::ops::Range<usize>, _, cx| {
                range.map(|i| v.row_el(&rows[i], cx)).collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h_0();
        root.child(Self::header_el(cx)).child(
            v_flex()
                .id("space-list")
                .role(Role::List)
                .aria_label("Espaces")
                .flex_1()
                .min_h_0()
                .child(list),
        )
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn format_bytes_fr() {
        assert_eq!(format_bytes(0), "0 o");
        assert_eq!(format_bytes(812), "812 o");
        assert_eq!(format_bytes(1536), "1,5 Ko");
        assert_eq!(format_bytes(812 * 1024), "812 Ko");
        assert_eq!(format_bytes(1 << 30), "1 Go");
        assert_eq!(format_bytes((12.4 * (1u64 << 30) as f64) as u64), "12,4 Go");
        assert_eq!(format_bytes(3 << 40), "3 To");
    }

    fn entry(id: &str, bytes: u64, incomplete: bool, at: i64) -> v1::SpaceEntry {
        v1::SpaceEntry {
            workspace_id: id.into(),
            bytes,
            reclaimable_bytes: bytes / 2,
            scanned_at: at,
            incomplete,
        }
    }

    fn report(items: Vec<v1::SpaceEntry>) -> v1::SpaceReport {
        v1::SpaceReport {
            items,
            ..Default::default()
        }
    }

    /// Taille décroissante ; un espace sans mesure à la fin ; les disparus absents.
    #[test]
    fn sorted_by_size() {
        let snap = plan::fixture();
        let r = report(vec![
            entry("w2", 5 << 20, false, 1),
            entry("api-y", 9 << 30, false, 1),
            entry("lab", 700 << 20, false, 1),
        ]);
        let rows = rows(&snap, Some(&r), 0);
        let ids: Vec<&str> = rows.iter().take(3).map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["api-y", "lab", "w2"]);
        assert_eq!(rows[0].size, "9 Go");
        assert_eq!(rows[0].reclaimable, "4,5 Go");
        assert_eq!(rows.last().unwrap().size, "—");
        assert!(rows.iter().all(|r| r.id != "gone"));
    }

    /// Mesure incomplète : « ≥ » devant la taille, récupérable inconnu ; en échec sans mesure d'avant :
    /// « — », jamais « ≥ 0 o ».
    #[test]
    fn incomplete_shows_ge() {
        assert_eq!(size_text(Some(&entry("w", 3 << 30, true, 1))), "≥ 3 Go");
        assert_eq!(reclaimable_text(Some(&entry("w", 3 << 30, true, 1))), "—");
        assert_eq!(size_text(Some(&entry("w", 0, true, 0))), "—");
        assert_eq!(size_text(None), "—");
        assert_eq!(size_text(Some(&entry("w", 2048, false, 1))), "2 Ko");
    }

    /// Ni le principal (`lab`), ni un dossier (`notes`) n'ont de case ; un worktree (`w2`) en a une.
    #[test]
    fn main_has_no_checkbox() {
        let snap = plan::fixture();
        let rows = rows(&snap, None, 0);
        let row = |id: &str| rows.iter().find(|r| r.id == id).unwrap();
        assert!(!row("lab").deletable);
        assert!(!row("orca").deletable);
        assert!(!row("notes").deletable);
        assert!(row("w2").deletable);
        assert_eq!(row("notes").project, "Dossier");
    }

    /// Somme des tailles connues ; un espace sans taille : « ≥ » ; aucune : rien.
    #[test]
    fn disk_text_forms() {
        let mut snap = plan::fixture();
        assert_eq!(disk_text(&snap), None);
        for w in &mut snap.workspaces {
            w.disk_bytes = Some(1 << 30);
        }
        // `gone` ne compte pas.
        let live = snap
            .workspaces
            .iter()
            .filter(|w| w.gone_at.is_none())
            .count() as u64;
        assert_eq!(
            disk_text(&snap).as_deref(),
            Some(format!("Espaces : {}", format_bytes(live << 30)).as_str())
        );
        snap.workspaces[0].disk_bytes = None;
        assert!(disk_text(&snap).unwrap().starts_with("Espaces : ≥ "));
    }

    /// Noms et branches du dépôt : caractères cachés échappés, une ligne.
    #[test]
    fn rows_escape_hidden() {
        let mut snap = plan::fixture();
        let w = snap.workspaces.iter_mut().find(|w| w.id == "w2").unwrap();
        w.display_name = "a\u{202e}b\nc".into();
        w.branch = "evil\u{200b}".into();
        let rows = rows(&snap, None, 0);
        let row = rows.iter().find(|r| r.id == "w2").unwrap();
        assert_eq!(row.name, "a\\u{202e}b\\u{a}c");
        assert_eq!(row.branch, "evil\\u{200b}");
    }

    /// Colonne PR (J5d) : numéro et état de la PR en cache, « MR » sur GitLab, périmée dite ; sans PR,
    /// vide.
    #[test]
    fn rows_show_the_cached_review() {
        let mut snap = plan::fixture();
        let w = snap.workspaces.iter_mut().find(|w| w.id == "w2").unwrap();
        w.review = Some(v1::ReviewSummary {
            provider: "gitlab".into(),
            number: 45,
            state: "open".into(),
            stale: true,
            ..Default::default()
        });
        let rows = rows(&snap, None, 0);
        let row = rows.iter().find(|r| r.id == "w2").unwrap();
        assert_eq!(row.pr, "○ !45");
        assert_eq!(row.pr_label, "MR !45 ouverte (état en cache, non relu)");
        let other = rows.iter().find(|r| r.id != "w2").unwrap();
        assert_eq!((other.pr.as_str(), other.pr_label.as_str()), ("", ""));
    }

    use gpui::{Modifiers, TestAppContext, VisualTestContext, px};
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;

    use crate::daemon_link::tests::{Fake, J5, in_space, until};
    use crate::windows::tests::{Win, first, frame, launched, show, tabs_json};

    pub(crate) const CAPS: [&str; 7] = [
        J5[0],
        J5[1],
        J5[2],
        J5[3],
        J5[4],
        nyris_protocol::CAP_WORKTREE,
        nyris_protocol::CAP_UPKEEP,
    ];

    /// `lab` montre un onglet « Espace disque » (feuille `v-s`) à côté de son terminal.
    pub(crate) const LAB_SPACE: &str = r#"{"v":2,"tabs":[
        {"id":"t-l1","tree":{"terminal":"l1","active":true}},
        {"id":"t-s","tree":{"view":"space","id":"v-s","active":true}}
    ],"active":"t-s"}"#;

    /// Faux démon (`lab` avec la vue, `api`) qui rend `items` à `SpaceReportGet`.
    pub(crate) fn fake(cx: &mut TestAppContext, items: Vec<v1::SpaceEntry>) -> Fake {
        let api = tabs_json(&["a1"]);
        let fake = Fake::with(
            cx,
            &CAPS,
            &[("ws:lab", LAB_SPACE), ("ws:api", &api)],
            vec![in_space("l1", "lab"), in_space("a1", "api")],
        );
        *fake.answer.lock().unwrap() = Some(Box::new(move |m| match m {
            Method::SpaceReportGet(_) => Some(response::Result::SpaceReport(report(items.clone()))),
            Method::SpaceScan(_) => {
                Some(response::Result::OperationStarted(v1::OperationStarted {
                    op_id: "op-scan".into(),
                }))
            }
            _ => None,
        }));
        fake
    }

    /// Fenêtre sur `lab`, la vue bâtie et son relevé lu.
    pub(crate) fn opened(cx: &mut TestAppContext, fake: &Fake) -> (Win, Entity<SpaceView>) {
        let link = launched(cx, fake);
        let win = first(cx, &link);
        show(cx, &win, "lab");
        let mut view = None;
        until(cx, "vue bâtie", |cx| {
            frame(cx, win.1);
            view = win.2.read_with(cx, |s, cx| {
                let area = s.workspace.as_ref()?.read(cx);
                area.leaf_views
                    .get("v-s")?
                    .clone()
                    .downcast::<SpaceView>()
                    .ok()
            });
            view.is_some()
        });
        let view = view.unwrap();
        until(cx, "relevé lu", |cx| {
            frame(cx, win.1);
            view.read_with(cx, |v, _| v.report.is_some())
        });
        (win, view)
    }

    /// Disposition rangée avec la feuille `space` (onglet fermé, app relancée) : la vue revient, son
    /// onglet s'appelle « Espace disque ».
    #[gpui::test]
    fn space_view_restores(cx: &mut TestAppContext) {
        let fake = fake(cx, vec![entry("lab", 1 << 30, false, 1)]);
        let (win, _) = opened(cx, &fake);
        let title = win.2.read_with(cx, |s, cx| {
            s.workspace.as_ref().unwrap().read(cx).tab_title("t-s", cx)
        });
        assert_eq!(title, TITLE);
        let mut vcx = frame(cx, win.1);
        assert!(vcx.debug_bounds("space-row-lab").is_some());
    }

    /// À 200 % : ligne et en-tête au double.
    #[gpui::test]
    fn space_table_scales_with_zoom(cx: &mut TestAppContext) {
        let fake = fake(cx, vec![entry("lab", 1 << 30, false, 1)]);
        let (win, _) = opened(cx, &fake);
        let h = |vcx: &mut VisualTestContext, s: &'static str| {
            vcx.debug_bounds(s).expect(s).size.height
        };
        let mut vcx = frame(cx, win.1);
        assert_eq!(h(&mut vcx, "space-row-lab"), px(ROW));
        assert_eq!(h(&mut vcx, "space-header"), px(ROW));
        vcx.update(|_, cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        let mut vcx = frame(cx, win.1);
        assert_eq!(h(&mut vcx, "space-row-lab"), px(ROW * 2.));
        assert_eq!(h(&mut vcx, "space-header"), px(ROW * 2.));
    }

    /// Une `space_scan` en cours dans l'instantané : « 3 / 12 » dans la vue, avec « Annuler », qui
    /// envoie `OperationCancel`.
    #[gpui::test]
    fn scan_progress_in_view(cx: &mut TestAppContext) {
        let fake = fake(cx, Vec::new());
        crate::source_control::tests::set_snapshot(&fake, |snap| {
            snap.operations.push(v1::Operation {
                op_id: "op-scan".into(),
                kind: "space_scan".into(),
                label: "Mesure de l'espace disque".into(),
                phase: "3 / 12".into(),
                percent: Some(16),
                ..Default::default()
            });
        });
        let (win, _) = opened(cx, &fake);
        assert_eq!(
            scan_text(&v1::Operation {
                phase: "3 / 12".into(),
                ..Default::default()
            }),
            "Mesure en cours : 3 / 12"
        );
        let mut vcx = frame(cx, win.1);
        assert!(vcx.debug_bounds("space-progress").is_some());
        let b = vcx.debug_bounds("space-progress-cancel").unwrap();
        vcx.simulate_click(b.center(), Modifiers::none());
        until(cx, "annulée", |_| {
            !fake
                .sent(|m| match m {
                    Method::OperationCancel(c) if c.op_id == "op-scan" => Some(()),
                    _ => None,
                })
                .is_empty()
        });
    }

    /// « Mesurer » : `SpaceScan` de tous les espaces.
    #[gpui::test]
    fn measure_sends_scan_all(cx: &mut TestAppContext) {
        let fake = fake(cx, Vec::new());
        let (win, _) = opened(cx, &fake);
        let mut vcx = frame(cx, win.1);
        let b = vcx.debug_bounds("space-scan").unwrap();
        vcx.simulate_click(b.center(), Modifiers::none());
        until(cx, "mesure demandée", |_| {
            !fake
                .sent(|m| match m {
                    Method::SpaceScan(s) => Some(s.workspace_ids.clone()),
                    _ => None,
                })
                .is_empty()
        });
        let ids = fake.sent(|m| match m {
            Method::SpaceScan(s) => Some(s.workspace_ids.clone()),
            _ => None,
        });
        assert_eq!(ids, [Vec::<String>::new()]);
    }

    /// `api-y` coché, « Supprimer… » : le dialogue de J3c lit l'état (`WorkspaceDeleteCheck`), puis sa
    /// confirmation envoie `WorkspaceDelete` ; rien avant.
    #[gpui::test]
    fn delete_goes_through_j3c_dialog(cx: &mut TestAppContext) {
        let fake = fake(cx, vec![entry("api-y", 1 << 30, false, 1)]);
        let report_items = vec![entry("api-y", 1 << 30, false, 1)];
        *fake.answer.lock().unwrap() = Some(Box::new(move |m| match m {
            Method::SpaceReportGet(_) => {
                Some(response::Result::SpaceReport(report(report_items.clone())))
            }
            Method::WorkspaceDeleteCheck(c) => {
                Some(response::Result::DeleteCheck(v1::DeleteCheck {
                    mode: "worktree".into(),
                    path: format!("/r/{}", c.workspace_id),
                    branch: c.workspace_id.clone(),
                    ..Default::default()
                }))
            }
            Method::WorkspaceDelete(_) => {
                Some(response::Result::OperationStarted(v1::OperationStarted {
                    op_id: "op-del".into(),
                }))
            }
            _ => None,
        }));
        let (win, view) = opened(cx, &fake);
        let deletes = |fake: &Fake| {
            fake.sent(|m| match m {
                Method::WorkspaceDelete(d) => Some(d.workspace_id.clone()),
                _ => None,
            })
        };
        let mut vcx = frame(cx, win.1);
        let check = vcx.debug_bounds("space-row-api-y").unwrap();
        // La case est au début de la ligne.
        let at = gpui::point(check.left() + px(16.), check.center().y);
        vcx.simulate_click(at, Modifiers::none());
        let mut vcx = frame(cx, win.1);
        assert!(view.read_with(&vcx, |v, _| v.checked.contains("api-y")));
        let b = vcx.debug_bounds("space-delete").unwrap();
        vcx.simulate_click(b.center(), Modifiers::none());
        until(cx, "état lu", |cx| {
            frame(cx, win.1);
            fake.asked("WorkspaceDeleteCheck") > 0
        });
        assert!(deletes(&fake).is_empty(), "rien avant la confirmation");
        until(cx, "dialogue prêt", |cx| {
            frame(cx, win.1).debug_bounds("delete-confirm").is_some()
        });
        // Le bouton qui supprime n'obéit qu'après le délai d'armement de J3c.
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(600));
        let mut vcx = frame(cx, win.1);
        let ok = vcx.debug_bounds("delete-confirm").unwrap();
        vcx.simulate_click(ok.center(), Modifiers::none());
        until(cx, "suppression envoyée", |_| !deletes(&fake).is_empty());
        assert_eq!(deletes(&fake), ["api-y"]);
    }

    /// Deux espaces cochés, puis l'onglet de la vue caché (celui du terminal activé) : le premier dialogue
    /// fermé, le second s'ouvre quand même, sans rendu de la vue (T7 m8).
    #[gpui::test]
    fn delete_queue_advances_without_a_frame(cx: &mut TestAppContext) {
        let items = vec![
            entry("api-y", 1 << 30, false, 1),
            entry("w2", 1 << 20, false, 1),
        ];
        let fake = fake(cx, items);
        let (win, view) = opened(cx, &fake);
        view.update(cx, |v, _| v.checked.extend(["api-y".into(), "w2".into()]));
        let mut vcx = frame(cx, win.1);
        let b = vcx.debug_bounds("space-delete").unwrap();
        vcx.simulate_click(b.center(), Modifiers::none());
        until(cx, "premier dialogue", |cx| {
            frame(cx, win.1);
            fake.asked("WorkspaceDeleteCheck") == 1
        });
        let area = win.2.read_with(cx, |s, _| s.workspace.clone()).unwrap();
        cx.update_window(win.1, |_, window, cx| {
            area.update(cx, |a, cx| a.activate("t-l1".into(), window, cx));
        })
        .unwrap();
        frame(cx, win.1);
        cx.update_window(win.1, |_, window, cx| window.close_dialog(cx))
            .unwrap();
        cx.run_until_parked();
        assert_eq!(
            fake.asked("WorkspaceDeleteCheck"),
            2,
            "second dialogue ouvert"
        );
    }

    /// Un espace de la file qui n'ouvre aucun dialogue (parti de l'instantané) ne bloque pas la file : le
    /// suivant s'ouvre aussitôt.
    #[gpui::test]
    fn delete_queue_skips_space_without_dialog(cx: &mut TestAppContext) {
        let fake = fake(cx, vec![entry("api-y", 1 << 30, false, 1)]);
        let (win, view) = opened(cx, &fake);
        cx.update_window(win.1, |_, window, cx| {
            view.update(cx, |v, cx| {
                v.queue = vec!["api-y".into(), "parti".into()];
                v.next_delete(window, cx);
            });
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(fake.asked("WorkspaceDeleteCheck"), 1, "api-y ouvert");
        assert!(view.read_with(cx, |v, _| v.queue.is_empty()));
    }
}
