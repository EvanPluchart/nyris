//! Démon Nyris.

pub mod db;
mod detached;
pub use nyris_runtime::endpoint;
#[allow(
    dead_code,
    reason = "exécuteur des hébergeurs, branché par la tâche 3 (détection)"
)]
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
