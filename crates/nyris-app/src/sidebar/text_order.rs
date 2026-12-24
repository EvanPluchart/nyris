//! Ordre des libellés, comme Orca (tâche 2).
//!
//! Règles reprises d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. »),
//! `src/shared/sidebar-list/sorting/text-order.ts` : clé pliée (casse et accents ignorés) en ordre
//! naturel, puis points de code bruts.

use std::cmp::Ordering;

/// Lettre de base de U+00C0 à U+017F (premier caractère de leur décomposition canonique) ; une
/// lettre sans décomposition (Æ, ß, Ł…) reste elle-même.
// ponytail: table latine seulement ; `unicode-normalization` si un autre alphabet l'exige.
const LATIN: &str = "AAAAAAÆCEEEEIIIIÐNOOOOO×ØUUUUYÞßaaaaaaæceeeeiiiiðnooooo÷øuuuuyþy\
AaAaAaCcCcCcCcDdĐđEeEeEeEeEeGgGgGgGgHhĦħIiIiIiIiIıĲĳJjKkĸLlLlLlĿŀŁłNnNnNnŉŊŋOoOoOoŒœRrRrRrSsSsSsSs\
TtTtŦŧUuUuUuUuUuUuWwYyYZzZzZzſ";

/// Clé primaire : minuscules, accents retirés.
pub(crate) fn fold(s: &str) -> Vec<char> {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| match c as u32 {
            n @ 0xc0..=0x17f => LATIN.chars().nth((n - 0xc0) as usize).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// Ordre naturel : une suite de chiffres ASCII se compare comme un nombre, zéros de tête ignorés.
fn natural(a: &[char], b: &[char]) -> Ordering {
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let run = |s: &[char], start: usize| {
                let end = start + s[start..].iter().take_while(|c| c.is_ascii_digit()).count();
                let first = start + s[start..end - 1].iter().take_while(|&&c| c == '0').count();
                (first, end)
            };
            let ((a0, a1), (b0, b1)) = (run(a, i), run(b, j));
            let by = (a1 - a0)
                .cmp(&(b1 - b0))
                .then_with(|| a[a0..a1].cmp(&b[b0..b1]));
            if by.is_ne() {
                return by;
            }
            (i, j) = (a1, b1);
            continue;
        }
        if a[i] != b[j] {
            return a[i].cmp(&b[j]);
        }
        (i, j) = (i + 1, j + 1);
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// Clé pliée en ordre naturel, puis points de code bruts : `Equal` seulement pour deux chaînes
/// identiques.
pub fn compare_text(a: &str, b: &str) -> Ordering {
    natural(&fold(a), &fold(b)).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn primary(a: &str, b: &str) -> Ordering {
        natural(&fold(a), &fold(b))
    }

    /// Ordre de `scenario-name-order.txt` d'Orca.
    #[test]
    fn name_order_matches_orca() {
        let mut names = [
            "zebra",
            "w10",
            "w2",
            "W2",
            "éclair",
            "eclair",
            "Eclair",
            "ångström",
            "angstrom",
        ];
        names.sort_by(|a, b| compare_text(a, b));
        assert_eq!(
            names,
            [
                "angstrom",
                "ångström",
                "Eclair",
                "eclair",
                "éclair",
                "W2",
                "w2",
                "w10",
                "zebra"
            ]
        );
    }

    #[test]
    fn fold_ignores_case_and_accents() {
        assert_eq!(primary("e\u{301}clair", "eclair"), Ordering::Equal);
        assert_eq!(primary("Éclair", "eclair"), Ordering::Equal);
        assert_eq!(primary("ÅNGSTRÖM", "angstrom"), Ordering::Equal);
        assert_eq!(LATIN.chars().count(), 0x180 - 0xc0);
        assert_eq!(fold("ſŷŽ"), ['ſ', 'y', 'z']);
    }

    #[test]
    fn natural_digits() {
        assert_eq!(primary("w02", "w2"), Ordering::Equal);
        assert_eq!(compare_text("w2", "w10"), Ordering::Less);
        assert_eq!(compare_text("a9", "a10"), Ordering::Less);
        assert_eq!(compare_text("a10", "a9"), Ordering::Greater);
    }

    #[test]
    fn equal_only_when_identical() {
        assert_eq!(compare_text("w2", "w2"), Ordering::Equal);
        assert_ne!(compare_text("w02", "w2"), Ordering::Equal);
        assert_ne!(compare_text("e\u{301}clair", "éclair"), Ordering::Equal);
        assert_ne!(compare_text("Eclair", "eclair"), Ordering::Equal);
    }
}
