//! Planificateur pur : projets, espaces et état de la barre → lignes (tâche 2).
//!
//! Règles reprises d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. ») :
//! `src/shared/sidebar-list/sections/root-project-order.ts:15-40` (rang des projets et des groupes),
//! `src/shared/workspace-view/workspace-row-sort.ts` (tri des espaces),
//! `src/shared/sidebar-list/sorting/smart-sort.ts:105-106` (rang manuel : `manualOrder`, sinon
//! `sortOrder`),
//! `src/renderer/src/components/sidebar/hidden-projects/HiddenProjectsSectionSurface.tsx`
//! (section « Projets masqués (N) ») ; scénarios et format des goldens de
//! `src/renderer/src/components/sidebar/__goldens__/sidebar-list-stamp-order/`.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::Path;

use nyris_protocol::v1;

use super::filters;
use super::state::{Filters, GroupBy, ProjectOrder, SidebarState, SortBy, default_statuses};
use super::text_order::compare_text;

pub struct PlanInput<'a> {
    pub snapshot: &'a v1::ProjectSnapshot,
    pub state: &'a SidebarState,
    /// `""` : hors projet.
    pub active: &'a str,
    pub main_terminals: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderKind {
    Pinned,
    All,
    Group,
    Project,
    Status,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    OutOfProject,
    Header {
        key: String,
        label: String,
        count: usize,
        depth: usize,
        collapsed: bool,
        kind: HeaderKind,
    },
    Workspace {
        id: String,
        depth: usize,
    },
    HiddenProjects {
        count: usize,
        collapsed: bool,
    },
    HiddenProject {
        id: String,
    },
    /// Opération en cours ou en échec (J3c, `pending.rs`).
    Pending {
        op_id: String,
        /// Sorte de l'opération (`"clone"`, `"create"`…) : le texte de son erreur en dépend.
        kind: String,
        project_id: String,
        label: String,
        phase: String,
        percent: Option<u32>,
        error: Option<v1::Error>,
        depth: usize,
    },
    /// « N worktrees masqués » en fin de section d'un projet (`external.rs`), à la profondeur de
    /// ses cartes ; `open` : ses worktrees posés dessous.
    HiddenWorktrees {
        project_id: String,
        count: usize,
        open: bool,
        depth: usize,
    },
    /// Un worktree externe masqué, sous sa ligne.
    HiddenWorktree {
        id: String,
        depth: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Empty {
    NoProjects,
    AllHidden,
    Filtered,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub rows: Vec<Row>,
    pub empty: Option<Empty>,
    /// Espaces disparus (`gone_at`), pour `dump`.
    #[cfg(test)]
    gone: std::collections::BTreeSet<String>,
}

/// Clé de la ligne « Hors projet ».
pub(crate) const OUT_OF_PROJECT: &str = "out";

impl Row {
    pub fn key(&self) -> String {
        match self {
            Row::OutOfProject => OUT_OF_PROJECT.into(),
            Row::Header { key, .. } => key.clone(),
            Row::Workspace { id, .. } => format!("ws:{id}"),
            Row::HiddenProjects { .. } => "hidden".into(),
            Row::HiddenProject { id } => format!("hidden:{id}"),
            Row::Pending { op_id, .. } => format!("op:{op_id}"),
            Row::HiddenWorktrees { project_id, .. } => super::external::key(project_id),
            Row::HiddenWorktree { id, .. } => format!("ext:{id}"),
        }
    }

    fn depth(&self) -> usize {
        match self {
            Row::Header { depth, .. } | Row::Workspace { depth, .. } => *depth,
            Row::HiddenProject { .. } => 1,
            Row::OutOfProject | Row::HiddenProjects { .. } => 0,
            Row::Pending { depth, .. }
            | Row::HiddenWorktrees { depth, .. }
            | Row::HiddenWorktree { depth, .. } => *depth,
        }
    }
}

impl Plan {
    /// Ordre de sélection : `""` pour hors projet, puis les espaces dans l'ordre des lignes.
    pub fn workspaces(&self) -> Vec<&str> {
        self.rows
            .iter()
            .filter_map(|r| match r {
                Row::OutOfProject => Some(""),
                Row::Workspace { id, .. } => Some(id.as_str()),
                _ => None,
            })
            .collect()
    }

    /// Cible de ⌘`n` (1 à 9).
    pub fn jump(&self, n: usize) -> Option<&str> {
        (1..=9)
            .contains(&n)
            .then(|| self.workspaces().get(n - 1).copied())
            .flatten()
    }

    /// Ligne qui englobe la ligne `index` : un en-tête, ou la carte du parent d'un enfant.
    pub fn parent(&self, index: usize) -> Option<usize> {
        let depth = self.rows.get(index)?.depth();
        self.rows[..index].iter().rposition(|r| r.depth() < depth)
    }

    #[cfg(test)]
    pub fn dump(&self) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        let folded = |c: bool| if c { " collapsed" } else { "" };
        for row in &self.rows {
            out += &"  ".repeat(row.depth());
            let _ = match row {
                Row::OutOfProject => write!(out, "OUT"),
                Row::Header {
                    key,
                    label,
                    count,
                    collapsed,
                    ..
                } => write!(
                    out,
                    "HEADER {key} \"{label}\" {count}{}",
                    folded(*collapsed)
                ),
                Row::Workspace { id, .. } => {
                    let gone = if self.gone.contains(id) { " gone" } else { "" };
                    write!(out, "WS {id}{gone}")
                }
                Row::HiddenProjects { count, collapsed } => {
                    write!(out, "HIDDEN {count}{}", folded(*collapsed))
                }
                Row::HiddenProject { id } => write!(out, "PROJECT {id}"),
                Row::Pending { .. } => write!(out, "{}", super::pending::dump(row)),
                Row::HiddenWorktrees {
                    project_id,
                    count,
                    open,
                    ..
                } => {
                    let open = if *open { " open" } else { "" };
                    write!(out, "EXTERNAL {project_id} {count}{open}")
                }
                Row::HiddenWorktree { id, .. } => write!(out, "EXTWS {id}"),
            };
            out.push('\n');
        }
        if let Some(empty) = self.empty {
            let empty = match empty {
                Empty::NoProjects => "no-projects",
                Empty::AllHidden => "all-hidden",
                Empty::Filtered => "filtered",
            };
            let _ = writeln!(out, "EMPTY {empty}");
        }
        out += "jump:";
        for n in 1..=9 {
            if let Some(id) = self.jump(n) {
                let _ = write!(out, " {n}={}", if id.is_empty() { "-" } else { id });
            }
        }
        out.push('\n');
        out
    }
}

/// Nom affiché rogné, sinon nom de base du chemin, sinon identifiant.
pub fn label(ws: &v1::Workspace) -> String {
    let name = ws.display_name.trim();
    if !name.is_empty() {
        return name.into();
    }
    Path::new(&ws.path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&ws.id)
        .into()
}

/// Ordre des espaces selon `sort_by`, puis libellé, puis identifiant.
fn compare_workspaces(
    snap: &v1::ProjectSnapshot,
    sort_by: SortBy,
    a: &v1::Workspace,
    b: &v1::Workspace,
) -> Ordering {
    let rank = |w: &v1::Workspace| {
        w.manual_order
            .or((w.sort_order != 0).then_some(w.sort_order as f64))
    };
    let project = |w: &v1::Workspace| {
        snap.projects
            .iter()
            .find(|p| p.id == w.project_id)
            .map_or("", |p| p.name.as_str())
    };
    match sort_by {
        // Rang décroissant, les sans-rang après.
        SortBy::Manual => match (rank(a), rank(b)) {
            (Some(x), Some(y)) => y.total_cmp(&x),
            (x, y) => y.is_some().cmp(&x.is_some()),
        },
        SortBy::Recent => b.last_activity_at.cmp(&a.last_activity_at),
        SortBy::Name => Ordering::Equal,
        SortBy::Project => compare_text(project(a), project(b)),
    }
    .then_with(|| compare_text(&label(a), &label(b)))
    .then_with(|| a.id.cmp(&b.id))
}

/// Un groupe ou un projet dans l'arbre ; l'index est la place du projet dans `snapshot.projects`.
enum Item<'a> {
    Group(&'a v1::ProjectGroup),
    Project(usize, &'a v1::Project),
}

struct Planner<'a> {
    snap: &'a v1::ProjectSnapshot,
    state: &'a SidebarState,
    /// Filtres en vigueur (`filters::effective`).
    filters: Filters,
    rows: Vec<Row>,
    /// Espaces montrés hors épinglés, par projet et par groupe (espaces de groupe).
    by_project: HashMap<&'a str, Vec<&'a v1::Workspace>>,
    by_group: HashMap<&'a str, Vec<&'a v1::Workspace>>,
    /// Activité la plus récente des espaces montrés (épinglés compris), par projet.
    activity: HashMap<&'a str, i64>,
}

impl<'a> Planner<'a> {
    /// Pose l'en-tête ; vrai s'il est déplié.
    fn header(
        &mut self,
        key: String,
        label: &str,
        count: usize,
        depth: usize,
        kind: HeaderKind,
    ) -> bool {
        let collapsed = self.state.collapsed.contains(&key);
        self.rows.push(Row::Header {
            key,
            label: label.into(),
            count,
            depth,
            collapsed,
            kind,
        });
        !collapsed
    }

    fn workspaces(&mut self, mut list: Vec<&'a v1::Workspace>, depth: usize) {
        list.sort_by(|a, b| compare_workspaces(self.snap, self.state.sort_by, a, b));
        let nested = super::lineage::nest(list, self.snap, &self.state.collapsed);
        self.rows
            .extend(nested.into_iter().map(|(w, level)| Row::Workspace {
                id: w.id.clone(),
                depth: depth + level,
            }));
    }

    /// Pose la section ; vrai si elle est dépliée.
    fn section(
        &mut self,
        key: String,
        label: &str,
        kind: HeaderKind,
        depth: usize,
        list: Vec<&'a v1::Workspace>,
    ) -> bool {
        let open = self.header(key, label, list.len(), depth, kind);
        if open {
            self.workspaces(list, depth + 1);
        }
        open
    }

    fn filtering_projects(&self) -> bool {
        !self.filters.projects.is_empty()
    }

    /// Contenu montré d'un groupe (`None` : racine) : ses espaces de groupe, puis ses sous-groupes
    /// et projets triés. Filtre de projets : un groupe sans rien de montré dessous disparaît.
    fn children(&self, group: Option<&str>) -> (Vec<&'a v1::Workspace>, Vec<Item<'a>>) {
        let snap = self.snap;
        let known = |id: &str| snap.groups.iter().any(|g| g.id == id);
        let inside = |id: &str| group.map_or(!known(id), |g| id == g);
        let mut items: Vec<Item<'a>> = snap
            .groups
            .iter()
            .filter(|g| inside(&g.parent_group_id))
            .filter(|g| {
                if !self.filtering_projects() {
                    return true;
                }
                let (spaces, items) = self.children(Some(&g.id));
                !spaces.is_empty() || !items.is_empty()
            })
            .map(Item::Group)
            .chain(
                snap.projects
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.hidden_at.is_none() && inside(&p.group_id))
                    .filter(|(_, p)| {
                        !self.filtering_projects()
                            || self.filters.projects.contains(&p.id)
                            || self.activity.contains_key(p.id.as_str())
                    })
                    .map(|(i, p)| Item::Project(i, p)),
            )
            .collect();
        items.sort_by(|a, b| self.compare_items(a, b));
        let spaces = group
            .and_then(|g| self.by_group.get(g).cloned())
            .unwrap_or_default();
        (spaces, items)
    }

    /// Rang croissant (groupe sans rang : −∞, projet sans rang : index × 1000), les groupes avant
    /// les projets à rang égal ; `Recent` : groupes par rang, puis projets par activité.
    fn compare_items(&self, a: &Item, b: &Item) -> Ordering {
        let rank = |i: &Item| match i {
            Item::Group(g) => g.rank.unwrap_or(f64::NEG_INFINITY),
            Item::Project(n, p) => p.group_rank.unwrap_or(*n as f64 * 1000.),
        };
        let is_project = |i: &Item| matches!(i, Item::Project(..));
        let activity = |p: &v1::Project| self.activity.get(p.id.as_str()).copied().unwrap_or(0);
        let by_rank = || rank(a).total_cmp(&rank(b));
        match self.state.project_order {
            ProjectOrder::Manual => by_rank().then(is_project(a).cmp(&is_project(b))),
            ProjectOrder::Recent => is_project(a)
                .cmp(&is_project(b))
                .then_with(|| match (a, b) {
                    (Item::Project(_, x), Item::Project(_, y)) => activity(y).cmp(&activity(x)),
                    _ => by_rank(),
                }),
        }
        .then_with(|| match (a, b) {
            (Item::Group(x), Item::Group(y)) => x
                .tab_order
                .cmp(&y.tab_order)
                .then_with(|| compare_text(&x.name, &y.name))
                .then_with(|| x.id.cmp(&y.id)),
            (Item::Project(_, x), Item::Project(_, y)) => {
                compare_text(&x.name, &y.name).then_with(|| x.id.cmp(&y.id))
            }
            _ => Ordering::Equal,
        })
    }

    fn tree(&mut self, group: Option<&str>, depth: usize) {
        let (spaces, items) = self.children(group);
        self.workspaces(spaces, depth);
        for item in items {
            match item {
                Item::Group(g) => {
                    let (spaces, items) = self.children(Some(&g.id));
                    let count = spaces.len() + items.len();
                    let key = format!("group:{}", g.id);
                    if self.header(key, &g.name, count, depth, HeaderKind::Group) {
                        self.tree(Some(&g.id), depth + 1);
                    }
                }
                Item::Project(_, p) => {
                    let list = self.by_project.get(p.id.as_str()).cloned();
                    let key = format!("project:{}", p.id);
                    let list = list.unwrap_or_default();
                    if self.section(key, &p.name, HeaderKind::Project, depth, list) {
                        let snap = self.snap;
                        let rows = super::external::rows(snap, &p.id, self.state, depth + 1);
                        self.rows.extend(rows);
                    }
                }
            }
        }
    }
}

