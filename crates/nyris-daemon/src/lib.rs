//! Démon Nyris.

pub mod db;
pub use nyris_runtime::endpoint;
pub mod logging;
pub mod pty_host;
mod server;

pub use server::{DaemonError, run};
