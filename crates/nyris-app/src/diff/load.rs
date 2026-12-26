//! Chargement à la demande du diff combiné (Orca : `combined-diff-on-demand-load.ts`). Pur : l'horloge
//! est passée. Les 6 premiers fichiers à l'ouverture, puis ceux du haut de la vue et les 5 suivants ;
//! 3 requêtes en vol au plus ; 30 s par fichier ; un fichier de plus de 10 000 lignes changées attend
//! un clic.

use std::time::{Duration, Instant};

use nyris_protocol::v1;

/// Fichiers voulus après celui du haut de la vue (surbalayage).
pub(crate) const OVERSCAN: usize = 5;
/// Requêtes `GitDiffFile` en vol au plus.
pub(crate) const IN_FLIGHT: usize = 3;
/// Lignes changées au-delà desquelles un fichier ne se charge que sur un clic.
pub(crate) const HUGE: u64 = 10_000;
/// Délai d'un fichier, puis « Chargement impossible — Réessayer ».
pub(crate) const TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Load {
    Pending,
    /// Requête partie à cet instant.
    Loading(Instant),
    Loaded,
    Failed,
    /// Trop gros : chargé sur un clic seulement.
    Manual,
}

pub(crate) struct Loader {
    pub(crate) states: Vec<Load>,
    /// Fichiers demandés hors de la vue (clic, F7), servis d'abord.
    forced: Vec<usize>,
}

/// Lignes changées d'une entrée de la liste.
pub(crate) fn changed_lines(e: &v1::DiffFileEntry) -> u64 {
    u64::from(e.additions) + u64::from(e.deletions)
}

impl Loader {
    pub(crate) fn new(entries: &[v1::DiffFileEntry]) -> Self {
        let states = entries
            .iter()
            .map(|e| match changed_lines(e) > HUGE {
                true => Load::Manual,
                false => Load::Pending,
            })
            .collect();
        Self {
            states,
            forced: Vec::new(),
        }
    }

    pub(crate) fn in_flight(&self) -> usize {
        self.states
            .iter()
            .filter(|s| matches!(s, Load::Loading(_)))
            .count()
    }

    /// Fichiers à demander maintenant, `top_file` en haut de la vue : les demandés hors vue, puis
    /// `top_file ..= top_file + 5` (à l'ouverture, 0 : les 6 premiers) ; jamais un manuel ; dans la
    /// place laissée par les requêtes en vol.
    pub(crate) fn wanted(&self, top_file: usize) -> Vec<usize> {
        let room = IN_FLIGHT.saturating_sub(self.in_flight());
        let window = top_file..(top_file + OVERSCAN + 1).min(self.states.len());
        let mut out: Vec<usize> = Vec::new();
        for ix in self.forced.iter().copied().chain(window) {
            if self.states.get(ix) == Some(&Load::Pending) && !out.contains(&ix) {
                out.push(ix);
            }
        }
        out.truncate(room);
        out
    }

    pub(crate) fn start(&mut self, ix: usize, now: Instant) {
        self.forced.retain(|f| *f != ix);
        if let Some(s) = self.states.get_mut(ix) {
            *s = Load::Loading(now);
        }
    }

    /// Réponse arrivée : `Loaded` ou `Failed`. Rend faux si le fichier n'attendait plus (délai passé) :
    /// la réponse est ignorée.
    pub(crate) fn done(&mut self, ix: usize, ok: bool) -> bool {
        match self.states.get_mut(ix) {
            Some(s @ Load::Loading(_)) => {
                *s = if ok { Load::Loaded } else { Load::Failed };
                true
            }
            _ => false,
        }
    }

    /// Requêtes parties depuis 30 s ou plus à `now` : en échec, rendues.
    pub(crate) fn timed_out(&mut self, now: Instant) -> Vec<usize> {
        let mut out = Vec::new();
        for (ix, s) in self.states.iter_mut().enumerate() {
            if let Load::Loading(at) = *s
                && now.saturating_duration_since(at) >= TIMEOUT
            {
                *s = Load::Failed;
                out.push(ix);
            }
        }
        out
    }

    /// Clic sur « Charger » ou « Réessayer », ou F7 : demandé au prochain tour, où qu'il soit.
    pub(crate) fn request(&mut self, ix: usize) {
        if let Some(s) = self.states.get_mut(ix)
            && matches!(s, Load::Pending | Load::Manual | Load::Failed)
        {
            *s = Load::Pending;
            if !self.forced.contains(&ix) {
                self.forced.push(ix);
            }
        }
    }

    pub(crate) fn state(&self, ix: usize) -> Option<Load> {
        self.states.get(ix).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(n: usize) -> Vec<v1::DiffFileEntry> {
        (0..n)
            .map(|i| v1::DiffFileEntry {
                path: format!("f{i}.rs"),
                additions: 1,
                ..Default::default()
            })
            .collect()
    }

    /// Tout ce que `wanted` rend part, puis répond : rend les fichiers demandés, dans l'ordre.
    fn settle(l: &mut Loader, top: usize, now: Instant) -> Vec<usize> {
        let mut asked = Vec::new();
        loop {
            let w = l.wanted(top);
            if w.is_empty() {
                return asked;
            }
            for ix in w {
                l.start(ix, now);
                asked.push(ix);
            }
            for ix in asked.clone() {
                l.done(ix, true);
            }
        }
    }

    #[test]
    fn six_first_then_overscan() {
        let now = Instant::now();
        let mut l = Loader::new(&entries(30));
        assert_eq!(settle(&mut l, 0, now), [0, 1, 2, 3, 4, 5]);
        assert_eq!(settle(&mut l, 10, now), [10, 11, 12, 13, 14, 15]);
        // Près de la fin : borné à la liste.
        assert_eq!(settle(&mut l, 28, now), [28, 29]);
    }

    #[test]
    fn manual_over_10000() {
        let now = Instant::now();
        let mut e = entries(3);
        e[1].additions = 9_000;
        e[1].deletions = 3_400;
        let mut l = Loader::new(&e);
        assert_eq!(l.state(1), Some(Load::Manual));
        assert_eq!(settle(&mut l, 0, now), [0, 2]);
        l.request(1);
        assert_eq!(l.wanted(0), [1]);
    }

    #[test]
    fn three_in_flight() {
        let now = Instant::now();
        let mut l = Loader::new(&entries(300));
        let w = l.wanted(0);
        assert_eq!(w, [0, 1, 2]);
        for ix in w {
            l.start(ix, now);
        }
        assert!(l.wanted(0).is_empty() && l.wanted(100).is_empty());
        l.request(200);
        assert!(l.wanted(0).is_empty(), "le clic attend aussi une place");
        l.done(1, true);
        assert_eq!(l.wanted(0), [200], "demandé d'abord");
        assert_eq!(l.in_flight(), 2);
    }

    #[test]
    fn timeout_after_30s() {
        let t0 = Instant::now();
        let mut l = Loader::new(&entries(4));
        l.start(0, t0);
        l.start(1, t0 + Duration::from_secs(10));
        assert!(l.timed_out(t0 + Duration::from_secs(29)).is_empty());
        assert_eq!(l.timed_out(t0 + TIMEOUT), [0]);
        assert_eq!(l.state(0), Some(Load::Failed));
        // Réponse tardive : ignorée.
        assert!(!l.done(0, true));
        assert_eq!(l.state(0), Some(Load::Failed));
        l.request(0);
        assert_eq!(l.wanted(3), [0, 3], "le demandé d'abord");
        assert_eq!(l.timed_out(t0 + Duration::from_secs(40)), [1]);
    }
}
