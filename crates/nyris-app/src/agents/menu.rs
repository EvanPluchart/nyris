//! Section « agents » du menu ▾ à côté du « + » de la barre d'onglets (spec §5.6) : un élément par
//! agent installé et activé (nom du catalogue), qui ouvre un onglet avec cet agent sans invite, un
//! séparateur, puis « Nouvel agent… ». Sans `agent.v1` (catalogue absent) : aucune section.

use gpui::{App, WeakEntity};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use nyris_protocol::v1;

use super::{Catalog, launchable};
use crate::commands::NewAgentDialog;
use crate::tab_area::TabArea;

/// Une ligne de la section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Separator,
    /// Agent du catalogue : identifiant, nom montré.
    Agent(String, String),
    /// « Nouvel agent… ».
    Dialog,
}

/// Lignes de la section pour `catalog` (`None` : démon sans `agent.v1`, hors ligne ou pas encore lu).
pub(crate) fn entries(catalog: Option<&v1::AgentCatalog>) -> Vec<Entry> {
    let Some(catalog) = catalog else {
        return Vec::new();
    };
    let agents: Vec<Entry> = launchable(catalog)
        .map(|a| Entry::Agent(a.id.clone(), a.name.clone()))
        .collect();
    let mut out = vec![Entry::Separator];
    if !agents.is_empty() {
        out.extend(agents);
        out.push(Entry::Separator);
    }
    out.push(Entry::Dialog);
    out
}

/// `menu` suivi de la section des agents ; chaque ouverture relit le catalogue pour la suivante (un
/// agent installé entre-temps).
pub(crate) fn extend(menu: PopupMenu, area: WeakEntity<TabArea>, cx: &mut App) -> PopupMenu {
    let Some(model) = Catalog::global(cx) else {
        return menu;
    };
    let shown = entries(model.read(cx).get());
    model.update(cx, |m, cx| m.refresh(cx));
    shown.into_iter().fold(menu, |menu, entry| match entry {
        Entry::Separator => menu.separator(),
        Entry::Dialog => menu.menu("Nouvel agent…", Box::new(NewAgentDialog)),
        Entry::Agent(id, name) => {
            let area = area.clone();
            menu.item(PopupMenuItem::new(name).on_click(move |_, _, cx| {
                let launch = v1::AgentLaunch {
                    agent: id.clone(),
                    ..Default::default()
                };
                area.update(cx, |a, cx| a.new_agent_tab(launch, cx)).ok();
            }))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::tests::catalog;

    /// Installés et activés seulement, dans l'ordre du catalogue, puis « Nouvel agent… » ; sans
    /// catalogue (pas d'`agent.v1`), rien.
    #[test]
    fn menu_lists_installed_enabled() {
        let agent = |id: &str, name: &str| Entry::Agent(id.into(), name.into());
        assert_eq!(
            entries(Some(&catalog())),
            [
                Entry::Separator,
                agent("claude", "Claude"),
                agent("codex", "Codex"),
                agent("omp", "omp"),
                Entry::Separator,
                Entry::Dialog,
            ]
        );
        let none = v1::AgentCatalog {
            agents: catalog()
                .agents
                .into_iter()
                .map(|a| v1::AgentInfo {
                    installed: false,
                    ..a
                })
                .collect(),
            ..catalog()
        };
        assert_eq!(entries(Some(&none)), [Entry::Separator, Entry::Dialog]);
        assert!(entries(None).is_empty());
    }
}
