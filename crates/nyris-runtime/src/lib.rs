//! Chemins, dossier privé et jeton local du démon Nyris.

mod paths;
pub mod token;
#[cfg(windows)]
pub mod win_pipe;

pub use paths::{Endpoint, Paths, PathsError};
