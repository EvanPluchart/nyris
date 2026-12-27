//! Cadence des lectures d'hébergeur, par dépôt (pur : l'horloge est passée, en ms).
//!
//! Valeurs et règles d'Orca (MIT), code écrit pour Nyris : intervalles par priorité
//! (`review-refresh-policy.ts`), répit et plafond (`pr-refresh-pacing.ts`), 20 lectures par 5 min et 10 s
//! (`pr-refresh-coordinator.ts:50`). Orca les applique par branche et globalement ; Nyris interroge par
//! dépôt et compte par hôte (spec J5 §5.13, calcul au §9.3).

use std::collections::{HashMap, VecDeque};
use std::time::Duration;

/// Lectures comptées (non-304) d'arrière-plan au plus, par hôte et par `WINDOW_MS` glissantes.
pub(crate) const CAP: usize = 20;
const WINDOW_MS: i64 = 5 * 60_000;
/// Répit entre deux interrogations d'un même dépôt.
const RESPITE_MS: i64 = 10_000;
/// Attente après une poussée avant de relire.
const AFTER_PUSH_MS: i64 = 2_500;
/// Revue d'une échéance retenue (plafond, hors ligne, disjoncteur).
const BLOCKED_MS: i64 = 5_000;
/// Lectures comptées d'un tour au pire (liste, puis GraphQL ; §9.3).
const ROUND_READS: usize = 2;

/// Priorité d'un dépôt : la plus haute de ses espaces (ordre : `Selected` d'abord).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub(crate) enum Priority {
    /// Un espace sélectionné (fenêtre active).
    Selected,
    /// Un espace montré.
    Shown,
    /// Un espace à terminal vivant.
    Live,
    #[default]
    Other,
}

/// État de la PR d'un espace, pour son intervalle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RepoState {
    Open,
    /// Pas encore de PR.
    NoReview,
    /// Fusionnée, vérifications en cours.
    MergedPending,
    /// Fusionnée, vérifications finies : plus rien à relire.
    Merged,
    Closed,
}

/// Intervalle de relecture (table du §5.13) ; `factor` : 1 (`default`), 5 (`reduced`), 10 (`minimal`), 0
/// (`off`). `None` : jamais.
pub(crate) fn interval(p: Priority, state: RepoState, factor: u32) -> Option<Duration> {
    use Priority as P;
    use RepoState as S;
    let secs: u64 = match (p, state) {
        (P::Other, _) | (_, S::Merged) | (P::Live, S::Closed) => return None,
        (P::Selected | P::Shown, S::Closed) => 15 * 60,
        (P::Selected, _) => 60,
        (P::Shown, S::NoReview) => 5 * 60,
        (P::Shown, _) => 120,
        (P::Live, S::NoReview) => 15 * 60,
        (P::Live, _) => 10 * 60,
    };
    (factor > 0).then(|| Duration::from_secs(secs * u64::from(factor)))
}

/// Un dépôt suivi : `provider`, hôte (en minuscules), chemin.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct RepoKey {
    pub provider: String,
    pub host: String,
    pub repo: String,
}

#[derive(Debug, Clone, Default)]
struct Slot {
    priority: Priority,
    every: Option<Duration>,
    /// Début de la dernière interrogation.
    last: Option<i64>,
    /// Relecture demandée (`ForgeRefresh`) : passe l'intervalle, le répit et le plafond.
    forced: bool,
    /// Relecture demandée hors geste (aperçu du nettoyage) : passe l'intervalle, pas le répit ni le
    /// plafond.
    soon: bool,
    /// Poussée : relecture à partir de.
    pushed: Option<i64>,
}

/// Cadence des dépôts d'un hôte : intervalle par dépôt, répit, plafond de lectures comptées.
#[derive(Debug, Default)]
pub(crate) struct Pacer {
    repos: HashMap<RepoKey, Slot>,
    /// Lectures comptées d'arrière-plan des 5 dernières min : (instant, dépôt sélectionné).
    reads: VecDeque<(i64, bool)>,
}

