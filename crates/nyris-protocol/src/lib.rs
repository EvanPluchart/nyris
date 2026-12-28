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

/// Capacité du démon (`HelloAck`) : hébergeurs GitHub et GitLab (`ForgeStatus`, `ReviewGet`…).
pub const CAP_FORGE: &str = "forge.v1";

/// Capacité annoncée par le démon (`HelloAck`) et par le client (`Hello`) : entretien des espaces
/// (`PortsList`, `SpaceScan`, `CleanupRun`…, `UpkeepChanged`). Sans elle côté client, le démon ne lui
/// envoie pas `UpkeepChanged`.
pub const CAP_UPKEEP: &str = "workspace.upkeep.v1";

/// Capacité annoncée par le démon (`HelloAck`) et par le client (`Hello`) : agents (`AgentCatalogGet`,
/// `AgentDetect`, `AgentStatesGet`, `AgentHookEvent`, `TerminalInfo.agent`). Sans elle côté client, le
/// démon ne lui envoie pas `AgentChanged`.
pub const CAP_AGENT: &str = "agent.v1";

/// Plafonds de `upkeep.proto` (textes en octets, coupés à une frontière UTF-8) : le démon les applique et
/// pose le drapeau `…truncated` du message ; l'app les connaît. Une réponse entière reste sous la moitié
/// de [`MAX_FRAME_LEN`] (`upkeep_worst_case_fits_frame`).
pub mod upkeep {
    /// `Ports.items`.
    pub const PORTS_MAX: usize = 1000;
    /// `Port.process`.
    pub const PROCESS_MAX: usize = 256;
    /// `Port.command`.
    pub const COMMAND_MAX: usize = 1024;
    /// `Port.address`.
    pub const ADDRESS_MAX: usize = 64;
    /// `CleanupPlan.items` (et cibles d'un `CleanupRun`).
    pub const CANDIDATES_MAX: usize = 500;
    /// `CleanupPlan.branches` (et `CleanupRun.branches`).
    pub const BRANCHES_MAX: usize = 1000;
    /// `CleanupCandidate.blockers`.
    pub const BLOCKERS_MAX: usize = 10;
    /// `CleanupCandidate.ignored_paths` montrés ; le total est dans `ignored_count`.
    pub const IGNORED_SHOWN: usize = 10;
    /// Chaque texte du dépôt d'un plan : `reason`, `keep_cause`, un blocage, un chemin ignoré,
    /// `KeptBranch.branch`.
    pub const TEXT_MAX: usize = 512;
}

/// Taille maximale d'une trame (corps protobuf, préfixe exclu), en octets.
pub const MAX_FRAME_LEN: usize = 16 * 1024 * 1024;

#[cfg(test)]
mod tests {
    use prost::Message;

    use super::v1;

    /// Un `TerminalInfo` qui porte un `AgentState` (champ 12) se relit à l'identique ; un `TerminalInfo`
    /// d'avant J6 se relit sans agent ; `Probe.command` et `InspectOk.name` absents se relisent vides.
    #[test]
    fn agent_messages_roundtrip() {
        let info = v1::TerminalInfo {
            terminal_id: "t".into(),
            agent: Some(v1::AgentState {
                agent: "claude".into(),
                status: v1::AgentStatus::Blocked as i32,
                kind: v1::BlockKind::Permission as i32,
                line: "Bash".into(),
                session_id: "s".into(),
                source: v1::StateSource::Hook as i32,
                subagents: 2,
                since_ms: 7,
                ..Default::default()
            }),
            ..Default::default()
        };
        let bytes = info.encode_to_vec();
        assert_eq!(v1::TerminalInfo::decode(bytes.as_slice()).unwrap(), info);
        let old = v1::TerminalInfo {
            terminal_id: "t".into(),
            ..Default::default()
        };
        let read = v1::TerminalInfo::decode(old.encode_to_vec().as_slice()).unwrap();
        assert!(read.agent.is_none());
        // Un `Probe` et un `InspectOk` d'avant J6 n'ont que leurs premiers champs.
        let probe = v1::Probe::decode(&[0x08, 0x02][..]).unwrap();
        assert_eq!((probe.state, probe.command.as_str()), (2, ""));
        let inspect = v1::InspectOk::decode(&[0x08, 0x07][..]).unwrap();
        assert_eq!((inspect.pid, inspect.name.as_str()), (7, ""));
        // Requête 88 et réponse 45 sur le fil.
        let ev = v1::Request {
            id: 3,
            method: Some(v1::request::Method::AgentHookEvent(Box::new(
                v1::AgentHookEvent {
                    terminal_id: "t".into(),
                    event: "Stop".into(),
                    lines: vec![v1::LineHashes {
                        path: "a.rs".into(),
                        hashes: vec![u64::MAX, 1],
                    }],
                    ..Default::default()
                },
            ))),
        };
        assert_eq!(
            v1::Request::decode(ev.encode_to_vec().as_slice()).unwrap(),
            ev
        );
        let reply = v1::Response {
            id: 3,
            result: Some(v1::response::Result::AgentReply(v1::AgentReply {
                kind: Some(v1::agent_reply::Kind::States(v1::AgentStates::default())),
            })),
        };
        assert_eq!(
            v1::Response::decode(reply.encode_to_vec().as_slice()).unwrap(),
            reply
        );
    }