pub fn plan(input: &PlanInput) -> Plan {
    let &PlanInput {
        snapshot: snap,
        state,
        active,
        main_terminals,
    } = input;
    let f = &filters::effective(&state.filters, snap);
    let group_known = |id: &str| snap.groups.iter().any(|g| g.id == id);
    let shown: Vec<&v1::Workspace> = snap
        .workspaces
        .iter()
        .filter(|w| {
            let placed = match snap.projects.iter().find(|p| p.id == w.project_id) {
                Some(p) => p.hidden_at.is_none(),
                None => w.project_id.is_empty() && group_known(&w.group_id),
            };
            let visible = !matches!(
                w.visibility(),
                v1::WorkspaceVisibility::HiddenExternal | v1::WorkspaceVisibility::HiddenScratch
            );
            let main = w.kind == "main";
            let kept = (f.projects.is_empty() || f.projects.contains(&w.project_id))
                && !(f.hide_sleeping
                    && w.live_terminals == 0
                    && !(main && f.except_default_branch))
                && !(f.hide_default_branch && main)
                && !(f.hide_detached && w.detached);
            placed && visible && (kept || w.id == active)
        })
        .collect();

    let mut p = Planner {
        snap,
        state,
        filters: f.clone(),
        rows: Vec::new(),
        by_project: HashMap::new(),
        by_group: HashMap::new(),
        activity: HashMap::new(),
    };
    for &w in &shown {
        if !w.project_id.is_empty() {
            let last = p.activity.entry(&w.project_id).or_default();
            *last = (*last).max(w.last_activity_at);
        }
        if w.pinned {
            continue;
        }
        let owner = if w.project_id.is_empty() {
            &mut p.by_group
        } else {
            &mut p.by_project
        };
        let key = if w.project_id.is_empty() {
            &w.group_id
        } else {
            &w.project_id
        };
        owner.entry(key).or_default().push(w);
    }

    if main_terminals > 0 || active.is_empty() {
        p.rows.push(Row::OutOfProject);
    }
    let (pinned, rest): (Vec<_>, Vec<_>) = shown.iter().copied().partition(|w| w.pinned);
    if !pinned.is_empty() {
        p.section("pinned".into(), "Épinglés", HeaderKind::Pinned, 0, pinned);
    }
    match state.group_by {
        GroupBy::Project => p.tree(None, 0),
        GroupBy::None => {
            p.section("all".into(), "Espaces", HeaderKind::All, 0, rest);
        }
        GroupBy::Status => {
            let statuses = if state.statuses.is_empty() {
                default_statuses()
            } else {
                state.statuses.clone()
            };
            let mut lists = vec![Vec::new(); statuses.len()];
            for w in rest {
                // Statut vide ou inconnu : le premier.
                let i = statuses.iter().position(|s| s.id == w.status).unwrap_or(0);
                lists[i].push(w);
            }
            for (s, list) in statuses.iter().zip(lists) {
                p.section(
                    format!("status:{}", s.id),
                    &s.label,
                    HeaderKind::Status,
                    0,
                    list,
                );
            }
        }
    }

    let mut hidden: Vec<_> = snap
        .projects
        .iter()
        .filter(|p| p.hidden_at.is_some())
        .collect();
    if !hidden.is_empty() {
        hidden.sort_by(|a, b| compare_text(&a.name, &b.name).then_with(|| a.id.cmp(&b.id)));
        let collapsed = state.collapsed.contains("hidden");
        p.rows.push(Row::HiddenProjects {
            count: hidden.len(),
            collapsed,
        });
        if !collapsed {
            p.rows.extend(
                hidden
                    .iter()
                    .map(|h| Row::HiddenProject { id: h.id.clone() }),
            );
        }
    }

    let group_spaces = snap
        .workspaces
        .iter()
        .any(|w| w.project_id.is_empty() && group_known(&w.group_id));
    let filtering = filters::active_count(f) > 0;
    let empty = if snap.projects.is_empty() && !group_spaces {
        Some(Empty::NoProjects)
    } else if !group_spaces && snap.projects.iter().all(|p| p.hidden_at.is_some()) {
        Some(Empty::AllHidden)
    } else if filtering && !snap.projects.is_empty() && shown.is_empty() {
        Some(Empty::Filtered)
    } else {
        None
    };
    #[cfg(test)]
    let gone = shown
        .iter()
        .filter(|w| w.gone_at.is_some())
        .map(|w| w.id.clone())
        .collect();
    let mut plan = Plan {
        rows: p.rows,
        empty,
        #[cfg(test)]
        gone,
    };
    super::pending::insert(&mut plan, &snap.operations);
    plan
}