impl Pacer {
    /// Pose la priorité et l'intervalle de `repo` (ajouté au besoin).
    pub(crate) fn set(&mut self, repo: &RepoKey, priority: Priority, every: Option<Duration>) {
        let slot = self.repos.entry(repo.clone()).or_default();
        slot.priority = priority;
        slot.every = every;
    }

    /// Oublie les dépôts hors de `keep`.
    pub(crate) fn retain(&mut self, keep: impl Fn(&RepoKey) -> bool) {
        self.repos.retain(|k, _| keep(k));
    }

    /// Relecture demandée (`ForgeRefresh`, geste) : due aussitôt.
    pub(crate) fn force(&mut self, repo: &RepoKey) {
        self.repos.entry(repo.clone()).or_default().forced = true;
    }

    /// Relecture demandée hors geste (aperçu du nettoyage) : due le répit passé, sous le plafond et les
    /// planchers.
    pub(crate) fn soon(&mut self, repo: &RepoKey) {
        self.repos.entry(repo.clone()).or_default().soon = true;
    }

    /// Poussée réussie à `now` : relue 2,5 s après (et jamais avant le répit).
    pub(crate) fn after_push(&mut self, repo: &RepoKey, now: i64) {
        self.repos.entry(repo.clone()).or_default().pushed = Some(now + AFTER_PUSH_MS);
    }

    /// Relecture demandée ou poussée échue : un geste (planchers et plafond passés, jamais le disjoncteur).
    pub(crate) fn urgent(&self, repo: &RepoKey, now: i64) -> bool {
        self.repos
            .get(repo)
            .is_some_and(|s| s.forced || s.pushed.is_some_and(|at| at <= now && respite(s, now)))
    }

    /// Dépôts à interroger à `now`, priorité la plus haute d'abord. Le tour vérifie la place (`room`) :
    /// plafond atteint, il ne lit rien et marque ses résumés `stale` (repoussé).
    pub(crate) fn due(&self, now: i64) -> Vec<RepoKey> {
        let mut due: Vec<(&RepoKey, &Slot)> = self
            .repos
            .iter()
            .filter(|(k, s)| self.urgent(k, now) || periodic(s, now) || (s.soon && respite(s, now)))
            .collect();
        due.sort_by(|a, b| (a.1.priority, a.0).cmp(&(b.1.priority, b.0)));
        due.into_iter().map(|(k, _)| k.clone()).collect()
    }

    /// Une lecture comptable de `priority` peut partir à `now`. Le plafond vaut pour toutes les priorités ;
    /// `Selected` a en plus la part que `left` réserve, les autres sont repoussées d'abord.
    pub(crate) fn room(&self, priority: Priority, now: i64) -> bool {
        match priority {
            Priority::Selected => self.window(now) < CAP,
            _ => self.left(now) > 0,
        }
    }

    /// Lectures encore permises aux priorités 2 et 3 : le plafond, moins celles des 5 dernières min hors
    /// sélection, moins la part que la sélection peut prendre sur 5 min (jamais repoussée).
    fn left(&self, now: i64) -> usize {
        let others = self
            .reads
            .iter()
            .filter(|(at, sel)| !sel && now - at < WINDOW_MS)
            .count();
        let selected: usize = self
            .repos
            .values()
            .filter(|s| s.priority == Priority::Selected)
            .filter_map(|s| s.every)
            .map(|e| {
                let per = (WINDOW_MS as u128).div_ceil(e.as_millis().max(1));
                ROUND_READS * usize::try_from(per).unwrap_or(usize::MAX)
            })
            .sum();
        CAP.saturating_sub(others).saturating_sub(selected)
    }

    /// Interrogation de `repo` commencée à `now`.
    pub(crate) fn polled(&mut self, repo: &RepoKey, now: i64) {
        let slot = self.repos.entry(repo.clone()).or_default();
        slot.last = Some(now);
        (slot.forced, slot.soon) = (false, false);
        if slot.pushed.is_some_and(|at| at <= now) {
            slot.pushed = None;
        }
    }

