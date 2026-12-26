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

#[cfg(test)]
mod tests {
    use super::*;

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
