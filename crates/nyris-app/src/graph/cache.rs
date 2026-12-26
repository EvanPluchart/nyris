//! Lignes du graphe gardées côté app : pages de `PAGE` lignes demandées autour de ce qui est visible,
//! au plus `KEEP` lignes, celles d'une génération plus ancienne jetées.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use nyris_protocol::graph::{Segment, decode_segments};
use nyris_protocol::v1;

use crate::terminal::hyperlink::display;

/// Lignes d'une page demandée ; les pages commencent aux multiples de `PAGE`.
pub(crate) const PAGE: u32 = 300;
/// Lignes gardées au plus : au-delà, les pages les plus loin de ce qui est visible sont évincées.
pub(crate) const KEEP: usize = 5_000;

/// Une ligne décodée ; sujet et auteur (venus du dépôt) déjà échappés pour l'affichage.
#[derive(Clone, Debug, Default)]
pub(crate) struct Row {
    pub sha: Vec<u8>,
    pub parents: Vec<u32>,
    pub subject: String,
    pub author: String,
    pub time: i64,
    pub refs: Vec<u32>,
    pub lane: u16,
    pub color: u8,
    pub segments: Vec<Segment>,
}

impl From<v1::GraphRow> for Row {
    fn from(r: v1::GraphRow) -> Self {
        Row {
            segments: decode_segments(&r.segments).unwrap_or_default(),
            sha: r.sha,
            parents: r.parents,
            subject: display(&r.subject),
            author: display(&r.author),
            time: r.time,
            refs: r.refs,
            lane: u16::try_from(r.lane).unwrap_or(u16::MAX),
            color: (r.color % 8) as u8,
        }
    }
}

#[derive(Default)]
pub(crate) struct RowCache {
    generation: u64,
    rows: HashMap<u32, Row>,
    in_flight: HashSet<u32>,
}

impl RowCache {
    /// Page reçue : `generation` plus ancienne → jetée (`false`) ; plus récente → cache vidé d'abord.
    /// Sa demande n'est plus en vol dans tous les cas.
    pub(crate) fn insert(&mut self, page: v1::GraphRows) -> bool {
        self.settle(page.from);
        if page.generation < self.generation {
            return false;
        }
        if page.generation > self.generation {
            self.renew(page.generation);
        }
        for (i, row) in (page.from..).zip(page.rows) {
            self.rows.insert(i, row.into());
        }
        true
    }

    /// Demande de la page qui commence à `from` finie sans page (refus, erreur) : redemandable.
    pub(crate) fn settle(&mut self, from: u32) {
        self.in_flight.remove(&(from / PAGE * PAGE));
    }

