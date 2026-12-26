//! Lignes d'un graphe en tableaux contigus : une entrée par ligne, arènes pour ce qui varie en longueur.
//! Les segments ne sont pas gardés : une page les rejoue depuis un instantané des couloirs.

use std::collections::{HashMap, HashSet};

use nyris_protocol::graph::encode_segments;
use nyris_protocol::v1;

use super::lanes::{Lanes, RowLayout};
use super::parse::Parsed;

/// Parent absent du graphe, ou pas encore lu.
pub(crate) const NO_ROW: u32 = u32::MAX;
/// Un instantané des couloirs avant chaque ligne multiple de tant : une page en rejoue au plus autant
/// avant sa première ligne.
const CHECKPOINT: usize = 256;

/// Lignes d'une génération, dans l'ordre du flux.
pub(crate) struct Store {
    hash_len: usize,
    /// `--first-parent` : seul le premier parent entre dans les couloirs (`lane_parents`).
    first_parent: bool,
    /// Couloirs après la dernière ligne, et leur état avant la ligne `i * CHECKPOINT`.
    lanes: Lanes,
    checkpoints: Vec<Lanes>,
    checkpoint_bytes: usize,
    /// Seul index des sha : sha → clé, parents pas encore lus compris ; clé → ligne (`NO_ROW` sinon).
    keys: HashMap<Vec<u8>, u32>,
    row_of_key: Vec<u32>,
    /// Sha de la ligne `i` : `shas[i * hash_len..][..hash_len]`.
    shas: Vec<u8>,
    /// Sujets bout à bout ; la ligne `i` finit à `subject_ends[i]`.
    subjects: String,
    subject_ends: Vec<u32>,
    /// Clés de tous les parents (`%P`) bout à bout ; la ligne `i` en a jusqu'à `parent_ends[i]`.
    parents: Vec<u32>,
    parent_ends: Vec<u32>,
    refs: Vec<u32>,
    ref_ends: Vec<u32>,
    authors: Vec<String>,
    /// Capacités des `authors`, tenues à jour pour un `heap_bytes` en temps constant.
    author_bytes: usize,
    author_ids: HashMap<String, u32>,
    author: Vec<u32>,
    time: Vec<i64>,
}

/// Parents tels que les couloirs les reçoivent : le premier seul sous `--first-parent` (où `%P` les donne
/// tous), sans doublon. Le flux et le rejeu d'une page passent tous deux par ici.
fn lane_parents(parents: &[u32], first_parent: bool) -> Vec<u32> {
    let take = if first_parent { 1 } else { usize::MAX };
    let mut seen = HashSet::new();
    (parents.iter().take(take))
        .filter(|&&k| seen.insert(k))
        .copied()
        .collect()
}

impl Store {
    /// `lanes` : neuves, ou plates dès la première ligne (filtre d'auteurs).
    pub(crate) fn new(hash_len: usize, first_parent: bool, lanes: Lanes) -> Self {
        Store {
            hash_len,
            first_parent,
            lanes,
            checkpoints: Vec::new(),
            checkpoint_bytes: 0,
            keys: HashMap::new(),
            row_of_key: Vec::new(),
            shas: Vec::new(),
            subjects: String::new(),
            subject_ends: Vec::new(),
            parents: Vec::new(),
            parent_ends: Vec::new(),
            refs: Vec::new(),
            ref_ends: Vec::new(),
            authors: Vec::new(),
            author_bytes: 0,
            author_ids: HashMap::new(),
            author: Vec::new(),
            time: Vec::new(),
        }
    }

    /// Ligne suivante : le commit `p`, disposé dans les couloirs, et ses références (indices de la table).
    pub(crate) fn push(&mut self, p: &Parsed, refs: Vec<u32>) {
        let row = self.len();
        let key = self.key(&p.sha);
        let parents: Vec<u32> = p.parents.iter().map(|s| self.key(s)).collect();
        if (row as usize).is_multiple_of(CHECKPOINT) {
            let snapshot = self.lanes.clone();
            self.checkpoint_bytes += snapshot.heap_bytes();
            self.checkpoints.push(snapshot);
        }
        self.lanes
            .push(key, &lane_parents(&parents, self.first_parent));
        self.row_of_key[key as usize] = row;
        self.shas.extend_from_slice(&p.sha);
        self.subjects.push_str(&p.subject);
        self.subject_ends.push(end(self.subjects.len()));
        self.parents.extend(parents);
        self.parent_ends.push(end(self.parents.len()));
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
    }

