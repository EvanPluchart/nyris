//! Glisser-déposer et Alt-↑/↓ dans la barre (J3d) : zone visée sur une ligne, effet du dépôt, rangs
//! à poser, toast du passage au tri manuel.
//!
//! Règles reprises d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. ») :
//! `src/renderer/src/components/sidebar/worktree-list/drag/worktree-manual-order-ranks.ts` (rangs
//! espacés de 1000, milieu entre deux voisins rangés, sinon tous les frères réécrits),
//! `src/renderer/src/components/sidebar/worktree-list/listing/manual-sort-switch-toast.ts` (tri passé
//! en manuel, « Revenir à » pendant 8 s, sans effet si le tri a changé depuis). La bande de
//! défilement automatique (32 px, 12 px par mouvement) est une valeur de Nyris, comme la règle des
//! frères (C12) : tous ceux de l'instantané, lignes filtrées et repliées comprises, dans leur ordre
//! connu, où seule la ligne glissée change de place ; les autres gardent leur ordre entre elles.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use gpui::{App, Context, Entity, IntoElement, Render, SharedString, Window, div, prelude::*};
use gpui_kit::component::button::Button;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _};
use nyris_protocol::v1;

use super::lineage;
use super::menu::request;
use super::model::ProjectsModel;
use super::nav;
use super::options::Opt;
use super::plan::{HeaderKind, Plan, PlanInput, Row, plan};
use super::project_conn;
use super::state::{Filters, ProjectOrder, SidebarState, SortBy};
use crate::menus::toast_window;
use crate::shell::Shell;

/// Écart entre deux rangs posés.
const STRIDE: f64 = 1000.;
/// Bande de défilement automatique en haut et en bas de la liste, et pas maximal par mouvement.
const BAND: f32 = 32.;
const SCROLL: f32 = 12.;
/// Durée du toast « Revenir à » (Orca : 8 s ; l'autohide de gpui-kit est fixé à 5 s, C13).
pub(crate) const UNDO: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Zone {
    Before,
    Nest,
    After,
}

/// Zone de la ligne visée à `y` depuis son haut : gouttière de `min(0.2 × height, 8 px)` en haut
/// (`Before`) et en bas (`After`), le milieu (`Nest`).
pub(crate) fn zone(y: f32, height: f32) -> Zone {
    let gutter = (0.2 * height).min(8.);
    if y < gutter {
        Zone::Before
    } else if y > height - gutter {
        Zone::After
    } else {
        Zone::Nest
    }
}

/// Ce qu'on glisse : une carte, un en-tête de projet ou de groupe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Dragged {
    Workspace(String),
    Project(String),
    Group(String),
}

impl Dragged {
    /// Ligne glissée (`Row::key`).
    fn key(&self) -> String {
        match self {
            Dragged::Workspace(id) => format!("ws:{id}"),
            Dragged::Project(id) => format!("project:{id}"),
            Dragged::Group(id) => format!("group:{id}"),
        }
    }

    /// La charge de la ligne `row`, si elle se glisse.
    pub(crate) fn of(row: &Row) -> Option<Dragged> {
        match row {
            Row::Workspace { id, .. } => Some(Dragged::Workspace(id.clone())),
            Row::Header { key, kind, .. } => match kind {
                HeaderKind::Project => Some(Dragged::Project(key.strip_prefix("project:")?.into())),
                HeaderKind::Group => Some(Dragged::Group(key.strip_prefix("group:")?.into())),
                _ => None,
            },
            _ => None,
        }
    }
}

/// Le tri d'avant le passage en manuel, pour « Revenir à ».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Switch {
    Sort(SortBy),
    Order(ProjectOrder),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DropEffect {
    Ranks {
        ranks: Vec<v1::Rank>,
        switch: Option<Switch>,
    },
    Pin(String),
    Status {
        workspace_id: String,
        status: String,
    },
    /// Nouveau parent ; `ranks` (vide au milieu de la carte) la pose en premier de ses enfants.
    Parent {
        workspace_id: String,
        parent_id: String,
        ranks: Vec<v1::Rank>,
        switch: Option<Switch>,
    },
    MoveProject {
        project_id: String,
        group_id: String,
        ranks: Vec<v1::Rank>,
        switch: Option<Switch>,
    },
    MoveGroup {
        group_id: String,
        parent_group_id: String,
        ranks: Vec<v1::Rank>,
        switch: Option<Switch>,
    },
}

/// Rangs espacés, plus haut d'abord (espaces) : `siblings` dans l'ordre d'avant, la ligne `from`
/// posée en `to` (sa place dans le nouvel ordre). En haut `max(now, premier + 1000)`, en bas
/// `dernier − 1000`, entre deux voisins rangés d'écart > 1 le milieu ; sinon tous les frères, dans le
/// nouvel ordre, à `now − i × 1000`.
pub(crate) fn ranks_desc(
    siblings: &[(String, Option<f64>)],
    from: usize,
    to: usize,
    manual: bool,
    now: f64,
) -> Vec<(String, f64)> {
    ranks(siblings, from, to, manual, now, true)
}

/// Rangs espacés, plus petit d'abord (projets et groupes) : en haut `premier − 1000`, en bas
/// `dernier + 1000`, le milieu, sinon `(i + 1) × 1000`.
pub(crate) fn ranks_asc(
    siblings: &[(String, Option<f64>)],
    from: usize,
    to: usize,
    manual: bool,
    now: f64,
) -> Vec<(String, f64)> {
    ranks(siblings, from, to, manual, now, false)
}

fn ranks(
    siblings: &[(String, Option<f64>)],
    from: usize,
    to: usize,
    manual: bool,
    now: f64,
    desc: bool,
) -> Vec<(String, f64)> {
    let mut order: Vec<&(String, Option<f64>)> = siblings.iter().collect();
    let moved = order.remove(from);
    order.insert(to, moved);
    let prev = to.checked_sub(1).map(|i| order[i].1);
    let next = order.get(to + 1).map(|s| s.1);
    // Signe du pas en descendant la liste.
    let down = if desc { -STRIDE } else { STRIDE };
    let single = match (prev, next) {
        _ if !manual => None,
        (None, Some(Some(n))) if desc => Some(now.max(n + STRIDE)),
        (None, Some(Some(n))) => Some(n - STRIDE),
        (Some(Some(p)), None) => Some(p + down),
        (Some(Some(p)), Some(Some(n))) if (n - p) * down.signum() > 1. => Some((p + n) / 2.),
        _ => None,
    };
    match single {
        Some(v) => vec![(moved.0.clone(), v)],
        None => order
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let v = if desc {
                    now - i as f64 * STRIDE
                } else {
                    (i + 1) as f64 * STRIDE
                };
                (s.0.clone(), v)
            })
            .collect(),
    }
}

/// Sorte d'une ligne pour ses frères : carte, ou en-tête de groupe ou de projet ; les autres ne se
/// glissent pas et ne reçoivent pas.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Card,
    Container,
}

fn class(row: &Row) -> Option<Class> {
    match row {
        Row::Workspace { .. } => Some(Class::Card),
        Row::Header {
            kind: HeaderKind::Group | HeaderKind::Project,
            ..
        } => Some(Class::Container),
        _ => None,
    }
}

/// Clés des lignes de sorte `class` sous la ligne `parent` (`None` : racine), dans l'ordre.
fn children(plan: &Plan, parent: Option<usize>, class: Class) -> Vec<String> {
    (0..plan.rows.len())
        .filter(|&k| self::class(&plan.rows[k]) == Some(class) && plan.parent(k) == parent)
        .map(|k| plan.rows[k].key())
        .collect()
}

