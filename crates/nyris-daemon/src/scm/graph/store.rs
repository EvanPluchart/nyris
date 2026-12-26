//! Lignes d'un graphe en tableaux contigus : une entrée par ligne, arènes pour ce qui varie en longueur.

use std::collections::HashMap;

use nyris_protocol::graph::encode_segments;
use nyris_protocol::v1;

use super::lanes::RowLayout;
use super::parse::Parsed;

/// Parent absent du graphe, ou pas encore lu.
pub(crate) const NO_ROW: u32 = u32::MAX;

/// Lignes d'une génération, dans l'ordre du flux.
pub(crate) struct Store {
    hash_len: usize,
    /// Sha de la ligne `i` : `shas[i * hash_len..][..hash_len]`.
    shas: Vec<u8>,
    rows: HashMap<Vec<u8>, u32>,
    /// Sujets bout à bout ; la ligne `i` finit à `subject_ends[i]`.
    subjects: String,
    subject_ends: Vec<u32>,
    /// Sha des parents bout à bout ; la ligne `i` en a jusqu'à `parent_ends[i]` (en parents).
    parents: Vec<u8>,
    parent_ends: Vec<u32>,
    segments: Vec<u8>,
    segment_ends: Vec<u32>,
    refs: Vec<u32>,
    ref_ends: Vec<u32>,
    authors: Vec<String>,
    /// Capacités des `authors`, tenues à jour pour un `heap_bytes` en temps constant.
    author_bytes: usize,
    author_ids: HashMap<String, u32>,
    author: Vec<u32>,
    time: Vec<i64>,
    lane: Vec<u16>,
    color: Vec<u8>,
}

impl Store {
    pub(crate) fn new(hash_len: usize) -> Self {
        Store {
            hash_len,
            shas: Vec::new(),
            rows: HashMap::new(),
            subjects: String::new(),
            subject_ends: Vec::new(),
            parents: Vec::new(),
            parent_ends: Vec::new(),
            segments: Vec::new(),
            segment_ends: Vec::new(),
            refs: Vec::new(),
            ref_ends: Vec::new(),
            authors: Vec::new(),
            author_bytes: 0,
            author_ids: HashMap::new(),
            author: Vec::new(),
            time: Vec::new(),
            lane: Vec::new(),
            color: Vec::new(),
        }
    }

    /// Ligne suivante : le commit `p`, sa disposition et ses références (indices de la table).
    pub(crate) fn push(&mut self, p: &Parsed, layout: RowLayout, refs: Vec<u32>) {
        let row = self.len();
        self.shas.extend_from_slice(&p.sha);
        self.rows.insert(p.sha.clone(), row);
        self.subjects.push_str(&p.subject);
        self.subject_ends.push(end(self.subjects.len()));
        for parent in &p.parents {
            self.parents.extend_from_slice(parent);
        }
        self.parent_ends
            .push(end(self.parents.len() / self.hash_len.max(1)));
        self.segments
            .extend_from_slice(&encode_segments(&layout.segments));
        self.segment_ends.push(end(self.segments.len()));
        self.refs.extend(refs);
        self.ref_ends.push(end(self.refs.len()));
        let next = end(self.authors.len());
        let id = *self.author_ids.entry(p.author.clone()).or_insert(next);
        if id == next {
            let author = p.author.clone();
            // Deux copies : la table et la clé de l'index.
            self.author_bytes += 2 * author.capacity();
            self.authors.push(author);
        }
        self.author.push(id);
        self.time.push(p.at);
        self.lane.push(layout.lane);
        self.color.push(layout.color);
    }

    /// Lignes `from..from + count` (bornées à la fin), arrêtées avant `max_bytes` encodés (une au moins) ;
    /// parents résolus maintenant (`NO_ROW` sinon).
    pub(crate) fn rows(&self, from: u32, count: u32, max_bytes: usize) -> Vec<v1::GraphRow> {
        use prost::Message;
        let end = from.saturating_add(count).min(self.len());
        let (mut rows, mut bytes) = (Vec::new(), 0);
        for r in from..end {
            let row = self.row(r as usize);
            bytes += row.encoded_len() + 4; // clé et longueur du champ répété
            if bytes > max_bytes && !rows.is_empty() {
                break;
            }
            rows.push(row);
        }
        rows
    }