    /// Clé de `sha`, ajoutée à l'index s'il n'y est pas encore.
    fn key(&mut self, sha: &[u8]) -> u32 {
        if let Some(&k) = self.keys.get(sha) {
            return k;
        }
        let k = end(self.keys.len());
        self.keys.insert(sha.to_vec(), k);
        self.row_of_key.push(NO_ROW);
        k
    }

    /// Lignes `from..from + count` (bornées à la fin), arrêtées avant `max_bytes` encodés (une au moins) ;
    /// segments rejoués depuis l'instantané qui précède `from`, parents résolus maintenant (`NO_ROW` sinon).
    pub(crate) fn rows(&self, from: u32, count: u32, max_bytes: usize) -> Vec<v1::GraphRow> {
        use prost::Message;
        let end = from.saturating_add(count).min(self.len());
        if from >= end {
            return Vec::new();
        }
        let c = from as usize / CHECKPOINT;
        let mut lanes = self.checkpoints[c].clone();
        for r in c * CHECKPOINT..from as usize {
            self.replay(&mut lanes, r);
        }
        let (mut rows, mut bytes) = (Vec::new(), 0);
        for r in from as usize..end as usize {
            let layout = self.replay(&mut lanes, r);
            let row = self.row(r, layout);
            bytes += row.encoded_len() + 4; // clé et longueur du champ répété
            if bytes > max_bytes && !rows.is_empty() {
                break;
            }
            rows.push(row);
        }
        rows
    }

    /// La ligne `r` rejouée dans `lanes`, comme le flux l'a poussée.
    fn replay(&self, lanes: &mut Lanes, r: usize) -> RowLayout {
        let key = self.keys[self.sha(end(r))];
        lanes.push(
            key,
            &lane_parents(&self.parents[span(&self.parent_ends, r)], self.first_parent),
        )
    }

    fn row(&self, i: usize, layout: RowLayout) -> v1::GraphRow {
        let parents = self.parents[span(&self.parent_ends, i)]
            .iter()
            .map(|&k| self.row_of_key[k as usize])
            .collect();
        v1::GraphRow {
            sha: self.sha(end(i)).to_vec(),
            parents,
            subject: self.subjects[span(&self.subject_ends, i)].to_owned(),
            author: self.authors[self.author[i] as usize].clone(),
            time: self.time[i],
            refs: self.refs[span(&self.ref_ends, i)].to_vec(),
            lane: u32::from(layout.lane),
            color: u32::from(layout.color),
            segments: encode_segments(&layout.segments),
        }
    }

    /// Couloirs après la dernière ligne (mode plat, largeur).
    pub(crate) fn lanes(&self) -> &Lanes {
        &self.lanes
    }

    /// Sha de la ligne `i` (`i < len()`).
    pub(crate) fn sha(&self, i: u32) -> &[u8] {
        let h = self.hash_len;
        &self.shas[i as usize * h..][..h]
    }

    /// Sujet de la ligne `i`.
    pub(crate) fn subject(&self, i: u32) -> &str {
        &self.subjects[span(&self.subject_ends, i as usize)]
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
        let k = *self.keys.get(sha)?;
        Some(self.row_of_key[k as usize]).filter(|&r| r != NO_ROW)
    }

    pub(crate) fn len(&self) -> u32 {
        end(self.subject_ends.len())
    }

