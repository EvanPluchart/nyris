//! Entretien des espaces (`workspace.upkeep.v1`) : ports à l'écoute (tâche 2), espace disque (tâche 3) ;
//! nettoyage côté lecture (tâche 4). Porté par `Projects` (comme `scm`) : l'instantané lit les ports de chaque
//! espace sans que ses appelants changent.

pub(crate) mod cleanup;
pub(crate) mod ports;
pub(crate) mod space;

use std::collections::HashSet;

use crate::projects::Projects;

/// Entretien global du démon.
#[derive(Default)]
pub(crate) struct Upkeep {
    pub(crate) ports: ports::PortService,
    pub(crate) space: space::SpaceService,
    pub(crate) cleanup: cleanup::CleanupService,
}

/// Espaces montrés : l'espace actif de chaque connexion (J3), plus les ensembles `GitWatch` (J5a).
pub(crate) fn shown(projects: &Projects) -> HashSet<String> {
    let mut shown = projects.scm.shown();
    let active = projects.active.lock().unwrap_or_else(|e| e.into_inner());
    shown.extend(active.values().cloned());
    shown
}

/// Une fenêtre au moins montre un espace.
pub(crate) fn visible(projects: &Projects) -> bool {
    !shown(projects).is_empty()
}