/// Golden `goldens/{name}.txt`, fins de ligne normalisées (une extraction Windows peut les
/// rendre en CRLF) ; vide s'il manque.
#[cfg(test)]
pub(crate) fn golden(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/sidebar/goldens")
        .join(format!("{name}.txt"));
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .replace("\r\n", "\n")
}

/// Instantané de test : groupes, projets et espaces de la tâche 2 (calqués sur `group-by-repo.txt`
/// d'Orca). Une extraction par projet au chemin de son espace `main`, sauf `p-empty` ; branche =
/// identifiant, sauf HEAD détachée et dossiers.
#[cfg(test)]
pub(crate) fn fixture() -> v1::ProjectSnapshot {
    use v1::WorkspaceVisibility as V;

    let groups = [
        ("g-folders", "Folders", "", None),
        ("g-work", "Work", "", Some(1000.)),
        ("g-nested", "Nested", "g-work", None),
    ]
    .map(|(id, name, parent, rank)| v1::ProjectGroup {
        id: id.into(),
        name: name.into(),
        parent_group_id: parent.into(),
        rank,
        ..Default::default()
    });
    // (identifiant, nom, groupe, rang, masqué, espace `main`)
    let projects = [
        ("p-orca", "orca", "g-work", Some(100.), None, Some("orca")),
        ("p-lab", "lab", "g-nested", None, None, Some("lab")),
        ("p-api", "api", "", Some(500.), None, Some("api")),
        ("p-ext", "ext", "", Some(2000.), None, Some("ext")),
        ("p-shared", "shared", "", Some(3000.), None, Some("same")),
        ("p-empty", "empty", "", None, None, None),
        ("p-old", "old", "", None, Some(1), Some("old")),
    ]
    .map(|(id, name, group, rank, hidden_at, main)| v1::Project {
        id: id.into(),
        name: name.into(),
        kind: "git".into(),
        group_id: group.into(),
        group_rank: rank,
        hidden_at,
        checkouts: main
            .map(|main| v1::Checkout {
                id: format!("c-{name}"),
                path: format!("/r/{main}"),
                ..Default::default()
            })
            .into_iter()
            .collect(),
        ..Default::default()
    });
    // (identifiant, projet ou groupe, genre, épinglé, rang manuel, activité, terminaux vivants)
    let rows = [
        ("orca", "p-orca", "main", false, None, 10, 1),
        ("feat-a", "p-orca", "worktree", true, Some(3000.), 50, 1),
        ("feat-b", "p-orca", "worktree", true, Some(2000.), 70, 0),
        ("Zeta", "p-orca", "worktree", false, None, 90, 0),
        ("w2", "p-orca", "worktree", false, Some(1000.), 20, 2),
        ("w10", "p-orca", "worktree", false, Some(1000.), 30, 0),
        ("gone", "p-orca", "worktree", false, None, 5, 0),
        ("scratch", "p-orca", "worktree", false, None, 1, 0),
        ("ext-hidden", "p-orca", "worktree", false, None, 1, 0),
        ("lab", "p-lab", "main", false, None, 40, 0),
        ("gitlab-mr", "p-lab", "worktree", true, None, 60, 0),
        ("api", "p-api", "main", false, None, 3, 0),
        ("api-y", "p-api", "worktree", false, None, 80, 0),
        ("ext", "p-ext", "main", false, None, 15, 0),
        ("same", "p-shared", "main", false, None, 25, 0),
        ("old", "p-old", "main", false, None, 2, 0),
        ("notes", "g-folders", "folder", false, None, 12, 0),
        ("review", "g-folders", "folder", false, None, 14, 0),
    ];
    let mut workspaces: Vec<v1::Workspace> = rows
        .iter()
        .map(|&(id, owner, kind, pinned, manual_order, last, live)| {
            let folder = kind == "folder";
            let checkout = projects
                .iter()
                .find(|p| p.id == owner)
                .and_then(|p| p.checkouts.first())
                .map_or(String::new(), |c| c.id.clone());
            v1::Workspace {
                id: id.into(),
                project_id: if folder { "" } else { owner }.into(),
                group_id: if folder { owner } else { "" }.into(),
                checkout_id: checkout,
                path: format!("/r/{id}"),
                kind: kind.into(),
                pinned,
                manual_order,
                last_activity_at: last,
                live_terminals: live,
                branch: if folder { "" } else { id }.into(),
                visibility: V::Visible as i32,
                ..Default::default()
            }
        })
        .collect();
    for w in &mut workspaces {
        match w.id.as_str() {
            "w2" => {
                w.status = "in-review".into();
                w.unread = true;
            }
            "w10" => {
                w.detached = true;
                w.branch.clear();
            }
            "gone" => w.gone_at = Some(1),
            "scratch" => w.visibility = V::HiddenScratch as i32,
            "ext-hidden" => w.visibility = V::HiddenExternal as i32,
            "api-y" => w.status = "in-progress".into(),
            _ => {}
        }
    }
    v1::ProjectSnapshot {
        revision: 1,
        groups: groups.into(),
        projects: projects.into(),
        workspaces,
        active_workspace_id: "w2".into(),
        operations: Vec::new(),
    }
}

