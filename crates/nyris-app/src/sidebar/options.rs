//! Options de la barre (⋯ de l'en-tête « PROJETS ») : regroupement, tri, ordre des projets, style
//! et affichage des cartes. Chaque choix pose sa clé de `ui.sidebar`.

use super::state::{CardStyle, GroupBy, ProjectOrder, SidebarDoc, SidebarState, SortBy};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opt {
    Group(GroupBy),
    Sort(SortBy),
    Order(ProjectOrder),
    Cards(CardStyle),
    Branch,
    Note,
    Status,
    Children,
}

/// Sections du popover, dans l'ordre ; chaque entrée y a sa place fixe (son focus, `ALL`).
const SECTIONS: [(&str, &[Opt]); 5] = [
    (
        "Regrouper par",
        &[
            Opt::Group(GroupBy::Project),
            Opt::Group(GroupBy::Status),
            Opt::Group(GroupBy::None),
        ],
    ),
    (
        "Trier par",
        &[
            Opt::Sort(SortBy::Manual),
            Opt::Sort(SortBy::Recent),
            Opt::Sort(SortBy::Name),
            Opt::Sort(SortBy::Project),
        ],
    ),
    (
        "Ordre des projets",
        &[
            Opt::Order(ProjectOrder::Manual),
            Opt::Order(ProjectOrder::Recent),
        ],
    ),
    (
        "Cartes",
        &[Opt::Cards(CardStyle::V2), Opt::Cards(CardStyle::Compact)],
    ),
    (
        "Affichage des cartes",
        &[Opt::Branch, Opt::Note, Opt::Status, Opt::Children],
    ),
];

/// Toutes les entrées, montrées ou non.
pub fn all() -> impl Iterator<Item = Opt> {
    SECTIONS.iter().flat_map(|(_, opts)| opts.iter().copied())
}

/// Sections montrées : « Ordre des projets » seulement regroupé par projet.
pub fn sections(state: &SidebarState) -> impl Iterator<Item = (&'static str, &'static [Opt])> {
    let by_project = state.group_by == GroupBy::Project;
    SECTIONS
        .into_iter()
        .filter(move |(title, _)| by_project || *title != "Ordre des projets")
}

impl Opt {
    pub fn label(self) -> &'static str {
        match self {
            Opt::Group(GroupBy::Project) | Opt::Sort(SortBy::Project) => "Projet",
            Opt::Group(GroupBy::Status) | Opt::Status => "Statut",
            Opt::Group(GroupBy::None) => "Aucun",
            Opt::Sort(SortBy::Manual) | Opt::Order(ProjectOrder::Manual) => "Manuel",
            Opt::Sort(SortBy::Recent) | Opt::Order(ProjectOrder::Recent) => "Récent",
            Opt::Sort(SortBy::Name) => "Nom",
            Opt::Cards(CardStyle::V2) => "Détaillées",
            Opt::Cards(CardStyle::Compact) => "Compactes",
            Opt::Branch => "Branche",
            Opt::Note => "Note",
            Opt::Children => "Enfants",
        }
    }

    /// Sélecteur de test de l'entrée (`sidebar-option-<id>`).
    pub fn id(self) -> &'static str {
        match self {
            Opt::Group(GroupBy::Project) => "group-project",
            Opt::Group(GroupBy::Status) => "group-status",
            Opt::Group(GroupBy::None) => "group-none",
            Opt::Sort(SortBy::Manual) => "sort-manual",
            Opt::Sort(SortBy::Recent) => "sort-recent",
            Opt::Sort(SortBy::Name) => "sort-name",
            Opt::Sort(SortBy::Project) => "sort-project",
            Opt::Order(ProjectOrder::Manual) => "order-manual",
            Opt::Order(ProjectOrder::Recent) => "order-recent",
            Opt::Cards(CardStyle::V2) => "cards-v2",
            Opt::Cards(CardStyle::Compact) => "cards-compact",
            Opt::Branch => "show-branch",
            Opt::Note => "show-note",
            Opt::Status => "show-status",
            Opt::Children => "show-children",
        }
    }

    /// Choix en vigueur, ou case cochée.
    pub fn checked(self, state: &SidebarState) -> bool {
        match self {
            Opt::Group(g) => state.group_by == g,
            Opt::Sort(s) => state.sort_by == s,
            Opt::Order(o) => state.project_order == o,
            Opt::Cards(c) => state.card_style == c,
            Opt::Branch => state.card.branch,
            Opt::Note => state.card.note,
            Opt::Status => state.card.status,
            Opt::Children => state.card.children,
        }
    }

    /// Pose la clé de l'entrée : le choix, ou la case basculée (les trois autres telles qu'elles
    /// sont lues, celles d'Orca comprises).
    pub fn apply(self, state: &SidebarState, doc: &mut SidebarDoc) {
        let mut card = state.card.clone();
        match self {
            Opt::Group(g) => return doc.set("groupBy", Some(g)),
            Opt::Sort(s) => return doc.set("sortBy", Some(s)),
            Opt::Order(o) => return doc.set("projectOrder", Some(o)),
            Opt::Cards(c) => return doc.set("cardStyle", Some(c)),
            Opt::Branch => card.branch = !card.branch,
            Opt::Note => card.note = !card.note,
            Opt::Status => card.status = !card.status,
            Opt::Children => card.children = !card.children,
        }
        doc.set("card", Some(card));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque entrée pose sa clé sous le nom que `resolve` relit.
    #[test]
    fn each_option_round_trips() {
        for opt in all() {
            let before = SidebarDoc::default().resolve();
            let mut doc = SidebarDoc::default();
            opt.apply(&before, &mut doc);
            let after = SidebarDoc::parse(&doc.to_json()).resolve();
            let is_case = matches!(opt, Opt::Branch | Opt::Note | Opt::Status | Opt::Children);
            assert_eq!(opt.checked(&after), !is_case, "{opt:?}");
        }
        let mut doc = SidebarDoc::default();
        Opt::Group(GroupBy::Status).apply(&doc.resolve(), &mut doc);
        assert_eq!(doc.raw["groupBy"], "status");
    }

    #[test]
    fn project_order_only_grouped_by_project() {
        let titles = |g| {
            let mut state = SidebarDoc::default().resolve();
            state.group_by = g;
            sections(&state).map(|(t, _)| t).collect::<Vec<_>>()
        };
        assert!(titles(GroupBy::Project).contains(&"Ordre des projets"));
        assert!(!titles(GroupBy::Status).contains(&"Ordre des projets"));
        assert!(!titles(GroupBy::None).contains(&"Ordre des projets"));
        assert_eq!(all().count(), 15);
    }
}
