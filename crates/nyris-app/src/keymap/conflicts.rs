//! Conflits entre raccourcis (pur) : deux raccourcis se gênent quand leurs frappes sont les
//! mêmes ou que l'une est le début de l'autre, dans des contextes identiques ou dont l'un est
//! absent (global).

use super::Os;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Default,
    User,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingRef {
    /// Une chaîne par frappe, sous la forme de `normalize_keys`.
    pub keys: Vec<String>,
    pub context: Option<String>,
    pub action: String,
    pub source: Source,
}

/// Les entrées de `all` qui gênent `candidate`. Une entrée de même action n'est pas un conflit
/// (c'est le même raccourci, ou un synonyme).
pub fn conflicts(candidate: &BindingRef, all: &[BindingRef]) -> Vec<BindingRef> {
    all.iter()
        .filter(|other| {
            other.action != candidate.action
                && contexts_overlap(&candidate.context, &other.context)
                && keys_overlap(&candidate.keys, &other.keys)
        })
        .cloned()
        .collect()
}

fn contexts_overlap(a: &Option<String>, b: &Option<String>) -> bool {
    a.is_none() || b.is_none() || a == b
}

/// Mêmes frappes, ou l'une est le début de l'autre.
fn keys_overlap(a: &[String], b: &[String]) -> bool {
    let common = a.len().min(b.len());
    common > 0 && a[..common] == b[..common]
}

/// `"Shift-CMD-P"` -> `["shift-cmd-p"]` : une chaîne par frappe, modificateurs dans un ordre fixe
/// (`ctrl`, `alt`, `shift`, `cmd`, `fn`), touche en minuscules. Reconnaît les mêmes alias que
/// `Keystroke::parse` (`super`/`win` = `cmd`, `secondary` = `cmd` sur macOS, `ctrl` ailleurs, une
/// lettre majuscule seule = `shift` + minuscule) sans valider la frappe.
pub fn normalize_keys(keys: &str, os: Os) -> Vec<String> {
    keys.split_whitespace()
        .map(|stroke| normalize_stroke(stroke, os))
        .collect()
}

fn normalize_stroke(stroke: &str, os: Os) -> String {
    let (mut ctrl, mut alt, mut shift, mut cmd, mut func) = (false, false, false, false, false);
    // Les modificateurs s'arrêtent à la première partie qui n'en est pas un : le reste est la
    // touche, même si c'est « - » (`cmd--`).
    let mut key = stroke;
    while let Some((head, tail)) = key.split_once('-') {
        match head.to_ascii_lowercase().as_str() {
            "ctrl" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            "fn" => func = true,
            "cmd" | "super" | "win" => cmd = true,
            "secondary" if os == Os::MacOs => cmd = true,
            "secondary" => ctrl = true,
            _ => break,
        }
        key = tail;
    }
    shift |= key.len() == 1 && key.as_bytes()[0].is_ascii_uppercase();

    let mut normalized = String::new();
    for (on, name) in [
        (ctrl, "ctrl"),
        (alt, "alt"),
        (shift, "shift"),
        (cmd, "cmd"),
        (func, "fn"),
    ] {
        if on {
            normalized.push_str(name);
            normalized.push('-');
        }
    }
    normalized.push_str(&key.to_ascii_lowercase());
    normalized
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding(keys: &str, context: Option<&str>, action: &str) -> BindingRef {
        BindingRef {
            keys: normalize_keys(keys, Os::MacOs),
            context: context.map(String::from),
            action: action.into(),
            source: Source::Default,
        }
    }

    #[test]
    fn same_keys_same_context_conflict() {
        let all = [binding("cmd-k", Some("Workspace"), "a::One")];
        let candidate = binding("cmd-k", Some("Workspace"), "a::Two");
        assert_eq!(conflicts(&candidate, &all), all);
    }

    #[test]
    fn prefix_conflict() {
        let chord = [binding("cmd-k cmd-t", None, "a::One")];
        let single = [binding("cmd-k", None, "a::Two")];
        // Dans les deux sens : la frappe seule masque le chord, le chord attend la suite.
        assert_eq!(conflicts(&single[0], &chord), chord);
        assert_eq!(conflicts(&chord[0], &single), single);
        // Une autre suite n'est pas un conflit.
        let other = binding("cmd-k cmd-y", None, "a::Three");
        assert!(conflicts(&other, &chord).is_empty());
    }

    #[test]
    fn context_absent_conflicts_with_any() {
        let global = [binding("cmd-k", None, "a::One")];
        let scoped = [binding("cmd-k", Some("Workspace"), "a::Two")];
        assert_eq!(conflicts(&scoped[0], &global), global);
        assert_eq!(conflicts(&global[0], &scoped), scoped);
    }

    #[test]
    fn different_contexts_do_not_conflict() {
        let all = [binding("cmd-k", Some("Workspace"), "a::One")];
        let candidate = binding("cmd-k", Some("Editor"), "a::Two");
        assert!(conflicts(&candidate, &all).is_empty());
    }

    #[test]
    fn same_action_is_not_a_conflict() {
        let all = [
            binding("cmd-k", None, "a::One"),
            binding("cmd-shift-p", None, "a::One"),
        ];
        assert!(conflicts(&binding("cmd-k", None, "a::One"), &all).is_empty());
    }

    #[test]
    fn different_keys_do_not_conflict() {
        let all = [binding("cmd-k", None, "a::One")];
        assert!(conflicts(&binding("cmd-j", None, "a::Two"), &all).is_empty());
    }

    #[test]
    fn spelling_does_not_hide_a_conflict() {
        let all = [binding("shift-cmd-P", None, "a::One")];
        assert_eq!(
            conflicts(&binding("cmd-shift-p", None, "a::Two"), &all).len(),
            1
        );
    }

    #[test]
    fn normalizes_modifier_order_case_and_aliases() {
        assert_eq!(normalize_keys("shift-cmd-p", Os::MacOs), ["shift-cmd-p"]);
        assert_eq!(normalize_keys("cmd-shift-p", Os::MacOs), ["shift-cmd-p"]);
        assert_eq!(
            normalize_keys("Super-Alt-Ctrl-X", Os::MacOs),
            ["ctrl-alt-shift-cmd-x"]
        );
        assert_eq!(normalize_keys("win-fn-f6", Os::Linux), ["cmd-fn-f6"]);
        assert_eq!(normalize_keys("secondary-k", Os::MacOs), ["cmd-k"]);
        assert_eq!(normalize_keys("secondary-k", Os::Linux), ["ctrl-k"]);
        // Chord : une chaîne par frappe, espaces multiples tolérés.
        assert_eq!(
            normalize_keys("cmd-k   Cmd-t", Os::MacOs),
            ["cmd-k", "cmd-t"]
        );
        // Comme `Keystroke::parse` : une lettre majuscule seule ajoute `shift`.
        assert_eq!(normalize_keys("cmd-T", Os::MacOs), ["shift-cmd-t"]);
        // La touche « - » et les touches nommées.
        assert_eq!(normalize_keys("cmd--", Os::MacOs), ["cmd--"]);
        assert_eq!(normalize_keys("ctrl-Left", Os::Linux), ["ctrl-left"]);
        assert!(normalize_keys("  ", Os::Linux).is_empty());
    }
}
