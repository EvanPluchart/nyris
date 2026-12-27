//! Chemins, dossier privé, jeton local, publication du point d'accès et
//! client du démon Nyris, arbre de disposition des panneaux et onglets, format des notes de revue, citation pour le shell.

pub mod agents;
pub mod client;
pub mod clock;
pub mod endpoint;
pub mod hidden;
pub mod layout;
mod mux;
mod paths;
pub mod proc;
pub mod quote;
pub mod review;
pub mod tabs;
pub mod token;
#[cfg(windows)]
pub mod win_pipe;

pub use paths::{Endpoint, Paths, PathsError};
