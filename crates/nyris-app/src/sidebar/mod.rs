//! Barre de projets : groupes, projets et espaces du démon (J3b).

// ponytail: types et méthodes posés par la tâche 1 avant leurs appelants (tâches 2 à 9) ; la
// tâche 10 retire cet attribut et ce qui reste inutilisé.
#![cfg_attr(any(not(test), not(unix)), allow(dead_code))]

pub mod card;
pub mod empty;
pub mod model;
pub mod nav;
pub mod plan;
pub mod state;
pub mod text_order;
pub mod view;
