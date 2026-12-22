//! Protocole Nyris : schéma protobuf versionné et tramage des messages.

mod frame;
pub mod term;

pub use frame::{FrameError, read_frame, write_frame};

/// Messages générés depuis `proto/nyris/v1/` (package `nyris.v1`).
pub mod v1 {
    include!(concat!(env!("OUT_DIR"), "/nyris.v1.rs"));
}

/// Version du protocole annoncée dans `Hello` / `HelloAck`.
pub const PROTOCOL_VERSION: u32 = 1;

/// Version majeure du fil du pty-host (`HostHello.major`, nom du socket
/// `pty-host-v{N}`), indépendante de [`PROTOCOL_VERSION`].
pub const PTY_HOST_MAJOR: u32 = 1;

/// Capacité du démon (`HelloAck.capabilities`) : il sert `TerminalSearch`.
pub const CAP_TERMINAL_SEARCH: &str = "terminal.search.v1";

/// Capacité du démon (`HelloAck.capabilities`) : il sert `TerminalProbe`.
pub const CAP_TERMINAL_PROBE: &str = "terminal.probe.v1";

/// Capacité du démon (`HelloAck`) : dispositions nommées (`LayoutGet.name`…). Annoncée aussi par le
/// client (`Hello`) : sans elle, le démon ne lui envoie que les `LayoutChanged` de `main`.
pub const CAP_LAYOUT_NAMED: &str = "layout.named.v1";

/// Capacité annoncée par le démon (`HelloAck`) et par le client (`Hello`) : projets, groupes et espaces
/// (`ProjectList`…). Sans elle côté client, le démon ne lui envoie pas `ProjectsChanged`.
pub const CAP_PROJECT: &str = "project.v1";

/// Capacité annoncée par le démon (`HelloAck`) et par le client (`Hello`) : dispositions `ws:<id>` et
/// `ui.sidebar`. Sans elle côté client, le démon ne lui envoie pas leurs `LayoutChanged`.
pub const CAP_LAYOUT_WORKSPACE: &str = "layout.workspace.v1";

/// Capacité annoncée par le démon (`HelloAck`) et par le client (`Hello`) : worktrees et scripts
/// (`WorkspaceCreate`…). Sans elle côté client, le démon ne lui envoie pas `OperationProgress` ni
/// `OperationDone`.
pub const CAP_WORKTREE: &str = "project.worktree.v1";

/// Taille maximale d'une trame (corps protobuf, préfixe exclu), en octets.
pub const MAX_FRAME_LEN: usize = 16 * 1024 * 1024;
