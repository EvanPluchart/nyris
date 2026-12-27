//! Mentions `@` dans un champ de la page de PR. D'après Orca (MIT) :
//! `src/renderer/src/components/pull-request-page/mentions/options.ts` (ordre des personnes, doublons
//! écartés sans égard à la casse, `ghost` jamais proposé) et `mentions/query.ts` (le `@` en cours de
//! saisie). Valeurs et comportement seulement, code écrit pour Nyris.
//!
//! Personnes : l'auteur, puis les participants, puis les personnes assignables ; le démon rend les deux
//! dernières listes dans `Review.participants`, dans cet ordre.

use nyris_protocol::v1;

/// Personnes proposées au plus.
pub(crate) const SHOWN: usize = 8;

/// Login d'hébergeur proposable : `[A-Za-z0-9._-]`, 40 caractères au plus (inséré tel quel dans le corps).
fn login_ok(login: &str) -> bool {
    (1..=40).contains(&login.len())
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Personnes de la PR, dans l'ordre : auteur, participants, assignables ; doublons (casse ignorée), vides,
/// `ghost` et logins d'une autre forme (`login_ok`) écartés.
pub(crate) fn options(review: &v1::Review) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for login in std::iter::once(&review.author).chain(&review.participants) {
        let known = out.iter().any(|o| o.eq_ignore_ascii_case(login));
        if login_ok(login) && login != "ghost" && !known {
            out.push(login.clone());
        }
    }
    out
}

/// `@` en cours de saisie avant le curseur `caret` (octets) de `text` : (place du `@`, texte tapé après).
/// Un `@` ne compte qu'en début de texte ou après un blanc ou une ponctuation ouvrante.
pub(crate) fn query(text: &str, caret: usize) -> Option<(usize, String)> {
    let before = text.get(..caret)?;
    let at = before.rfind('@')?;
    let typed = &before[at + 1..];
    let word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
    if !typed.chars().all(word) {
        return None;
    }
    let opens = before[..at]
        .chars()
        .next_back()
        .is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '[' | '{' | ',' | '、' | '，'));
    opens.then(|| (at, typed.to_owned()))
}

/// Personnes dont le nom commence par `prefix` (casse ignorée), `SHOWN` au plus.
pub(crate) fn filter(options: &[String], prefix: &str) -> Vec<String> {
    let prefix = prefix.to_lowercase();
    options
        .iter()
        .filter(|o| o.to_lowercase().starts_with(&prefix))
        .take(SHOWN)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Auteur, participants puis assignables (rendus par le démon dans cet ordre) ; doublons, vides et
    /// `ghost` écartés ; filtre par préfixe, casse ignorée.
    #[test]
    fn mention_options_order() {
        let review = v1::Review {
            author: "ana".into(),
            participants: vec![
                "bob".into(),
                "Ana".into(),
                "ghost".into(),
                String::new(),
                "carol".into(),
                "boris".into(),
            ],
            ..Default::default()
        };
        let all = options(&review);
        assert_eq!(all, ["ana", "bob", "carol", "boris"]);
        assert_eq!(filter(&all, "BO"), ["bob", "boris"]);
        assert_eq!(filter(&all, ""), all);
        assert_eq!(query("salut @bo", 9), Some((6, "bo".into())));
        assert_eq!(query("@", 1), Some((0, String::new())));
        assert_eq!(query("a@bo", 4), None, "adresse, pas une mention");
        assert_eq!(query("@bo ici", 7), None, "mention finie");
        assert_eq!(query("(@an", 4), Some((1, "an".into())));
    }

    /// Logins venus de l'hébergeur : seuls ceux de forme `[A-Za-z0-9._-]`, 40 caractères au plus, sont
    /// proposés (ils sont insérés tels quels dans le corps).
    #[test]
    fn mention_options_refuse_odd_logins() {
        let review = v1::Review {
            author: "ana".into(),
            participants: vec![
                "bob\u{202e}x".into(),
                "a b".into(),
                "x".repeat(41),
                "ok.name-1_2".into(),
            ],
            ..Default::default()
        };
        assert_eq!(options(&review), ["ana", "ok.name-1_2"]);
    }
}
