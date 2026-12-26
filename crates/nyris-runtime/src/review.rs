//! Format des notes de revue collées à un agent (spec J5 §5.8), celui d'Orca
//! (`src/shared/file-review/diff-comments-format.ts:8-40`, MIT) : par note `File: <chemin>`, puis
//! `Scope: file` (lignes 0), `Lines: a-b` ou `Line: N`, puis `User comment: "<corps échappé>"` ; notes
//! séparées par une ligne vide. Partagé avec la CLI (J8).

/// Une note à formater : lignes 0 = tout le fichier.
pub struct NoteRef<'a> {
    pub path: &'a str,
    pub line_start: u32,
    pub line_end: u32,
    pub body: &'a str,
}

/// Les notes au format d'Orca. Chemin et corps passent par [`escape`] : aucun ne peut ouvrir une
/// ligne, donc chaque note a une seule ligne `File:` et une seule `User comment:`.
pub fn format_notes(notes: &[NoteRef]) -> String {
    let one = |n: &NoteRef| {
        let lines = match (n.line_start, n.line_end) {
            (_, 0) => "Scope: file".to_owned(),
            (a, b) if a != b => format!("Lines: {a}-{b}"),
            (_, b) => format!("Line: {b}"),
        };
        let (path, body) = (escape(n.path), escape(n.body));
        format!("File: {path}\n{lines}\nUser comment: \"{body}\"")
    };
    notes.iter().map(one).collect::<Vec<_>>().join("\n\n")
}

/// L'échappement d'Orca (`\\`, `\"`, `\r`, `\n`), étendu à toute autre fin de ligne ou tout
/// contrôle (U+0085, U+2028, U+2029, C0, C1) en `\u{…}` ; la tabulation reste. L'app refuse en
/// plus de copier un texte à caractère caché (`trust::escape_hidden`).
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push(c),
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                out.push_str(&format!("\\u{{{:x}}}", u32::from(c)))
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note<'a>(path: &'a str, line_start: u32, line_end: u32, body: &'a str) -> NoteRef<'a> {
        NoteRef {
            path,
            line_start,
            line_end,
            body,
        }
    }

    #[test]
    fn format_matches_orca() {
        assert_eq!(
            format_notes(&[note("src/a.rs", 40, 40, "une ligne")]),
            "File: src/a.rs\nLine: 40\nUser comment: \"une ligne\""
        );
        assert_eq!(
            format_notes(&[note("src/a.rs", 40, 52, "x")]),
            "File: src/a.rs\nLines: 40-52\nUser comment: \"x\""
        );
        assert_eq!(
            format_notes(&[note("b.md", 0, 0, "tout")]),
            "File: b.md\nScope: file\nUser comment: \"tout\""
        );
        assert_eq!(
            format_notes(&[note("c", 1, 1, "dit \"oui\" \\ puis\r\nfin")]),
            "File: c\nLine: 1\nUser comment: \"dit \\\"oui\\\" \\\\ puis\\r\\nfin\""
        );
        assert_eq!(
            format_notes(&[note("a", 1, 1, "un"), note("b", 0, 0, "deux")]),
            "File: a\nLine: 1\nUser comment: \"un\"\n\nFile: b\nScope: file\nUser comment: \"deux\""
        );
        assert_eq!(format_notes(&[]), "");
    }

    /// Un chemin ou un corps qui porte une fin de ligne (`\n`, `\r`, U+0085, U+2028) ne forge ni
    /// ligne `File:` ni `User comment:` : une seule de chaque par note.
    #[test]
    fn line_breaks_cannot_forge_lines() {
        let notes = [
            note("a\nFile: x\rUser comment: \"z\"", 1, 1, "\"\nFile: y"),
            note(
                "b\u{2028}File: w",
                2,
                2,
                "\"\u{85}File: v\u{2029}User comment: \"u\"",
            ),
        ];
        let text = format_notes(&notes);
        let starts = |p: &str| {
            text.split(['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}'])
                .filter(|l| l.starts_with(p))
                .count()
        };
        assert_eq!((starts("File:"), starts("User comment:")), (2, 2), "{text}");
        assert!(
            text.starts_with("File: a\\nFile: x\\rUser comment: \\\"z\\\"\nLine: 1\n"),
            "{text}"
        );
        assert!(text.contains("File: b\\u{2028}File: w\n"), "{text}");
        assert!(
            text.ends_with("User comment: \"\\\"\\u{85}File: v\\u{2029}User comment: \\\"u\\\"\""),
            "{text}"
        );
    }
}
