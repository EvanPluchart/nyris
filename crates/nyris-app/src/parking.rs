//! Stationnement des onglets cachés (spec J4 §5.5) : un onglet caché lâche ses vues après 30 s ; les
//! 4 onglets cachés les plus récents de l'app (tous espaces confondus) restent chauds 5 min.
//! Stationné, il ne garde rien côté app ; ses terminaux tournent dans le démon, et le retour
//! (`TerminalAttach`) rend l'instantané.
//!
//! Valeurs reprises d'Orca (licence MIT, commit `aa011193`) :
//! `terminal-pane/parking/retention/terminal-hidden-view-parking.ts:11-17` (30 s, 5 min ; Orca garde 6
//! onglets chauds, Nyris 4). Orca ne classe que les onglets déjà cachés depuis 30 s et garde toujours le
//! dernier caché ; ici, le rang se compte sur tous les onglets cachés de l'app (spec). Valeurs et règle
//! seulement, code écrit pour Nyris.

use std::time::{Duration, Instant};

use gpui::SharedString;
use serde_json::Value;

use crate::settings::Settings;

/// Onglet d'une disposition : (disposition, onglet).
pub(crate) type TabKey = (SharedString, String);

/// Règle de stationnement.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Policy {
    /// Caché depuis au moins ce délai : stationné ; zéro : jamais (`tabs.park_after_s` à 0).
    pub(crate) after: Duration,
    /// Onglets cachés les plus récents gardés chauds…
    pub(crate) warm: usize,
    /// … tant qu'ils le sont depuis moins que ce délai.
    pub(crate) warm_for: Duration,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            after: Duration::from_secs(30),
            warm: 4,
            warm_for: Duration::from_secs(5 * 60),
        }
    }
}

/// Plafond de `tabs.park_after_s` : un jour. Au-delà d'environ 9,2e9 s, la minuterie de gpui
/// (`dispatch_after`, convertie en i64) part tout de suite et se réarme sans fin.
const MAX_PARK_AFTER_S: u64 = 24 * 3600;

impl Policy {
    /// `tabs.park_after_s` de `settings.json` (secondes, défaut 30, 0 = jamais, plafonné à un
    /// jour) ; une valeur invalide garde le défaut.
    pub(crate) fn from_settings(settings: &Settings) -> Self {
        let after = settings
            .root_value("tabs")
            .and_then(|t| t.get("park_after_s"))
            .and_then(Value::as_u64);
        let mut policy = Self::default();
        if let Some(after) = after {
            policy.after = Duration::from_secs(after.min(MAX_PARK_AFTER_S));
        }
        policy
    }

    /// Délai propre à chaque onglet caché : `warm_for` pour les `warm` plus récents, sinon `after`.
    fn limits<'a>(
        &self,
        hidden: &'a [(TabKey, Instant)],
    ) -> impl Iterator<Item = (&'a TabKey, Instant)> {
        let mut ranked: Vec<&(TabKey, Instant)> = hidden.iter().collect();
        ranked.sort_by_key(|(_, since)| std::cmp::Reverse(*since));
        let (after, warm, warm_for) = (self.after, self.warm, self.warm_for);
        ranked
            .into_iter()
            .enumerate()
            .filter(move |_| !after.is_zero())
            .filter_map(move |(rank, (key, since))| {
                let limit = if rank < warm {
                    warm_for.max(after)
                } else {
                    after
                };
                // Délai hors de portée d'un `Instant` (réglage immense) : jamais stationné.
                Some((key, since.checked_add(limit)?))
            })
    }
}

/// Onglets cachés (`hidden` : depuis quand) à stationner à `now`.
pub(crate) fn to_park(hidden: &[(TabKey, Instant)], now: Instant, policy: &Policy) -> Vec<TabKey> {
    policy
        .limits(hidden)
        .filter(|(_, due)| *due <= now)
        .map(|(key, _)| key.clone())
        .collect()
}

