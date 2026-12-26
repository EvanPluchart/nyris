//! Démon Nyris.

pub mod db;
mod detached;
pub use nyris_runtime::endpoint;
mod forge;
pub mod logging;
mod memory;
mod private;
mod projects;
pub mod pty_host;
mod scm;
mod server;
mod terminals;

pub use server::{DaemonError, run};
