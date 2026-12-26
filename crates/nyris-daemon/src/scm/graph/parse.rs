//! Lecture d'un enregistrement du flux du graphe : `%H%x1f%P%x1f%aN%x1f%aE%x1f%at%x1f%ct%x1f%D%x1f%s`
//! de `git log -z --decorate=full`.

use nyris_protocol::v1;

use crate::scm::catfile::is_sha;

/// Une décoration (`%D`) : nom complet, sorte ; `head` : HEAD y pointe (`HEAD -> refs/heads/x`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Decoration {
    pub name: String,
    pub kind: v1::GraphRefKind,
    pub head: bool,
}

/// Un commit lu ; sha et parents en octets (`hash_len` chacun).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Parsed {
    pub sha: Vec<u8>,
    pub parents: Vec<Vec<u8>>,
    pub author: String,
    pub email: String,
    pub at: i64,
    pub ct: i64,
    pub decorations: Vec<Decoration>,
    pub subject: String,
}

/// Huit champs séparés par `\x1f` ; sha de `2 × hash_len` chiffres hexadécimaux. Un UTF-8 invalide est
/// remplacé par `\u{FFFD}`.
pub(crate) fn parse_record(rec: &[u8], hash_len: usize) -> Result<Parsed, String> {
    let fields: Vec<&[u8]> = rec.splitn(8, |&b| b == 0x1f).collect();
    let [sha, parents, author, email, at, ct, decorations, subject] = fields[..] else {
        return Err(format!("{} fields", fields.len()));
    };
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let hash = |h: &[u8]| -> Result<Vec<u8>, String> {
        let h = std::str::from_utf8(h).map_err(|_| "sha not ASCII".to_owned())?;
        if !is_sha(h) || h.len() != hash_len * 2 {
            return Err(format!("bad sha {h:?}"));
        }
        (0..h.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&h[i..i + 2], 16).map_err(|e| e.to_string()))
            .collect()
    };
    let time = |t: &[u8]| -> Result<i64, String> {
        std::str::from_utf8(t)
            .ok()
            .and_then(|t| t.parse().ok())
            .ok_or_else(|| format!("bad time {:?}", text(t)))
    };
    let parents = match parents {
        [] => Vec::new(),
        p => p
            .split(|&b| b == b' ')
            .map(hash)
            .collect::<Result<_, _>>()?,
    };
    Ok(Parsed {
        sha: hash(sha)?,
        parents,
        author: text(author),
        email: text(email),
        at: time(at)?,
        ct: time(ct)?,
        decorations: parse_decorations(&text(decorations)),
        subject: text(subject),
    })
}

/// `%D` de `--decorate=full`, séparé par `, ` : `HEAD -> refs/heads/x` (`head`), `HEAD` seul (détachée),
/// `tag: refs/tags/v`, `refs/heads/x`, `refs/remotes/o/x`, `refs/stash`. Toute autre référence est sautée.
pub(crate) fn parse_decorations(d: &str) -> Vec<Decoration> {
    use v1::GraphRefKind as K;
    d.split(", ")
        .filter_map(|part| {
            let (name, head) = match part.strip_prefix("HEAD -> ") {
                Some(name) => (name, true),
                None => (part.strip_prefix("tag: ").unwrap_or(part), false),
            };
            let kind = match name {
                "HEAD" => K::Head,
                "refs/stash" => K::Stash,
                n if n.starts_with("refs/heads/") => K::Local,
                n if n.starts_with("refs/remotes/") => K::Remote,
                n if n.starts_with("refs/tags/") => K::Tag,
                _ => return None,
            };
            Some(Decoration {
                name: name.to_owned(),
                kind,
                head,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const C: &str = "cccccccccccccccccccccccccccccccccccccccc";

    fn record(fields: [&str; 8]) -> Vec<u8> {
        fields.join("\x1f").into_bytes()
    }

    #[test]
    fn parses_records() {
        // Fusion à deux parents, décorée.
        let rec = record([
            A,
            &format!("{B} {C}"),
            "Ann",
            "ann@x",
            "10",
            "20",
            "HEAD -> refs/heads/main",
            "Fusion de x",
        ]);
        let p = parse_record(&rec, 20).unwrap();
        assert_eq!(p.sha, vec![0xaa; 20]);
        assert_eq!(p.parents, vec![vec![0xbb; 20], vec![0xcc; 20]]);
        assert_eq!((p.author.as_str(), p.email.as_str()), ("Ann", "ann@x"));
        assert_eq!((p.at, p.ct), (10, 20));
        assert_eq!(p.decorations.len(), 1);
        assert_eq!(p.subject, "Fusion de x");
        // Racine, sujet vide ; le sujet peut contenir le séparateur de champ.
        let p = parse_record(&record([A, "", "Ann", "a@x", "1", "2", "", ""]), 20).unwrap();
        assert!(p.parents.is_empty() && p.decorations.is_empty() && p.subject.is_empty());
        let rec = record([A, "", "Ann", "a@x", "1", "2", "", "un\x1fdeux"]);
        assert_eq!(parse_record(&rec, 20).unwrap().subject, "un\x1fdeux");
        // SHA-256 : 64 caractères, 32 octets.
        let long = "d".repeat(64);
        let p = parse_record(&record([&long, &long, "x", "y", "1", "1", "", "s"]), 32).unwrap();
        assert_eq!((p.sha.len(), p.parents[0].len()), (32, 32));
        assert!(parse_record(&record([A, "", "x", "y", "1", "1", "", "s"]), 32).is_err());
        // UTF-8 invalide : remplacé, jamais une erreur.
        let mut rec = record([A, "", "Ann", "a@x", "1", "1", "", "s"]);
        rec.extend_from_slice(b"\xff");
        assert_eq!(parse_record(&rec, 20).unwrap().subject, "s\u{FFFD}");
        // Mal formés.
        assert!(parse_record(b"", 20).is_err());
        assert!(parse_record(&record(["zz", "", "x", "y", "1", "1", "", "s"]), 20).is_err());
        assert!(parse_record(&record([A, "", "x", "y", "t", "1", "", "s"]), 20).is_err());
    }

    #[test]
    fn parses_decorations() {
        use v1::GraphRefKind as K;
        let d = parse_decorations(
            "HEAD -> refs/heads/x, tag: refs/tags/v1, refs/remotes/o/x, refs/stash, refs/notes/n",
        );
        let got: Vec<(&str, K, bool)> = d
            .iter()
            .map(|d| (d.name.as_str(), d.kind, d.head))
            .collect();
        assert_eq!(
            got,
            [
                ("refs/heads/x", K::Local, true),
                ("refs/tags/v1", K::Tag, false),
                ("refs/remotes/o/x", K::Remote, false),
                ("refs/stash", K::Stash, false),
            ]
        );
        let d = parse_decorations("HEAD, refs/heads/y");
        assert_eq!(
            (d[0].name.as_str(), d[0].kind, d[0].head),
            ("HEAD", K::Head, false)
        );
        assert_eq!(d[1].kind, K::Local);
        assert!(parse_decorations("").is_empty());
    }
}
