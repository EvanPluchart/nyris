//! Caractères cachés : une seule table, pour l'app (liens, approbation, diff) et pour le texte collé
//! à un agent (`review::format_notes`, CLI J8).

/// Caractère qui fait mentir un texte ou une cible : contrôle, format (Cf : direction, jointures,
/// U+FEFF, étiquettes U+E0000…) ou ignorable par défaut (U+00AD, U+034F, U+115F, U+3164, sélecteurs
/// de variante…).
pub fn format_char(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{00ad}' | '\u{034f}' | '\u{061c}' | '\u{0600}'..='\u{0605}' | '\u{06dd}' | '\u{070f}'
            | '\u{0890}' | '\u{0891}' | '\u{08e2}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
            | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}'
            | '\u{ffa0}' | '\u{fff0}'..='\u{fffc}' | '\u{110bd}' | '\u{110cd}'
            | '\u{13430}'..='\u{1343f}' | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}')
}

/// Blanc Unicode (U+00A0, U+202F avant AM/PM des captures macOS, U+2000 à U+200A, U+2028, U+3000…)
/// et blanc d'aspect (U+2800) : échappé à l'affichage, jamais une raison de refuser un lien.
pub fn blank(c: char) -> bool {
    (!c.is_ascii() && c.is_whitespace()) || c == '\u{2800}'
}

/// Espace insécable (U+00A0) ou fine insécable (U+202F) d'un texte français : cachée comme les autres
/// blancs, mais gardée dans un texte que l'on écrit (corps d'une note, résultat d'un conflit).
pub fn french_space(c: char) -> bool {
    matches!(c, '\u{00a0}' | '\u{202f}')
}

/// Caractère caché : `format_char` ou `blank` (les blancs ASCII autres que l'espace sont des
/// contrôles). Les appelants gardent ce qu'il leur faut (`\n`, `\t`).
pub fn hidden(c: char) -> bool {
    format_char(c) || blank(c)
}

/// `text` sans ses séquences de terminal complètes (ECMA-48) : CSI (`ESC [`, U+009B), chaînes OSC, DCS,
/// SOS, PM, APC (`ESC ]` … jusqu'à BEL ou ST, ou leurs formes C1) et échappements courts (`ESC (B`,
/// `ESC 7`). Une séquence incomplète reste : son `ESC` est un caractère caché, que l'affichage échappe.
/// À appliquer **avant** l'échappement (sinon chaque couleur devient `\u{1b}[31m`).
pub fn strip_ansi(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let (mut out, mut i) = (String::with_capacity(text.len()), 0);
    while i < c.len() {
        let next = c.get(i + 1).copied();
        let end = match (c[i], next) {
            ('\u{1b}', Some('[')) => csi_end(&c, i + 2),
            ('\u{9b}', _) => csi_end(&c, i + 1),
            ('\u{1b}', Some(']' | 'P' | 'X' | '^' | '_')) => string_end(&c, i + 2),
            ('\u{9d}' | '\u{90}' | '\u{98}' | '\u{9e}' | '\u{9f}', _) => string_end(&c, i + 1),
            ('\u{1b}', Some(n)) if ('\u{20}'..='\u{2f}').contains(&n) => {
                let mut j = i + 1;
                while c.get(j).is_some_and(|x| ('\u{20}'..='\u{2f}').contains(x)) {
                    j += 1;
                }
                c.get(j)
                    .is_some_and(|x| ('\u{30}'..='\u{7e}').contains(x))
                    .then_some(j + 1)
            }
            ('\u{1b}', Some(n)) if ('\u{30}'..='\u{7e}').contains(&n) => Some(i + 2),
            _ => None,
        };
        match end {
            Some(end) => i = end,
            None => {
                out.push(c[i]);
                i += 1;
            }
        }
    }
    out
}

/// Fin (exclue) d'une CSI dont les paramètres commencent à `at` : paramètres et intermédiaires
/// (U+0020 à U+003F), puis un octet final (U+0040 à U+007E).
fn csi_end(c: &[char], mut at: usize) -> Option<usize> {
    while c.get(at).is_some_and(|x| ('\u{20}'..='\u{3f}').contains(x)) {
        at += 1;
    }
    c.get(at)
        .is_some_and(|x| ('\u{40}'..='\u{7e}').contains(x))
        .then_some(at + 1)
}

/// Fin (exclue) d'une chaîne de commande commencée à `at` : BEL, ST (`ESC \`) ou U+009C.
fn string_end(c: &[char], at: usize) -> Option<usize> {
    (at..c.len()).find_map(|j| match (c[j], c.get(j + 1)) {
        ('\u{7}' | '\u{9c}', _) => Some(j + 1),
        ('\u{1b}', Some('\\')) => Some(j + 2),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Couleurs, titres de fenêtre, liens OSC 8, formes C1 et échappements courts retirés ; texte
    /// visible gardé ; séquence incomplète gardée (son `ESC` sera échappé à l'affichage).
    #[test]
    fn ansi_stripped() {
        let cases = [
            ("\u{1b}[31merreur\u{1b}[0m : x", "erreur : x"),
            ("\u{1b}[1;38;5;196mgras\u{1b}[m", "gras"),
            ("\u{1b}]0;titre\u{7}reste", "reste"),
            ("\u{1b}]8;;https://x\u{1b}\\lien\u{1b}]8;;\u{1b}\\", "lien"),
            ("\u{9b}32mvert\u{9b}0m", "vert"),
            ("\u{1b}(Bascii\u{1b}7\u{1b}c", "ascii"),
            ("\u{1b}P1$r\u{1b}\\dcs", "dcs"),
            ("a\u{1b}[31", "a\u{1b}[31"),
            ("a\u{1b}]non fini", "a\u{1b}]non fini"),
            ("fin\u{1b}", "fin\u{1b}"),
            ("été\r\n\tok", "été\r\n\tok"),
        ];
        for (text, want) in cases {
            assert_eq!(strip_ansi(text), want, "{text:?}");
        }
    }

    #[test]
    fn table() {
        for c in [
            '\u{e0041}',
            '\u{e007f}',
            '\u{fe00}',
            '\u{fe0f}',
            '\u{ad}',
            '\u{2061}',
            '\u{2064}',
            '\u{3164}',
            '\u{202e}',
            '\u{2066}',
            '\u{200b}',
            '\u{a0}',
            '\u{202f}',
            '\u{2028}',
            '\u{2800}',
            '\u{fffc}',
            '\u{1b}',
            '\u{85}',
        ] {
            assert!(hidden(c), "U+{:04X}", u32::from(c));
        }
        for c in [' ', 'é', '→', 'a', '€'] {
            assert!(!hidden(c), "U+{:04X}", u32::from(c));
        }
        assert!(!format_char('\u{a0}') && !format_char('\u{2800}'));
    }
}
