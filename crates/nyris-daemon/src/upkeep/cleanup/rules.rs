//! Règles de nettoyage, entièrement pures : raisons, bloquants, empreinte et verdict d'un espace.
//!
//! Repris d'Orca (commit aa011193), Copyright (c) 2026 Lovecast Inc., licence MIT (voir
//! `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`) : `src/shared/workspace-cleanup/workspace-cleanup.ts`
//! (bloquants, raisons de fusion, empreinte) et `workspace-cleanup-evaluation.ts`
//! (`evaluateWorkspaceCleanup`, ordre des protections, grâce d'une heure).

use std::time::Duration;

use super::policy::{InactiveAction, KeepWhen, Rules};

pub(crate) const CLASSIFIER_VERSION: u32 = 3;
pub(crate) const GRACE: Duration = Duration::from_secs(3600);
const DAY_MS: i64 = 24 * 3600 * 1000;

/// Règle qui retirerait un espace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reason {
    Bot,
    Merged,
    Unchanged,
    Inactive,
    AutomationRun,
    OrchestrationWorker,
}

impl Reason {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Reason::Bot => "bot-workspace",
            Reason::Merged => "merged",
            Reason::Unchanged => "unchanged",
            Reason::Inactive => "inactive",
            Reason::AutomationRun => "automation-run",
            Reason::OrchestrationWorker => "orchestration-worker",
        }
    }
}

/// Ce qui empêche ou masque un retrait. Celles d'un jalon à venir (agents, bots, SSH, tampons de
/// l'éditeur) ne se produisent pas avant lui ; elles gardent la liste d'Orca. `OpenPr` vient de J5d.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Blocker {
    MainWorktree,
    FolderRepo,
    Pinned,
    ActiveWorkspace,
    RunningTerminal,
    TerminalLivenessUnknown,
    DirtyEditorBuffer,
    LiveAgent,
    BotWorkActive,
    BotWorkspaceShared,
    BotStorageUnverified,
    OpenPr,
    SshDisconnected,
    GitStatusError,
    DirtyFiles,
    /// Un stash pris sur la branche de l'espace, ou HEAD détachée et un stash quelconque (Nyris).
    StashedChanges,
    IgnoredFiles,
    UnpushedCommits,
    UnknownBase,
    Dismissed,
}

impl Blocker {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Blocker::MainWorktree => "main-worktree",
            Blocker::FolderRepo => "folder-repo",
            Blocker::Pinned => "pinned",
            Blocker::ActiveWorkspace => "active-workspace",
            Blocker::RunningTerminal => "running-terminal",
            Blocker::TerminalLivenessUnknown => "terminal-liveness-unknown",
            Blocker::DirtyEditorBuffer => "dirty-editor-buffer",
            Blocker::LiveAgent => "live-agent",
            Blocker::BotWorkActive => "bot-work-active",
            Blocker::BotWorkspaceShared => "bot-workspace-shared",
            Blocker::BotStorageUnverified => "bot-storage-unverified",
            Blocker::OpenPr => "open-pr",
            Blocker::SshDisconnected => "ssh-disconnected",
            Blocker::GitStatusError => "git-status-error",
            Blocker::DirtyFiles => "dirty-files",
            Blocker::StashedChanges => "stashed-changes",
            Blocker::IgnoredFiles => "ignored-files",
            Blocker::UnpushedCommits => "unpushed-commits",
            Blocker::UnknownBase => "unknown-base",
            Blocker::Dismissed => "dismissed",
        }
    }
}

/// Pourquoi un espace reste. `busy`, `archive-script`, `changed` et `dismissed` ne viennent que de
/// `CleanupRun`, qui saute la cible (tâche 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeepCause {
    NotRemovable,
    RulesOff,
    Pinned,
    NoRuleMatched,
    Waiting,
    RecentlyActive,
    ActiveWorkspace,
    AgentRunning,
    BotWorkActive,
    BotWorkspaceShared,
    BotStorageUnverified,
    OpenPr,
    TerminalRunning,
    TerminalUnknown,
    UnsavedEditorChanges,
    UncommittedChanges,
    StashedChanges,
    UnpushedCommits,
    IgnoredFiles,
    GitUnknown,
    /// Une opération vit sur l'espace (`conflict` de `delete::start`).
    Busy,
    /// Script d'archive non approuvé : la suppression passe par la vue de l'espace (Orca).
    ArchiveScript,
    /// Empreinte ou verdict changé depuis l'aperçu confirmé.
    Changed,
    /// Écarté par « Ignorer » (empreinte inchangée).
    Dismissed,
}

