//! Modèle pur de la vue de conflit : garder une partie d'un bloc de marqueurs, compter les blocs,
//! retrouver une partie dans un étage (liaison du défilement des volets du haut).

use gpui_kit::component::diff::{DiffConflict, DiffFile};

/// Partie gardée d'un bloc (`apply_take`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Take {
    Current,
    Incoming,
    /// L'actuel puis l'entrant.
    Both,
    /// La section `|||||||` d'un conflit diff3.
    Base,
}

/// Blocs de marqueurs de `text` ; illisible (marqueur seul, bloc non fermé) : aucun.
pub(crate) fn conflicts(text: &str) -> Vec<DiffConflict> {
    DiffFile::parse_conflicts("", text)
        .map(|f| f.conflicts().to_vec())
        .unwrap_or_default()
}

pub(crate) fn count(text: &str) -> usize {
    conflicts(text).len()
}

/// `text` dont le bloc `ix` (marqueurs compris) est remplacé par les lignes de la partie `take`,
/// fins de ligne gardées telles quelles. `None` : `ix` hors limites, ou `Base` sans section de base.
pub(crate) fn apply_take(text: &str, ix: usize, take: Take) -> Option<String> {
    let c = conflicts(text).into_iter().nth(ix)?;
    let parts = match take {
        Take::Current => vec![c.current_lines()],
        Take::Incoming => vec![c.incoming_lines()],
        Take::Both => vec![c.current_lines(), c.incoming_lines()],
        Take::Base => vec![c.base_lines()?],
    };
    // Rangs 1-based, fin exclue ; lignes gardées avec leur fin.
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let block = c.lines();
    let mut out: String = lines[..block.start - 1].concat();
    for part in parts {
        out.extend(lines[part.start - 1..part.end - 1].iter().copied());
    }
    out.push_str(&lines[block.end - 1..].concat());
    Some(out)
}

/// Première ligne (0-based) de `stage`, à partir de `from`, où commencent les lignes de `part`
/// (fins de ligne ignorées) ; `None` si absente ou `part` vide.
pub(crate) fn anchor_line(stage: &str, part: &[&str], from: usize) -> Option<usize> {
    let trim = |l: &str| l.trim_end_matches(['\n', '\r']).to_owned();
    let lines: Vec<String> = stage.split_inclusive('\n').map(trim).collect();
    let part: Vec<String> = part.iter().map(|l| trim(l)).collect();
    if part.is_empty() {
        return None;
    }
    (from..lines.len()).find(|&at| lines[at..].starts_with(&part))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deux conflits diff3, le second sur `x` : chaque partie gardée sur le second ; le premier
    /// reste intact.
    const DIFF3: &str = "a\n<<<<<<< HEAD\nours1\n||||||| base\nbase1\n=======\ntheirs1\n>>>>>>> feature\nmid\n<<<<<<< HEAD\nours2\nours2b\n||||||| base\nbase2\n=======\ntheirs2\n>>>>>>> feature\nz\n";

    #[test]
    fn apply_take_cases() {
        let head =
            "a\n<<<<<<< HEAD\nours1\n||||||| base\nbase1\n=======\ntheirs1\n>>>>>>> feature\nmid\n";
        let cases = [
            (Take::Current, "ours2\nours2b\n"),
            (Take::Incoming, "theirs2\n"),
            (Take::Both, "ours2\nours2b\ntheirs2\n"),
            (Take::Base, "base2\n"),
        ];
        for (take, kept) in cases {
            let got = apply_take(DIFF3, 1, take);
            assert_eq!(got, Some(format!("{head}{kept}z\n")), "{take:?}");
        }
        assert_eq!(count(DIFF3), 2);
        assert_eq!(apply_take(DIFF3, 2, Take::Current), None, "hors limites");
        // CRLF gardé, y compris dans les lignes gardées.
        let crlf = "a\r\n<<<<<<< HEAD\r\nx\r\n=======\r\ny\r\n>>>>>>> f\r\nb\r\n";
        assert_eq!(
            apply_take(crlf, 0, Take::Both).as_deref(),
            Some("a\r\nx\r\ny\r\nb\r\n")
        );
        // Sans `|||||||` : pas de base.
        assert_eq!(apply_take(crlf, 0, Take::Base), None);
        assert_eq!(count(crlf), 1);
        assert_eq!(count("<<<<<<< seul\n"), 0, "illisible : aucun bloc");
    }

    #[test]
    fn anchor_line_finds_part() {
        let stage = "a\nours2\nx\nours2\nours2b\nz";
        assert_eq!(anchor_line(stage, &["ours2", "ours2b"], 0), Some(3));
        assert_eq!(anchor_line(stage, &["ours2"], 0), Some(1));
        assert_eq!(anchor_line(stage, &["a"], 0), Some(0), "première ligne");
        assert_eq!(
            anchor_line(stage, &["ours2"], 2),
            Some(3),
            "à partir de from"
        );
        assert_eq!(anchor_line("a\r\nb\r\n", &["b"], 0), Some(1), "CRLF ignoré");
        assert_eq!(anchor_line(stage, &["absent"], 0), None);
        assert_eq!(anchor_line(stage, &[], 0), None);
    }
}
