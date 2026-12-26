//! Lecture d'un enregistrement du flux du graphe : `%H%x00%P%x00%aN%x00%aE%x00%at%x00%ct%x00%D%x00%s`
//! de `git log -z --decorate=full`. Le contenu vient d'un dépôt étranger : `\x1f` peut être dans un nom,
//! un courriel ou un sujet, NUL jamais (git les écrit en chaînes C). Huit champs terminés par NUL font un
//! commit, `-z` terminant le dernier.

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

/// Champs d'un commit.
pub(crate) const FIELDS: usize = 8;
/// Parents lus d'un commit au plus ; les suivants sont ignorés (au-delà, le graphe est plat de toute
/// façon, `LANES_MAX`). Les vraies fusions « pieuvre » en ont quelques dizaines.
pub(crate) const PARENTS_MAX: usize = 512;
/// Références gardées d'un commit, et octets lus de son `%D`.
pub(crate) const DECORATIONS_MAX: usize = 32;
const DECORATIONS_BYTES: usize = 32 << 10;

/// Octets lus du champ `i` d'un enregistrement (`GitStream::next_record_capped`) : assez pour un champ
/// valide, un de plus pour reconnaître un champ trop long ; le reste n'est jamais tenu en mémoire.
pub(crate) fn field_cap(i: usize, hash_len: usize) -> usize {
    1 + match i {
        0 => 2 * hash_len,
        1 => PARENTS_MAX * (2 * hash_len + 1),
        4 | 5 => 31,
        6 => DECORATIONS_BYTES,
        _ => TEXT_MAX,
    }
}

/// Octets gardés d'un nom ou d'un sujet : une ligne doit tenir dans une page.
pub(crate) const TEXT_MAX: usize = 1024;

/// `FIELDS` champs séparés par NUL ; sha de `2 × hash_len` chiffres hexadécimaux. Erreur seulement si le
/// sha ou un parent est illisible (ou le nombre de champs faux) : un UTF-8 invalide est remplacé par
/// `\u{FFFD}`, une date illisible vaut 0 ; nom et sujet coupés à `TEXT_MAX` octets, parents à `PARENTS_MAX`.
pub(crate) fn parse_record(rec: &[u8], hash_len: usize) -> Result<Parsed, String> {
    let fields: Vec<&[u8]> = rec.split(|&b| b == 0).collect();
    let [sha, parents, author, email, at, ct, decorations, subject] = fields[..] else {
        return Err(format!("{} fields", fields.len()));
    };
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let short = short_text;
    let hash = |h: &[u8]| sha_bytes(h, hash_len).ok_or_else(|| format!("bad sha {:?}", text(h)));
    let parents = match parents {
        [] => Vec::new(),
        p => p
            .split(|&b| b == b' ')
            .take(PARENTS_MAX)
            .map(hash)
            .collect::<Result<_, _>>()?,
    };
    Ok(Parsed {
        sha: hash(sha)?,
        parents,
        author: short(author),
        email: short(email),
        at: time(at),
        ct: time(ct),
        decorations: parse_decorations(&text(whole(decorations))),
        subject: short(subject),
    })
}

/// Sha hexadécimal de `2 × hash_len` chiffres, en octets ; `None` sinon.
pub(crate) fn sha_bytes(h: &[u8], hash_len: usize) -> Option<Vec<u8>> {
    let h = std::str::from_utf8(h).ok()?;
    if !is_sha(h) || h.len() != hash_len * 2 {
        return None;
    }
    (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16).ok())
        .collect()
}

/// Texte d'un dépôt (UTF-8 invalide remplacé), coupé à `TEXT_MAX` octets sans caractère tronqué.
pub(crate) fn short_text(b: &[u8]) -> String {
    let mut s = String::from_utf8_lossy(&b[..b.len().min(TEXT_MAX)]).into_owned();
    if b.len() > TEXT_MAX && s.ends_with('\u{FFFD}') {
        s.pop(); // caractère coupé par la limite
    }
    s
}

/// Date en secondes ; illisible : 0 (elle ne cache pas le commit).
pub(crate) fn time(t: &[u8]) -> i64 {
    std::str::from_utf8(t)
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or(0)
}

/// `%D` coupé à la lecture (plus de `DECORATIONS_BYTES`) : jusqu'à la dernière référence entière.
fn whole(d: &[u8]) -> &[u8] {
    if d.len() <= DECORATIONS_BYTES {
        return d;
    }
    let d = &d[..DECORATIONS_BYTES];
    let end = d.windows(2).rposition(|w| w == b", ").unwrap_or(0);
    &d[..end]
}