impl KeepCause {
    pub(crate) fn id(self) -> &'static str {
        match self {
            KeepCause::NotRemovable => "not-removable",
            KeepCause::RulesOff => "rules-off",
            KeepCause::Pinned => "pinned",
            KeepCause::NoRuleMatched => "no-rule-matched",
            KeepCause::Waiting => "waiting",
            KeepCause::RecentlyActive => "recently-active",
            KeepCause::ActiveWorkspace => "active-workspace",
            KeepCause::AgentRunning => "agent-running",
            KeepCause::BotWorkActive => "bot-work-active",
            KeepCause::BotWorkspaceShared => "bot-workspace-shared",
            KeepCause::BotStorageUnverified => "bot-storage-unverified",
            KeepCause::OpenPr => "open-pr",
            KeepCause::TerminalRunning => "terminal-running",
            KeepCause::TerminalUnknown => "terminal-unknown",
            KeepCause::UnsavedEditorChanges => "unsaved-editor-changes",
            KeepCause::UncommittedChanges => "uncommitted-changes",
            KeepCause::StashedChanges => "stashed-changes",
            KeepCause::UnpushedCommits => "unpushed-commits",
            KeepCause::IgnoredFiles => "ignored-files",
            KeepCause::GitUnknown => "git-unknown",
            KeepCause::Busy => "busy",
            KeepCause::ArchiveScript => "archive-script",
            KeepCause::Changed => "changed",
            KeepCause::Dismissed => "dismissed",
        }
    }
}

/// Ordre de priorité d'Orca : le premier bloquant présent nomme la cause.
/// `stashed-changes` est de Nyris : un stash survit au worktree, mais sa branche partirait avec lui.
pub(crate) const PROTECTIONS: [(Blocker, KeepCause); 16] = [
    (Blocker::ActiveWorkspace, KeepCause::ActiveWorkspace),
    (Blocker::LiveAgent, KeepCause::AgentRunning),
    (Blocker::BotWorkActive, KeepCause::BotWorkActive),
    (Blocker::BotWorkspaceShared, KeepCause::BotWorkspaceShared),
    (
        Blocker::BotStorageUnverified,
        KeepCause::BotStorageUnverified,
    ),
    (Blocker::OpenPr, KeepCause::OpenPr),
    (Blocker::RunningTerminal, KeepCause::TerminalRunning),
    (Blocker::TerminalLivenessUnknown, KeepCause::TerminalUnknown),
    (Blocker::DirtyEditorBuffer, KeepCause::UnsavedEditorChanges),
    (Blocker::DirtyFiles, KeepCause::UncommittedChanges),
    (Blocker::StashedChanges, KeepCause::StashedChanges),
    (Blocker::UnpushedCommits, KeepCause::UnpushedCommits),
    (Blocker::IgnoredFiles, KeepCause::IgnoredFiles),
    (Blocker::UnknownBase, KeepCause::GitUnknown),
    (Blocker::GitStatusError, KeepCause::GitUnknown),
    (Blocker::SshDisconnected, KeepCause::GitUnknown),
];

const BOT_HOLDS: [(Blocker, KeepCause); 3] = [
    (Blocker::BotWorkActive, KeepCause::BotWorkActive),
    (Blocker::BotWorkspaceShared, KeepCause::BotWorkspaceShared),
    (
        Blocker::BotStorageUnverified,
        KeepCause::BotStorageUnverified,
    ),
];

/// Ce que HEAD porte au-delà de la base. `merged_review` : (numéro, contient HEAD), posé (J5d) seulement
/// quand la tête de la PR fusionnée retenue par la cadence est HEAD.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MergeEvidence {
    pub head_in_base: bool,
    pub ahead: u32,
    pub merged_review: Option<(u32, bool)>,
}

impl MergeEvidence {
    /// Les commits de HEAD vivent déjà ailleurs (base ou PR fusionnée) : les retirer n'en perd aucun.
    pub(crate) fn head_landed(&self) -> bool {
        self.head_in_base || self.merged_review.is_some_and(|(_, contains)| contains)
    }
}

