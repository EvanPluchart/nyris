//! Segments du graphe des commits : ce que le démon calcule pour chaque ligne et que l'app dessine.
//! Une ligne va du haut (couloirs ouverts au-dessus du commit) au bas (couloirs ouverts sous lui).

/// Forme d'un segment dans une ligne.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SegKind {
    /// Du haut du couloir `from` au bas du couloir `to`, sans toucher le nœud.
    Through = 0,
    /// Du haut du couloir `from` au nœud ; `to` est le couloir du nœud.
    IntoNode = 1,
    /// Du nœud au bas du couloir `to` ; `from` est le couloir du nœud.
    FromNode = 2,
}

/// Un trait d'une ligne du graphe ; `color` est le ton (0 à 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Segment {
    pub kind: SegKind,
    pub from: u16,
    pub to: u16,
    pub color: u8,
}

/// Octets par segment codé.
const SEG_LEN: usize = 6;

/// Six octets par segment : `kind` u8, `color` u8, `from` u16 LE, `to` u16 LE.
pub fn encode_segments(s: &[Segment]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() * SEG_LEN);
    for seg in s {
        out.extend_from_slice(&[seg.kind as u8, seg.color]);
        out.extend_from_slice(&seg.from.to_le_bytes());
        out.extend_from_slice(&seg.to.to_le_bytes());
    }
    out
}

/// L'inverse d'[`encode_segments`] ; `None` si la longueur n'est pas un multiple de six ou si un
/// `kind` est inconnu.
pub fn decode_segments(b: &[u8]) -> Option<Vec<Segment>> {
    let (chunks, rest) = b.as_chunks::<SEG_LEN>();
    if !rest.is_empty() {
        return None;
    }
    chunks
        .iter()
        .map(|c| {
            let kind = match c[0] {
                0 => SegKind::Through,
                1 => SegKind::IntoNode,
                2 => SegKind::FromNode,
                _ => return None,
            };
            let from = u16::from_le_bytes([c[2], c[3]]);
            let to = u16::from_le_bytes([c[4], c[5]]);
            Some(Segment {
                kind,
                from,
                to,
                color: c[1],
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_round_trip() {
        let segs = vec![
            Segment {
                kind: SegKind::Through,
                from: 0,
                to: 1,
                color: 7,
            },
            Segment {
                kind: SegKind::IntoNode,
                from: u16::MAX,
                to: 3,
                color: 0,
            },
            Segment {
                kind: SegKind::FromNode,
                from: 2,
                to: u16::MAX,
                color: 5,
            },
        ];
        let bytes = encode_segments(&segs);
        assert_eq!(bytes.len(), 3 * SEG_LEN);
        assert_eq!(&bytes[..SEG_LEN], &[0, 7, 0, 0, 1, 0]);
        assert_eq!(decode_segments(&bytes), Some(segs));
        assert_eq!(decode_segments(&[]), Some(vec![]));
    }

    #[test]
    fn decode_rejects_bad_len_and_kind() {
        let good = encode_segments(&[Segment {
            kind: SegKind::FromNode,
            from: 1,
            to: 2,
            color: 3,
        }]);
        assert_eq!(decode_segments(&good[..5]), None);
        let mut longer = good.clone();
        longer.push(0);
        assert_eq!(decode_segments(&longer), None);
        let mut bad_kind = good;
        bad_kind[0] = 3;
        assert_eq!(decode_segments(&bad_kind), None);
    }
}