    /// Une lecture comptée (non-304, d'arrière-plan) à `now`, d'un dépôt de priorité `priority`. Un 304
    /// ne l'appelle pas.
    pub(crate) fn counted(&mut self, priority: Priority, now: i64) {
        while self
            .reads
            .front()
            .is_some_and(|(at, _)| now - at >= WINDOW_MS)
        {
            self.reads.pop_front();
        }
        self.reads.push_back((now, priority == Priority::Selected));
    }

    /// Lectures comptées des 5 dernières min (toutes priorités).
    pub(crate) fn window(&self, now: i64) -> usize {
        self.reads
            .iter()
            .filter(|(at, _)| now - at < WINDOW_MS)
            .count()
    }

    /// Prochaine échéance après `now` (ms), demandes comprises. Une échéance passée mais retenue
    /// (plafond, recul hors ligne, disjoncteur) est revue `BLOCKED_MS` plus tard, pas en boucle.
    pub(crate) fn next(&self, now: i64) -> Option<i64> {
        self.repos
            .values()
            .filter_map(|s| {
                if s.forced {
                    return Some(now + BLOCKED_MS);
                }
                let periodic = match (s.last, s.every) {
                    (None, Some(_)) => Some(i64::MIN),
                    (Some(last), Some(e)) => Some(last + millis(e)),
                    _ => None,
                };
                let pushed = s
                    .pushed
                    .map(|at| at.max(s.last.map_or(at, |l| l + RESPITE_MS)));
                let soon = s.soon.then(|| s.last.map_or(now, |l| l + RESPITE_MS));
                let t = periodic.into_iter().chain(pushed).chain(soon).min()?;
                Some(if t <= now { now + BLOCKED_MS } else { t })
            })
            .min()
    }
}

fn millis(d: Duration) -> i64 {
    i64::try_from(d.as_millis()).unwrap_or(i64::MAX)
}

fn respite(s: &Slot, now: i64) -> bool {
    s.last.is_none_or(|last| now - last >= RESPITE_MS)
}