    /// J6c : `Attention` avec un seul réglage importé se relit à l'identique (les autres restent absents) ;
    /// un `Workspace` d'avant J6c se relit sans sourdine ; requête 100, réponse 52 et événement 17 sur le fil.
    #[test]
    fn attention_messages_roundtrip() {
        let attention = v1::Attention {
            keep_awake: true,
            awake_held: false,
            imported: Some(v1::NotificationDefaults {
                dock_badge: Some(true),
                ..Default::default()
            }),
        };
        let read = v1::Attention::decode(attention.encode_to_vec().as_slice()).unwrap();
        assert_eq!(read, attention);
        let imported = read.imported.unwrap();
        assert_eq!(imported.enabled, None);
        assert_eq!(imported.dock_badge, Some(true));
        let old = v1::Workspace {
            id: "w".into(),
            ..Default::default()
        };
        let mut bytes = old.encode_to_vec();
        assert!(!v1::Workspace::decode(bytes.as_slice()).unwrap().muted);
        bytes.clear();
        let muted = v1::Workspace { muted: true, ..old };
        muted.encode(&mut bytes).unwrap();
        assert!(v1::Workspace::decode(bytes.as_slice()).unwrap().muted);
        let seen = v1::Request {
            id: 4,
            method: Some(v1::request::Method::AgentSeen(v1::AgentSeen {
                terminal_ids: vec!["t".into()],
            })),
        };
        assert_eq!(
            v1::Request::decode(seen.encode_to_vec().as_slice()).unwrap(),
            seen
        );
        let reply = v1::Response {
            id: 4,
            result: Some(v1::response::Result::Attention(attention)),
        };
        assert_eq!(
            v1::Response::decode(reply.encode_to_vec().as_slice()).unwrap(),
            reply
        );
        let event = v1::Event {
            kind: Some(v1::event::Kind::AwakeChanged(v1::AwakeChanged {
                held: true,
            })),
        };
        assert_eq!(
            v1::Event::decode(event.encode_to_vec().as_slice()).unwrap(),
            event
        );
    }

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

    /// Pire réponse d'entretien, chaque plafond de [`super::upkeep`] rempli : loin sous la trame (la
    /// moitié), et les drapeaux de coupe existent.
    #[test]
    fn upkeep_worst_case_fits_frame() {
        use super::upkeep::*;
        let text = |n: usize| "é".repeat(n / 2);
        let id = || "i".repeat(64);
        let ports = v1::Ports {
            items: (0..PORTS_MAX)
                .map(|_| v1::Port {
                    workspace_id: id(),
                    port: 65535,
                    address: text(ADDRESS_MAX),
                    pid: u32::MAX,
                    start: u64::MAX,
                    process: text(PROCESS_MAX),
                    command: text(COMMAND_MAX),
                    matched_by: "command".into(),
                })
                .collect(),
            scanned_at: i64::MAX,
            backoff_until: i64::MAX,
            truncated: true,
        };
        let candidate = v1::CleanupCandidate {
            workspace_id: id(),
            action: "delete".into(),
            reason: text(TEXT_MAX),
            keep_cause: text(TEXT_MAX),
            blockers: vec![text(TEXT_MAX); BLOCKERS_MAX],
            blockers_truncated: true,
            ignored_paths: vec![text(TEXT_MAX); IGNORED_SHOWN],
            ignored_count: u32::MAX,
            ignored_complete: false,
            ignored_truncated: true,
            fingerprint: id(),
            waiting_elapsed_days: u32::MAX,
            waiting_after_days: u32::MAX,
            dismissed: true,
            reclaimable_bytes: u64::MAX,
            reclaimable_known: true,
        };
        let branch = v1::KeptBranch {
            project_id: id(),
            branch: text(TEXT_MAX),
            sha: id(),
            proof: "review".into(),
        };
        let plan = v1::CleanupPlan {
            policy: Some(v1::CleanupPolicy::default()),
            items: vec![candidate; CANDIDATES_MAX],
            branches: vec![branch; BRANCHES_MAX],
            evaluated_at: i64::MAX,
            pending: true,
            items_truncated: true,
            branches_truncated: true,
        };
        // Fin d'un lot : une entrée par cible et par branche d'un `CleanupRun` au plafond.
        let done = v1::CleanupDone {
            workspace_id: text(TEXT_MAX),
            project_id: text(TEXT_MAX),
            branch: text(TEXT_MAX),
            outcome: "skipped".into(),
            keep_cause: "uncommitted-changes".into(),
            journaled: true,
            branch_deleted: true,
        };
        let end = v1::UpkeepChanged {
            kinds: vec!["cleanup".into()],
            workspace_ids: Vec::new(),
            batch_id: id(),
            done: vec![done; CANDIDATES_MAX + BRANCHES_MAX],
        };
        for (what, len) in [
            ("Ports", prost::Message::encoded_len(&ports)),
            ("CleanupPlan", prost::Message::encoded_len(&plan)),
            ("UpkeepChanged", prost::Message::encoded_len(&end)),
        ] {
            assert!(len <= super::MAX_FRAME_LEN / 2, "{what} : {len} octets");
        }
    }
}