/// `%D` de `--decorate=full`, séparé par `, ` : `HEAD -> refs/heads/x` (`head`), `HEAD` seul (détachée),
/// `tag: refs/tags/v`, `refs/heads/x`, `refs/remotes/o/x`, `refs/stash`. Toute autre référence est sautée ;
/// les `DECORATIONS_MAX` premières seulement sont lues.
pub(crate) fn parse_decorations(d: &str) -> Vec<Decoration> {
    use v1::GraphRefKind as K;
    d.split(", ")
        .take(DECORATIONS_MAX)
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
        fields.join("\0").into_bytes()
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
        // Racine, sujet vide ; `\x1f` dans un nom, un courriel ou un sujet reste dedans.
        let p = parse_record(&record([A, "", "Ann", "a@x", "1", "2", "", ""]), 20).unwrap();
        assert!(p.parents.is_empty() && p.decorations.is_empty() && p.subject.is_empty());
        let rec = record([A, "", "A\x1fnn", "a\x1f@x", "1", "2", "", "un\x1fdeux"]);
        let p = parse_record(&rec, 20).unwrap();
        assert_eq!(
            (p.author.as_str(), p.email.as_str()),
            ("A\x1fnn", "a\x1f@x")
        );
        assert_eq!(p.subject, "un\x1fdeux");
        // Sujet trop long : coupé à `TEXT_MAX`, sans caractère tronqué.
        let long = "é".repeat(TEXT_MAX);
        let p = parse_record(&record([A, "", "x", "y", "1", "1", "", &long]), 20).unwrap();
        assert_eq!(p.subject, "é".repeat(TEXT_MAX / 2));
        let p = parse_record(
            &record([A, "", "x", "y", "1", "1", "", &format!("a{long}")]),
            20,
        )
        .unwrap();
        assert_eq!(p.subject.len(), TEXT_MAX - 1);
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
        assert!(parse_record(&record([A, "", "x", "y", "1", "1", "", "s"])[1..], 20).is_err());
        let nine = [
            record([A, "", "x", "y", "1", "1", "", "s"]),
            b"\0t".to_vec(),
        ]
        .concat();
        assert!(parse_record(&nine, 20).is_err());
        assert!(parse_record(&record(["zz", "", "x", "y", "1", "1", "", "s"]), 20).is_err());
        assert!(parse_record(&record([A, "zz", "x", "y", "1", "1", "", "s"]), 20).is_err());
        // Champ secondaire illisible : le commit reste, sa date à 0.
        let p = parse_record(&record([A, B, "x", "y", "t", "", "", "s"]), 20).unwrap();
        assert_eq!((p.at, p.ct, p.parents.len()), (0, 0, 1));
    }

    /// Un commit à 100 000 parents (dépôt forgé) : seuls les `PARENTS_MAX` premiers sont lus.
    #[test]
    fn parents_bounded() {
        let parents = vec![B; 100_000].join(" ");
        let p = parse_record(&record([A, &parents, "x", "y", "1", "1", "", "s"]), 20).unwrap();
        assert_eq!(p.parents.len(), PARENTS_MAX);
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
        // Au plus `DECORATIONS_MAX` par commit.
        let many: Vec<String> = (0..40).map(|i| format!("refs/tags/t{i}")).collect();
        assert_eq!(parse_decorations(&many.join(", ")).len(), DECORATIONS_MAX);
    }

    /// Champs lus coupés à `field_cap` : un `%D` coupé perd sa dernière référence, entamée, jamais un nom
    /// tronqué pris pour une autre référence.
    #[test]
    fn capped_fields_stay_whole() {
        let tag = format!("refs/tags/{}", "t".repeat(100));
        let deco = vec![tag.as_str(); 1000].join(", ");
        let cut = &deco[..field_cap(6, 20)];
        let p = parse_record(&record([A, "", "x", "y", "1", "1", cut, "s"]), 20).unwrap();
        assert!(!p.decorations.is_empty());
        assert!(
            p.decorations.iter().all(|d| d.name == tag),
            "nom tronqué gardé"
        );
        // Le reste des champs : de quoi juger la longueur, sans plus.
        assert_eq!(field_cap(0, 20), 41);
        assert_eq!(field_cap(1, 32), PARENTS_MAX * 65 + 1);
        assert_eq!(field_cap(7, 20), TEXT_MAX + 1);
        let long = "e".repeat(5000);
        let p = parse_record(&record([A, "", "x", &long, "1", "1", "", "s"]), 20).unwrap();
        assert_eq!(p.email.len(), TEXT_MAX);
    }
}
