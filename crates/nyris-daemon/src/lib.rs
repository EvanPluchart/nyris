//! Démon Nyris.

pub mod db;
pub use nyris_runtime::endpoint;
pub mod logging;
mod private;
pub mod pty_host;
mod server;
mod terminals;

pub use server::{DaemonError, run};