/// Intervalle échu (jamais interrogé : aussitôt), répit passé.
fn periodic(s: &Slot, now: i64) -> bool {
    let Some(every) = s.every else { return false };
    respite(s, now) && s.last.is_none_or(|last| now - last >= millis(every))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: usize) -> RepoKey {
        RepoKey {
            provider: "github".into(),
            host: "github.com".into(),
            repo: format!("o/r{n:02}"),
        }
    }

    /// Chaque case du §5.13 ; `reduced` ×5, `minimal` ×10 ; `off` : jamais.
    #[test]
    fn interval_table() {
        use Priority as P;
        use RepoState as S;
        let s = |n: u64| Some(Duration::from_secs(n));
        let table = [
            (P::Selected, [s(60), s(60), s(60), s(900)]),
            (P::Shown, [s(120), s(300), s(120), s(900)]),
            (P::Live, [s(600), s(900), s(600), None]),
            (P::Other, [None, None, None, None]),
        ];
        for (p, row) in table {
            let states = [S::Open, S::NoReview, S::MergedPending, S::Closed];
            for (state, want) in states.into_iter().zip(row) {
                assert_eq!(interval(p, state, 1), want, "{p:?} {state:?}");
                assert_eq!(
                    interval(p, state, 5),
                    want.map(|d| d * 5),
                    "{p:?} {state:?} reduced"
                );
                assert_eq!(interval(p, state, 10), want.map(|d| d * 10));
                assert_eq!(interval(p, state, 0), None, "off");
            }
            assert_eq!(interval(p, S::Merged, 1), None, "fusionnée : arrêt");
        }
    }

    /// 12 dépôts d'un hôte (1 sélectionné, 3 montrés, 8 à terminal vivant), chaque tour coûtant 2 lectures
    /// comptées, sur 30 min d'horloge : jamais plus de 20 lectures comptées en 5 min glissantes ; le
    /// sélectionné interrogé toutes les 60 s (sa part réservée) ; les autres sont repoussés d'abord.
    #[test]
    fn cadence_by_priority() {
        let mut pacer = Pacer::default();
        let prio = |n: usize| match n {
            0 => Priority::Selected,
            1..=3 => Priority::Shown,
            _ => Priority::Live,
        };
        for n in 0..12 {
            pacer.set(&key(n), prio(n), interval(prio(n), RepoState::Open, 1));
        }
        let mut selected_polls = Vec::new();
        let mut live_polls = 0;
        for second in 0..1800 {
            let now = second * 1000;
            for repo in pacer.due(now) {
                let n: usize = repo.repo[3..].parse().unwrap();
                if !pacer.room(prio(n), now) {
                    continue;
                }
                pacer.polled(&repo, now);
                pacer.counted(prio(n), now);
                if pacer.room(prio(n), now) {
                    pacer.counted(prio(n), now);
                }
                if n == 0 {
                    selected_polls.push(now);
                }
                if n >= 4 {
                    live_polls += 1;
                }
                assert!(
                    pacer.window(now) <= CAP,
                    "{} à {second} s",
                    pacer.window(now)
                );
            }
        }
        let expected: Vec<i64> = (0..30).map(|m| m * 60_000).collect();
        assert_eq!(selected_polls, expected, "sélectionné toutes les 60 s");
        assert!(
            live_polls < 8 * 3,
            "priorité 3 repoussée par le plafond : {live_polls}"
        );
    }

    /// Un 304 n'est pas compté : 30 tours calmes de 12 dépôts montrés ne retardent rien.
    #[test]
    fn three_oh_four_not_counted() {
        let mut pacer = Pacer::default();
        for n in 0..12 {
            pacer.set(&key(n), Priority::Shown, Some(Duration::from_secs(120)));
        }
        for round in 0..30 {
            let now = round * 120_000;
            let due = pacer.due(now);
            assert_eq!(due.len(), 12, "tour {round}");
            for repo in due {
                assert!(pacer.room(Priority::Shown, now));
                pacer.polled(&repo, now);
            }
        }
        assert_eq!(pacer.window(30 * 120_000), 0);
    }

    /// Relecture « bientôt » (aperçu du nettoyage) : due le répit passé, jamais un geste (plafond et
    /// planchers comptent) ; la lecture l'éteint.
    #[test]
    fn soon_is_due_not_urgent() {
        let mut pacer = Pacer::default();
        let k = key(0);
        pacer.set(&k, Priority::Live, Some(Duration::from_secs(600)));
        pacer.polled(&k, 0);
        pacer.soon(&k);
        assert!(pacer.due(5_000).is_empty(), "répit de 10 s");
        assert_eq!(pacer.next(5_000), Some(10_000));
        assert_eq!(pacer.due(10_000), std::slice::from_ref(&k));
        assert!(!pacer.urgent(&k, 10_000), "pas un geste");
        pacer.polled(&k, 10_000);
        assert!(pacer.due(10_001).is_empty());
        assert_eq!(pacer.next(10_001), Some(610_000));
    }

    /// `ForgeRefresh` passe l'intervalle, le répit et le plafond ; une poussée attend 2,5 s et le répit.
    #[test]
    fn forced_and_pushed() {
        let mut pacer = Pacer::default();
        let k = key(0);
        pacer.set(&k, Priority::Live, Some(Duration::from_secs(600)));
        pacer.polled(&k, 0);
        assert!(pacer.due(1_000).is_empty());
        pacer.force(&k);
        assert_eq!(
            pacer.next(1_000),
            Some(6_000),
            "demande retenue : revue 5 s après"
        );
        assert_eq!(pacer.due(1_000), std::slice::from_ref(&k));
        assert!(pacer.urgent(&k, 1_000));
        pacer.polled(&k, 1_000);
        assert!(pacer.due(1_001).is_empty());
        pacer.after_push(&k, 2_000);
        assert!(pacer.due(4_400).is_empty(), "2,5 s");
        assert!(pacer.due(10_999).is_empty(), "répit de 10 s");
        assert_eq!(pacer.due(11_000), std::slice::from_ref(&k));
        assert_eq!(pacer.next(5_000), Some(11_000));
        assert_eq!(
            pacer.next(11_000),
            Some(16_000),
            "échéance retenue : revue 5 s après"
        );
        pacer.polled(&k, 11_000);
        assert!(!pacer.urgent(&k, 11_000));
        assert_eq!(pacer.next(11_000), Some(611_000));
    }
}
