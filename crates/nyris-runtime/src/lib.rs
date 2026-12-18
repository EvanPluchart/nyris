//! Chemins, dossier privé, jeton local et client du démon Nyris.

pub mod client;
mod mux;
mod paths;
pub mod token;
#[cfg(windows)]
pub mod win_pipe;

pub use paths::{Endpoint, Paths, PathsError};
