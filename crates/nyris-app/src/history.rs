//! Historique des espaces d'une fenêtre : précédent et suivant (boutons de la souris, palette), et
//! les espaces récents (⌘J). `""` est « Hors projet ».

/// Entrées gardées de chaque côté ; au-delà, la plus ancienne tombe.
pub(crate) const HISTORY_LEN: usize = 50;

#[derive(Default)]
pub(crate) struct History {
    back: Vec<String>,
    forward: Vec<String>,
}

impl History {
    /// L'espace passe de `from` à `to` hors d'un pas d'historique : `from` empilé (sauf s'il est
    /// déjà au sommet), `forward` vidé. `from == to` : rien.
    pub(crate) fn visit(&mut self, from: &str, to: &str) {
        if from == to {
            return;
        }
        push(&mut self.back, from);
        self.forward.clear();
    }

    /// Espace précédent vivant (`alive`) ; les morts dépilés en route sont jetés, `current` passe
    /// sur `forward`. Aucun : `None`, rien d'autre ne change.
    pub(crate) fn back(&mut self, current: &str, alive: impl Fn(&str) -> bool) -> Option<String> {
        step(&mut self.back, &mut self.forward, current, alive)
    }

    /// Symétrique de `back`.
    pub(crate) fn forward(
        &mut self,
        current: &str,
        alive: impl Fn(&str) -> bool,
    ) -> Option<String> {
        step(&mut self.forward, &mut self.back, current, alive)
    }

    /// Espaces précédents, du plus récent au plus ancien, sans doublon ni `current` (`forward`
    /// n'en est pas).
    #[cfg_attr(not(test), expect(dead_code, reason = "lu par ⌘J (J4d tâche 1)"))]
    pub(crate) fn recent(&self, current: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for id in self.back.iter().rev() {
            if id != current && !out.contains(id) {
                out.push(id.clone());
            }
        }
        out
    }
}

/// `id` au sommet de `stack`, sauf s'il y est déjà ; au-delà de `HISTORY_LEN`, le plus ancien tombe.
fn push(stack: &mut Vec<String>, id: &str) {
    if stack.last().is_some_and(|top| top == id) {
        return;
    }
    stack.push(id.to_owned());
    if stack.len() > HISTORY_LEN {
        stack.remove(0);
    }
}

/// Dépile `from` jusqu'au premier espace vivant autre que `current`, qui passe alors sur `to`.
fn step(
    from: &mut Vec<String>,
    to: &mut Vec<String>,
    current: &str,
    alive: impl Fn(&str) -> bool,
) -> Option<String> {
    while let Some(id) = from.pop() {
        if id != current && alive(&id) {
            push(to, current);
            return Some(id);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walk(spaces: &[&str]) -> History {
        let mut h = History::default();
        for pair in spaces.windows(2) {
            h.visit(pair[0], pair[1]);
        }
        h
    }

    #[test]
    fn visit_back_forward() {
        let mut h = walk(&["A", "B", "C"]);
        let all = |_: &str| true;
        assert_eq!(h.back("C", all).as_deref(), Some("B"));
        assert_eq!(h.back("B", all).as_deref(), Some("A"));
        assert_eq!(h.back("A", all), None, "début de l'historique");
        assert_eq!(h.forward("A", all).as_deref(), Some("B"));
        h.visit("B", "D");
        assert_eq!(h.forward("D", all), None, "une visite vide `forward`");
        assert_eq!(h.back("D", all).as_deref(), Some("B"));
    }

    #[test]
    fn cap_at_50() {
        let names: Vec<String> = (0..=60).map(|i| format!("s{i}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let h = walk(&names);
        assert_eq!(h.back.len(), HISTORY_LEN);
        assert!(!h.back.contains(&"s0".to_owned()), "le plus ancien tombe");
        assert_eq!(h.back.last().map(String::as_str), Some("s59"));
    }

    #[test]
    fn skips_gone_spaces() {
        let mut h = walk(&["A", "B", "C"]);
        assert_eq!(h.back("C", |id| id != "B").as_deref(), Some("A"));
        assert!(h.back.is_empty(), "B retiré");
        assert_eq!(h.forward("A", |_| true).as_deref(), Some("C"));
        // Rien de vivant : rien ne bouge.
        let mut h = walk(&["A", "B"]);
        assert_eq!(h.back("B", |_| false), None);
        assert!(h.forward.is_empty());
    }

    #[test]
    fn no_duplicate_on_top() {
        let mut h = History::default();
        h.visit("A", "B");
        h.visit("A", "C");
        h.visit("C", "C");
        assert_eq!(h.back, ["A"]);
    }

    #[test]
    fn recent_order() {
        let h = walk(&["A", "B", "A", "C"]);
        assert_eq!(h.recent("C"), ["A", "B"]);
        assert_eq!(h.recent("A"), ["B"], "sans le courant");
    }
}