/// « fusionné » : la PR fusionnée contient HEAD, ou HEAD est dans la base et (`ahead > 0` ou une PR
/// fusionnée existe). Sinon « inchangé » si `ahead == 0`. Un espace neuf n'est jamais « fusionné ».
pub(crate) fn merge_reasons(m: Option<&MergeEvidence>) -> Vec<Reason> {
    let Some(m) = m else {
        return Vec::new();
    };
    let merged = m.merged_review.is_some_and(|(_, contains)| contains)
        || (m.head_in_base && (m.ahead > 0 || m.merged_review.is_some()));
    if merged {
        vec![Reason::Merged]
    } else if m.ahead == 0 {
        vec![Reason::Unchanged]
    } else {
        Vec::new()
    }
}

/// Empreinte des preuves : version du classement, branche, HEAD, propreté, relevé des fichiers ignorés
/// (`ignored`), jour de la dernière activité.
pub(crate) fn fingerprint(
    branch: &str,
    head: &str,
    clean: Option<bool>,
    ignored: &str,
    last_activity_ms: i64,
) -> String {
    let clean = match clean {
        None => "unknown",
        Some(true) => "clean",
        Some(false) => "dirty",
    };
    let day = last_activity_ms.max(0) / DAY_MS;
    format!("{CLASSIFIER_VERSION}|{branch}|{head}|{clean}|{ignored}|{day}")
}

/// Refus rangé d'un espace (`CleanupRun.dismiss`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Dismissal {
    pub fingerprint: String,
    pub classifier_version: u32,
}

