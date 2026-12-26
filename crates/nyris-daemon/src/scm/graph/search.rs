//! Recherche sur les lignes chargées d'un graphe : texte (sujet, préfixe de sha, auteur), sha, auteurs.
//! La recherche dans le code (`log -S`) lance git : `Registry::search`.

use super::store::Store;

/// Indices rendus au plus par une recherche (`GraphMatches.truncated` au-delà).
pub(crate) const MATCHES_MAX: usize = 10_000;
/// Auteurs proposés au plus.
const AUTHORS_MAX: usize = 20;
/// Préfixe de sha le plus court qui ancre une ligne.
const SHA_MIN: usize = 4;

/// Lignes dont le sujet ou l'auteur contient `q`, ou dont le sha commence par `q`, casse ignorée ; au plus
/// `limit`, vrai si d'autres suivaient.
pub(crate) fn search_text(s: &Store, q: &str, limit: usize) -> (Vec<u32>, bool) {
    let q = q.to_lowercase();
    if q.is_empty() {
        return (Vec::new(), false);
    }
    let authors: Vec<bool> = (s.authors().iter())
        .map(|a| a.to_lowercase().contains(&q))
        .collect();
    let mut rows = Vec::new();
    for i in 0..s.len() {
        let hit = authors[s.author_id(i) as usize]
            || hex_prefix(s.sha(i), &q)
            || s.subject(i).to_lowercase().contains(&q);
        if hit {
            if rows.len() == limit {
                return (rows, true);
            }
            rows.push(i);
        }
    }
    (rows, false)
}

/// Première ligne dont le sha commence par `q` (`SHA_MIN` caractères au moins).
pub(crate) fn search_sha(s: &Store, q: &str) -> Option<u32> {
    let q = q.to_ascii_lowercase();
    (q.len() >= SHA_MIN)
        .then(|| (0..s.len()).find(|&i| hex_prefix(s.sha(i), &q)))
        .flatten()
}

/// Auteurs distincts qui contiennent `q` (casse ignorée), du plus de commits au moins (à égalité, par
/// nom), `AUTHORS_MAX` au plus.
pub(crate) fn search_authors(s: &Store, q: &str) -> Vec<String> {
    let q = q.to_lowercase();
    let mut counts = vec![0u32; s.authors().len()];
    for i in 0..s.len() {
        counts[s.author_id(i) as usize] += 1;
    }
    let mut found: Vec<(u32, &String)> = (s.authors().iter().zip(counts))
        .filter(|(a, _)| a.to_lowercase().contains(&q))
        .map(|(a, n)| (n, a))
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
    found
        .into_iter()
        .take(AUTHORS_MAX)
        .map(|(_, a)| a.clone())
        .collect()
}

/// `sha` (octets) commence par les chiffres hexadécimaux minuscules `q`.
fn hex_prefix(sha: &[u8], q: &str) -> bool {
    q.len() <= 2 * sha.len()
        && q.bytes().enumerate().all(|(i, c)| {
            let nibble = if i % 2 == 0 {
                sha[i / 2] >> 4
            } else {
                sha[i / 2] & 0xf
            };
            char::from_digit(u32::from(nibble), 16) == Some(char::from(c))
        })
}

#[cfg(test)]
mod tests {
    use super::super::lanes::Lanes;
    use super::super::parse::Parsed;
    use super::*;

    /// Lignes `(sha, auteur, sujet)` dans cet ordre.
    fn store(rows: &[(Vec<u8>, &str, &str)]) -> Store {
        let mut s = Store::new(20);
        let mut lanes = Lanes::new();
        for (i, (sha, author, subject)) in rows.iter().enumerate() {
            let p = Parsed {
                sha: sha.clone(),
                parents: Vec::new(),
                author: (*author).to_owned(),
                email: String::new(),
                at: 0,
                ct: 0,
                decorations: Vec::new(),
                subject: (*subject).to_owned(),
            };
            s.push(&p, lanes.push(i as u32, &[]), Vec::new());
        }
        s
    }

    fn sha(first: &[u8]) -> Vec<u8> {
        let mut v = first.to_vec();
        v.resize(20, 0x11);
        v
    }

    #[test]
    fn text_search_cases() {
        let s = store(&[
            (sha(&[0xab, 0xcd]), "Ann", "Ajoute le Panneau"),
            (sha(&[0x12, 0x34]), "Bob", "corrige"),
            (sha(&[0xab, 0x99]), "Zoé", "rien"),
            (sha(&[0x55]), "ÉLodie", "autre"),
        ]);
        // Casse ignorée, sujet.
        assert_eq!(search_text(&s, "panneau", 100), (vec![0], false));
        assert_eq!(search_text(&s, "PANNEAU", 100), (vec![0], false));
        // Préfixe de sha (pas un milieu de sha), majuscules comprises.
        assert_eq!(search_text(&s, "ABcd", 100), (vec![0], false));
        assert_eq!(search_text(&s, "ab", 100), (vec![0, 2], false));
        assert_eq!(search_text(&s, "cd11", 100).0, Vec::<u32>::new());
        // Auteur, casse ignorée hors ASCII.
        assert_eq!(search_text(&s, "élodie", 100), (vec![3], false));
        assert_eq!(search_text(&s, "bob", 100), (vec![1], false));
        // Vide : rien.
        assert_eq!(search_text(&s, "", 100), (vec![], false));
        // Troncature.
        assert_eq!(search_text(&s, "e", 2), (vec![0, 1], true));
        let many: Vec<(Vec<u8>, &str, &str)> = (0..MATCHES_MAX as u32 + 5)
            .map(|i| (i.to_be_bytes().repeat(5), "A", "x"))
            .collect();
        let s = store(&many);
        let (rows, truncated) = search_text(&s, "x", MATCHES_MAX);
        assert_eq!((rows.len(), truncated), (MATCHES_MAX, true));
        // Sha : quatre caractères au moins, une ligne au plus.
        let s = store(&[
            (sha(&[0xab, 0xcd]), "A", "a"),
            (sha(&[0xab, 0xcd, 0xef]), "A", "b"),
        ]);
        assert_eq!(search_sha(&s, "abcd"), Some(0));
        assert_eq!(search_sha(&s, "ABCDEF"), Some(1));
        assert_eq!(search_sha(&s, "abc"), None);
        assert_eq!(search_sha(&s, "zzzz"), None);
    }

    #[test]
    fn authors_ranked() {
        let mut rows = Vec::new();
        for (author, n) in [("Ann", 1), ("Bob", 3), ("Anna", 2), ("Zed", 5)] {
            for i in 0..n {
                rows.push((sha(&[rows.len() as u8, i]), author, "s"));
            }
        }
        let s = store(&rows);
        assert_eq!(search_authors(&s, "ann"), ["Anna", "Ann"]);
        assert_eq!(search_authors(&s, ""), ["Zed", "Bob", "Anna", "Ann"]);
        let many: Vec<String> = (0..30).map(|i| format!("auteur {i:02}")).collect();
        let rows: Vec<(Vec<u8>, &str, &str)> = many
            .iter()
            .enumerate()
            .map(|(i, a)| (sha(&[i as u8]), a.as_str(), "s"))
            .collect();
        let s = store(&rows);
        let got = search_authors(&s, "AUTEUR");
        assert_eq!(got.len(), AUTHORS_MAX);
        assert_eq!(got[0], "auteur 00", "à égalité : par nom");
    }
}