    fn row(&self, i: usize) -> v1::GraphRow {
        let span = |ends: &[u32]| {
            let start = if i == 0 { 0 } else { ends[i - 1] as usize };
            start..ends[i] as usize
        };
        let h = self.hash_len;
        let parents = span(&self.parent_ends)
            .map(|p| {
                self.index_of(&self.parents[p * h..(p + 1) * h])
                    .unwrap_or(NO_ROW)
            })
            .collect();
        v1::GraphRow {
            sha: self.shas[i * h..(i + 1) * h].to_vec(),
            parents,
            subject: self.subjects[span(&self.subject_ends)].to_owned(),
            author: self.authors[self.author[i] as usize].clone(),
            time: self.time[i],
            refs: self.refs[span(&self.ref_ends)].to_vec(),
            lane: u32::from(self.lane[i]),
            color: u32::from(self.color[i]),
            segments: self.segments[span(&self.segment_ends)].to_vec(),
        }
    }

    /// Sha de la ligne `i` (`i < len()`).
    pub(crate) fn sha(&self, i: u32) -> &[u8] {
        let h = self.hash_len;
        &self.shas[i as usize * h..][..h]
    }

    /// Sujet de la ligne `i`.
    pub(crate) fn subject(&self, i: u32) -> &str {
        let i = i as usize;
        let start = if i == 0 {
            0
        } else {
            self.subject_ends[i - 1] as usize
        };
        &self.subjects[start..self.subject_ends[i] as usize]
    }

    /// Auteur de la ligne `i`, indice dans `authors()`.
    pub(crate) fn author_id(&self, i: u32) -> u32 {
        self.author[i as usize]
    }

    /// Auteurs distincts, dans l'ordre de leur première ligne.
    pub(crate) fn authors(&self) -> &[String] {
        &self.authors
    }

    pub(crate) fn index_of(&self, sha: &[u8]) -> Option<u32> {
        self.rows.get(sha).copied()
    }

    pub(crate) fn len(&self) -> u32 {
        end(self.subject_ends.len())
    }

    /// Mémoire tenue, estimée par les capacités (budget du flux, banc de la tâche 10).
    // ponytail: les tables de hachage comptées à l'entrée près, sans leur surcoût interne.
    pub(crate) fn heap_bytes(&self) -> usize {
        let entry = size_of::<Vec<u8>>() + self.hash_len + size_of::<u32>();
        self.shas.capacity()
            + self.rows.capacity() * entry
            + self.subjects.capacity()
            + self.parents.capacity()
            + self.segments.capacity()
            + 4 * (self.subject_ends.capacity()
                + self.parent_ends.capacity()
                + self.segment_ends.capacity()
                + self.refs.capacity()
                + self.ref_ends.capacity()
                + self.author.capacity())
            + self.authors.capacity() * size_of::<String>()
            + self.author_bytes
            + self.author_ids.capacity() * (size_of::<String>() + 4)
            + 8 * self.time.capacity()
            + 2 * self.lane.capacity()
            + self.color.capacity()
    }
}

