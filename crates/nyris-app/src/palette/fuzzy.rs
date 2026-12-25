//! Tri approximatif de la palette : sous-séquence insensible à la casse et aux accents.

use crate::commands::CommandInfo;

/// Bonus d'une lettre trouvée en début de mot, puis d'une lettre qui suit la précédente.
const WORD_START: u32 = 8;
const CONSECUTIVE: u32 = 4;

/// Score de `query` dans `candidate` : ses lettres (espaces ignorés) doivent y apparaître dans
/// l'ordre ; plus haut quand elles tombent en début de mot ou se suivent. `None` sinon.
/// Requête vide : `Some(0)`.
pub fn score(query: &str, candidate: &str) -> Option<u32> {
    let query: Vec<char> = fold(query).filter(|c| !c.is_whitespace()).collect();
    if query.is_empty() {
        return Some(0);
    }
    let text: Vec<char> = fold(candidate).collect();
    let value = |j: usize| {
        1 + if j == 0 || !text[j - 1].is_alphanumeric() {
            WORD_START
        } else {
            0
        }
    };
    // `best[j]` : meilleur score des lettres déjà placées, la dernière sur `text[j]`.
    let mut best: Vec<Option<u32>> = text
        .iter()
        .enumerate()
        .map(|(j, &c)| (c == query[0]).then(|| value(j)))
        .collect();
    for &q in &query[1..] {
        let mut next = vec![None; text.len()];
        // Meilleur placement de la lettre précédente avant `j - 1` (donc sans contiguïté).
        let mut before: Option<u32> = None;
        for j in 1..text.len() {
            if text[j] == q {
                let joined = best[j - 1].map(|s| s + CONSECUTIVE);
                next[j] = joined.max(before).map(|s| s + value(j));
            }
            before = before.max(best[j - 1]);
        }
        best = next;
    }
    best.into_iter().flatten().max()
}

/// Commandes qui correspondent à `query`, la meilleure d'abord : le libellé compte avant les
/// mots-clés ; à égalité, l'ordre du registre est gardé.
pub fn rank<'a>(query: &str, items: &'a [CommandInfo]) -> Vec<&'a CommandInfo> {
    rank_by(query, items, |c| c.label, |c| c.keywords.to_vec())
}

/// `rank` sur des éléments quelconques : `label` et `keywords` en disent le texte.
pub fn rank_by<'a, T, L: AsRef<str>, K: AsRef<str>>(
    query: &str,
    items: &'a [T],
    label: impl Fn(&T) -> L,
    keywords: impl Fn(&T) -> Vec<K>,
) -> Vec<&'a T> {
    let mut found: Vec<_> = items
        .iter()
        .filter_map(|item| {
            let key = match score(query, label(item).as_ref()) {
                Some(s) => (true, s),
                None => (
                    false,
                    keywords(item)
                        .iter()
                        .filter_map(|k| score(query, k.as_ref()))
                        .max()?,
                ),
            };
            Some((key, item))
        })
        .collect();
    found.sort_by_key(|&(key, _)| std::cmp::Reverse(key));
    found.into_iter().map(|(_, item)| item).collect()
}

/// Minuscules sans accents, une lettre pour une lettre.
// ponytail: table latine à la main (français), une crate de normalisation Unicode si d'autres
// langues arrivent.
fn fold(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().flat_map(char::to_lowercase).map(|c| match c {
        'à' | 'â' | 'ä' | 'á' | 'ã' | 'æ' => 'a',
        'ç' => 'c',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' | 'í' | 'ì' => 'i',
        'ô' | 'ö' | 'ó' | 'ò' | 'õ' | 'œ' => 'o',
        'ù' | 'û' | 'ü' | 'ú' => 'u',
        'ÿ' => 'y',
        'ñ' => 'n',
        c => c,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{CloseWindow, OpenSettings, commands};

    #[test]
    fn score_basics() {
        let palette = score("pal", "Ouvrir la palette de commandes");
        assert!(palette.is_some());
        assert_eq!(score("pal", "Ouvrir les réglages"), None);
        assert!(score("rg", "Ouvrir les réglages").is_some());
        assert!(score("theme", "Thème : clair").is_some());
        assert!(score("THÈME", "theme").is_some());
        assert_eq!(score("", "n'importe quoi"), Some(0));
        // Un début de mot vaut mieux qu'un milieu de mot.
        assert!(palette > score("pal", "Opalescent"));
    }

    #[test]
    fn rank_prefers_word_starts() {
        let info = |action: Box<dyn gpui::Action>, label| CommandInfo {
            action,
            label,
            category: "Test",
            keywords: &[],
        };
        let items = [
            info(Box::new(OpenSettings), "Préférences"),
            info(Box::new(CloseWindow), "Fermer la fenêtre"),
        ];
        let labels: Vec<_> = rank("fe", &items).iter().map(|c| c.label).collect();
        assert_eq!(labels, ["Fermer la fenêtre", "Préférences"]);
    }

    #[test]
    fn rank_filters_keeps_order_and_reads_keywords() {
        let all = commands();
        // Requête vide : tout, dans l'ordre du registre.
        let labels: Vec<_> = rank("", &all).iter().map(|c| c.label).collect();
        let expected: Vec<_> = all.iter().map(|c| c.label).collect();
        assert_eq!(labels, expected);
        // « préférences » n'est qu'un mot-clé des réglages.
        let found = rank("preferences", &all);
        assert_eq!(found.first().map(|c| c.label), Some("Ouvrir les réglages"));
        assert!(rank("zzz", &all).is_empty());
    }
}