    /// Génération `generation` (ou un autre graphe) : tout est oublié.
    pub(crate) fn renew(&mut self, generation: u64) {
        self.generation = generation;
        self.rows.clear();
        self.in_flight.clear();
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    pub(crate) fn get(&self, ix: u32) -> Option<&Row> {
        self.rows.get(&ix)
    }

    /// Indice de la ligne `sha`, si elle est gardée.
    pub(crate) fn index_of(&self, sha: &[u8]) -> Option<u32> {
        self.rows
            .iter()
            .find(|(_, r)| r.sha == sha)
            .map(|(i, _)| *i)
    }

    /// Débuts des pages à demander pour `visible` sur `ready` lignes prêtes : les pages visibles, une
    /// au-dessus et une en dessous, ni gardées entières ni en vol ; marquées en vol. Évince d'abord les
    /// pages les plus loin de `visible` au-delà de `KEEP` lignes.
    pub(crate) fn wanted(&mut self, visible: Range<usize>, ready: u32) -> Vec<u32> {
        if ready == 0 {
            return Vec::new();
        }
        let last_row = ready - 1;
        let first = (visible.start as u32).min(last_row) / PAGE;
        let last = (visible.end.saturating_sub(1) as u32).min(last_row) / PAGE;
        self.evict(first, last);
        let (lo, hi) = (first.saturating_sub(1), (last + 1).min(last_row / PAGE));
        let mut out = Vec::new();
        for page in lo..=hi {
            let start = page * PAGE;
            let end = (start + PAGE).min(ready);
            let kept = self.rows.contains_key(&start) && self.rows.contains_key(&(end - 1));
            if !kept && self.in_flight.insert(start) {
                out.push(start);
            }
        }
        out
    }

    /// Au-delà de `KEEP` lignes : les pages les plus loin des pages `first..=last` évincées.
    fn evict(&mut self, first: u32, last: u32) {
        if self.rows.len() <= KEEP {
            return;
        }
        let distance = |page: u32| first.saturating_sub(page).max(page.saturating_sub(last));
        let mut pages: Vec<u32> = self.rows.keys().map(|i| i / PAGE).collect();
        pages.sort_unstable();
        pages.dedup();
        pages.sort_by_key(|&p| std::cmp::Reverse(distance(p)));
        for page in pages {
            if self.rows.len() <= KEEP || distance(page) == 0 {
                break;
            }
            let start = page * PAGE;
            self.rows.retain(|i, _| !(start..start + PAGE).contains(i));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(generation: u64, from: u32, n: u32) -> v1::GraphRows {
        v1::GraphRows {
            generation,
            from,
            rows: (from..from + n)
                .map(|i| v1::GraphRow {
                    sha: i.to_be_bytes().to_vec(),
                    subject: format!("s{i}"),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn wanted_pages_around_visible() {
        let mut c = RowCache::default();
        assert_eq!(c.wanted(650..700, 10_000), [300, 600, 900]);
        assert!(c.wanted(650..700, 10_000).is_empty(), "déjà en vol");
        // Début : aucune page au-dessus ; une page partielle (flux en cours) est redemandée.
        let mut c = RowCache::default();
        assert_eq!(c.wanted(0..30, 450), [0, 300]);
        c.insert(page(1, 0, 300));
        c.insert(page(1, 300, 100));
        assert!(c.wanted(0..30, 400).is_empty());
        assert_eq!(c.wanted(0..30, 450), [300], "page 300 incomplète");
        assert!(c.wanted(0..30, 0).is_empty());
    }

    #[test]
    fn stale_generation_dropped() {
        let mut c = RowCache::default();
        assert!(c.insert(page(2, 0, 3)));
        assert!(!c.insert(page(1, 300, 3)));
        assert!(c.get(300).is_none());
        assert_eq!(c.get(1).unwrap().subject, "s1");
        assert_eq!(c.generation(), 2);
    }

    #[test]
    fn newer_generation_clears() {
        let mut c = RowCache::default();
        c.insert(page(1, 0, 3));
        c.insert(page(1, 300, 3));
        assert!(c.insert(page(2, 300, 2)));
        assert!(c.get(0).is_none(), "ancienne génération gardée");
        assert_eq!(c.get(301).unwrap().subject, "s301");
        assert_eq!(c.generation(), 2);
    }

    #[test]
    fn evicts_far_pages_over_5000() {
        let mut c = RowCache::default();
        for p in 0..21 {
            c.insert(page(1, p * PAGE, PAGE));
        }
        assert_eq!(c.rows.len(), 6300);
        c.wanted(0..30, 6300);
        assert!(c.rows.len() <= KEEP, "{}", c.rows.len());
        assert!(c.get(0).is_some() && c.get(300).is_some());
        assert!(c.get(6000).is_none(), "la plus loin gardée");
    }

    /// Sujet et auteur venus du dépôt : caractères cachés et sauts de ligne échappés ; segments décodés.
    #[test]
    fn untrusted_text_escaped() {
        let mut c = RowCache::default();
        let mut p = page(1, 0, 1);
        p.rows[0].subject = "abc\u{202e}fed\nx".into();
        p.rows[0].author = "Ève\u{200b}".into();
        p.rows[0].segments = nyris_protocol::graph::encode_segments(&[Segment {
            kind: nyris_protocol::graph::SegKind::Through,
            from: 1,
            to: 0,
            color: 3,
        }]);
        c.insert(p);
        let r = c.get(0).unwrap();
        assert_eq!(r.subject, "abc\\u{202e}fed\\u{a}x");
        assert_eq!(r.author, "Ève\\u{200b}");
        assert_eq!(r.segments.len(), 1);
    }
}
