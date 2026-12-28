//! Attention des agents, en fonctions pures (J6c, spec §5.1, §5.8) : rang d'urgence, « a besoin de
//! vous », comptes par rang et leur lecture.
//!
//! Ordre des rangs repris d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc., commit `aa011193` ») :
//! `AGENT_LIST_STATUS_RANK` de `src/shared/agent-status/presentation/agent-list-status.ts` (besoin de
//! vous, en échec, travaille, fini, au repos). Valeurs seulement, code écrit pour Nyris.

use nyris_protocol::v1;

/// Rangs, du plus urgent au moins urgent.
pub(crate) const RANKS: usize = 5;

/// Rang d'urgence : `BLOCKED` 0, `ERROR` 1, `WORKING` 2, `DONE` non vu 3, le reste (`IDLE`, `DONE` vu) 4.
pub(crate) fn rank(s: &v1::AgentState) -> u8 {
    match s.status() {
        v1::AgentStatus::Blocked => 0,
        v1::AgentStatus::Error => 1,
        v1::AgentStatus::Working => 2,
        v1::AgentStatus::Done if !s.seen => 3,
        _ => 4,
    }
}

/// « A besoin de vous » : `BLOCKED`, ou `DONE` non vu (spec §5.1).
pub(crate) fn needs_you(s: &v1::AgentState) -> bool {
    is_agent(s)
        && match s.status() {
            v1::AgentStatus::Blocked => true,
            v1::AgentStatus::Done => !s.seen,
            _ => false,
        }
}

/// Un agent du catalogue : un état qui ne porte qu'un `notice` (OSC 9 / 777 hors agent) n'en est pas un.
pub(crate) fn is_agent(s: &v1::AgentState) -> bool {
    !s.agent.is_empty() && s.status() != v1::AgentStatus::Unspecified
}

/// Nombre d'agents par rang.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Counts(pub [u32; RANKS]);

impl Counts {
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.0.iter().all(|n| *n == 0)
    }
}

/// Comptes des états qui sont des agents.
pub(crate) fn counts<'a>(it: impl Iterator<Item = &'a v1::AgentState>) -> Counts {
    let mut c = Counts::default();
    for s in it.filter(|s| is_agent(s)) {
        c.0[usize::from(rank(s))] += 1;
    }
    c
}

/// « 2 agents ont besoin de vous » : le nombre `n` d'agents du rang `rank`.
pub(crate) fn rank_label(rank: u8, n: u32) -> String {
    let (one, many) = FORMS[usize::from(rank).min(RANKS - 1)];
    match n {
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    }
}

const FORMS: [(&str, &str); RANKS] = [
    ("agent a besoin de vous", "agents ont besoin de vous"),
    ("agent en échec", "agents en échec"),
    ("agent travaille", "agents travaillent"),
    ("agent a fini", "agents ont fini"),
    ("agent au repos", "agents au repos"),
];

/// « 2 agents ont besoin de vous, 1 agent a fini » ; `None` sans agent.
pub(crate) fn counts_label(c: &Counts) -> Option<String> {
    let parts: Vec<String> = (0u8..)
        .zip(c.0)
        .filter(|(_, n)| *n > 0)
        .map(|(rank, n)| rank_label(rank, n))
        .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn st(status: v1::AgentStatus, seen: bool) -> v1::AgentState {
        v1::AgentState {
            agent: "claude".into(),
            status: status as i32,
            seen,
            ..Default::default()
        }
    }

    #[test]
    fn rank_follows_orca_order() {
        use v1::AgentStatus as S;
        let order: Vec<u8> = [
            st(S::Blocked, false),
            st(S::Error, false),
            st(S::Working, false),
            st(S::Done, false),
            st(S::Done, true),
            st(S::Idle, false),
        ]
        .iter()
        .map(rank)
        .collect();
        assert_eq!(order, [0, 1, 2, 3, 4, 4]);
    }

    #[test]
    fn needs_you_cases() {
        use v1::AgentStatus as S;
        assert!(needs_you(&st(S::Blocked, false)));
        assert!(needs_you(&st(S::Done, false)));
        assert!(!needs_you(&st(S::Done, true)));
        assert!(!needs_you(&st(S::Working, false)));
        assert!(!needs_you(&st(S::Error, false)));
        assert!(!needs_you(&st(S::Idle, false)));
    }

    #[test]
    fn counts_label_forms() {
        use v1::AgentStatus as S;
        let one = [st(S::Working, false)];
        assert_eq!(
            counts_label(&counts(one.iter())).as_deref(),
            Some("1 agent travaille")
        );
        let mixed = [
            st(S::Blocked, false),
            st(S::Blocked, false),
            st(S::Done, false),
        ];
        assert_eq!(
            counts_label(&counts(mixed.iter())).as_deref(),
            Some("2 agents ont besoin de vous, 1 agent a fini")
        );
        assert_eq!(counts_label(&counts(std::iter::empty())), None);
    }

    #[test]
    fn notice_only_state_is_not_an_agent() {
        let notice = v1::AgentState {
            notice: "construit".into(),
            ..Default::default()
        };
        assert!(!is_agent(&notice));
        assert!(!needs_you(&notice));
        assert!(counts([notice].iter()).is_empty());
    }
}
