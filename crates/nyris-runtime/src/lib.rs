//! Chemins, dossier privé, jeton local, publication du point d'accès et
//! client du démon Nyris.

pub mod client;
pub mod endpoint;
mod mux;
mod paths;
pub mod token;
#[cfg(windows)]
pub mod win_pipe;

pub use paths::{Endpoint, Paths, PathsError};
