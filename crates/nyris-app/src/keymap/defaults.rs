//! Raccourcis par défaut, par OS.

use gpui::Action;

use crate::commands::{
    CloseWindow, FocusNextRegion, FocusPrevRegion, OpenKeybindings, OpenPalette, OpenSettings,
    Quit, ToggleSidebar,
};

/// Système d'exploitation, au sens des raccourcis (pas de `gpui::OperatingSystem` : les défauts
/// se calculent sans `App`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::enum_variant_names)] // `MacOs` est le nom fixé par le plan J1b
pub enum Os {
    MacOs,
    Linux,
    Windows,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(target_os = "macos") {
            Os::MacOs
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

/// Frappes, action, contexte (`None` = global).
pub type Binding = (&'static str, Box<dyn Action>, Option<&'static str>);

/// Raccourcis par défaut de `os`. `KeyBinding::new` ne comprend pas `secondary-` : chaque
/// frappe est écrite en toutes lettres, ⌘ sur macOS, Ctrl ailleurs.
pub fn default_bindings(os: Os) -> Vec<Binding> {
    let mac = os == Os::MacOs;
    let pick = |mac_keys, other_keys| if mac { mac_keys } else { other_keys };
    let quit = match os {
        Os::MacOs => "cmd-q",
        Os::Linux => "ctrl-q",
        Os::Windows => "alt-f4",
    };
    vec![
        // L'ordre compte : le dernier lié a la priorité à l'affichage (palette, barre de titre).
        // ⌘K, le raccourci annoncé partout, doit donc venir après ⌘⇧P.
        (
            pick("cmd-shift-p", "ctrl-shift-p"),
            Box::new(OpenPalette),
            None,
        ),
        (pick("cmd-k", "ctrl-k"), Box::new(OpenPalette), None),
        (pick("cmd-,", "ctrl-,"), Box::new(OpenSettings), None),
        (
            pick("cmd-shift-,", "ctrl-shift-,"),
            Box::new(OpenKeybindings),
            None,
        ),
        (pick("cmd-b", "ctrl-b"), Box::new(ToggleSidebar), None),
        ("f6", Box::new(FocusNextRegion), None),
        ("shift-f6", Box::new(FocusPrevRegion), None),
        (
            pick("cmd-alt-right", "ctrl-alt-right"),
            Box::new(FocusNextRegion),
            None,
        ),
        (
            pick("cmd-alt-left", "ctrl-alt-left"),
            Box::new(FocusPrevRegion),
            None,
        ),
        (pick("cmd-w", "ctrl-w"), Box::new(CloseWindow), None),
        (quit, Box::new(Quit), None),
    ]
}

#[cfg(test)]
mod tests {
    use gpui::Keystroke;

    use super::*;

    const ALL: [Os; 3] = [Os::MacOs, Os::Linux, Os::Windows];

    /// Table des Global Constraints : `secondary` = ⌘ sur macOS, Ctrl ailleurs.
    const SPEC: &[(&str, &str)] = &[
        ("secondary-k", "nyris::OpenPalette"),
        ("secondary-shift-p", "nyris::OpenPalette"),
        ("secondary-,", "nyris::OpenSettings"),
        ("secondary-shift-,", "nyris::OpenKeybindings"),
        ("secondary-b", "nyris::ToggleSidebar"),
        ("f6", "nyris::FocusNextRegion"),
        ("shift-f6", "nyris::FocusPrevRegion"),
        ("secondary-alt-right", "nyris::FocusNextRegion"),
        ("secondary-alt-left", "nyris::FocusPrevRegion"),
        ("secondary-w", "nyris::CloseWindow"),
    ];

    fn quit_key(os: Os) -> &'static str {
        match os {
            Os::MacOs => "cmd-q",
            Os::Linux => "ctrl-q",
            Os::Windows => "alt-f4",
        }
    }

    #[test]
    fn defaults_cover_spec_table() {
        for os in ALL {
            let secondary = if os == Os::MacOs { "cmd" } else { "ctrl" };
            let mut expected: Vec<(String, &str)> = SPEC
                .iter()
                .map(|(keys, action)| (keys.replace("secondary", secondary), *action))
                .collect();
            expected.push((quit_key(os).to_string(), "nyris::Quit"));
            expected.sort();

            let mut actual: Vec<(String, &str)> = default_bindings(os)
                .iter()
                .map(|(keys, action, context)| {
                    assert_eq!(*context, None, "{keys} : défaut global attendu");
                    (keys.to_string(), action.name())
                })
                .collect();
            actual.sort();
            assert_eq!(actual, expected, "{os:?}");
        }
    }

    /// Frappes dont la première est aussi liée seule (le chord ne pourrait jamais aboutir).
    fn shadowed_chords<'a>(keys: &[&'a str]) -> Vec<&'a str> {
        let singles: Vec<&str> = keys
            .iter()
            .copied()
            .filter(|k| k.split_whitespace().count() == 1)
            .collect();
        keys.iter()
            .copied()
            .filter(|k| {
                let mut parts = k.split_whitespace();
                let first = parts.next().unwrap_or_default();
                parts.next().is_some() && singles.contains(&first)
            })
            .collect()
    }

    #[test]
    fn no_default_chord_shadows_a_single_key() {
        // Le détecteur détecte bien…
        assert_eq!(
            shadowed_chords(&["cmd-k", "cmd-k cmd-s", "cmd-j cmd-s"]),
            ["cmd-k cmd-s"]
        );
        // …et les défauts n'en ont aucun.
        for os in ALL {
            let bindings = default_bindings(os);
            let keys: Vec<&str> = bindings.iter().map(|(keys, ..)| *keys).collect();
            assert_eq!(shadowed_chords(&keys), Vec::<&str>::new(), "{os:?}");
        }
    }

    /// Touches mortes AZERTY : ni `` ` `` ni `^` (ni `¨`) seuls ne produisent de caractère.
    #[test]
    fn no_dead_keys_in_defaults() {
        for os in ALL {
            for (keys, ..) in default_bindings(os) {
                for stroke in keys.split_whitespace() {
                    // Panique sur une frappe invalide : c'est aussi la vérification de syntaxe.
                    let parsed = Keystroke::parse(stroke).unwrap();
                    assert!(
                        !["`", "^", "¨"].contains(&parsed.key.as_str()),
                        "{os:?} : touche morte dans {keys}"
                    );
                }
            }
        }
    }
}