    /// Flux fini : la marge de croissance des tableaux rendue (une capacité doublée peut valoir deux fois
    /// le contenu, et `heap_bytes` compte les capacités).
    pub(crate) fn shrink(&mut self) {
        self.checkpoints.shrink_to_fit();
        self.keys.shrink_to_fit();
        self.row_of_key.shrink_to_fit();
        self.shas.shrink_to_fit();
        self.subjects.shrink_to_fit();
        self.subject_ends.shrink_to_fit();
        self.parents.shrink_to_fit();
        self.parent_ends.shrink_to_fit();
        self.refs.shrink_to_fit();
        self.ref_ends.shrink_to_fit();
        self.authors.shrink_to_fit();
        self.author_ids.shrink_to_fit();
        self.author.shrink_to_fit();
        self.time.shrink_to_fit();
    }

    /// Mémoire tenue, estimée par les capacités (budget du flux, banc de la tâche 10).
    // ponytail: les tables de hachage comptées à l'entrée près, sans leur surcoût interne.
    pub(crate) fn heap_bytes(&self) -> usize {
        let key = size_of::<(Vec<u8>, u32)>() + self.hash_len;
        self.keys.capacity() * key
            + self.checkpoint_bytes
            + self.checkpoints.capacity() * size_of::<Lanes>()
            + self.lanes.heap_bytes()
            + self.shas.capacity()
            + self.subjects.capacity()
            + 4 * (self.row_of_key.capacity()
                + self.subject_ends.capacity()
                + self.parents.capacity()
                + self.parent_ends.capacity()
                + self.refs.capacity()
                + self.ref_ends.capacity()
                + self.author.capacity())
            + self.authors.capacity() * size_of::<String>()
            + self.author_bytes
            + self.author_ids.capacity() * (size_of::<String>() + 4)
            + 8 * self.time.capacity()
    }
}

/// Étendue de la ligne `i` dans une arène dont les fins sont `ends`.
fn span(ends: &[u32], i: usize) -> std::ops::Range<usize> {
    let start = if i == 0 { 0 } else { ends[i - 1] as usize };
    start..ends[i] as usize
}