impl Dismissal {
    /// Masque l'espace tant que ses preuves n'ont pas changé, sous le même classement.
    pub(crate) fn masks(&self, fingerprint: &str) -> bool {
        self.fingerprint == fingerprint && self.classifier_version == CLASSIFIER_VERSION
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Input {
    pub reasons: Vec<Reason>,
    pub blockers: Vec<Blocker>,
    pub last_activity_ms: i64,
    /// Statut lu pendant cette évaluation.
    pub git_checked: bool,
    pub git_clean: Option<bool>,
    pub bot_associated: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Verdict {
    Delete(Reason),
    Sleep(Reason),
    Keep {
        cause: KeepCause,
        reason: Option<Reason>,
        /// (jours écoulés, seuil) de la règle de temps la plus proche.
        waiting: Option<(u32, u32)>,
    },
}

fn keep(cause: KeepCause, reason: Option<Reason>) -> Verdict {
    Verdict::Keep {
        cause,
        reason,
        waiting: None,
    }
}

enum Match {
    Reason(Reason),
    Waiting(u32, u32),
}

fn time_rule(reason: Reason, after_days: u32, elapsed_ms: i64) -> Match {
    if elapsed_ms >= i64::from(after_days) * DAY_MS {
        Match::Reason(reason)
    } else {
        let days = elapsed_ms.max(0) / DAY_MS;
        Match::Waiting(u32::try_from(days).unwrap_or(u32::MAX), after_days)
    }
}

fn protection(i: &Input, rules: &Rules, reason: Reason) -> Option<KeepCause> {
    for (blocker, cause) in PROTECTIONS {
        let skipped = match reason {
            // Les bots ont déjà décidé de la sûreté des commits et laissent les fichiers ignorés.
            Reason::Bot => matches!(blocker, Blocker::IgnoredFiles | Blocker::UnpushedCommits),
            _ => blocker == Blocker::IgnoredFiles && rules.keep_when != KeepWhen::AnyLocalFiles,
        };
        if !skipped && i.blockers.contains(&blocker) {
            return Some(cause);
        }
    }
    // Retirer demande une preuve fraîche que rien n'est en cours : une preuve absente n'est jamais propre.
    match (i.git_checked, i.git_clean) {
        (true, Some(true)) => None,
        (true, Some(false)) => Some(KeepCause::UncommittedChanges),
        _ => Some(KeepCause::GitUnknown),
    }
}

/// `evaluateWorkspaceCleanup` d'Orca, pas à pas.
pub(crate) fn evaluate(i: &Input, rules: &Rules, now_ms: i64) -> Verdict {
    if i.blockers
        .iter()
        .any(|b| matches!(b, Blocker::MainWorktree | Blocker::FolderRepo))
    {
        return keep(KeepCause::NotRemovable, None);
    }
    if !rules.has_enabled() {
        return keep(KeepCause::RulesOff, None);
    }
    if i.blockers.contains(&Blocker::Pinned) {
        return keep(KeepCause::Pinned, None);
    }
    let elapsed = now_ms.saturating_sub(i.last_activity_ms);
    let has = |r: Reason| i.reasons.contains(&r);
    let mut matches = Vec::new();
    for (on, reason) in [
        (rules.bot_workspaces, Reason::Bot),
        (rules.merged, Reason::Merged),
        (rules.automation_runs, Reason::AutomationRun),
        (rules.orchestration_workers, Reason::OrchestrationWorker),
    ] {
        if on && has(reason) {
            matches.push(Match::Reason(reason));
        }
    }
    if rules.unchanged.enabled && has(Reason::Unchanged) {
        matches.push(time_rule(
            Reason::Unchanged,
            rules.unchanged.after_days,
            elapsed,
        ));
    }
    if rules.inactive.enabled {
        matches.push(time_rule(
            Reason::Inactive,
            rules.inactive.after_days,
            elapsed,
        ));
    }
    let matched = matches.iter().find_map(|m| match m {
        Match::Reason(r) => Some(*r),
        Match::Waiting(..) => None,
    });
    let Some(reason) = matched else {
        let waiting = matches
            .iter()
            .filter_map(|m| match m {
                Match::Waiting(e, a) => Some((*e, *a)),
                Match::Reason(_) => None,
            })
            .min_by_key(|(e, a)| a.saturating_sub(*e));
        if waiting.is_some() {
            return Verdict::Keep {
                cause: KeepCause::Waiting,
                reason: None,
                waiting,
            };
        }
        if rules.bot_workspaces && i.bot_associated {
            for (blocker, cause) in BOT_HOLDS {
                if i.blockers.contains(&blocker) {
                    return keep(cause, None);
                }
            }
        }
        return keep(KeepCause::NoRuleMatched, None);
    };
    let grace = i64::try_from(GRACE.as_millis()).unwrap_or(i64::MAX);
    if elapsed < grace {
        return keep(KeepCause::RecentlyActive, Some(reason));
    }
    if let Some(cause) = protection(i, rules, reason) {
        return keep(cause, Some(reason));
    }
    match (reason, rules.inactive_action) {
        (Reason::Inactive, InactiveAction::Sleep) => Verdict::Sleep(reason),
        _ => Verdict::Delete(reason),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::upkeep::cleanup::policy::TimeRule;

    const NOW: i64 = 1_000 * DAY_MS;

    fn rules() -> Rules {
        Rules {
            bot_workspaces: false,
            ..Rules::default()
        }
    }

    fn merged_rule() -> Rules {
        Rules {
            merged: true,
            ..rules()
        }
    }

    /// Espace propre, lu, inactif depuis 40 jours.
    fn clean(reasons: &[Reason], blockers: &[Blocker]) -> Input {
        Input {
            reasons: reasons.to_vec(),
            blockers: blockers.to_vec(),
            last_activity_ms: NOW - 40 * DAY_MS,
            git_checked: true,
            git_clean: Some(true),
            bot_associated: false,
        }
    }

    fn cause(v: Verdict) -> KeepCause {
        match v {
            Verdict::Keep { cause, .. } => cause,
            other => panic!("gardé attendu : {other:?}"),
        }
    }

    #[test]
    fn fresh_workspace_never_merged() {
        let fresh = MergeEvidence {
            head_in_base: true,
            ahead: 0,
            merged_review: None,
        };
        let reasons = merge_reasons(Some(&fresh));
        assert_eq!(reasons, [Reason::Unchanged]);
        let v = evaluate(&clean(&reasons, &[]), &merged_rule(), NOW);
        assert_eq!(cause(v), KeepCause::NoRuleMatched);
        assert!(merge_reasons(None).is_empty());
        let ahead = MergeEvidence {
            head_in_base: false,
            ahead: 3,
            merged_review: None,
        };
        assert!(merge_reasons(Some(&ahead)).is_empty());
    }

    #[test]
    fn merged_cases() {
        let m = |head_in_base, ahead, merged_review| MergeEvidence {
            head_in_base,
            ahead,
            merged_review,
        };
        for e in [
            m(false, 4, Some((7, true))),
            m(true, 2, None),
            m(true, 0, Some((7, false))),
        ] {
            assert_eq!(merge_reasons(Some(&e)), [Reason::Merged], "{e:?}");
        }
        let v = evaluate(&clean(&[Reason::Merged], &[]), &merged_rule(), NOW);
        assert_eq!(v, Verdict::Delete(Reason::Merged));
    }

    #[test]
    fn protections_follow_orca() {
        // Recopié de `workspace-cleanup-evaluation.ts` (PROTECTIONS), plus le stash de Nyris.
        let orca = [
            ("active-workspace", "active-workspace"),
            ("live-agent", "agent-running"),
            ("bot-work-active", "bot-work-active"),
            ("bot-workspace-shared", "bot-workspace-shared"),
            ("bot-storage-unverified", "bot-storage-unverified"),
            ("open-pr", "open-pr"),
            ("running-terminal", "terminal-running"),
            ("terminal-liveness-unknown", "terminal-unknown"),
            ("dirty-editor-buffer", "unsaved-editor-changes"),
            ("dirty-files", "uncommitted-changes"),
            ("stashed-changes", "stashed-changes"),
            ("unpushed-commits", "unpushed-commits"),
            ("ignored-files", "ignored-files"),
            ("unknown-base", "git-unknown"),
            ("git-status-error", "git-unknown"),
            ("ssh-disconnected", "git-unknown"),
        ];
        let ours: Vec<_> = PROTECTIONS.iter().map(|(b, c)| (b.id(), c.id())).collect();
        assert_eq!(ours, orca);
        for pair in PROTECTIONS.windows(2) {
            let ((first, want), (second, _)) = (pair[0], pair[1]);
            let i = clean(&[Reason::Merged], &[second, first]);
            assert_eq!(cause(evaluate(&i, &merged_rule(), NOW)), want, "{first:?}");
        }
    }

    #[test]
    fn bot_rule_skips_ignored_and_unpushed() {
        let r = Rules::default();
        let i = clean(
            &[Reason::Bot],
            &[Blocker::IgnoredFiles, Blocker::UnpushedCommits],
        );
        assert_eq!(evaluate(&i, &r, NOW), Verdict::Delete(Reason::Bot));
        let i = clean(&[Reason::Bot], &[Blocker::DirtyFiles]);
        assert_eq!(cause(evaluate(&i, &r, NOW)), KeepCause::UncommittedChanges);
        let i = clean(&[Reason::Bot], &[Blocker::StashedChanges]);
        assert_eq!(cause(evaluate(&i, &r, NOW)), KeepCause::StashedChanges);
    }

    #[test]
    fn ignored_blocks_only_with_any_local_files() {
        let i = clean(&[Reason::Merged], &[Blocker::IgnoredFiles]);
        assert_eq!(
            cause(evaluate(&i, &merged_rule(), NOW)),
            KeepCause::IgnoredFiles
        );
        let r = Rules {
            keep_when: KeepWhen::Uncommitted,
            ..merged_rule()
        };
        assert_eq!(evaluate(&i, &r, NOW), Verdict::Delete(Reason::Merged));
    }

    #[test]
    fn no_fresh_status_keeps() {
        let mut i = clean(&[Reason::Merged], &[]);
        i.git_checked = false;
        assert_eq!(
            cause(evaluate(&i, &merged_rule(), NOW)),
            KeepCause::GitUnknown
        );
        i.git_checked = true;
        i.git_clean = None;
        assert_eq!(
            cause(evaluate(&i, &merged_rule(), NOW)),
            KeepCause::GitUnknown
        );
        i.git_clean = Some(false);
        assert_eq!(
            cause(evaluate(&i, &merged_rule(), NOW)),
            KeepCause::UncommittedChanges
        );
    }

    #[test]
    fn grace_one_hour() {
        let mut i = clean(&[Reason::Merged], &[]);
        i.last_activity_ms = NOW - 59 * 60 * 1000;
        assert_eq!(
            evaluate(&i, &merged_rule(), NOW),
            Verdict::Keep {
                cause: KeepCause::RecentlyActive,
                reason: Some(Reason::Merged),
                waiting: None
            }
        );
        i.last_activity_ms = NOW - 61 * 60 * 1000;
        assert_eq!(
            evaluate(&i, &merged_rule(), NOW),
            Verdict::Delete(Reason::Merged)
        );
    }

    /// Une seule durée écoulée pour les deux règles : 3 jours, seuils 5 et 30 → la plus proche, (3, 5).
    #[test]
    fn waiting_closest() {
        let r = Rules {
            unchanged: TimeRule {
                enabled: true,
                after_days: 5,
            },
            inactive: TimeRule {
                enabled: true,
                after_days: 30,
            },
            ..rules()
        };
        let mut i = clean(&[Reason::Unchanged], &[]);
        i.last_activity_ms = NOW - 3 * DAY_MS - 1;
        assert_eq!(
            evaluate(&i, &r, NOW),
            Verdict::Keep {
                cause: KeepCause::Waiting,
                reason: None,
                waiting: Some((3, 5))
            }
        );
        // Sans la raison « inchangé », seule la règle d'inactivité attend.
        i.reasons.clear();
        assert_eq!(
            evaluate(&i, &r, NOW),
            Verdict::Keep {
                cause: KeepCause::Waiting,
                reason: None,
                waiting: Some((3, 30))
            }
        );
    }

    #[test]
    fn not_removable_first() {
        for b in [Blocker::MainWorktree, Blocker::FolderRepo] {
            let i = clean(&[Reason::Merged], &[Blocker::Pinned, b]);
            assert_eq!(cause(evaluate(&i, &rules(), NOW)), KeepCause::NotRemovable);
        }
        let i = clean(&[Reason::Merged], &[]);
        assert_eq!(cause(evaluate(&i, &rules(), NOW)), KeepCause::RulesOff);
    }

    #[test]
    fn pinned_before_rules() {
        let i = clean(&[Reason::Merged], &[Blocker::Pinned, Blocker::DirtyFiles]);
        assert_eq!(cause(evaluate(&i, &merged_rule(), NOW)), KeepCause::Pinned);
    }

    #[test]
    fn sleep_action() {
        let mut r = Rules {
            inactive: TimeRule {
                enabled: true,
                after_days: 30,
            },
            inactive_action: InactiveAction::Sleep,
            ..rules()
        };
        let i = clean(&[], &[]);
        assert_eq!(evaluate(&i, &r, NOW), Verdict::Sleep(Reason::Inactive));
        r.inactive_action = InactiveAction::Delete;
        assert_eq!(evaluate(&i, &r, NOW), Verdict::Delete(Reason::Inactive));
        // Une autre règle reste une suppression.
        r.merged = true;
        r.inactive_action = InactiveAction::Sleep;
        let i = clean(&[Reason::Merged], &[]);
        assert_eq!(evaluate(&i, &r, NOW), Verdict::Delete(Reason::Merged));
    }

    #[test]
    fn dismissed_masks_same_fingerprint_only() {
        let fp = fingerprint("feat", "abc", Some(true), "-", NOW);
        let d = Dismissal {
            fingerprint: fp.clone(),
            classifier_version: CLASSIFIER_VERSION,
        };
        assert!(d.masks(&fp));
        assert!(!d.masks(&fingerprint("feat", "abd", Some(true), "-", NOW)));
        assert!(!d.masks(&fingerprint("feat", "abc", None, "-", NOW)));
        assert!(!d.masks(&fingerprint("feat", "abc", Some(true), "1:1:x", NOW)));
        assert!(!d.masks(&fingerprint("feat", "abc", Some(true), "-", NOW + DAY_MS)));
        let old = Dismissal {
            classifier_version: CLASSIFIER_VERSION - 1,
            ..d
        };
        assert!(!old.masks(&fp));
        assert_eq!(fp, format!("3|feat|abc|clean|-|{}", NOW / DAY_MS));
        // Un masque n'est pas une protection : `Dismissed` ne garde rien à lui seul.
        let i = clean(&[Reason::Merged], &[Blocker::Dismissed]);
        assert_eq!(
            evaluate(&i, &merged_rule(), NOW),
            Verdict::Delete(Reason::Merged)
        );
    }
}
