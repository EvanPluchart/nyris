//! Lignes du graphe gardées côté app : pages de `PAGE` lignes demandées autour de ce qui est visible,
//! au plus `KEEP` lignes, celles d'une génération plus ancienne jetées.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::time::Duration;

use nyris_protocol::graph::{Segment, decode_segments};
use nyris_protocol::v1;

use crate::terminal::hyperlink::display;

/// Lignes d'une page demandée ; les pages commencent aux multiples de `PAGE`.
pub(crate) const PAGE: u32 = 300;
/// Lignes gardées au plus : au-delà, les pages les plus loin de ce qui est visible sont évincées.
pub(crate) const KEEP: usize = 5_000;
/// Délai avant de redemander une page en échec : doublé à chaque échec, borné.
pub(crate) const RETRY_MIN: Duration = Duration::from_secs(2);
const RETRY_MAX: Duration = Duration::from_secs(30);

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
    /// Pages en échec : dernier délai, et bloquée (pas redemandée) tant qu'il court.
    failed: HashMap<u32, (Duration, bool)>,
    /// Pages coupées par le démon (4 Mio) : fin des lignes servies. Le reste n'est jamais lu.
    cut: HashMap<u32, u32>,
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
        let start = page.from / PAGE * PAGE;
        self.failed.remove(&start);
        // Moins de lignes que demandées alors que d'autres étaient prêtes : page coupée.
        let want = PAGE.min(page.ready.saturating_sub(page.from)) as usize;
        if page.rows.len() < want {
            self.cut.insert(start, page.from + page.rows.len() as u32);
        }
        for (i, row) in (page.from..).zip(page.rows) {
            self.rows.insert(i, row.into());
        }
        true
    }

    /// Page de `from` en échec : bloquée ; rend le délai avant de la redemander (2 s, doublé, 30 s
    /// au plus).
    pub(crate) fn fail(&mut self, from: u32) -> Duration {
        let start = from / PAGE * PAGE;
        self.in_flight.remove(&start);
        let entry = self.failed.entry(start).or_insert((Duration::ZERO, true));
        entry.0 = (entry.0 * 2).clamp(RETRY_MIN, RETRY_MAX);
        entry.1 = true;
        entry.0
    }

    /// Délai écoulé ou geste : la page de `from` (toutes si `None`) redemandable.
    pub(crate) fn unblock(&mut self, from: Option<u32>) {
        for (start, entry) in &mut self.failed {
            if from.is_none_or(|f| f / PAGE * PAGE == *start) {
                entry.1 = false;
            }
        }
    }

    /// La ligne `ix` est dans une page en échec, bloquée.
    pub(crate) fn failed(&self, ix: u32) -> bool {
        self.failed.get(&(ix / PAGE * PAGE)).is_some_and(|e| e.1)
    }

    /// La ligne `ix` est après la coupure de sa page : jamais lue.
    pub(crate) fn is_cut(&self, ix: u32) -> bool {
        self.cut
            .get(&(ix / PAGE * PAGE))
            .is_some_and(|end| ix >= *end)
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
        self.failed.clear();
        self.cut.clear();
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
            let kept = self.cut.contains_key(&start)
                || (self.rows.contains_key(&start) && self.rows.contains_key(&(end - 1)));
            let blocked = self.failed.get(&start).is_some_and(|e| e.1);
            if !kept && !blocked && self.in_flight.insert(start) {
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
            self.cut.remove(&start);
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

    /// Échec : bloquée, délai doublé jusqu'à 30 s ; débloquée, redemandée ; une page reçue l'oublie.
    #[test]
    fn failed_page_backs_off() {
        let mut c = RowCache::default();
        assert_eq!(c.wanted(0..30, 300), [0]);
        let delays: Vec<u64> = (0..6).map(|_| c.fail(0).as_secs()).collect();
        assert_eq!(delays, [2, 4, 8, 16, 30, 30]);
        assert!(c.failed(5));
        assert!(c.wanted(0..30, 300).is_empty(), "bloquée");
        c.unblock(Some(10));
        assert_eq!(c.wanted(0..30, 300), [0]);
        c.insert(page(1, 0, 300));
        assert_eq!(c.fail(0).as_secs(), 2, "succès oublié");
    }

    /// Page coupée (moins de lignes que prêtes) : sa fin marquée, la page gardée telle quelle.
    #[test]
    fn cut_page_kept() {
        let mut c = RowCache::default();
        let mut p = page(1, 0, 120);
        p.ready = 500;
        c.insert(p);
        assert!(!c.is_cut(119) && c.is_cut(120) && c.is_cut(299) && !c.is_cut(300));
        assert_eq!(c.wanted(0..30, 500), [300], "page coupée redemandée");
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
        // U+FFFC : de la seule table de J5b (`nyris_runtime::hidden`), celle du graphe aussi.
        p.rows[0].author = "Ève\u{200b}\u{fffc}".into();
        p.rows[0].segments = nyris_protocol::graph::encode_segments(&[Segment {
            kind: nyris_protocol::graph::SegKind::Through,
            from: 1,
            to: 0,
            color: 3,
        }]);
        c.insert(p);
        let r = c.get(0).unwrap();
        assert_eq!(r.subject, "abc\\u{202e}fed\\u{a}x");
        assert_eq!(r.author, "Ève\\u{200b}\\u{fffc}");
        assert_eq!(r.segments.len(), 1);
    }

    /// Banc (spec J5 §5.21) : 5 000 lignes gardées, 94 couloirs par ligne (largeur du dépôt synthétique de
    /// 150 000 commits), sujet d'une cinquantaine d'octets : mémoire estimée ≤ 8 Mio (capacités, et la table
    /// comptée à l'entrée près).
    #[test]
    #[ignore = "banc : chiffres au rapport, jamais en CI"]
    fn bench_app_cache() {
        use nyris_protocol::graph::{SegKind, encode_segments};
        let segments = encode_segments(
            &(0..94u16)
                .map(|l| Segment {
                    kind: SegKind::Through,
                    from: l,
                    to: l,
                    color: (l % 8) as u8,
                })
                .collect::<Vec<_>>(),
        );
        let ready = 6_000;
        let mut c = RowCache::default();
        for p in 0..ready / PAGE {
            let mut page = page(1, p * PAGE, PAGE);
            for (i, r) in (p * PAGE..).zip(page.rows.iter_mut()) {
                r.sha = vec![7; 20];
                r.parents = vec![i + 1, i + 7];
                r.subject = format!("Corrige graphe : changement synthétique numéro {i}");
                r.author = "Auteur 12".into();
                r.refs = vec![i % 3];
                r.segments = segments.clone();
            }
            c.insert(page);
            c.wanted((p * PAGE) as usize..(p * PAGE + 60) as usize, ready);
        }
        assert!(c.rows.len() <= KEEP + PAGE as usize, "{}", c.rows.len());
        let heap: usize = c
            .rows
            .values()
            .map(|r| {
                r.sha.capacity()
                    + 4 * r.parents.capacity()
                    + r.subject.capacity()
                    + r.author.capacity()
                    + 4 * r.refs.capacity()
                    + size_of::<Segment>() * r.segments.capacity()
            })
            .sum();
        let bytes = heap + c.rows.capacity() * size_of::<(u32, Row)>();
        eprintln!(
            "BANC bench_app_cache : {} lignes, {:.2} Mio (Row {} o, Segment {} o)",
            c.rows.len(),
            bytes as f64 / f64::from(1 << 20),
            size_of::<Row>(),
            size_of::<Segment>()
        );
        assert!(bytes <= 8 << 20, "{bytes}");
    }
}