// ponytail: arènes indexées en `u32` (4 Gio de sujets, 4 milliards de lignes) ; aucun dépôt réel n'en
// approche.
fn end(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use nyris_protocol::graph::{SegKind, Segment, decode_segments};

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
        let mut store = Store::new(20, false, Lanes::new());
        for (n, parents) in &commits {
            store.push(&parsed(*n, parents), vec![u32::from(*n)]);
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
        let mut store = Store::new(20, false, Lanes::new());
        for n in 1..=10 {
            store.push(&parsed(n, &[]), Vec::new());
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
        let mut store = Store::new(20, false, Lanes::new());
        let mut text = 0;
        for n in 1..=50u8 {
            let mut p = parsed(n, &[]);
            p.author = format!("{n}{}", "a".repeat(10_000));
            text += p.author.len();
            store.push(&p, Vec::new());
        }
        assert!(
            store.heap_bytes() >= 2 * text,
            "{} < {}",
            store.heap_bytes(),
            2 * text
        );
    }

    /// Commit `n` (sha : `n` en tête), ses parents, sujet et auteur fixes.
    fn wide(n: u32, parents: &[u32]) -> Parsed {
        let sha = |n: u32| {
            let mut s = n.to_be_bytes().to_vec();
            s.resize(20, 0);
            s
        };
        Parsed {
            sha: sha(n),
            parents: parents.iter().map(|&p| sha(p)).collect(),
            author: "a".into(),
            email: String::new(),
            at: 0,
            ct: 0,
            decorations: Vec::new(),
            subject: "s".into(),
        }
    }

    /// Couloirs ouverts : aucun octet de plus par ligne. 50 chaînes entrelacées (chaque ligne longe 49
    /// couloirs) coûtent ce que coûte une seule chaîne, à quelques instantanés près.
    #[test]
    fn wide_lanes_cost_nothing_per_row() {
        let rows = 3000;
        let heap = |stride: u32| {
            let mut store = Store::new(20, false, Lanes::new());
            for n in 0..rows {
                store.push(&wide(n, &[n + stride]), Vec::new());
            }
            store.heap_bytes()
        };
        let (narrow, wide) = (heap(1), heap(50));
        assert!(wide < narrow + (64 << 10), "{wide} octets contre {narrow}");
    }

    #[test]
    fn parent_not_yet_read_is_max() {
        let mut store = Store::new(20, false, Lanes::new());
        store.push(&parsed(2, &[1]), Vec::new());
        assert_eq!(store.rows(0, 1, usize::MAX)[0].parents, [NO_ROW]);
        store.push(&parsed(1, &[]), Vec::new());
        assert_eq!(
            store.rows(0, 1, usize::MAX)[0].parents,
            [1],
            "résolu une fois lu"
        );
    }

    /// Les parents pas encore lus ont leur clé dans l'index : ils comptent au budget.
    #[test]
    fn unread_parents_counted() {
        let mut store = Store::new(20, false, Lanes::new());
        let parents: Vec<u32> = (1..=400).collect();
        store.push(&wide(0, &parents), Vec::new());
        assert!(store.heap_bytes() >= 400 * 20, "{}", store.heap_bytes());
    }

    /// Segments, couloir et ton de chaque page, rejoués depuis un instantané, égaux à ceux que des couloirs
    /// suivis ligne à ligne donnent : fusions, parents en double, racines, premier parent, plat d'emblée,
    /// passage en plat au-delà de `LANES_MAX` ; pages à cheval sur les instantanés.
    #[test]
    fn replayed_pages_match_stream() {
        use super::super::lanes::LANES_MAX;
        // Commit `n` → ses parents (clés = numéros).
        let mixed = |n: u32| -> Vec<u32> {
            match n {
                n if n % 500 == 499 => Vec::new(),
                n if n % 13 == 0 => vec![n + 1, n + 40],
                n if n % 97 == 0 => vec![n + 1, n + 1],
                n => vec![n + 1],
            }
        };
        // Chaque ligne ouvre un couloir qui ne se ferme pas : plat après `LANES_MAX`.
        let fan = |n: u32| vec![n + 1, 1_000_000 + n];
        type Parents<'a> = &'a dyn Fn(u32) -> Vec<u32>;
        let cases: [(&str, u32, Parents, bool, Lanes); 4] = [
            ("mêlé", 3000, &mixed, false, Lanes::new()),
            ("premier parent", 3000, &mixed, true, Lanes::new()),
            ("auteurs", 600, &mixed, false, Lanes::plain()),
            (
                "éventail",
                LANES_MAX as u32 + 300,
                &fan,
                false,
                Lanes::new(),
            ),
        ];
        for (name, n, parents, first_parent, lanes) in cases {
            let mut reference = lanes.clone();
            let mut store = Store::new(20, first_parent, lanes);
            let mut want = Vec::new();
            for i in 0..n {
                want.push(reference.push(i, &lane_parents(&parents(i), first_parent)));
                store.push(&wide(i, &parents(i)), Vec::new());
            }
            let starts = [0, 1, 255, 256, 257, 511, 512, 1000, n - 300, n - 1];
            for from in starts.into_iter().filter(|&f| f < n) {
                let page = store.rows(from, 300, usize::MAX);
                assert!(!page.is_empty(), "{name} @{from}");
                for (j, row) in page.iter().enumerate() {
                    let w = &want[from as usize + j];
                    assert_eq!(
                        (row.lane, row.color, &row.segments),
                        (
                            u32::from(w.lane),
                            u32::from(w.color),
                            &encode_segments(&w.segments)
                        ),
                        "{name} : ligne {}",
                        from as usize + j
                    );
                }
            }
            assert_eq!(store.lanes().flat(), reference.flat(), "{name}");
            assert_eq!(store.lanes().width(), reference.width(), "{name}");
            // Fusions : tous les parents de `%P` sur le fil, premier parent compris.
            let merge = &store.rows(13, 1, usize::MAX)[0];
            assert_eq!(merge.parents.len(), parents(13).len(), "{name}");
        }
        let fan_store = {
            let mut s = Store::new(20, false, Lanes::new());
            for i in 0..LANES_MAX as u32 + 300 {
                s.push(&wide(i, &fan(i)), Vec::new());
            }
            s
        };
        assert!(fan_store.lanes().flat(), "passé en plat");
    }
}