/// Plan de tous les frères connus : sans filtre ni repli (C12).
fn known(snap: &v1::ProjectSnapshot, state: &SidebarState) -> Plan {
    let mut all = state.clone();
    all.filters = Filters::default();
    all.collapsed.clear();
    plan(&PlanInput {
        snapshot: snap,
        state: &all,
        active: "",
        main_terminals: 0,
    })
}

/// Ordre visible fusionné dans l'ordre connu : les places des lignes visibles prennent l'ordre
/// visible, les autres gardent la leur (Orca `mergeVisibleOrderIntoKnownOrder`). Pour les en-têtes :
/// sous l'ordre « Récent », l'activité d'un projet ne compte que ses espaces montrés, et un filtre
/// d'espaces change donc l'ordre visible des projets, qui n'est plus celui de l'ordre connu.
fn merge(known: Vec<String>, visible: &[String]) -> Vec<String> {
    let visible: Vec<&String> = visible.iter().filter(|k| known.contains(k)).collect();
    let mut next = visible.iter();
    known
        .into_iter()
        .map(|k| match visible.contains(&&k) {
            true => next.next().map_or(k, |v| (*v).clone()),
            false => k,
        })
        .collect()
}

/// Cartes montrées ici mais rangées ailleurs dans l'ordre connu (enfant dont un filtre cache le
/// parent, montré en racine, P38) insérées à leur place visible. Tri manuel et carte rangée : par
/// son rang (les deux plans trient par rang, c'est la même place), le milieu reste possible et son
/// rang n'est pas réécrit (C12). Sinon juste après la carte montrée qui la précède, ou en tête.
fn promote(
    snap: &v1::ProjectSnapshot,
    mut order: Vec<String>,
    visible: &[String],
    manual: bool,
) -> Vec<String> {
    for (i, k) in visible.iter().enumerate() {
        if order.contains(k) {
            continue;
        }
        let at = match value(snap, k).filter(|_| manual) {
            // Rangs décroissants, les cartes sans rang en dernier.
            Some(v) => order
                .iter()
                .position(|o| value(snap, o).is_none_or(|w| w < v))
                .unwrap_or(order.len()),
            None => {
                let prev = i.checked_sub(1).map(|p| &visible[p]);
                let at = prev.and_then(|p| order.iter().position(|o| o == p));
                at.map_or(0, |a| a + 1)
            }
        };
        order.insert(at, k.clone());
    }
    order
}

/// Dernière ligne de la section de la ligne `i` (elle-même et tout ce qui est peint sous elle).
fn section_end(plan: &Plan, i: usize) -> usize {
    let within = |mut j: usize| loop {
        match plan.parent(j) {
            Some(p) if p == i => return true,
            Some(p) => j = p,
            None => return false,
        }
    };
    (i + 1..plan.rows.len())
        .take_while(|&j| within(j))
        .last()
        .unwrap_or(i)
}

/// Ligne et zone où peindre l'indice `(key, zone)` : « après » un en-tête de projet déplié, sous la
/// dernière ligne de sa section, là où le projet atterrit ; cette ligne hors de la liste visible
/// (`visible`) : au bord bas de l'en-tête, l'atterrissage inchangé.
pub(crate) fn painted(
    plan: &Plan,
    (key, zone): (String, Zone),
    visible: impl Fn(usize) -> bool,
) -> (String, Zone) {
    match nav::index(plan, &key) {
        Some(i)
            if zone == Zone::After
                && matches!(
                    plan.rows[i],
                    Row::Header {
                        kind: HeaderKind::Project,
                        ..
                    }
                ) =>
        {
            let end = section_end(plan, i);
            match visible(end) {
                true => (plan.rows[end].key(), zone),
                false => (key, zone),
            }
        }
        _ => (key, zone),
    }
}

/// Rang que le plan lit pour la ligne `key` ; sans rang, `None`.
fn value(snap: &v1::ProjectSnapshot, key: &str) -> Option<f64> {
    if let Some(id) = key.strip_prefix("ws:") {
        let w = snap.workspaces.iter().find(|w| w.id == id)?;
        w.manual_order
            .or((w.sort_order != 0).then_some(w.sort_order as f64))
    } else if let Some(id) = key.strip_prefix("project:") {
        snap.projects.iter().find(|p| p.id == id)?.group_rank
    } else {
        let id = key.strip_prefix("group:")?;
        snap.groups.iter().find(|g| g.id == id)?.rank
    }
}

/// Rang à envoyer pour la ligne `key`.
fn rank(key: &str, value: f64) -> v1::Rank {
    let (kind, id) = match key.split_once(':') {
        Some(("ws", id)) => ("workspace", id),
        Some((kind, id)) => (kind, id),
        None => ("", key),
    };
    v1::Rank {
        kind: kind.into(),
        id: id.into(),
        value,
    }
}

/// `dragged` posé avant (ou après, `after`) la ligne `anchor` de `order`, ou en dernier sans elle ;
/// `None` si l'ordre des lignes `visible` n'en change pas (frère caché dans l'écart compris).
fn place(
    snap: &v1::ProjectSnapshot,
    (mut order, visible): (Vec<String>, &[String]),
    dragged: &str,
    anchor: Option<(&str, bool)>,
    manual: bool,
    now: f64,
    desc: bool,
) -> Option<Vec<v1::Rank>> {
    let present = order.iter().position(|k| k == dragged);
    let from = present.unwrap_or_else(|| {
        order.push(dragged.to_owned());
        order.len() - 1
    });
    let mut rest = order.clone();
    rest.remove(from);
    let to = match anchor {
        Some((key, after)) => rest.iter().position(|k| k == key)? + usize::from(after),
        None => rest.len(),
    };
    if present == Some(to) {
        return None;
    }
    if present.is_some() {
        let mut new = rest;
        new.insert(to, dragged.to_owned());
        if new
            .iter()
            .filter(|k| visible.contains(k))
            .eq(visible.iter())
        {
            return None;
        }
    }
    let siblings: Vec<(String, Option<f64>)> = order
        .into_iter()
        .map(|k| {
            let v = value(snap, &k);
            (k, v)
        })
        .collect();
    let ranks = if desc { ranks_desc } else { ranks_asc };
    let ranks = ranks(&siblings, from, to, manual, now);
    Some(ranks.iter().map(|(k, v)| rank(k, *v)).collect())
}

/// `group` est `ancestor` ou sous lui (remontée bornée : une boucle en base ne bloque pas).
fn within(snap: &v1::ProjectSnapshot, group: &str, ancestor: &str) -> bool {
    let mut cur = group;
    for _ in 0..=snap.groups.len() {
        if cur == ancestor {
            return true;
        }
        match snap.groups.iter().find(|g| g.id == cur) {
            Some(g) if !g.parent_group_id.is_empty() => cur = &g.parent_group_id,
            _ => return false,
        }
    }
    true
}

/// En-tête de section de la ligne `i` (le premier en-tête au-dessus d'elle dans l'arbre).
fn section(plan: &Plan, mut i: usize) -> Option<usize> {
    while let Some(p) = plan.parent(i) {
        if matches!(plan.rows[p], Row::Header { .. }) {
            return Some(p);
        }
        i = p;
    }
    None
}

