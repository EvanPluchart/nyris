//! Disposition des couloirs du graphe, une ligne par commit dans l'ordre du flux (enfants avant
//! parents). D'après Orca (MIT, commit `aa011193`, `src/shared/git/history/git-history-graph.ts`),
//! plus la compaction de Nyris : au plus un couloir glisse vers la gauche par ligne, pour combler un
//! trou sans tordre tout le graphe d'un coup. Code écrit pour Nyris.

use nyris_protocol::graph::{SegKind, Segment};

/// Nombre de tons ; les couleurs tournent de 0 à 7.
const TONES: u8 = 8;
/// Couloirs au plus sur une ligne. Chaque ligne garde un segment par couloir ouvert : des milliers de
/// pointes ouvertes coûteraient lignes × couloirs. Au-delà, le flux finit en mode plat.
pub(crate) const LANES_MAX: usize = 512;

/// Ce qu'une ligne dessine : le nœud du commit (couloir et ton) et ses segments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RowLayout {
    pub lane: u16,
    pub color: u8,
    pub segments: Vec<Segment>,
}

/// État des couloirs entre deux lignes. Les clés de sha sont internées par l'appelant. Cloné en
/// instantané : une page du `Store` rejoue ses lignes depuis le dernier qui la précède.
#[derive(Clone)]
pub(crate) struct Lanes {
    /// Couloir → (sha attendu, ton) ; `None` est un couloir libre.
    slots: Vec<Option<(u32, u8)>>,
    next_color: u8,
    width: u16,
    /// Plus de `LANES_MAX` couloirs vus : chaque ligne suivante est `flat_row()`.
    flat: bool,
}

impl Lanes {
    pub(crate) fn new() -> Self {
        Lanes {
            slots: Vec::new(),
            next_color: 0,
            width: 0,
            flat: false,
        }
    }

    /// La ligne du commit `sha`, dont les `parents` sont déjà réduits par l'appelant (sans doublon).
    pub(crate) fn push(&mut self, sha: u32, parents: &[u32]) -> RowLayout {
        if self.flat || parents.len() > LANES_MAX {
            return self.go_flat();
        }
        let waiting: Vec<usize> = (0..self.slots.len())
            .filter(|&i| self.awaits(i, sha))
            .collect();
        let node = match waiting.first() {
            Some(&i) => i,
            None => self
                .slots
                .iter()
                .position(Option::is_none)
                .unwrap_or(self.slots.len()),
        };
        let color = match waiting.first() {
            Some(&i) => self.slots[i].map_or(0, |(_, c)| c),
            None => self.rotate(),
        };

        // Haut : chaque couloir ouvert entre dans le nœud ou passe à côté.
        let mut segments: Vec<Segment> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, slot)| {
                let (key, c) = (*slot)?;
                let (kind, to) = if key == sha {
                    (SegKind::IntoNode, node)
                } else {
                    (SegKind::Through, i)
                };
                Some(seg(kind, i, to, c))
            })
            .collect();
        for &i in &waiting {
            self.slots[i] = None;
        }

        // Bas : le premier parent garde le couloir du nœud, les autres rejoignent un couloir qui les
        // attend déjà ou en ouvrent un à droite du nœud.
        if let Some(&first) = parents.first() {
            self.set(node, (first, color));
            segments.push(seg(SegKind::FromNode, node, node, color));
        }
        for &p in parents.iter().skip(1) {
            let (j, c) = match (0..self.slots.len()).find(|&i| self.awaits(i, p)) {
                Some(j) => (j, self.slots[j].map_or(0, |(_, c)| c)),
                None => {
                    let c = self.rotate();
                    let j = (node + 1..self.slots.len())
                        .find(|&i| self.slots[i].is_none())
                        .unwrap_or(self.slots.len());
                    self.set(j, (p, c));
                    // Plafond vérifié à chaque couloir ouvert : chaque parent parcourt les couloirs.
                    if self.slots.len() > LANES_MAX {
                        return self.go_flat();
                    }
                    (j, c)
                }
            };
            segments.push(seg(SegKind::FromNode, node, j, c));
        }
        let seen = self.slots.len().max(node + 1);
        self.width = self.width.max(u16::try_from(seen).unwrap_or(u16::MAX));

        // Compaction : le premier trou suivi d'un couloir ouvert est comblé par ce couloir.
        if let Some(g) = self.slots.iter().position(Option::is_none)
            && let Some(m) = (g + 1..self.slots.len()).find(|&i| self.slots[i].is_some())
        {
            self.slots[g] = self.slots[m].take();
            for s in segments
                .iter_mut()
                .filter(|s| s.kind != SegKind::IntoNode && usize::from(s.to) == m)
            {
                s.to = lane(g);
            }
        }
        while self.slots.last() == Some(&None) {
            self.slots.pop();
        }
        if self.slots.len() > LANES_MAX {
            return self.go_flat();
        }
        RowLayout {
            lane: lane(node),
            color,
            segments,
        }
    }

    /// Couloirs plats dès la première ligne (filtre d'auteurs).
    pub(crate) fn plain() -> Self {
        Lanes {
            flat: true,
            ..Lanes::new()
        }
    }

    /// Mode plat jusqu'à la fin du flux.
    fn go_flat(&mut self) -> RowLayout {
        self.flat = true;
        self.slots = Vec::new();
        flat_row()
    }

    /// Passé en mode plat (`LANES_MAX`).
    pub(crate) fn flat(&self) -> bool {
        self.flat
    }

    /// Octets tenus hors de la structure.
    pub(crate) fn heap_bytes(&self) -> usize {
        self.slots.capacity() * size_of::<Option<(u32, u8)>>()
    }

    /// Le plus grand nombre de couloirs vu.
    pub(crate) fn width(&self) -> u16 {
        self.width
    }

    fn awaits(&self, i: usize, sha: u32) -> bool {
        matches!(self.slots[i], Some((k, _)) if k == sha)
    }

    fn rotate(&mut self) -> u8 {
        let c = self.next_color;
        self.next_color = (c + 1) % TONES;
        c
    }

    fn set(&mut self, i: usize, v: (u32, u8)) {
        if i == self.slots.len() {
            self.slots.push(Some(v));
        } else {
            self.slots[i] = Some(v);
        }
    }
}

