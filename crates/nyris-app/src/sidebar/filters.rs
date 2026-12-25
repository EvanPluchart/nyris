//! Filtres de la barre (bouton à côté de ⋯) : projets (choix multiple), espaces en veille sauf la
//! branche par défaut, branche par défaut, HEAD détachée. Chaque case pose `filters` dans
//! `ui.sidebar` ; le plan (`plan.rs`) les applique, l'espace affiché toujours gardé.

use gpui::{App, Entity};
use nyris_protocol::v1;

use super::model::ProjectsModel;
use super::state::{Filters, SidebarDoc};
use super::text_order::compare_text;

/// Filtres en vigueur : la liste de projets réduite à ceux encore montrés (ni oubliés ni masqués).
/// Le plan et le compte du bouton lisent ceux-là.
pub(crate) fn effective(f: &Filters, snap: &v1::ProjectSnapshot) -> Filters {
    let shown = |id: &&String| {
        snap.projects
            .iter()
            .any(|p| &p.id == *id && p.hidden_at.is_none())
    };
    Filters {
        projects: f.projects.iter().filter(shown).cloned().collect(),
        ..f.clone()
    }
}

/// Filtres actifs (de `effective`) : la liste de projets compte un, « Sauf la branche par défaut »
/// rien. Le plan en tire aussi son état vide « filtré ».
pub(crate) fn active_count(f: &Filters) -> usize {
    [
        !f.projects.is_empty(),
        f.hide_sleeping,
        f.hide_default_branch,
        f.hide_detached,
    ]
    .into_iter()
    .filter(|on| *on)
    .count()
}

/// Projet `id` retiré de la liste de projets du filtre ; absent : rien.
pub(crate) fn forget(doc: &mut SidebarDoc, id: &str) {
    let mut f = doc.resolve().filters;
    if f.projects.iter().any(|p| p == id) {
        f.projects.retain(|p| p != id);
        doc.set("filters", Some(f));
    }
}

/// « Effacer les filtres » : la clé retirée, tous à leur défaut.
pub(crate) fn clear(model: &Entity<ProjectsModel>, cx: &mut App) {
    model.update(cx, |m, cx| {
        m.update_doc(cx, |d| d.set::<Filters>("filters", None))
    });
}

/// Entrée du popover.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    /// Case d'un projet visible : `(id, nom)`.
    Project(String, String),
    HideSleeping,
    ExceptDefault,
    HideDefault,
    HideDetached,
    Clear,
}

/// Entrées dans l'ordre : un projet visible par case (par nom), puis les filtres fixes.
pub(crate) fn entries(snap: Option<&v1::ProjectSnapshot>) -> Vec<Entry> {
    let mut projects: Vec<&v1::Project> = snap
        .into_iter()
        .flat_map(|s| &s.projects)
        .filter(|p| p.hidden_at.is_none())
        .collect();
    projects.sort_by(|a, b| compare_text(&a.name, &b.name));
    projects
        .into_iter()
        .map(|p| Entry::Project(p.id.clone(), p.name.clone()))
        .chain([
            Entry::HideSleeping,
            Entry::ExceptDefault,
            Entry::HideDefault,
            Entry::HideDetached,
            Entry::Clear,
        ])
        .collect()
}

impl Entry {
    pub(crate) fn label(&self) -> &str {
        match self {
            Entry::Project(_, name) => name,
            Entry::HideSleeping => "Masquer les espaces en veille",
            Entry::ExceptDefault => "Sauf la branche par défaut",
            Entry::HideDefault => "Masquer la branche par défaut",
            Entry::HideDetached => "Masquer les HEAD détachées",
            Entry::Clear => "Effacer les filtres",
        }
    }

    /// Sélecteur de test (`sidebar-filter-<id>`).
    pub(crate) fn id(&self) -> String {
        match self {
            Entry::Project(id, _) => format!("project-{id}"),
            Entry::HideSleeping => "hide-sleeping".into(),
            Entry::ExceptDefault => "except-default".into(),
            Entry::HideDefault => "hide-default".into(),
            Entry::HideDetached => "hide-detached".into(),
            Entry::Clear => "clear".into(),
        }
    }

    /// Case cochée (`Clear` : jamais).
    pub(crate) fn checked(&self, f: &Filters) -> bool {
        match self {
            Entry::Project(id, _) => f.projects.contains(id),
            Entry::HideSleeping => f.hide_sleeping,
            Entry::ExceptDefault => f.except_default_branch,
            Entry::HideDefault => f.hide_default_branch,
            Entry::HideDetached => f.hide_detached,
            Entry::Clear => false,
        }
    }