// ponytail: arènes indexées en `u32` (4 Gio de sujets, 4 milliards de lignes) ; aucun dépôt réel n'en
// approche.
fn end(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use nyris_protocol::graph::{SegKind, Segment, decode_segments};

    use super::super::lanes::Lanes;
    use super::*;

    fn sha(n: u8) -> Vec<u8> {
        vec![n; 20]
    }

    fn parsed(n: u8, parents: &[u8]) -> Parsed {
        Parsed {
            sha: sha(n),
            parents: parents.iter().map(|&p| sha(p)).collect(),
            author: format!("auteur {}", n % 2),
            email: String::new(),
            at: i64::from(n),
            ct: 100 + i64::from(n),
            decorations: Vec::new(),
            subject: format!("sujet {n}"),
        }
    }

    #[test]
    fn rows_round_trip() {
        // 5 → 4 → 3 → 2 → 1, plus une fusion 5 → 2.
        let commits = [
            (5, vec![4, 2]),
            (4, vec![3]),
            (3, vec![2]),
            (2, vec![1]),
            (1, vec![]),
        ];
        let mut store = Store::new(20);
        let mut lanes = Lanes::new();
        for (n, parents) in &commits {
            let keys: Vec<u32> = parents.iter().map(|&p| u32::from(p)).collect();
            let layout = lanes.push(u32::from(*n), &keys);
            store.push(&parsed(*n, parents), layout, vec![u32::from(*n)]);
        }
        assert_eq!(store.len(), 5);
        let rows = store.rows(1, 3, usize::MAX);
        assert_eq!(rows.len(), 3);
        let shas: Vec<&[u8]> = rows.iter().map(|r| &r.sha[..]).collect();
        assert_eq!(shas, [&sha(4)[..], &sha(3)[..], &sha(2)[..]]);
        assert_eq!(rows[0].parents, [2], "parent en indice de ligne");
        assert_eq!(rows[2].parents, [4]);
        assert_eq!(store.rows(0, 1, usize::MAX)[0].parents, [1, 3]);
        assert_eq!(rows[0].subject, "sujet 4");
        assert_eq!(
            (rows[0].author.as_str(), rows[1].author.as_str()),
            ("auteur 0", "auteur 1")
        );
        assert_eq!(rows[0].time, 4, "date d'auteur");
        assert_eq!(rows[0].refs, [4]);
        for r in &rows {
            let segs = decode_segments(&r.segments).expect("segments décodables");
            assert!(!segs.is_empty());
        }
        assert_eq!(
            decode_segments(&store.rows(0, 1, usize::MAX)[0].segments).unwrap()[0],
            Segment {
                kind: SegKind::FromNode,
                from: 0,
                to: 0,
                color: 0
            }
        );
        // Au-delà de la fin : borné.
        assert_eq!(store.rows(4, 300, usize::MAX).len(), 1);
        assert!(store.rows(9, 3, usize::MAX).is_empty());
        assert_eq!(store.index_of(&sha(3)), Some(2));
        assert!(store.heap_bytes() > 0);
    }

    /// Une page s'arrête avant `max_bytes` encodés, une ligne au moins.
    #[test]
    fn rows_bounded_by_bytes() {
        use prost::Message;
        let mut lanes = Lanes::new();
        let mut store = Store::new(20);
        for n in 1..=10 {
            store.push(&parsed(n, &[]), lanes.push(u32::from(n), &[]), Vec::new());
        }
        let all = store.rows(0, 10, usize::MAX);
        assert_eq!(all.len(), 10);
        let three: usize = all[..3].iter().map(|r| r.encoded_len() + 4).sum();
        assert_eq!(store.rows(0, 10, three).len(), 3);
        assert_eq!(store.rows(0, 10, three - 1).len(), 2);
        assert_eq!(store.rows(0, 10, 1).len(), 1, "une ligne au moins");
    }

    /// Chaque auteur distinct est tenu deux fois (table et index) : les deux comptent au budget.
    #[test]
    fn authors_counted_twice() {
        let mut store = Store::new(20);
        let mut lanes = Lanes::new();
        let mut text = 0;
        for n in 1..=50u8 {
            let mut p = parsed(n, &[]);
            p.author = format!("{n}{}", "a".repeat(10_000));
            text += p.author.len();
            store.push(&p, lanes.push(u32::from(n), &[]), Vec::new());
        }
        assert!(
            store.heap_bytes() >= 2 * text,
            "{} < {}",
            store.heap_bytes(),
            2 * text
        );
    }

    #[test]
    fn parent_not_yet_read_is_max() {
        let mut store = Store::new(20);
        let mut lanes = Lanes::new();
        store.push(&parsed(2, &[1]), lanes.push(2, &[1]), Vec::new());
        assert_eq!(store.rows(0, 1, usize::MAX)[0].parents, [NO_ROW]);
        store.push(&parsed(1, &[]), lanes.push(1, &[]), Vec::new());
        assert_eq!(
            store.rows(0, 1, usize::MAX)[0].parents,
            [1],
            "résolu une fois lu"
        );
    }
}
