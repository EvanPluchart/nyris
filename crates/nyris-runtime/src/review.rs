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

/// Les notes au format d'Orca.
pub fn format_notes(notes: &[NoteRef]) -> String {
    let one = |n: &NoteRef| {
        let body = n
            .body
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\r', "\\r")
            .replace('\n', "\\n");
        let lines = match (n.line_start, n.line_end) {
            (_, 0) => "Scope: file".to_owned(),
            (a, b) if a != b => format!("Lines: {a}-{b}"),
            (_, b) => format!("Line: {b}"),
        };
        format!("File: {}\n{lines}\nUser comment: \"{body}\"", n.path)
    };
    notes.iter().map(one).collect::<Vec<_>>().join("\n\n")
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
}