// ponytail: au-delà de 65 535 couloirs ouverts, les indices saturent ; aucun dépôt réel n'en approche.
fn lane(i: usize) -> u16 {
    u16::try_from(i).unwrap_or(u16::MAX)
}

fn seg(kind: SegKind, from: usize, to: usize, color: u8) -> Segment {
    Segment {
        kind,
        from: lane(from),
        to: lane(to),
        color,
    }
}

/// Ligne du mode plat : couloir 0, ton 0, aucun segment.
pub(crate) fn flat_row() -> RowLayout {
    RowLayout {
        lane: 0,
        color: 0,
        segments: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    /// Des milliers de pointes ouvertes (parents jamais lus) : au-delà de 512 couloirs, chaque ligne est
    /// plate, sans segment, jusqu'à la fin du flux.
    #[test]
    fn lanes_capped_then_flat() {
        let mut l = Lanes::new();
        for i in 0..2000 {
            let row = l.push(i, &[100_000 + i]);
            if i < 512 {
                assert_eq!(usize::from(row.lane), i as usize, "ligne {i}");
                assert_eq!(row.segments.len(), i as usize + 1, "ligne {i}");
            } else {
                assert!(row == flat_row(), "ligne {i} : couloir {}", row.lane);
            }
        }
        assert!(l.flat());
        assert!(l.push(5, &[]) == flat_row(), "plat jusqu'au bout");
    }

    /// Une seule ligne à des dizaines de milliers de parents : plate tout de suite, sans parcourir chaque
    /// couloir pour chaque parent (quadratique sinon).
    #[test]
    fn many_parents_on_one_row_capped() {
        let mut l = Lanes::new();
        let parents: Vec<u32> = (1..50_000).collect();
        let at = std::time::Instant::now();
        assert!(l.push(0, &parents) == flat_row());
        assert!(
            at.elapsed() < std::time::Duration::from_secs(1),
            "{:?}",
            at.elapsed()
        );
        assert!(l.flat());
        // Juste au-dessus du plafond, déjà ouverts ou non : plate aussi.
        let mut l = Lanes::new();
        let parents: Vec<u32> = (1..=LANES_MAX as u32 + 2).collect();
        assert!(l.push(0, &parents) == flat_row());
    }

    use super::*;

    fn seg(kind: SegKind, from: u16, to: u16, color: u8) -> Segment {
        Segment {
            kind,
            from,
            to,
            color,
        }
    }

    /// `"S0→1 c1"` → segment.
    fn parse_seg(s: &str) -> Segment {
        let (lanes, color) = s.split_once(' ').unwrap();
        let mut chars = lanes.chars();
        let kind = match chars.next().unwrap() {
            'T' => SegKind::Through,
            'E' => SegKind::IntoNode,
            'S' => SegKind::FromNode,
            k => panic!("sorte {k}"),
        };
        let (from, to) = chars.as_str().split_once('→').unwrap();
        seg(
            kind,
            from.parse().unwrap(),
            to.parse().unwrap(),
            color[1..].parse().unwrap(),
        )
    }

    /// Rejoue `input` (commit, parents) et compare aux lignes du golden, écrites comme dans le
    /// brief : `A 0 c0 : S0→0 c0 · B 0 c0 : …`. Les segments sont comparés comme un ensemble ;
    /// `width` est la largeur attendue à la fin.
    fn golden(input: &[(&str, &[&str])], expected: &str, width: u16) {
        let key: HashMap<&str, u32> = input
            .iter()
            .enumerate()
            .map(|(i, (n, _))| (*n, i as u32))
            .collect();
        let rows: Vec<&str> = expected.split(" · ").collect();
        assert_eq!(rows.len(), input.len());
        let mut lanes = Lanes::new();
        for ((name, parents), want) in input.iter().zip(rows) {
            let parents: Vec<u32> = parents.iter().map(|p| key[p]).collect();
            let got = lanes.push(key[name], &parents);
            let (head, segs) = want.split_once(" : ").unwrap();
            let head: Vec<&str> = head.split(' ').collect();
            assert_eq!(head[0], *name);
            let want_segs: HashSet<Segment> = segs.split(", ").map(parse_seg).collect();
            let got_segs: HashSet<Segment> = got.segments.iter().copied().collect();
            assert_eq!(
                got.segments.len(),
                got_segs.len(),
                "{name} : segment en double"
            );
            assert_eq!(
                (got.lane, got.color, got_segs),
                (
                    head[1].parse().unwrap(),
                    head[2][1..].parse().unwrap(),
                    want_segs
                ),
                "ligne {name}"
            );
        }
        assert_eq!(lanes.width(), width, "largeur");
    }

    #[test]
    fn linear() {
        golden(
            &[("A", &["B"]), ("B", &["C"]), ("C", &[])],
            "A 0 c0 : S0→0 c0 · B 0 c0 : E0→0 c0, S0→0 c0 · C 0 c0 : E0→0 c0",
            1,
        );
    }

    #[test]
    fn branch_and_merge() {
        golden(
            &[("M", &["A", "F"]), ("F", &["A"]), ("A", &["R"]), ("R", &[])],
            "M 0 c0 : S0→0 c0, S0→1 c1 · F 1 c1 : T0→0 c0, E1→1 c1, S1→1 c1 · A 0 c0 : E0→0 c0, E1→0 c1, S0→0 c0 · R 0 c0 : E0→0 c0",
            2,
        );
    }

    #[test]
    fn octopus() {
        golden(
            &[
                ("O", &["A", "B", "C"]),
                ("C", &["A"]),
                ("B", &["A"]),
                ("A", &[]),
            ],
            "O 0 c0 : S0→0 c0, S0→1 c1, S0→2 c2 · C 2 c2 : T0→0 c0, T1→1 c1, E2→2 c2, S2→2 c2 · B 1 c1 : T0→0 c0, E1→1 c1, T2→2 c2, S1→1 c1 · A 0 c0 : E0→0 c0, E1→0 c1, E2→0 c2",
            3,
        );
    }

    #[test]
    fn criss_cross() {
        golden(
            &[
                ("M1", &["X", "Y"]),
                ("M2", &["Y", "X"]),
                ("X", &["B"]),
                ("Y", &["B"]),
                ("B", &[]),
            ],
            "M1 0 c0 : S0→0 c0, S0→1 c1 · M2 2 c2 : T0→0 c0, T1→1 c1, S2→2 c2, S2→0 c0 · X 0 c0 : E0→0 c0, T1→1 c1, T2→2 c2, S0→0 c0 · Y 1 c1 : T0→0 c0, E1→1 c1, E2→1 c2, S1→1 c1 · B 0 c0 : E0→0 c0, E1→0 c1",
            3,
        );
    }

    #[test]
    fn several_roots() {
        golden(
            &[("A", &["C"]), ("B", &["D"]), ("C", &[]), ("D", &[])],
            "A 0 c0 : S0→0 c0 · B 1 c1 : T0→0 c0, S1→1 c1 · C 0 c0 : E0→0 c0, T1→0 c1 · D 0 c1 : E0→0 c1",
            2,
        );
    }

    #[test]
    fn long_branch_compacts() {
        golden(
            &[
                ("A", &["A1"]),
                ("B", &["B1"]),
                ("C", &["C1"]),
                ("A1", &[]),
                ("B1", &["B2"]),
                ("C1", &["C2"]),
                ("B2", &[]),
                ("C2", &[]),
            ],
            "A 0 c0 : S0→0 c0 · B 1 c1 : T0→0 c0, S1→1 c1 · C 2 c2 : T0→0 c0, T1→1 c1, S2→2 c2 · A1 0 c0 : E0→0 c0, T1→0 c1, T2→2 c2 · B1 0 c1 : E0→0 c1, T2→1 c2, S0→0 c1 · C1 1 c2 : T0→0 c1, E1→1 c2, S1→1 c2 · B2 0 c1 : E0→0 c1, T1→0 c2 · C2 0 c2 : E0→0 c2",
            3,
        );
    }

    #[test]
    fn stash() {
        // La remise est réduite à sa base par l'appelant.
        golden(
            &[("H", &["B"]), ("S", &["B"]), ("B", &["R"]), ("R", &[])],
            "H 0 c0 : S0→0 c0 · S 1 c1 : T0→0 c0, S1→1 c1 · B 0 c0 : E0→0 c0, E1→0 c1, S0→0 c0 · R 0 c0 : E0→0 c0",
            2,
        );
    }

    #[test]
    fn merge_opens_lane_in_first_hole_right_of_node() {
        // Ligne 11 : la compaction a laissé un trou en 1 ; la fusion y ouvre son couloir, pas en 3.
        golden(
            &[
                ("1", &["10"]),
                ("2", &["11"]),
                ("3", &["12"]),
                ("10", &[]),
                ("11", &["20", "21"]),
                ("12", &[]),
                ("20", &[]),
                ("21", &[]),
            ],
            "1 0 c0 : S0→0 c0 · 2 1 c1 : T0→0 c0, S1→1 c1 · 3 2 c2 : T0→0 c0, T1→1 c1, S2→2 c2 · 10 0 c0 : E0→0 c0, T1→0 c1, T2→2 c2 · 11 0 c1 : E0→0 c1, T2→2 c2, S0→0 c1, S0→1 c3 · 12 2 c2 : T0→0 c1, T1→1 c3, E2→2 c2 · 20 0 c1 : E0→0 c1, T1→0 c3 · 21 0 c3 : E0→0 c3",
            3,
        );
    }

    #[test]
    fn merge_never_opens_lane_left_of_node() {
        // Ligne M : un trou reste en 1 à gauche du nœud (couloir 3) ; le couloir de Q s'ouvre à
        // droite du nœud, puis la compaction recale le premier parent.
        golden(
            &[
                ("A", &["X"]),
                ("B", &["X"]),
                ("C", &["Y"]),
                ("D", &["M"]),
                ("X", &[]),
                ("M", &["P", "Q"]),
                ("Y", &[]),
                ("P", &[]),
                ("Q", &[]),
            ],
            "A 0 c0 : S0→0 c0 · B 1 c1 : T0→0 c0, S1→1 c1 · C 2 c2 : T0→0 c0, T1→1 c1, S2→2 c2 · D 3 c3 : T0→0 c0, T1→1 c1, T2→2 c2, S3→3 c3 · X 0 c0 : E0→0 c0, E1→0 c1, T2→0 c2, T3→3 c3 · M 3 c3 : T0→0 c2, E3→3 c3, S3→1 c3, S3→4 c4 · Y 0 c2 : E0→0 c2, T1→0 c3, T4→4 c4 · P 0 c3 : E0→0 c3, T4→0 c4 · Q 0 c4 : E0→0 c4",
            5,
        );
    }

    #[test]
    fn merge_into_open_lane_takes_no_tone() {
        // `criss_cross` plus une tête N après M2 : M2 rejoint le couloir de X sans prendre de ton,
        // donc N prend c3.
        golden(
            &[
                ("M1", &["X", "Y"]),
                ("M2", &["Y", "X"]),
                ("N", &[]),
                ("X", &["B"]),
                ("Y", &["B"]),
                ("B", &[]),
            ],
            "M1 0 c0 : S0→0 c0, S0→1 c1 · M2 2 c2 : T0→0 c0, T1→1 c1, S2→2 c2, S2→0 c0 · N 3 c3 : T0→0 c0, T1→1 c1, T2→2 c2 · X 0 c0 : E0→0 c0, T1→1 c1, T2→2 c2, S0→0 c0 · Y 1 c1 : T0→0 c0, E1→1 c1, E2→1 c2, S1→1 c1 · B 0 c0 : E0→0 c0, E1→0 c1",
            4,
        );
    }

    #[test]
    fn compaction_retargets_every_segment_ending_in_moved_lane() {
        // Ligne M : T2→2 (Q attendu) et S0→2 (fusion vers Q) finissent en 2 ; la compaction comble
        // le trou en 1 et recale les deux.
        golden(
            &[
                ("A", &["M"]),
                ("C", &["M"]),
                ("B", &["Q"]),
                ("M", &["P", "Q"]),
                ("P", &[]),
                ("Q", &[]),
            ],
            "A 0 c0 : S0→0 c0 · C 1 c1 : T0→0 c0, S1→1 c1 · B 2 c2 : T0→0 c0, T1→1 c1, S2→2 c2 · M 0 c0 : E0→0 c0, E1→0 c1, T2→1 c2, S0→0 c0, S0→1 c2 · P 0 c0 : E0→0 c0, T1→0 c2 · Q 0 c2 : E0→0 c2",
            3,
        );
    }

    #[test]
    fn nine_heads_cycle_eight_tones() {
        let mut lanes = Lanes::new();
        let colors: Vec<u8> = (0..9).map(|k| lanes.push(k, &[]).color).collect();
        assert_eq!(colors, [0, 1, 2, 3, 4, 5, 6, 7, 0]);
        assert_eq!(
            lanes.width(),
            1,
            "des têtes seules tiennent dans un couloir"
        );
    }

    #[test]
    fn missing_parent_keeps_lane_open_to_the_bottom() {
        // Z n'est jamais lu (hors de la portée) : son couloir passe sous chaque ligne suivante.
        let mut lanes = Lanes::new();
        let a = lanes.push(0, &[99]);
        assert_eq!(a.segments, [seg(SegKind::FromNode, 0, 0, 0)]);
        for k in 1..4 {
            let row = lanes.push(k, &[]);
            assert_eq!(row.lane, 1);
            assert_eq!(row.segments, [seg(SegKind::Through, 0, 0, 0)], "ligne {k}");
        }
        assert_eq!(lanes.slots, [Some((99, 0))]);
        assert_eq!(lanes.width(), 2);
    }

    #[test]
    fn flat_row_has_no_segment() {
        assert_eq!(
            flat_row(),
            RowLayout {
                lane: 0,
                color: 0,
                segments: vec![]
            }
        );
    }

    /// 10 000 commits sur 40 branches, une fusion tous les 50 commits. Créés du plus ancien au plus
    /// récent, puis rejoués à l'envers : chaque enfant passe avant ses parents (ordre topologique).
    fn synthetic() -> Vec<(u32, Vec<u32>)> {
        const N: u32 = 10_000;
        const BRANCHES: usize = 40;
        let mut tips: Vec<Option<u32>> = vec![None; BRANCHES];
        let mut commits = vec![(0, vec![])];
        tips[0] = Some(0);
        for k in 1..N {
            let b = (k as usize * 7) % BRANCHES;
            // Une branche neuve part du tronc ; tous les 13 commits, une branche repart du tronc
            // et laisse son ancienne pointe : des couloirs s'ouvrent et se ferment tout du long, et
            // la compaction travaille.
            let first = if k % 13 == 0 {
                tips[0]
            } else {
                tips[b].or(tips[0])
            }
            .unwrap();
            let mut parents = vec![first];
            if k % 50 == 0 {
                let other = tips[(b + 1 + k as usize % (BRANCHES - 1)) % BRANCHES].unwrap_or(0);
                if other != first {
                    parents.push(other);
                }
            }
            tips[b] = Some(k);
            commits.push((k, parents));
        }
        commits.reverse();
        commits
    }

    #[test]
    fn properties_on_10k() {
        let commits = synthetic();
        let row_of: HashMap<u32, usize> = commits
            .iter()
            .enumerate()
            .map(|(r, (c, _))| (*c, r))
            .collect();
        let mut lanes = Lanes::new();
        let rows: Vec<RowLayout> = commits.iter().map(|(c, p)| lanes.push(*c, p)).collect();
        let lanes_of = |r: &RowLayout, kinds: &[SegKind], top: bool| -> HashSet<u16> {
            let segs = r.segments.iter().filter(|s| kinds.contains(&s.kind));
            segs.map(|s| if top { s.from } else { s.to }).collect()
        };
        let mut open_max = 0;
        for (r, row) in rows.iter().enumerate() {
            let top = lanes_of(row, &[SegKind::Through, SegKind::IntoNode], true);
            let bottom = lanes_of(row, &[SegKind::Through, SegKind::FromNode], false);
            open_max = open_max.max(top.len()).max(bottom.len());
            if r > 0 {
                let above = lanes_of(&rows[r - 1], &[SegKind::Through, SegKind::FromNode], false);
                assert_eq!(
                    top, above,
                    "ligne {r} : le haut ne prolonge pas le bas d'avant"
                );
            }
            assert!(row.color < TONES, "ligne {r} : ton {}", row.color);
            // Un seul nœud : tout ce qui entre ou sort le touche, aucun passage ne part de lui.
            for s in &row.segments {
                assert!(s.color < TONES, "ligne {r} : ton {}", s.color);
                match s.kind {
                    SegKind::IntoNode => assert_eq!(s.to, row.lane, "ligne {r}"),
                    SegKind::FromNode => assert_eq!(s.from, row.lane, "ligne {r}"),
                    SegKind::Through => assert_ne!(s.from, row.lane, "ligne {r}"),
                }
            }
        }
        // Chaque arête : un S part du nœud de l'enfant, le couloir descend par des T et entre en E
        // dans le nœud du parent.
        for (r, (_, parents)) in commits.iter().enumerate() {
            for p in parents {
                let target = row_of[p];
                let reaches = rows[r]
                    .segments
                    .iter()
                    .filter(|s| s.kind == SegKind::FromNode)
                    .any(|s| {
                        let mut lane = s.to;
                        for row in &rows[r + 1..target] {
                            let Some(t) = row
                                .segments
                                .iter()
                                .find(|t| t.kind == SegKind::Through && t.from == lane)
                            else {
                                return false;
                            };
                            lane = t.to;
                        }
                        rows[target]
                            .segments
                            .iter()
                            .any(|e| e.kind == SegKind::IntoNode && e.from == lane)
                    });
                assert!(
                    reaches,
                    "ligne {r} : le parent {p} (ligne {target}) n'est pas atteint"
                );
            }
        }
        assert!(
            lanes
                .slots
                .iter()
                .flatten()
                .all(|(k, _)| !row_of.contains_key(k)),
            "un couloir attend encore un commit du flux"
        );
        assert!(
            usize::from(lanes.width()) >= open_max,
            "largeur {} pour {open_max} ouverts",
            lanes.width()
        );
        assert!(
            usize::from(lanes.width()) <= open_max + 1,
            "largeur {} pour {open_max} ouverts",
            lanes.width()
        );
    }
}
