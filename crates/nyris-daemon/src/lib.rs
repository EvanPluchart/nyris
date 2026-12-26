//! Démon Nyris.

pub mod db;
pub use nyris_runtime::endpoint;
pub mod logging;
mod memory;
mod private;
mod projects;
pub mod pty_host;
mod scm;
mod server;
mod terminals;
mod upkeep;

pub use server::{DaemonError, run};