/// Chaque espace d'instance `i-<id>`, puis `(enfant, parent)` liés (lignée, tâche 5).
#[cfg(test)]
pub(crate) fn link(snap: &mut v1::ProjectSnapshot, links: &[(&str, &str)]) {
    for w in &mut snap.workspaces {
        w.instance_id = format!("i-{}", w.id);
    }
    for (child, parent) in links {
        let w = snap.workspaces.iter_mut().find(|w| w.id == *child).unwrap();
        w.parent_id = (*parent).into();
        w.parent_instance_id = format!("i-{parent}");
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::sidebar::state::{GroupBy, ProjectOrder, SidebarDoc, SortBy, Status};

    /// Scénario → ligne `jump` attendue (le plan de la tâche 2 la donne ; un golden régénéré ne
    /// peut pas la changer en silence).
    const SCENARIOS: &[(&str, &str)] = &[
        (
            "group-by-project",
            "1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=api 8=api-y 9=lab",
        ),
        (
            "sort-recent",
            "1=- 2=feat-b 3=gitlab-mr 4=feat-a 5=review 6=notes 7=api-y 8=api 9=lab",
        ),
        (
            "sort-name",
            "1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=api 8=api-y 9=lab",
        ),
        (
            "sort-project",
            "1=- 2=gitlab-mr 3=feat-a 4=feat-b 5=notes 6=review 7=api 8=api-y 9=lab",
        ),
        (
            "project-order-recent",
            "1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=lab 8=w2 9=w10",
        ),
        ("collapsed", "1=- 2=notes 3=review 4=ext 5=same"),
        (
            "group-by-none",
            "1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=w2 6=w10 7=api 8=api-y 9=ext",
        ),
        (
            "group-by-status",
            "1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=w10 6=api 7=ext 8=gone 9=lab",
        ),
        (
            "hide-sleeping",
            "1=- 2=feat-a 3=api 4=lab 5=w2 6=orca 7=ext 8=same",
        ),
        ("hide-sleeping-all", "1=- 2=feat-a 3=w2 4=orca"),
        (
            "hide-default-branch",
            "1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=api-y 8=w2 9=w10",
        ),
        (
            "hide-detached",
            "1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=api 8=api-y 9=lab",
        ),
        (
            "project-filter",
            "1=- 2=feat-a 3=feat-b 4=w2 5=w10 6=gone 7=orca 8=Zeta",
        ),
        ("filtered-empty", "1=-"),
        ("no-projects", "1=-"),
        ("all-hidden", "1=-"),
        (
            "name-order",
            "1=angstrom 2=ångström 3=Eclair 4=eclair 5=éclair 6=W2 7=w2 8=w10 9=zebra",
        ),
        (
            "status-override",
            "1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=w2 6=w10 7=api 8=api-y 9=ext",
        ),
        (
            "lineage",
            "1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=api 8=api-y 9=lab",
        ),
        (
            "lineage-collapsed",
            "1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=api 8=api-y 9=lab",
        ),
        (
            "lineage-pinned",
            "1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=api 8=api-y 9=lab",
        ),
        (
            "lineage-status",
            "1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=w10 6=api 7=ext 8=gone 9=lab",
        ),
        (
            "external",
            "1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=api 8=api-y 9=lab",
        ),
        (
            "external-open",
            "1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=api 8=api-y 9=lab",
        ),
        (
            "external-kept",
            "1=- 2=feat-a 3=feat-b 4=gitlab-mr 5=notes 6=review 7=api 8=api-y 9=lab",
        ),
    ];

    fn state() -> SidebarState {
        SidebarDoc::default().resolve()
    }

    /// Un projet dont les espaces portent les noms de `name_order_matches_orca` (identifiant =
    /// nom affiché, chemin sans rapport).
    fn names_snapshot() -> v1::ProjectSnapshot {
        let names = [
            "zebra",
            "w10",
            "w2",
            "W2",
            "éclair",
            "eclair",
            "Eclair",
            "ångström",
            "angstrom",
        ];
        v1::ProjectSnapshot {
            projects: vec![v1::Project {
                id: "p-names".into(),
                name: "names".into(),
                ..Default::default()
            }],
            workspaces: names
                .iter()
                .enumerate()
                .map(|(i, name)| v1::Workspace {
                    id: (*name).into(),
                    project_id: "p-names".into(),
                    path: format!("/r/x{i}"),
                    display_name: (*name).into(),
                    kind: "worktree".into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    fn scenario(name: &str) -> Plan {
        let mut snapshot = fixture();
        let mut s = state();
        let (mut active, mut main_terminals) = ("w2", 1);
        match name {
            "group-by-project" => {}
            "sort-recent" => s.sort_by = SortBy::Recent,
            "sort-name" => s.sort_by = SortBy::Name,
            "sort-project" => s.sort_by = SortBy::Project,
            "project-order-recent" => s.project_order = ProjectOrder::Recent,
            "collapsed" => {
                s.collapsed = ["pinned", "group:g-work", "project:p-api"]
                    .map(String::from)
                    .into()
            }
            "group-by-none" => s.group_by = GroupBy::None,
            "group-by-status" => s.group_by = GroupBy::Status,
            "hide-sleeping" => s.filters.hide_sleeping = true,
            "hide-sleeping-all" => {
                s.filters.hide_sleeping = true;
                s.filters.except_default_branch = false;
            }
            "hide-default-branch" => s.filters.hide_default_branch = true,
            "hide-detached" => s.filters.hide_detached = true,
            "project-filter" => s.filters.projects = vec!["p-orca".into()],
            "filtered-empty" => {
                s.filters.projects = vec!["p-empty".into()];
                active = "";
            }
            "no-projects" => {
                snapshot = v1::ProjectSnapshot::default();
                active = "";
                main_terminals = 0;
            }
            "all-hidden" => {
                snapshot.groups.clear();
                snapshot.projects.retain(|p| p.id == "p-old");
                snapshot.workspaces.retain(|w| w.project_id == "p-old");
                active = "";
            }
            "name-order" => {
                snapshot = names_snapshot();
                s.group_by = GroupBy::None;
                s.sort_by = SortBy::Name;
                active = "angstrom";
                main_terminals = 0;
            }
            "status-override" => {
                s.group_by = GroupBy::Status;
                s.statuses = [("doing", "Doing"), ("done", "Done")]
                    .map(|(id, label)| Status {
                        id: id.into(),
                        label: label.into(),
                        color: "#8a9099".into(),
                    })
                    .into();
            }
            "lineage" => link(&mut snapshot, &[("w10", "w2"), ("Zeta", "w10")]),
            "lineage-collapsed" => {
                link(&mut snapshot, &[("w10", "w2"), ("Zeta", "w10")]);
                s.collapsed = ["children:w2".to_owned()].into();
            }
            "lineage-pinned" => link(&mut snapshot, &[("feat-b", "feat-a"), ("w10", "feat-a")]),
            "lineage-status" => {
                link(&mut snapshot, &[("w10", "w2")]);
                s.group_by = GroupBy::Status;
            }
            "external" => {}
            "external-open" => s.expanded = ["external:p-orca".to_owned()].into(),
            "external-kept" => s.kept_hidden = ["/r/ext-hidden".to_owned()].into(),
            _ => unreachable!("{name}"),
        }
        plan(&PlanInput {
            snapshot: &snapshot,
            state: &s,
            active,
            main_terminals,
        })
    }

    fn plan_with(s: &SidebarState, active: &str, main_terminals: usize) -> Plan {
        plan(&PlanInput {
            snapshot: &fixture(),
            state: s,
            active,
            main_terminals,
        })
    }

    /// Identifiants des espaces sous l'en-tête `key`, à tout niveau.
    fn under(p: &Plan, key: &str) -> Vec<String> {
        let at = p.rows.iter().position(|r| r.key() == key).unwrap();
        let depth = match &p.rows[at] {
            Row::Header { depth, .. } => *depth,
            _ => unreachable!(),
        };
        p.rows[at + 1..]
            .iter()
            .take_while(|r| !matches!(r, Row::Header { depth: d, .. } if *d <= depth))
            .take_while(|r| !matches!(r, Row::HiddenProjects { .. }))
            .filter_map(|r| match r {
                Row::Workspace { id, .. } => Some(id.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn goldens_match() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/sidebar/goldens");
        let update = std::env::var("NYRIS_UPDATE_GOLDENS").is_ok_and(|v| v == "1");
        let mut failures = Vec::new();
        for (name, jump) in SCENARIOS {
            let dump = scenario(name).dump();
            let want_jump = format!("jump: {jump}");
            if dump.lines().last() != Some(want_jump.as_str()) {
                failures.push(format!("{name} : {want_jump} attendu"));
            }
            let path = dir.join(format!("{name}.txt"));
            if update {
                std::fs::write(&path, &dump).unwrap();
                continue;
            }
            let want = golden(name);
            if want != dump {
                failures.push(format!("{name}.txt\n--- attendu\n{want}--- obtenu\n{dump}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    /// Statut retiré du réglage (`w2` en revue, `api-y` en cours) : l'espace va sous le premier ;
    /// pas d'en-tête pour le statut disparu.
    #[test]
    fn removed_status_counts_as_first() {
        let p = scenario("status-override");
        let doing = under(&p, "status:doing");
        assert!(doing.iter().any(|w| w == "w2"), "{doing:?}");
        assert!(doing.iter().any(|w| w == "api-y"), "{doing:?}");
        let headers: Vec<String> = p
            .rows
            .iter()
            .filter(|r| {
                matches!(
                    r,
                    Row::Header {
                        kind: HeaderKind::Status,
                        ..
                    }
                )
            })
            .map(|r| r.key())
            .collect();
        assert_eq!(headers, ["status:doing", "status:done"]);
    }

    /// Lignes consécutives `block` dans le dump du scénario `name`.
    fn has_block(name: &str, block: &[&str]) {
        let dump = scenario(name).dump();
        let lines: Vec<&str> = dump.lines().collect();
        assert!(
            lines.windows(block.len()).any(|w| w == block),
            "{name} : {block:#?}\n{dump}"
        );
    }

    /// Lignée par section : enfant sous son parent, repli, épinglés, statuts (tâche 5).
    #[test]
    fn lineage_blocks() {
        has_block(
            "lineage",
            &[
                r#"  HEADER project:p-orca "orca" 5"#,
                "    WS w2",
                "      WS w10",
                "        WS Zeta",
                "    WS gone gone",
                "    WS orca",
            ],
        );
        has_block(
            "lineage-collapsed",
            &[
                r#"  HEADER project:p-orca "orca" 5"#,
                "    WS w2",
                "    WS gone gone",
                "    WS orca",
            ],
        );
        has_block(
            "lineage-pinned",
            &[
                r#"HEADER pinned "Épinglés" 3"#,
                "  WS feat-a",
                "    WS feat-b",
                "  WS gitlab-mr",
            ],
        );
        has_block(
            "lineage-pinned",
            &[
                r#"  HEADER project:p-orca "orca" 5"#,
                "    WS w2",
                "    WS w10",
            ],
        );
        assert_eq!(
            scenario("lineage-status").dump(),
            scenario("group-by-status").dump()
        );
    }

    /// Ligne « N worktrees masqués » en fin de section de `p-orca` (tâche 6) : fermée par défaut,
    /// ouverte par `expanded`, absente si son seul worktree est gardé masqué.
    #[test]
    fn external_blocks() {
        has_block("external", &["    WS Zeta", "    EXTERNAL p-orca 1"]);
        has_block(
            "external-open",
            &[
                "    WS Zeta",
                "    EXTERNAL p-orca 1 open",
                "      EXTWS ext-hidden",
                r#"HEADER project:p-ext "ext" 1"#,
            ],
        );
        let reference = scenario("group-by-project").dump();
        assert_eq!(scenario("external").dump(), reference);
        let without: String = reference
            .lines()
            .filter(|l| l.trim() != "EXTERNAL p-orca 1")
            .map(|l| format!("{l}\n"))
            .collect();
        assert_ne!(without, reference);
        assert_eq!(scenario("external-kept").dump(), without);
        // Hors de `workspaces()` : ⌘n et le compte de l'en-tête ne changent pas.
        let open = scenario("external-open");
        assert!(!open.workspaces().contains(&"ext-hidden"));
        let at = |key: &str| open.rows.iter().position(|r| r.key() == key).unwrap();
        let line = open.parent(at("ext:ext-hidden")).unwrap();
        assert_eq!(open.rows[line].key(), "external:p-orca");
        assert_eq!(
            open.rows[open.parent(line).unwrap()].key(),
            "project:p-orca"
        );
    }

    /// Regroupé par statut ou sans regroupement : aucune ligne `EXTERNAL`.
    #[test]
    fn external_line_only_by_project() {
        for name in ["group-by-status", "group-by-none"] {
            let dump = scenario(name).dump();
            assert!(!dump.contains("EXTERNAL"), "{name}\n{dump}");
        }
    }

    #[test]
    fn external_hidden_when_project_collapsed() {
        let mut s = state();
        s.expanded = ["external:p-orca".to_owned()].into();
        s.collapsed = ["project:p-orca".to_owned()].into();
        let dump = plan_with(&s, "w2", 1).dump();
        assert!(
            !dump.contains("EXTERNAL") && !dump.contains("EXTWS"),
            "{dump}"
        );
    }

    /// Une carte n'a jamais plus de niveaux de lignée que de profondeur (`view.rs` retire
    /// `depth - level` pas des en-têtes), quelles que soient les lignes posées autour d'elle.
    #[test]
    fn lineage_level_within_depth() {
        for (name, _) in SCENARIOS {
            let p = scenario(name);
            for (i, row) in p.rows.iter().enumerate() {
                if let Row::Workspace { id, depth } = row {
                    let level = crate::sidebar::lineage::level(&p, i);
                    assert!(level <= *depth, "{name} : {id} niveau {level} > {depth}");
                }
            }
        }
    }

    /// Faits du plan que la ligne `jump` ne couvre pas.
    #[test]
    fn golden_facts() {
        let has = |name: &str, line: &str| {
            let dump = scenario(name).dump();
            assert!(dump.lines().any(|l| l == line), "{name} : {line:?}\n{dump}");
        };
        has("group-by-none", r#"HEADER all "Espaces" 12"#);
        has("group-by-status", r#"HEADER status:todo "À faire" 10"#);
        has(
            "group-by-status",
            r#"HEADER status:in-progress "En cours" 1"#,
        );
        has("group-by-status", r#"HEADER status:in-review "En revue" 1"#);
        has("group-by-status", r#"HEADER status:completed "Terminé" 0"#);
        has("hide-sleeping", r#"HEADER group:g-folders "Folders" 0"#);
        has("project-filter", r#"HEADER group:g-work "Work" 1"#);
        has("filtered-empty", "EMPTY filtered");
        has("no-projects", "OUT");
        has("no-projects", "EMPTY no-projects");
        has("all-hidden", "HIDDEN 1");
        has("all-hidden", "EMPTY all-hidden");
        has("status-override", r#"HEADER status:doing "Doing" 12"#);
        has("status-override", r#"HEADER status:done "Done" 0"#);

        let status = scenario("group-by-status");
        assert_eq!(under(&status, "status:in-progress"), ["api-y"]);
        assert_eq!(under(&status, "status:in-review"), ["w2"]);

        let orca = |name| under(&scenario(name), "project:p-orca");
        assert_eq!(orca("sort-recent"), ["Zeta", "w10", "w2", "orca", "gone"]);
        assert_eq!(orca("sort-name"), ["gone", "orca", "w2", "w10", "Zeta"]);
        assert_eq!(orca("hide-detached"), ["w2", "gone", "orca", "Zeta"]);

        let filter = scenario("project-filter").dump();
        assert!(!filter.contains("g-nested") && !filter.contains("g-folders"));

        let roots: Vec<_> = scenario("project-order-recent")
            .rows
            .into_iter()
            .filter_map(|r| match r {
                Row::Header {
                    depth: 0,
                    label,
                    kind: HeaderKind::Group | HeaderKind::Project,
                    ..
                } => Some(label),
                _ => None,
            })
            .collect();
        assert_eq!(roots, ["Folders", "Work", "api", "shared", "ext", "empty"]);

        let collapsed = scenario("collapsed");
        let mut folded = 0;
        for (i, row) in collapsed.rows.iter().enumerate() {
            if let Row::Header {
                collapsed: true,
                depth,
                ..
            } = row
            {
                folded += 1;
                let next = collapsed.rows.get(i + 1);
                assert!(next.is_none_or(|n| !matches!(n, Row::Workspace { depth: d, .. } | Row::Header { depth: d, .. } if d > depth)));
            }
        }
        assert_eq!(folded, 3);
    }

    #[test]
    fn out_of_project_only_when_needed() {
        let p = plan_with(&state(), "w2", 0);
        assert!(!p.rows.contains(&Row::OutOfProject));
        assert_eq!(p.jump(1), Some("feat-a"));
        assert!(plan_with(&state(), "w2", 1).rows[0] == Row::OutOfProject);
        assert!(plan_with(&state(), "", 0).rows[0] == Row::OutOfProject);
    }

    #[test]
    fn active_survives_filters() {
        let mut s = state();
        s.filters.hide_sleeping = true;
        s.filters.hide_default_branch = true;
        let p = plan_with(&s, "Zeta", 1);
        assert!(p.dump().lines().any(|l| l.trim() == "WS Zeta"));
        assert!(!plan_with(&s, "w2", 1).workspaces().contains(&"Zeta"));
    }

    /// P38 : le parent masqué par un filtre (en veille), son enfant remonte en racine, au niveau
    /// de ses frères.
    #[test]
    fn filtered_parent_leaves_child_as_root() {
        let mut snap = fixture();
        link(&mut snap, &[("w2", "Zeta")]);
        let mut s = state();
        let depth = |p: &Plan, id: &str| {
            p.rows.iter().find_map(|r| match r {
                Row::Workspace { id: w, depth } if w == id => Some(*depth),
                _ => None,
            })
        };
        let at = |s: &SidebarState| {
            plan(&PlanInput {
                snapshot: &snap,
                state: s,
                active: "feat-a",
                main_terminals: 1,
            })
        };
        let p = at(&s);
        assert_eq!(depth(&p, "w2"), depth(&p, "Zeta").map(|d| d + 1));
        s.filters.hide_sleeping = true;
        let p = at(&s);
        assert_eq!(depth(&p, "Zeta"), None);
        assert!(depth(&p, "w2").is_some());
        assert_eq!(depth(&p, "w2"), depth(&p, "orca"));
    }

    /// Filtre de projets fait seulement d'identifiants partis : aucun filtre, tout est montré, pas
    /// d'état vide « filtré ».
    #[test]
    fn stale_only_project_filter_shows_everything() {
        let snap = fixture();
        let at = |s: &SidebarState| {
            plan(&PlanInput {
                snapshot: &snap,
                state: s,
                active: "feat-a",
                main_terminals: 1,
            })
        };
        let mut s = state();
        let all = at(&s);
        s.filters.projects = vec!["p-gone".into()];
        let stale = at(&s);
        assert_eq!(stale.rows, all.rows);
        assert_eq!(stale.empty, None);
    }

    /// Des espaces filtrés existent sous des en-têtes repliés : pas d'état vide « filtré ».
    #[test]
    fn collapsed_matches_are_not_filtered_empty() {
        let mut s = state();
        s.filters.projects = vec!["p-orca".into()];
        s.collapsed = ["pinned", "group:g-work"].map(String::from).into();
        let p = plan_with(&s, "", 0);
        assert!(!p.rows.iter().any(|r| matches!(r, Row::Workspace { .. })));
        assert_eq!(p.empty, None);
    }

    #[test]
    fn jump_skips_headers() {
        let p = scenario("group-by-project");
        assert_eq!(p.jump(1), Some(""));
        assert_eq!(p.jump(2), Some("feat-a"));
        assert_eq!(p.jump(0), None);
        assert_eq!(p.jump(10), None);
        assert_eq!(p.workspaces().len(), 16);
    }

    #[test]
    fn parent_of_nested_row() {
        let p = scenario("group-by-project");
        let at = |key: &str| p.rows.iter().position(|r| r.key() == key).unwrap();
        let lab = p.parent(at("ws:lab")).unwrap();
        assert_eq!(p.rows[lab].key(), "project:p-lab");
        assert!(matches!(
            p.rows[lab],
            Row::Header {
                kind: HeaderKind::Project,
                ..
            }
        ));
        let nested = p.parent(lab).unwrap();
        assert_eq!(p.rows[nested].key(), "group:g-nested");
        assert!(matches!(
            p.rows[nested],
            Row::Header {
                kind: HeaderKind::Group,
                ..
            }
        ));
        assert_eq!(
            p.rows[p.parent(at("hidden:p-old")).unwrap()].key(),
            "hidden"
        );
        assert_eq!(p.parent(at("out")), None);
        assert_eq!(p.parent(at("pinned")), None);
    }

    #[test]
    fn label_falls_back() {
        let mut ws = v1::Workspace {
            id: "id".into(),
            path: "/r/base".into(),
            display_name: "  Nom  ".into(),
            ..Default::default()
        };
        assert_eq!(label(&ws), "Nom");
        ws.display_name = " ".into();
        assert_eq!(label(&ws), "base");
        ws.path.clear();
        assert_eq!(label(&ws), "id");
    }
}
