//! Raccourcis clavier : défauts par OS, puis fichier utilisateur `keybindings.json`.

pub mod conflicts;
mod defaults;
pub mod edit;
pub mod file;
mod watch;

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{Action, App, FocusHandle, Global, KeyBinding, KeyBindingContextPredicate, Window};

pub use defaults::{Os, default_bindings};
pub(crate) use watch::reload_and_report;
pub use watch::{load_keymap, show_errors, show_watch_off, watch_keymap};

/// Copie de tous les bindings (gpui-kit + défauts Nyris) : `clear_key_bindings` vide tout, y
/// compris les raccourcis internes des composants, il faut donc les remettre à chaque rechargement.
pub struct KeymapBase(pub(super) Vec<KeyBinding>);

impl Global for KeymapBase {}

/// Chemin de `keybindings.json`, pour l'éditeur de raccourcis et `OpenKeybindingsFile`.
pub struct KeymapPath(pub PathBuf);

impl Global for KeymapPath {}

/// Texte d'une frappe pour l'œil : l'affichage de gpui (`display`), touches de fonction en
/// majuscules (« ⇧F6 », pas « ⇧f6 »). `key` : la touche seule, comme gpui la nomme.
pub fn key_label(display: impl std::fmt::Display, key: &str) -> String {
    let text = display.to_string();
    let function =
        key.len() > 1 && key.starts_with('f') && key[1..].bytes().all(|b| b.is_ascii_digit());
    match text.strip_suffix(key) {
        Some(head) if function => format!("{head}{}", key.to_uppercase()),
        _ => text,
    }
}

/// Raccourci prioritaire de `action` vu depuis `focus`, chord compris : `Kbd` n'en montre que la
/// première frappe, on les écrit toutes, séparées par une espace. `None` : sans raccourci. Seule
/// source des indications de raccourcis affichées (palette, barre de titre, état vide).
pub fn shortcut_text(
    action: &dyn Action,
    focus: &FocusHandle,
    window: &Window,
    cx: &App,
) -> Option<String> {
    let binding = window.highest_precedence_binding_for_action_in(action, focus)?;
    let os = cx.platform_info().os;
    let keys: Vec<String> = binding
        .keystrokes()
        .iter()
        .map(|k| key_label(k.display(os), k.key()))
        .collect();
    Some(keys.join(" "))
}

/// Lie les raccourcis par défaut de l'OS courant, puis prend la copie de base.
/// À appeler après `nyris_ui::init` (donc `gpui_kit::init`), avant `set_menus`.
pub fn install_defaults(cx: &mut App) {
    install_defaults_for(Os::current(), cx);
}

/// [`install_defaults`] avec les défauts de `os` (les tests y lient aussi ceux des autres OS).
pub fn install_defaults_for(os: Os, cx: &mut App) {
    // `KeyBinding::new` veut un type d'action concret ; `load` prend un `Box<dyn Action>`.
    // Les frappes et contextes sont des littéraux du code : `expect` ne peut échouer que sur
    // une faute de frappe de notre part, que les tests de `defaults` attrapent.
    let bindings: Vec<KeyBinding> = default_bindings(os)
        .into_iter()
        .map(|(keys, action, context)| {
            let context = context.map(|c| {
                Rc::new(KeyBindingContextPredicate::parse(c).expect("contexte par défaut valide"))
            });
            KeyBinding::load(keys, action, context, false, None, cx)
                .expect("raccourci par défaut valide")
        })
        .collect();
    cx.bind_keys(bindings);
    let base = cx.key_bindings().borrow().bindings().cloned().collect();
    cx.set_global(KeymapBase(base));
}

/// Raccourci de l'app sur `key` (k, b, w…) : ⌘ sur macOS, Ctrl+Maj ailleurs (spec J2 §5.7 point 7).
#[cfg(test)]
pub fn app_key(key: &str) -> String {
    match Os::current() {
        Os::MacOs => format!("cmd-{key}"),
        _ => format!("ctrl-shift-{key}"),
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::commands::OpenPalette;

    #[test]
    fn function_keys_display_uppercase() {
        assert_eq!(key_label("⇧f6", "f6"), "⇧F6");
        assert_eq!(key_label("f12", "f12"), "F12");
        assert_eq!(key_label("⌘K", "k"), "⌘K");
        assert_eq!(key_label("⌘f", "f"), "⌘f");
    }

    #[gpui::test]
    fn defaults_install_without_panic(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            install_defaults(cx);
            let keymap = cx.key_bindings();
            let keymap = keymap.borrow();
            assert!(
                keymap.bindings_for_action(&OpenPalette).next().is_some(),
                "OpenPalette non liée"
            );
            // Les raccourcis internes de gpui-kit sont toujours là et dans la copie de base.
            let base = cx.global::<KeymapBase>();
            assert!(base.0.len() > default_bindings(Os::current()).len());
            assert!(base.0.len() == keymap.bindings().len());
            assert!(
                keymap
                    .bindings()
                    .any(|b| b.action().name().starts_with("input::")),
                "aucun binding input:: de gpui-kit"
            );
        });
    }
}
