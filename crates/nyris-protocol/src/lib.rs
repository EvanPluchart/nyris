//! Protocole Nyris : schéma protobuf versionné et tramage des messages.

mod frame;
pub mod git_config;
pub mod graph;
pub mod term;

pub use frame::{FrameError, read_frame, write_frame};

/// Messages générés depuis `proto/nyris/v1/` (package `nyris.v1`).
pub mod v1 {
    include!(concat!(env!("OUT_DIR"), "/nyris.v1.rs"));
}

/// Sans l'URL, qui peut porter un mot de passe : une requête affichée finit dans un journal.
impl std::fmt::Debug for v1::ProjectClone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectClone")
            .field("parent", &self.parent)
            .field("name", &self.name)
            .field("dry_run", &self.dry_run)
            .finish_non_exhaustive()
    }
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

/// Capacité annoncée par le démon (`HelloAck`) et par le client (`Hello`) : documents de disposition
/// v2 (onglets) et `ui.windows`. Côté client, « j'écris jusqu'à la version 2 » ; sans elle, le démon
/// lui refuse d'écrire sur un document v2 et ne lui en pousse pas.
pub const CAP_LAYOUT_TABS: &str = "layout.tabs.v1";

/// Capacité du démon (`HelloAck`) : `SetupRun.trust_only` retient la confiance sans lancer le setup.
pub const CAP_SETUP_TRUST_ONLY: &str = "project.setup_trust_only.v1";

/// Capacité du démon (`HelloAck`) : contrôle de source (`GitWatch`, `GitStatusGet`…, `GitChanged`).
pub const CAP_GIT: &str = "git.v1";

/// Capacité annoncée par le démon (`HelloAck`) et par le client (`Hello`) : entretien des espaces
/// (`PortsList`, `SpaceScan`, `CleanupRun`…, `UpkeepChanged`). Sans elle côté client, le démon ne lui
/// envoie pas `UpkeepChanged`.
pub const CAP_UPKEEP: &str = "workspace.upkeep.v1";

/// Taille maximale d'une trame (corps protobuf, préfixe exclu), en octets.
pub const MAX_FRAME_LEN: usize = 16 * 1024 * 1024;

#[cfg(test)]
mod tests {
    use super::v1;

    #[test]
    fn clone_url_is_not_in_debug() {
        let clone = v1::ProjectClone {
            url: "https://user:s3cret@h/r".into(),
            name: "r".into(),
            ..Default::default()
        };
        let request = v1::Request {
            id: 1,
            method: Some(v1::request::Method::ProjectClone(clone)),
        };
        let text = format!("{request:?}");
        assert!(
            text.contains("ProjectClone") && !text.contains("s3cret"),
            "{text}"
        );
    }
}
