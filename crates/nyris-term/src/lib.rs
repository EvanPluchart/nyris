//! Émulateur de terminal du démon, sans E/S : un `Term` d'alacritty par terminal, les réponses aux requêtes
//! (DA, DSR, OSC 10/11, `CSI 14t`) et un instantané fidèle (protobuf `nyris.v1.TerminalSnapshot`) qui
//! permet de reconstruire l'émulateur à l'identique.

mod emulator;
mod snapshot;

pub use emulator::{
    DEFAULT_SCROLLBACK, Emulator, EmulatorOptions, OSC52_MAX, ReplyPalette, SYNC_TIMEOUT,
};
pub use snapshot::{Cursor, Grid, Row, Snapshot, SnapshotError, StyleRun};