/// Prochaine échéance de stationnement ; `None` : rien à stationner.
pub(crate) fn next_deadline(hidden: &[(TabKey, Instant)], policy: &Policy) -> Option<Instant> {
    policy.limits(hidden).map(|(_, due)| due).min()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(tab: &str) -> TabKey {
        ("main".into(), tab.into())
    }

    /// Cachés depuis `ago` (secondes) à `now`.
    fn hidden(now: Instant, ago: &[(&str, u64)]) -> Vec<(TabKey, Instant)> {
        ago.iter()
            .map(|(tab, s)| (key(tab), now - Duration::from_secs(*s)))
            .collect()
    }

    #[test]
    fn policy_rules() {
        let now = Instant::now() + Duration::from_secs(3600);
        let policy = Policy::default();
        // Cinq cachés : les quatre plus récents restent chauds (< 5 min) ; le plus ancien, au-delà
        // des quatre et caché depuis 30 s au moins, est stationné.
        let five = hidden(
            now,
            &[("a", 31), ("b", 120), ("c", 180), ("d", 240), ("e", 360)],
        );
        assert_eq!(to_park(&five, now, &policy), [key("e")]);
        // Le rang et la durée se distinguent : un cinquième stationne à 30 s (le quatrième, caché
        // depuis 31 s, reste chaud), un chaud à 5 min.
        let fifth = hidden(
            now,
            &[("a", 10), ("b", 20), ("c", 25), ("d", 31), ("e", 40)],
        );
        assert_eq!(to_park(&fifth, now, &policy), [key("e")]);
        let old = hidden(now, &[("a", 10), ("b", 301)]);
        assert_eq!(to_park(&old, now, &policy), [key("b")]);
        let fresh = hidden(now, &[("a", 1), ("b", 2), ("c", 3), ("d", 4), ("e", 29)]);
        assert!(to_park(&fresh, now, &policy).is_empty(), "pas encore 30 s");
        assert_eq!(
            next_deadline(&fresh, &policy),
            Some(now + Duration::from_secs(1)),
            "le cinquième, à 30 s"
        );
        // Réglage à 0 : jamais.
        let never = Policy {
            after: Duration::ZERO,
            ..Policy::default()
        };
        assert!(to_park(&five, now, &never).is_empty());
        assert_eq!(next_deadline(&five, &never), None);
        assert_eq!(next_deadline(&[], &policy), None);
    }

    /// `tabs.park_after_s` immense (« jamais » écrit en nombre) : aucune échéance, aucune panique.
    #[test]
    fn huge_delay_never_parks() {
        let now = Instant::now();
        let huge = Policy {
            after: Duration::from_secs(u64::MAX),
            ..Policy::default()
        };
        let five = hidden(now, &[("a", 0), ("b", 0), ("c", 0), ("d", 0), ("e", 0)]);
        assert!(to_park(&five, now, &huge).is_empty());
        assert_eq!(next_deadline(&five, &huge), None);
        // Lu des réglages : plafonné à un jour, la minuterie reste dans la portée de gpui.
        let mut settings = Settings::default();
        let json = serde_json::json!({ "park_after_s": u64::MAX });
        settings.set_root_value("tabs", json);
        let read = Policy::from_settings(&settings);
        assert_eq!(read.after, Duration::from_secs(24 * 3600));
        assert_eq!(
            next_deadline(&five, &read),
            Some(now + Duration::from_secs(24 * 3600))
        );
    }

    #[test]
    fn policy_reads_settings() {
        let settings = |json: &str| {
            let mut s = Settings::default();
            s.set_root_value("tabs", serde_json::from_str(json).unwrap());
            s
        };
        assert_eq!(
            Policy::from_settings(&Settings::default()),
            Policy::default()
        );
        let off = Policy::from_settings(&settings(r#"{"park_after_s":0}"#));
        assert_eq!(off.after, Duration::ZERO);
        let ten = Policy::from_settings(&settings(r#"{"park_after_s":10}"#));
        assert_eq!(ten.after, Duration::from_secs(10));
        let bad = Policy::from_settings(&settings(r#"{"park_after_s":"x"}"#));
        assert_eq!(bad, Policy::default());
    }
}