/// Effet de `dragged` lâché sur la ligne `row`, dans sa `zone` ; `now` : millisecondes depuis
/// l'époque Unix (l'unité d'Orca). Carte entre cartes sœurs → `Ranks` ; carte au milieu d'une
/// carte du même projet, ni elle ni un descendant → `Parent` ; carte sur « Épinglés » → `Pin`, sur
/// un en-tête de statut → `Status` ; en-tête de projet ou de groupe avant ou après un autre → dans le
/// conteneur de celui-ci (`Ranks` s'il y est déjà) ; au milieu d'un en-tête de groupe → dedans, en
/// dernier. Sous une ligne dépliée (groupe, carte aux enfants montrés), la ligne d'insertion est
/// entre elle et son premier enfant : on y atterrit, en premier enfant ; après un projet déplié, sa
/// section entière passée (ligne peinte sous elle, [`painted`]). Tout autre cas : `None`.
pub(crate) fn resolve(
    plan: &Plan,
    snap: &v1::ProjectSnapshot,
    state: &SidebarState,
    dragged: &Dragged,
    row: usize,
    zone: Zone,
    now: f64,
) -> Option<DropEffect> {
    effect(plan, snap, state, dragged, (row, zone), now, true)
}

/// [`resolve`] ; `open` faux (Alt-↓), « après » une ligne dépliée reste après elle, parmi ses frères.
fn effect(
    plan: &Plan,
    snap: &v1::ProjectSnapshot,
    state: &SidebarState,
    dragged: &Dragged,
    (row, zone): (usize, Zone),
    now: f64,
    open: bool,
) -> Option<DropEffect> {
    let opens = open && zone == Zone::After && plan.parent(row + 1) == Some(row);
    let target = plan.rows.get(row)?;
    let key = dragged.key();
    if target.key() == key {
        return None;
    }
    let after = zone == Zone::After;
    match (dragged, target) {
        (Dragged::Workspace(id), Row::Workspace { id: tid, .. }) => {
            let ws = snap.workspaces.iter().find(|w| w.id == *id)?;
            let candidate = || {
                lineage::candidates(ws, snap)
                    .iter()
                    .any(|c| c.id == *tid && !c.checked)
            };
            let manual = state.sort_by == SortBy::Manual;
            let switch = (!manual).then_some(Switch::Sort(state.sort_by));
            let from = nav::index(plan, &key)?;
            // La lignée est par section : un parent pris dans une autre ne se verrait pas.
            let same_section = section(plan, from) == section(plan, row);
            if zone == Zone::Nest {
                return (same_section && candidate()).then(|| DropEffect::Parent {
                    workspace_id: id.clone(),
                    parent_id: tid.clone(),
                    ranks: Vec::new(),
                    switch: None,
                });
            }
            if opens {
                // Enfants montrés dessous : en premier d'entre eux.
                if plan.parent(from) == Some(row) {
                    return effect(
                        plan,
                        snap,
                        state,
                        dragged,
                        (row + 1, Zone::Before),
                        now,
                        open,
                    );
                }
                if !same_section || !candidate() {
                    return None;
                }
                let all = known(snap, state);
                let kids = children(&all, Some(nav::index(&all, &target.key())?), Class::Card);
                let first = kids.first().cloned();
                let anchor = first.as_deref().map(|k| (k, false));
                let ranks = place(snap, (kids, &[]), &key, anchor, manual, now, true)?;
                return Some(DropEffect::Parent {
                    workspace_id: id.clone(),
                    parent_id: tid.clone(),
                    ranks,
                    switch,
                });
            }
            if plan.parent(from) != plan.parent(row) {
                return None;
            }
            let all = known(snap, state);
            let container = match plan.parent(row) {
                Some(p) => Some(nav::index(&all, &plan.rows[p].key())?),
                None => None,
            };
            let visible = children(plan, plan.parent(row), Class::Card);
            let order = promote(
                snap,
                children(&all, container, Class::Card),
                &visible,
                manual,
            );
            let anchor = Some((target.key(), after));
            let anchor = anchor.as_ref().map(|(k, a)| (k.as_str(), *a));
            let ranks = place(snap, (order, &visible), &key, anchor, manual, now, true)?;
            Some(DropEffect::Ranks { ranks, switch })
        }
        (
            Dragged::Workspace(id),
            Row::Header {
                kind: HeaderKind::Pinned,
                ..
            },
        ) => {
            let ws = snap.workspaces.iter().find(|w| w.id == *id)?;
            (!ws.pinned).then(|| DropEffect::Pin(id.clone()))
        }
        (
            Dragged::Workspace(id),
            Row::Header {
                key: header,
                kind: HeaderKind::Status,
                ..
            },
        ) => {
            let status = header.strip_prefix("status:")?;
            let ws = snap.workspaces.iter().find(|w| w.id == *id)?;
            (ws.status != status).then(|| DropEffect::Status {
                workspace_id: id.clone(),
                status: status.into(),
            })
        }
        (
            Dragged::Project(_) | Dragged::Group(_),
            Row::Header {
                key: header,
                kind: kind @ (HeaderKind::Group | HeaderKind::Project),
                ..
            },
        ) => {
            let all = known(snap, state);
            let t = nav::index(&all, header)?;
            // Déplié : la ligne d'insertion « après » est au-dessus de son premier enfant.
            let next_is_header = plan.rows.get(row + 1).and_then(class) == Some(Class::Container);
            let (container, anchor, first) = match zone {
                Zone::Nest if *kind == HeaderKind::Group => (Some(t), None, false),
                Zone::Nest => return None,
                _ if opens && *kind == HeaderKind::Group && next_is_header => (Some(t), None, true),
                // Groupe déplié sur des cartes : pas de frère d'en-tête où atterrir.
                _ if opens && *kind == HeaderKind::Group => return None,
                _ => (all.parent(t), Some((header.as_str(), after)), false),
            };
            let container_key = container.map(|c| all.rows[c].key());
            let group_id = container_key
                .as_deref()
                .and_then(|k| k.strip_prefix("group:"))
                .unwrap_or_default()
                .to_owned();
            if let Dragged::Group(g) = dragged
                && !group_id.is_empty()
                && within(snap, &group_id, g)
            {
                return None;
            }
            let shown = match &container_key {
                Some(c) => nav::index(plan, c).map(Some),
                None => Some(None),
            };
            let visible = shown.map_or_else(Vec::new, |c| children(plan, c, Class::Container));
            let order = merge(children(&all, container, Class::Container), &visible);
            let same = order.contains(&key);
            let head = order.iter().find(|k| **k != key).cloned();
            let anchor = match first {
                true => head.as_deref().map(|k| (k, false)),
                false => anchor,
            };
            let manual = state.project_order == ProjectOrder::Manual;
            let ranks = place(snap, (order, &visible), &key, anchor, manual, now, false)?;
            // Hors du tri manuel, un déplacement d'un groupe à l'autre y passe aussi : l'ordre du
            // conteneur d'arrivée n'est jamais réécrit en silence.
            let switch = (!manual).then_some(Switch::Order(state.project_order));
            match dragged {
                _ if same => Some(DropEffect::Ranks { ranks, switch }),
                Dragged::Project(id) => Some(DropEffect::MoveProject {
                    project_id: id.clone(),
                    group_id,
                    ranks,
                    switch,
                }),
                Dragged::Group(id) => Some(DropEffect::MoveGroup {
                    group_id: id.clone(),
                    parent_group_id: group_id,
                    ranks,
                    switch,
                }),
                Dragged::Workspace(_) => None,
            }
        }
        _ => None,
    }
}