    /// « Sauf la branche par défaut » ne vaut que sous « Masquer les espaces en veille ».
    pub(crate) fn disabled(&self, f: &Filters) -> bool {
        *self == Entry::ExceptDefault && !f.hide_sleeping
    }

    /// Filtres après un clic ; `None` : la clé retirée (`Clear`).
    pub(crate) fn apply(&self, f: &Filters) -> Option<Filters> {
        let mut f = f.clone();
        match self {
            Entry::Project(id, _) if f.projects.contains(id) => f.projects.retain(|p| p != id),
            Entry::Project(id, _) => f.projects.push(id.clone()),
            Entry::HideSleeping => f.hide_sleeping = !f.hide_sleeping,
            Entry::ExceptDefault => f.except_default_branch = !f.except_default_branch,
            Entry::HideDefault => f.hide_default_branch = !f.hide_default_branch,
            Entry::HideDetached => f.hide_detached = !f.hide_detached,
            Entry::Clear => return None,
        }
        Some(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_projects_once() {
        let f = Filters {
            projects: vec!["p-api".into(), "p-orca".into()],
            hide_sleeping: true,
            ..Filters::default()
        };
        assert_eq!(active_count(&f), 2);
        assert_eq!(active_count(&Filters::default()), 0);
    }

    #[test]
    fn except_default_branch_not_counted() {
        let mut f = Filters {
            hide_detached: true,
            ..Filters::default()
        };
        assert_eq!(active_count(&f), 1);
        f.except_default_branch = !f.except_default_branch;
        assert_eq!(active_count(&f), 1);
    }

    /// Barre fermée, « Filtrer la barre… » depuis la palette : la barre rouvre, le popover aussi,
    /// focus sur sa première case, `api` (Espace la coche). « Effacer les filtres » : tous à leur
    /// défaut.
    #[gpui::test]
    fn palette_opens_filters_then_clears(cx: &mut gpui::TestAppContext) {
        use gpui::{KeyUpEvent, Keystroke};

        let (shell, cx) = crate::shell::tests::setup(cx, "[]");
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| {
            m.set_snapshot(super::super::plan::fixture(), cx)
        });
        shell.update(cx, |s, cx| {
            s.sidebar_open = false;
            cx.notify()
        });
        let frame = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        };
        frame(cx);
        cx.dispatch_action(crate::commands::OpenPalette);
        frame(cx);
        cx.simulate_input("filtrer la barre");
        frame(cx);
        cx.simulate_keystrokes("enter");
        frame(cx);
        assert!(shell.read_with(cx, |s, _| s.sidebar_open));
        assert!(cx.debug_bounds("sidebar-filter-popover").is_some());
        cx.simulate_keystrokes("space");
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("space").unwrap(),
        });
        frame(cx);
        let filters =
            |cx: &mut gpui::VisualTestContext| projects.read_with(cx, |m, _| m.state().filters);
        assert_eq!(filters(cx).projects, vec!["p-api".to_owned()]);
        cx.dispatch_action(crate::commands::ClearFilters);
        frame(cx);
        assert_eq!(filters(cx), Filters::default());
    }

    /// Projet oublié ou masqué gardé dans `filters.projects` : ni compté ni filtrant.
    #[test]
    fn stale_projects_not_counted() {
        let snap = super::super::plan::fixture();
        let f = Filters {
            projects: vec!["p-old".into(), "p-gone".into()],
            ..Filters::default()
        };
        assert_eq!(active_count(&effective(&f, &snap)), 0);
        let f = Filters {
            projects: vec!["p-old".into(), "p-api".into()],
            ..f
        };
        assert_eq!(effective(&f, &snap).projects, vec!["p-api".to_owned()]);
    }

    /// Cases de projets par nom (`compare_text`), pas dans l'ordre de l'instantané.
    #[test]
    fn project_entries_sorted_by_name() {
        let snap = super::super::plan::fixture();
        let names: Vec<String> = entries(Some(&snap))
            .iter()
            .filter(|e| matches!(e, Entry::Project(..)))
            .map(|e| e.label().to_owned())
            .collect();
        assert_eq!(names, ["api", "empty", "ext", "lab", "orca", "shared"]);
    }

    /// Une case basculée deux fois revient ; « Effacer » retire la clé.
    #[test]
    fn entries_toggle_and_clear() {
        let snap = super::super::plan::fixture();
        let all = entries(Some(&snap));
        assert!(!all.iter().any(|e| e.id() == "project-p-old"), "masqué");
        let f = Filters::default();
        for e in &all {
            match e.apply(&f) {
                Some(once) => {
                    assert_ne!(once, f, "{e:?}");
                    assert_eq!(e.apply(&once), Some(f.clone()), "{e:?}");
                }
                None => assert_eq!(*e, Entry::Clear),
            }
        }
    }
}