/// Alt-↑/↓ : la carte ou l'en-tête (projet ou groupe) de la ligne `row` déplacé d'un rang parmi ses
/// frères visibles ; au bord, ou sur une autre ligne : `None`.
pub(crate) fn step(
    plan: &Plan,
    snap: &v1::ProjectSnapshot,
    state: &SidebarState,
    row: usize,
    delta: i32,
    now: f64,
) -> Option<DropEffect> {
    let r = plan.rows.get(row)?;
    let dragged = Dragged::of(r)?;
    let siblings = children(plan, plan.parent(row), class(r)?);
    let at = siblings.iter().position(|k| *k == r.key())?;
    let to = siblings.get(at.checked_add_signed(delta as isize)?)?;
    let zone = if delta < 0 { Zone::Before } else { Zone::After };
    let at = (nav::index(plan, to)?, zone);
    effect(plan, snap, state, &dragged, at, now, false)
}

/// Défilement à appliquer pendant un glisser à `y` du haut d'une liste haute de `height` : jusqu'à
/// 12 px par mouvement dans la bande de 32 px du haut (négatif) et du bas, 0 ailleurs.
/// ponytail: le défilement n'avance qu'aux mouvements de souris ; une boucle de trames si
/// l'immobilité au bord gêne.
pub(crate) fn autoscroll(y: f32, height: f32) -> f32 {
    if y < BAND {
        -SCROLL * (BAND - y.max(0.)) / BAND
    } else if y > height - BAND {
        SCROLL * (y.min(height) - (height - BAND)) / BAND
    } else {
        0.
    }
}

/// Millisecondes depuis l'époque Unix.
pub(crate) fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0., |d| d.as_millis() as f64)
}

/// Fantôme du glisser : le libellé de la ligne.
pub(crate) struct Ghost(pub(crate) SharedString);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            // Neutre : l'ambre est réservé à la ligne d'insertion.
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .text_sm()
            .child(self.0.clone())
    }
}

/// Mise à jour qui précède les rangs d'un effet.
enum Update {
    Space(v1::WorkspaceUpdate),
    Project(v1::ProjectUpdate),
    Group(v1::GroupUpdate),
}

/// Envoie l'effet au démon : sa mise à jour, puis ses rangs ; fait et `switch` donné, le tri passe en
/// manuel avec le toast « Revenir à ».
pub(crate) fn apply(shell: &Shell, effect: &DropEffect, cx: &mut App) {
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let space = |id: String| v1::WorkspaceUpdate {
        workspace_id: id,
        ..Default::default()
    };
    let (update, ranks, switch) = match effect.clone() {
        DropEffect::Ranks { ranks, switch } => (None, ranks, switch),
        DropEffect::Pin(id) => {
            let u = v1::WorkspaceUpdate {
                pinned: Some(true),
                ..space(id)
            };
            (Some(Update::Space(u)), Vec::new(), None)
        }
        DropEffect::Status {
            workspace_id,
            status,
        } => {
            let u = v1::WorkspaceUpdate {
                status: Some(status),
                ..space(workspace_id)
            };
            (Some(Update::Space(u)), Vec::new(), None)
        }
        DropEffect::Parent {
            workspace_id,
            parent_id,
            ranks,
            switch,
        } => {
            let u = v1::WorkspaceUpdate {
                parent_id: Some(parent_id),
                ..space(workspace_id)
            };
            (Some(Update::Space(u)), ranks, switch)
        }
        DropEffect::MoveProject {
            project_id,
            group_id,
            ranks,
            switch,
        } => {
            let u = v1::ProjectUpdate {
                project_id,
                group_id: Some(group_id),
                ..Default::default()
            };
            (Some(Update::Project(u)), ranks, switch)
        }
        DropEffect::MoveGroup {
            group_id,
            parent_group_id,
            ranks,
            switch,
        } => {
            let u = v1::GroupUpdate {
                group_id,
                parent_group_id: Some(parent_group_id),
                ..Default::default()
            };
            (Some(Update::Group(u)), ranks, switch)
        }
    };
    let sent = async move {
        match update {
            Some(Update::Space(u)) => conn.workspace_update(u).await?,
            Some(Update::Project(u)) => conn.project_update(u).await?,
            Some(Update::Group(u)) => drop(conn.group_update(u).await?),
            None => {}
        }
        if !ranks.is_empty() {
            conn.rank_update(ranks).await?;
        }
        Ok(())
    };
    let model = shell.projects.clone();
    request(cx, sent, move |cx| {
        if let Some(switch) = switch {
            to_manual(&model, switch, cx);
        }
    });
}

/// Toast « Revenir à » ; chaque toast a sa clé, que seul son minuteur retire.
struct ManualToast;
static TOASTS: AtomicU64 = AtomicU64::new(0);

/// Le tri (ou l'ordre des projets) passe en manuel ; toast de 8 s dont l'action remet `switch`, si
/// le réglage est encore manuel (seulement la clé : les rangs restent).
pub(crate) fn to_manual(model: &Entity<ProjectsModel>, switch: Switch, cx: &mut App) {
    let (manual, back, text) = match switch {
        Switch::Sort(s) => (
            Opt::Sort(SortBy::Manual),
            Opt::Sort(s),
            "Tri passé en manuel",
        ),
        Switch::Order(o) => (
            Opt::Order(ProjectOrder::Manual),
            Opt::Order(o),
            "Ordre des projets passé en manuel",
        ),
    };
    model.update(cx, |m, cx| {
        let state = m.state();
        m.update_doc(cx, |d| manual.apply(&state, d));
    });
    let key = SharedString::from(TOASTS.fetch_add(1, Ordering::Relaxed).to_string());
    let model = model.clone();
    let toast = Notification::info(text)
        .id1::<ManualToast>(key.clone())
        .autohide(false)
        .action(move |_, _, cx| {
            let (model, note) = (model.clone(), cx.entity().downgrade());
            Button::new("sidebar-sort-back")
                .debug_selector(|| "sidebar-sort-back".into())
                .label(format!("Revenir à {}", back.label()))
                .on_click(move |_, window, cx| {
                    model.update(cx, |m, cx| {
                        let state = m.state();
                        if manual.checked(&state) {
                            m.update_doc(cx, |d| back.apply(&state, d));
                        }
                    });
                    note.update(cx, |n, cx| n.dismiss(window, cx)).ok();
                })
        });
    // Différé comme `show_toast` (l'appelant met souvent à jour la fenêtre même) ; la fenêtre est
    // choisie une fois, et le minuteur retire le toast de celle qui l'a reçu, même si une autre est
    // devenue active entre-temps.
    cx.defer(move |cx| {
        let Some(window) = toast_window(cx) else {
            return;
        };
        window
            .update(cx, |_, window, cx| window.push_notification(toast, cx))
            .ok();
        let timer = cx.background_executor().timer(UNDO);
        cx.spawn(async move |cx| {
            timer.await;
            cx.update(|cx| {
                window
                    .update(cx, |_, window, cx| {
                        window.remove_notification1::<ManualToast>(key, cx)
                    })
                    .ok();
            })
        })
        .detach();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar::plan::{fixture, link};
    use crate::sidebar::state::{GroupBy, SidebarDoc};

    const NOW: f64 = 10_000.;

    fn s(list: &[(&str, Option<f64>)]) -> Vec<(String, Option<f64>)> {
        list.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
    }

    fn want(list: &[(&str, f64)]) -> Vec<(String, f64)> {
        list.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
    }

    fn plan_of(snap: &v1::ProjectSnapshot, state: &SidebarState) -> Plan {
        plan(&PlanInput {
            snapshot: snap,
            state,
            active: "w2",
            main_terminals: 1,
        })
    }

    fn state() -> SidebarState {
        SidebarDoc::default().resolve()
    }

    fn row(plan: &Plan, key: &str) -> usize {
        nav::index(plan, key).unwrap_or_else(|| panic!("{key} absent"))
    }

    fn ws(id: &str) -> Dragged {
        Dragged::Workspace(id.into())
    }

    fn ranks_of(effect: Option<DropEffect>) -> Vec<(String, String, f64)> {
        let ranks = match effect {
            Some(DropEffect::Ranks { ranks, .. })
            | Some(DropEffect::Parent { ranks, .. })
            | Some(DropEffect::MoveProject { ranks, .. })
            | Some(DropEffect::MoveGroup { ranks, .. }) => ranks,
            other => panic!("rangs attendus : {other:?}"),
        };
        ranks.into_iter().map(|r| (r.kind, r.id, r.value)).collect()
    }

    fn r(kind: &str, id: &str, v: f64) -> (String, String, f64) {
        (kind.into(), id.into(), v)
    }

    #[test]
    fn zone_gutters() {
        assert_eq!(zone(7.9, 44.), Zone::Before);
        assert_eq!(zone(8.1, 44.), Zone::Nest);
        assert_eq!(zone(36.1, 44.), Zone::After);
        assert_eq!(zone(5.5, 28.), Zone::Before);
        assert_eq!(zone(5.7, 28.), Zone::Nest);
    }

    #[test]
    fn midpoint_insert() {
        let sib = s(&[("a", Some(3000.)), ("b", Some(2000.)), ("c", Some(1000.))]);
        assert_eq!(ranks_desc(&sib, 2, 1, true, NOW), want(&[("c", 2500.)]));
    }

    #[test]
    fn top_uses_now() {
        let sib = s(&[("a", Some(3000.)), ("b", Some(2000.))]);
        assert_eq!(ranks_desc(&sib, 1, 0, true, NOW), want(&[("b", NOW)]));
        // Plus haut que `now` : au-dessus du premier.
        let sib = s(&[("a", Some(30_000.)), ("b", Some(2000.))]);
        assert_eq!(ranks_desc(&sib, 1, 0, true, NOW), want(&[("b", 31_000.)]));
    }

    #[test]
    fn bottom_minus_stride() {
        let sib = s(&[("x", Some(5000.)), ("a", Some(2000.)), ("b", Some(1000.))]);
        assert_eq!(ranks_desc(&sib, 0, 2, true, NOW), want(&[("x", 0.)]));
    }

    #[test]
    fn unranked_materialises() {
        let sib = s(&[("a", Some(3000.)), ("b", None), ("c", Some(1000.))]);
        assert_eq!(
            ranks_desc(&sib, 2, 1, true, NOW),
            want(&[("a", NOW), ("c", NOW - 1000.), ("b", NOW - 2000.)])
        );
    }

    #[test]
    fn tight_gap_materialises() {
        let sib = s(&[("a", Some(2000.)), ("b", Some(1999.5)), ("c", Some(1000.))]);
        assert_eq!(
            ranks_desc(&sib, 2, 1, true, NOW),
            want(&[("a", NOW), ("c", NOW - 1000.), ("b", NOW - 2000.)])
        );
    }

    /// Tri « Récent » : l'ordre visible (par activité) fait foi, tous les frères réécrits, et le tri
    /// d'avant est rendu pour « Revenir à ».
    #[test]
    fn non_manual_materialises_visible_order() {
        let snap = fixture();
        let mut st = state();
        st.sort_by = SortBy::Recent;
        let p = plan_of(&snap, &st);
        let effect = resolve(
            &p,
            &snap,
            &st,
            &ws("w2"),
            row(&p, "ws:Zeta"),
            Zone::Before,
            NOW,
        );
        let Some(DropEffect::Ranks { switch, .. }) = &effect else {
            panic!("{effect:?}");
        };
        assert_eq!(*switch, Some(Switch::Sort(SortBy::Recent)));
        let w = |id: &str, i: f64| r("workspace", id, NOW - i * 1000.);
        assert_eq!(
            ranks_of(effect),
            [
                w("w2", 0.),
                w("Zeta", 1.),
                w("w10", 2.),
                w("orca", 3.),
                w("gone", 4.)
            ]
        );
    }

    #[test]
    fn ranks_asc_mirror() {
        let sib = s(&[("a", Some(1000.)), ("b", Some(2000.)), ("c", Some(3000.))]);
        assert_eq!(ranks_asc(&sib, 2, 0, true, NOW), want(&[("c", 0.)]));
        assert_eq!(ranks_asc(&sib, 0, 2, true, NOW), want(&[("a", 4000.)]));
        assert_eq!(ranks_asc(&sib, 2, 1, true, NOW), want(&[("c", 1500.)]));
        let sib = s(&[("a", None), ("b", Some(2000.)), ("c", Some(3000.))]);
        assert_eq!(
            ranks_asc(&sib, 2, 1, true, NOW),
            want(&[("a", 1000.), ("c", 2000.), ("b", 3000.)])
        );
        let sib = s(&[("a", Some(1000.)), ("b", Some(2000.))]);
        assert_eq!(
            ranks_asc(&sib, 1, 0, false, NOW),
            want(&[("b", 1000.), ("a", 2000.)])
        );
    }

    /// Review Focus 2 : sur elle-même, au milieu d'un enfant de lignée ou d'une carte d'un autre
    /// projet : rien.
    #[test]
    fn drop_on_self_descendant_or_foreign_is_none() {
        let mut snap = fixture();
        link(&mut snap, &[("w10", "w2")]);
        let st = state();
        let p = plan_of(&snap, &st);
        let on = |key: &str, zone| resolve(&p, &snap, &st, &ws("w2"), row(&p, key), zone, NOW);
        for zone in [Zone::Before, Zone::Nest, Zone::After] {
            assert_eq!(on("ws:w2", zone), None, "{zone:?}");
        }
        assert_eq!(on("ws:w10", Zone::Nest), None, "enfant");
        assert_eq!(on("ws:api", Zone::Nest), None, "autre projet");
        assert_eq!(on("ws:api", Zone::Before), None, "autre section");
        assert_eq!(
            on("ws:orca", Zone::Nest),
            Some(DropEffect::Parent {
                workspace_id: "w2".into(),
                parent_id: "orca".into(),
                ranks: Vec::new(),
                switch: None,
            })
        );
        // Lignes qui ne reçoivent rien (P44).
        assert_eq!(on("external:p-orca", Zone::Nest), None);
        assert_eq!(on("out", Zone::Nest), None);
        assert_eq!(on("hidden:p-old", Zone::Nest), None);
    }

    /// Final I2 : au milieu d'une carte d'une autre section (épinglées et projet, autre statut) :
    /// le lien ne se verrait pas, rien ; dans la même section, le parent.
    #[test]
    fn nest_across_sections_is_none() {
        let snap = fixture();
        let mut st = state();
        let p = plan_of(&snap, &st);
        let nest = |p: &Plan, st: &SidebarState, from: &str, on: &str| {
            resolve(p, &snap, st, &ws(from), row(p, on), Zone::Nest, NOW)
        };
        assert_eq!(
            nest(&p, &st, "w10", "ws:feat-a"),
            None,
            "vers les épinglées"
        );
        assert_eq!(
            nest(&p, &st, "feat-b", "ws:orca"),
            None,
            "depuis les épinglées"
        );
        assert!(nest(&p, &st, "feat-b", "ws:feat-a").is_some());
        st.group_by = GroupBy::Status;
        let p = plan_of(&snap, &st);
        assert_eq!(nest(&p, &st, "w10", "ws:w2"), None, "autre statut");
    }

    #[test]
    fn drop_on_pinned_header_pins() {
        let snap = fixture();
        let st = state();
        let p = plan_of(&snap, &st);
        let pinned = row(&p, "pinned");
        assert_eq!(
            resolve(&p, &snap, &st, &ws("w2"), pinned, Zone::Nest, NOW),
            Some(DropEffect::Pin("w2".into()))
        );
        assert_eq!(
            resolve(&p, &snap, &st, &ws("feat-a"), pinned, Zone::Nest, NOW),
            None,
            "déjà épinglée"
        );
    }

    #[test]
    fn drop_on_status_header_sets_status() {
        let snap = fixture();
        let mut st = state();
        st.group_by = GroupBy::Status;
        let p = plan_of(&snap, &st);
        let header = row(&p, "status:in-review");
        assert_eq!(
            resolve(&p, &snap, &st, &ws("w10"), header, Zone::After, NOW),
            Some(DropEffect::Status {
                workspace_id: "w10".into(),
                status: "in-review".into()
            })
        );
        assert_eq!(
            resolve(&p, &snap, &st, &ws("w2"), header, Zone::Nest, NOW),
            None
        );
    }

    #[test]
    fn project_header_into_group() {
        let snap = fixture();
        let st = state();
        let p = plan_of(&snap, &st);
        let api = Dragged::Project("p-api".into());
        let effect = resolve(
            &p,
            &snap,
            &st,
            &api,
            row(&p, "group:g-work"),
            Zone::Nest,
            NOW,
        );
        assert_eq!(
            effect,
            Some(DropEffect::MoveProject {
                project_id: "p-api".into(),
                group_id: "g-work".into(),
                // Après `p-orca` (100), le dernier.
                ranks: vec![rank("project:p-api", 1100.)],
                switch: None,
            })
        );
        // Avant `p-lab` : dans le groupe de `p-lab`.
        let effect = resolve(
            &p,
            &snap,
            &st,
            &api,
            row(&p, "project:p-lab"),
            Zone::Before,
            NOW,
        );
        let Some(DropEffect::MoveProject { group_id, .. }) = effect else {
            panic!("{effect:?}");
        };
        assert_eq!(group_id, "g-nested");
        // Au milieu d'un en-tête de projet : rien.
        let on_project = resolve(
            &p,
            &snap,
            &st,
            &api,
            row(&p, "project:p-ext"),
            Zone::Nest,
            NOW,
        );
        assert_eq!(on_project, None);
    }

    #[test]
    fn group_into_own_descendant_is_none() {
        let snap = fixture();
        let st = state();
        let p = plan_of(&snap, &st);
        let work = Dragged::Group("g-work".into());
        for (key, zone) in [
            ("group:g-nested", Zone::Nest),
            ("project:p-lab", Zone::After),
            ("group:g-work", Zone::Nest),
        ] {
            assert_eq!(
                resolve(&p, &snap, &st, &work, row(&p, key), zone, NOW),
                None,
                "{key}"
            );
        }
        let effect = resolve(
            &p,
            &snap,
            &st,
            &work,
            row(&p, "group:g-folders"),
            Zone::Nest,
            NOW,
        );
        assert!(
            matches!(effect, Some(DropEffect::MoveGroup { ref parent_group_id, .. }) if parent_group_id == "g-folders")
        );
    }

    #[test]
    fn step_at_edge_is_none() {
        let snap = fixture();
        let st = state();
        let p = plan_of(&snap, &st);
        assert_eq!(step(&p, &snap, &st, row(&p, "ws:w2"), -1, NOW), None);
        assert_eq!(step(&p, &snap, &st, row(&p, "ws:Zeta"), 1, NOW), None);
        assert_eq!(
            step(&p, &snap, &st, row(&p, "project:p-empty"), 1, NOW),
            None
        );
        for key in ["external:p-orca", "out", "pinned", "hidden", "hidden:p-old"] {
            assert_eq!(step(&p, &snap, &st, row(&p, key), 1, NOW), None, "{key}");
        }
        // w2 et w10 au même rang : tous réécrits.
        assert_eq!(
            ranks_of(step(&p, &snap, &st, row(&p, "ws:w2"), 1, NOW))[0],
            r("workspace", "w10", NOW)
        );
    }

    #[test]
    fn step_moves_group_header() {
        let snap = fixture();
        let st = state();
        let p = plan_of(&snap, &st);
        let work = row(&p, "group:g-work");
        // Entre `p-ext` (2000) et `p-shared` (3000).
        assert_eq!(
            step(&p, &snap, &st, work, 1, NOW),
            Some(DropEffect::Ranks {
                ranks: vec![rank("group:g-work", 2500.)],
                switch: None
            })
        );
        // Avant `p-api`, après `g-folders` sans rang : tous réécrits.
        assert_eq!(
            ranks_of(step(&p, &snap, &st, work, -1, NOW)),
            [
                r("group", "g-folders", 1000.),
                r("group", "g-work", 2000.),
                r("project", "p-api", 3000.),
                r("project", "p-ext", 4000.),
                r("project", "p-shared", 5000.),
                r("project", "p-empty", 6000.),
            ]
        );
        let mut recent = st.clone();
        recent.project_order = ProjectOrder::Recent;
        let p = plan_of(&snap, &recent);
        let effect = step(&p, &snap, &recent, row(&p, "group:g-work"), -1, NOW);
        let Some(DropEffect::Ranks { switch, .. }) = effect else {
            panic!("{effect:?}");
        };
        assert_eq!(switch, Some(Switch::Order(ProjectOrder::Recent)));
    }

    /// Filtre actif : les frères cachés gardent leur place dans l'ordre réécrit (C12).
    #[test]
    fn filtered_siblings_keep_their_place() {
        let snap = fixture();
        let mut st = state();
        st.sort_by = SortBy::Recent;
        st.filters.hide_sleeping = true;
        let p = plan_of(&snap, &st);
        assert!(nav::index(&p, "ws:w10").is_none(), "w10 filtrée");
        let w = |id: &str, i: f64| r("workspace", id, NOW - i * 1000.);
        assert_eq!(
            ranks_of(step(&p, &snap, &st, row(&p, "ws:orca"), -1, NOW)),
            [
                w("Zeta", 0.),
                w("w10", 1.),
                w("orca", 2.),
                w("w2", 3.),
                w("gone", 4.)
            ]
        );
        // `Zeta` avant `orca`, `w10` cachée entre les deux : l'ordre visible ne change pas, rien
        // n'est écrit.
        let zeta = ws("Zeta");
        let orca = row(&p, "ws:orca");
        assert_eq!(
            resolve(&p, &snap, &st, &zeta, orca, Zone::Before, NOW),
            None
        );
        // Non adjacent, `[A, H, B]` = `[Zeta, w10, w2]` (`w10` détachée, masquée), `w2` déposée
        // avant `Zeta` : seule `w2` bouge, `w10` garde sa place derrière `Zeta` (`[B, A, H]`, pas
        // `[B, H, A]` comme la fusion d'Orca).
        let mut st = state();
        st.sort_by = SortBy::Recent;
        st.filters.hide_detached = true;
        let p = plan_of(&snap, &st);
        assert!(nav::index(&p, "ws:w10").is_none(), "w10 filtrée");
        let zeta = row(&p, "ws:Zeta");
        let effect = resolve(&p, &snap, &st, &ws("w2"), zeta, Zone::Before, NOW);
        assert_eq!(
            ranks_of(effect),
            [
                w("w2", 0.),
                w("Zeta", 1.),
                w("w10", 2.),
                w("orca", 3.),
                w("gone", 4.)
            ]
        );
    }

    /// Section p-orca de la final I3 : `w2` enfant de `Zeta`, endormie et masquée, donc montrée en
    /// racine (P38) ; `w10` réveillée.
    fn promoted() -> (v1::ProjectSnapshot, SidebarState) {
        let mut snap = fixture();
        link(&mut snap, &[("w2", "Zeta")]);
        let w10 = snap.workspaces.iter_mut().find(|w| w.id == "w10").unwrap();
        w10.live_terminals = 1;
        let mut st = state();
        st.filters.hide_sleeping = true;
        (snap, st)
    }

    /// Cartes racines montrées de p-orca, rangs de `effect` posés et tri passé en manuel.
    fn roots_after(
        mut snap: v1::ProjectSnapshot,
        mut st: SidebarState,
        effect: Option<DropEffect>,
    ) -> Vec<String> {
        for (_, id, v) in ranks_of(effect) {
            let w = snap.workspaces.iter_mut().find(|w| w.id == id).unwrap();
            w.manual_order = Some(v);
        }
        st.sort_by = SortBy::Manual;
        let p = plan_of(&snap, &st);
        children(&p, Some(row(&p, "project:p-orca")), Class::Card)
    }

    /// Final I3, tri manuel : `[S, C, X]` montrés (`C` = `w2` promue), `S` lâchée avant `X` atterrit
    /// entre `C` et `X`, là où est la ligne, même si `P` (`Zeta`, cachée) est entre `S` et `X`.
    #[test]
    fn promoted_child_neighbours_land_on_the_line() {
        let (mut snap, mut st) = promoted();
        for (id, v) in [
            ("w10", 5000.),
            ("Zeta", 4000.),
            ("w2", 3200.),
            ("orca", 3000.),
        ] {
            let w = snap.workspaces.iter_mut().find(|w| w.id == id).unwrap();
            w.manual_order = Some(v);
        }
        st.sort_by = SortBy::Manual;
        let p = plan_of(&snap, &st);
        let shown = children(&p, Some(row(&p, "project:p-orca")), Class::Card);
        assert_eq!(shown, ["ws:w10", "ws:w2", "ws:orca"]);
        let orca = row(&p, "ws:orca");
        let effect = resolve(&p, &snap, &st, &ws("w10"), orca, Zone::Before, NOW);
        // Seule `w10` est rangée, au milieu de `w2` et `orca` ; `w2` garde son rang.
        assert_eq!(ranks_of(effect.clone()), [r("workspace", "w10", 3100.)]);
        assert_eq!(
            roots_after(snap, st, effect),
            ["ws:w2", "ws:w10", "ws:orca"]
        );
    }

    /// Re-relecture, Important 1 : tri manuel, `P` (`Zeta`) cachée avec ses enfants `C2` (`w10`,
    /// cachée, 3300) et `C` (`w2`, montrée en racine, 3200). Une racine sans rapport glissée : seule
    /// elle est rangée ; le filtre levé, `P` garde `[C2, C]` (C12).
    #[test]
    fn promoted_child_rank_untouched_under_manual() {
        let mut snap = fixture();
        link(&mut snap, &[("w2", "Zeta"), ("w10", "Zeta")]);
        for (id, v) in [
            ("Zeta", 4000.),
            ("w10", 3300.),
            ("w2", 3200.),
            ("orca", 3000.),
        ] {
            let w = snap.workspaces.iter_mut().find(|w| w.id == id).unwrap();
            w.manual_order = Some(v);
        }
        let b = snap
            .workspaces
            .iter_mut()
            .find(|w| w.id == "feat-b")
            .unwrap();
        (b.pinned, b.live_terminals, b.manual_order) = (false, 1, Some(2000.));
        let mut st = state();
        st.sort_by = SortBy::Manual;
        st.filters.hide_sleeping = true;
        let p = plan_of(&snap, &st);
        let shown = children(&p, Some(row(&p, "project:p-orca")), Class::Card);
        assert_eq!(shown, ["ws:w2", "ws:orca", "ws:feat-b"]);
        let orca = row(&p, "ws:orca");
        let effect = resolve(&p, &snap, &st, &ws("feat-b"), orca, Zone::Before, NOW);
        assert_eq!(ranks_of(effect.clone()), [r("workspace", "feat-b", 3100.)]);
        assert_eq!(
            roots_after(snap.clone(), st.clone(), effect.clone()),
            ["ws:w2", "ws:feat-b", "ws:orca"]
        );
        for (_, id, v) in ranks_of(effect) {
            let w = snap.workspaces.iter_mut().find(|w| w.id == id).unwrap();
            w.manual_order = Some(v);
        }
        st.filters = Filters::default();
        let p = plan_of(&snap, &st);
        let kids = children(&p, Some(row(&p, "ws:Zeta")), Class::Card);
        assert_eq!(kids, ["ws:w10", "ws:w2"]);
    }

    /// Final I3, hors tri manuel : le tri passe en manuel, `C` (jamais touchée) garde sa place ;
    /// visée elle-même et voisine d'Alt-↑/↓, elle reçoit aussi.
    #[test]
    fn promoted_child_keeps_its_place_on_switch() {
        let (snap, mut st) = promoted();
        st.sort_by = SortBy::Recent;
        let p = plan_of(&snap, &st);
        let shown = children(&p, Some(row(&p, "project:p-orca")), Class::Card);
        assert_eq!(shown, ["ws:w10", "ws:w2", "ws:orca"]);
        let orca = row(&p, "ws:orca");
        let effect = resolve(&p, &snap, &st, &ws("w10"), orca, Zone::After, NOW);
        assert!(matches!(
            effect,
            Some(DropEffect::Ranks {
                switch: Some(Switch::Sort(SortBy::Recent)),
                ..
            })
        ));
        let after = roots_after(snap.clone(), st.clone(), effect);
        assert_eq!(after, ["ws:w2", "ws:orca", "ws:w10"]);
        let up = step(&p, &snap, &st, orca, -1, NOW);
        assert_eq!(
            roots_after(snap.clone(), st.clone(), up),
            ["ws:w10", "ws:orca", "ws:w2"]
        );
        let w2 = row(&p, "ws:w2");
        let effect = resolve(&p, &snap, &st, &ws("w2"), orca, Zone::After, NOW);
        assert_eq!(
            roots_after(snap.clone(), st.clone(), effect),
            ["ws:w10", "ws:orca", "ws:w2"]
        );
        let effect = resolve(&p, &snap, &st, &ws("orca"), w2, Zone::Before, NOW);
        assert_eq!(
            roots_after(snap, st, effect),
            ["ws:w10", "ws:orca", "ws:w2"]
        );
    }

    /// Review Important 2 : « après » un en-tête de groupe déplié, la ligne est au-dessus de son
    /// premier enfant ; on y atterrit, en premier du groupe. Pas pour Alt-↓, qui reste parmi les
    /// frères.
    #[test]
    fn after_open_group_lands_first_inside() {
        let snap = fixture();
        let st = state();
        let p = plan_of(&snap, &st);
        let api = Dragged::Project("p-api".into());
        let work = row(&p, "group:g-work");
        let effect = resolve(&p, &snap, &st, &api, work, Zone::After, NOW);
        let Some(DropEffect::MoveProject { ref group_id, .. }) = effect else {
            panic!("{effect:?}");
        };
        assert_eq!(group_id, "g-work");
        assert_eq!(
            ranks_of(effect),
            [
                r("project", "p-api", 1000.),
                r("group", "g-nested", 2000.),
                r("project", "p-orca", 3000.)
            ]
        );
        // Alt-↓ sur `g-work` : après lui, parmi ses frères.
        assert!(matches!(
            step(&p, &snap, &st, work, 1, NOW),
            Some(DropEffect::Ranks { .. })
        ));
    }

    /// Review Important 2 : « après » une carte aux enfants montrés : en premier de ses enfants.
    #[test]
    fn after_open_parent_card_lands_first_child() {
        let mut snap = fixture();
        link(&mut snap, &[("w10", "w2")]);
        let st = state();
        let p = plan_of(&snap, &st);
        let w2 = row(&p, "ws:w2");
        assert_eq!(p.parent(w2 + 1), Some(w2), "w10 sous w2");
        let effect = resolve(&p, &snap, &st, &ws("Zeta"), w2, Zone::After, NOW);
        assert_eq!(
            effect,
            Some(DropEffect::Parent {
                workspace_id: "Zeta".into(),
                parent_id: "w2".into(),
                // Au-dessus de w10, le premier enfant.
                ranks: vec![rank("ws:Zeta", NOW)],
                switch: None,
            })
        );
    }

    /// Review Important 4 : sous « Récent », passer d'un groupe à l'autre bascule aussi en manuel.
    #[test]
    fn cross_group_move_under_recent_switches() {
        let snap = fixture();
        let mut st = state();
        st.project_order = ProjectOrder::Recent;
        let p = plan_of(&snap, &st);
        let api = Dragged::Project("p-api".into());
        let effect = resolve(
            &p,
            &snap,
            &st,
            &api,
            row(&p, "group:g-work"),
            Zone::Nest,
            NOW,
        );
        let Some(DropEffect::MoveProject { switch, .. }) = effect else {
            panic!("{effect:?}");
        };
        assert_eq!(switch, Some(Switch::Order(ProjectOrder::Recent)));
    }

    /// Ordre « Récent », espaces endormis cachés : l'ordre visible des projets n'est plus l'ordre
    /// connu (activité des seuls espaces montrés).
    fn recent_sleeping() -> SidebarState {
        let mut st = state();
        st.project_order = ProjectOrder::Recent;
        st.filters.hide_sleeping = true;
        st
    }

    /// Clés d'un effet rangées par rang croissant.
    fn by_rank(effect: Option<DropEffect>) -> Vec<String> {
        let mut ranks = ranks_of(effect);
        ranks.sort_by(|a, b| a.2.total_cmp(&b.2));
        ranks.into_iter().map(|(_, id, _)| id).collect()
    }

    /// Re-review 1 : visible `[shared, ext, api, empty]`, connu `[api, shared, ext, empty]`. Les
    /// en-têtes glissés travaillent dans l'ordre visible fusionné à l'ordre connu.
    #[test]
    fn header_drag_under_recent_filter_keeps_visible_order() {
        let snap = fixture();
        let st = recent_sleeping();
        let p = plan_of(&snap, &st);
        let all = known(&snap, &st);
        let projects = |plan: &Plan| -> Vec<String> {
            let root = children(plan, None, Class::Container);
            root.into_iter()
                .filter(|k| k.starts_with("project:"))
                .collect()
        };
        assert_eq!(
            projects(&p),
            [
                "project:p-shared",
                "project:p-ext",
                "project:p-api",
                "project:p-empty"
            ]
        );
        assert_eq!(
            projects(&all),
            [
                "project:p-api",
                "project:p-shared",
                "project:p-ext",
                "project:p-empty"
            ]
        );
        let drag = |id: &str, on: &str, zone| {
            let d = Dragged::Project(id.into());
            resolve(&p, &snap, &st, &d, row(&p, on), zone, NOW)
        };
        // `[B, A, P]` : `empty` avant `api`, `shared` reste en tête.
        let order = [
            "g-folders",
            "g-work",
            "p-shared",
            "p-ext",
            "p-empty",
            "p-api",
        ];
        assert_eq!(
            by_rank(drag("p-empty", "project:p-api", Zone::Before)),
            order
        );
        // Refusé dans l'ordre connu (déjà juste après `api`), accepté dans l'ordre visible.
        let order = [
            "g-folders",
            "g-work",
            "p-ext",
            "p-api",
            "p-shared",
            "p-empty",
        ];
        assert_eq!(
            by_rank(drag("p-shared", "project:p-api", Zone::After)),
            order
        );
    }

    /// Re-review 1 : « après » un groupe déplié dont l'ordre visible diffère de l'ordre connu : on
    /// atterrit sous la ligne, avant le premier enfant visible.
    #[test]
    fn after_open_group_under_recent_filter_lands_under_line() {
        let mut snap = fixture();
        for g in &mut snap.groups {
            if g.id == "g-nested" {
                g.parent_group_id.clear();
            }
        }
        for proj in &mut snap.projects {
            if proj.id == "p-ext" {
                proj.group_id = "g-work".into();
            }
        }
        for w in &mut snap.workspaces {
            if w.id == "ext" {
                (w.live_terminals, w.last_activity_at) = (1, 50);
            }
        }
        let st = recent_sleeping();
        let p = plan_of(&snap, &st);
        let all = known(&snap, &st);
        let kids = |plan: &Plan| {
            let g = nav::index(plan, "group:g-work");
            children(plan, g, Class::Container)
        };
        assert_eq!(kids(&p), ["project:p-ext", "project:p-orca"], "visible");
        assert_eq!(kids(&all), ["project:p-orca", "project:p-ext"], "connu");
        let api = Dragged::Project("p-api".into());
        let work = row(&p, "group:g-work");
        let effect = resolve(&p, &snap, &st, &api, work, Zone::After, NOW);
        assert_eq!(by_rank(effect), ["p-api", "p-ext", "p-orca"]);
    }

    /// Re-review 1 : « après » le dernier projet de la racine, déplié : il atterrit après toute sa
    /// section, et la ligne est peinte sous la dernière ligne de celle-ci.
    #[test]
    fn after_open_project_lands_after_its_section() {
        let mut snap = fixture();
        snap.projects.retain(|p| p.id != "p-empty");
        let st = state();
        let p = plan_of(&snap, &st);
        let shared = row(&p, "project:p-shared");
        assert_eq!(p.parent(shared + 1), Some(shared), "déplié");
        let api = Dragged::Project("p-api".into());
        let effect = resolve(&p, &snap, &st, &api, shared, Zone::After, NOW);
        assert_eq!(
            effect,
            Some(DropEffect::Ranks {
                ranks: vec![rank("project:p-api", 4000.)],
                switch: None,
            })
        );
        let hint = ("project:p-shared".to_owned(), Zone::After);
        let all = |_| true;
        let line = ("ws:same".to_owned(), Zone::After);
        assert_eq!(painted(&p, hint.clone(), all), line);
        // Fin de section hors de la liste visible : au bord bas de l'en-tête ; l'atterrissage ne
        // change pas.
        let end = row(&p, "ws:same");
        assert_eq!(painted(&p, hint.clone(), |i| i != end), hint);
        // Ailleurs, l'indice reste sur sa ligne.
        let hint = ("ws:same".to_owned(), Zone::After);
        assert_eq!(painted(&p, hint.clone(), |_| false), hint);
    }

    #[test]
    fn autoscroll_edges() {
        assert_eq!(autoscroll(0., 400.), -12.);
        assert_eq!(autoscroll(16., 400.), -6.);
        assert_eq!(autoscroll(200., 400.), 0.);
        assert_eq!(autoscroll(384., 400.), 6.);
        assert_eq!(autoscroll(400., 400.), 12.);
    }
}
