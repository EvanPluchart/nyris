//! Raccourcis clavier : défauts par OS, puis fichier utilisateur `keybindings.json`.

pub mod conflicts;
mod defaults;
pub mod edit;
pub mod file;
mod watch;

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    Action, App, FocusHandle, Global, KeyBinding, KeyBindingContextPredicate, Keystroke, Window,
};

pub use defaults::{Os, default_bindings};
pub use watch::{load_keymap, show_errors, show_watch_off, watch_keymap};
pub(crate) use watch::{relayout, reload_and_report};

/// Copie de tous les bindings (gpui-kit + défauts Nyris) : `clear_key_bindings` vide tout, y
/// compris les raccourcis internes des composants, il faut donc les remettre à chaque rechargement.
pub struct KeymapBase(pub(super) Vec<KeyBinding>);

impl Global for KeymapBase {}

/// De quoi refaire `KeymapBase` quand la disposition du clavier change : les raccourcis des
/// composants, pris avant les défauts de Nyris, et les OS dont les défauts sont liés.
struct BaseSource {
    kit: Vec<KeyBinding>,
    oses: Vec<Os>,
}

impl Global for BaseSource {}

/// Sous macOS, sans Maj écrite : chiffre avec ⌘ ou Ctrl, ou `[ ] { }` avec ⌘ (Alt permis). La
/// touche suit alors la disposition, comme les menus d'Apple : en AZERTY, ⌘1 est ⌘ sur la touche
/// &/1, que macOS rapporte `cmd-&` ; `cmd-}` (⌘⇧] tel que macOS le livre en US) est ⌘⇧ sur $,
/// rapporté `cmd-*` (`french_keystrokes_replay`). Le reste garde sa touche écrite : French-PC
/// déplacerait ⌘- sur `)` ; avec Maj, macOS rapporte déjà le chiffre (⌘⇧& = `cmd-1`). Vaut pour
/// les défauts comme pour `keybindings.json`, qui doivent se comparer.
pub fn uses_key_equivalents(os: Os, keys: &str) -> bool {
    let mapped = |stroke: &str| {
        Keystroke::parse_with_os(stroke, gpui::OperatingSystem::Mac).is_ok_and(|k| {
            let m = k.modifiers;
            let digit = k.key.len() == 1 && k.key.as_bytes()[0].is_ascii_digit();
            let bracket = ["[", "]", "{", "}"].contains(&k.key.as_str());
            !m.shift && ((digit && (m.platform || m.control)) || (bracket && m.platform))
        })
    };
    os == Os::MacOs
        && keys.split_whitespace().next().is_some()
        && keys.split_whitespace().all(mapped)
}

/// Chemin de `keybindings.json`, pour l'éditeur de raccourcis et `OpenKeybindingsFile`.
pub struct KeymapPath(pub PathBuf);

impl Global for KeymapPath {}

/// Texte d'une frappe pour l'œil : l'affichage de gpui (`display`, pour `os`), touches de fonction
/// en majuscules (« ⇧F6 », pas « ⇧f6 »), Entrée en ↩ sous macOS. `key` : la touche seule, comme gpui
/// la nomme.
pub fn key_label(display: impl std::fmt::Display, key: &str, os: gpui::OperatingSystem) -> String {
    let text = display.to_string();
    let function =
        key.len() > 1 && key.starts_with('f') && key[1..].bytes().all(|b| b.is_ascii_digit());
    match text.strip_suffix(key) {
        Some(head) if function => format!("{head}{}", key.to_uppercase()),
        // gpui n'a pas de glyphe pour Entrée : celui des menus de macOS.
        Some(head) if key == "enter" && os == gpui::OperatingSystem::Mac => format!("{head}↩"),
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
        .map(|k| key_label(k.display(os), k.key(), os))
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
    if !cx.has_global::<BaseSource>() {
        let kit = cx.key_bindings().borrow().bindings().cloned().collect();
        cx.set_global(BaseSource {
            kit,
            oses: Vec::new(),
        });
    }
    cx.global_mut::<BaseSource>().oses.push(os);
    let bindings = load_defaults(os, cx);
    cx.bind_keys(bindings);
    let base = cx.key_bindings().borrow().bindings().cloned().collect();
    cx.set_global(KeymapBase(base));
}

/// Défauts de `os`, lus selon la disposition du clavier courante.
fn load_defaults(os: Os, cx: &App) -> Vec<KeyBinding> {
    // `KeyBinding::new` veut un type d'action concret ; `load` prend un `Box<dyn Action>`.
    // Les frappes et contextes sont des littéraux du code : `expect` ne peut échouer que sur
    // une faute de frappe de notre part, que les tests de `defaults` attrapent.
    default_bindings(os)
        .into_iter()
        .map(|(keys, action, context)| {
            let context = context.map(|c| {
                Rc::new(KeyBindingContextPredicate::parse(c).expect("contexte par défaut valide"))
            });
            let equivalents = uses_key_equivalents(os, keys);
            KeyBinding::load(keys, action, context, equivalents, None, cx)
                .expect("raccourci par défaut valide")
        })
        .collect()
}

/// `KeymapBase` refaite sur la disposition courante : composants, puis défauts relus.
fn rebuild_base(cx: &mut App) {
    let Some(source) = cx.try_global::<BaseSource>() else {
        return;
    };
    let (mut base, oses) = (source.kit.clone(), source.oses.clone());
    for os in oses {
        base.extend(load_defaults(os, cx));
    }
    cx.set_global(KeymapBase(base));
}

/// La disposition du clavier change (FR ↔ US) : gpui change de table de touches mais garde les
/// raccourcis déjà lus ; ceux qui suivent la disposition (`uses_key_equivalents` : ⌘0–9, Ctrl-1–9,
/// ⌘{ ⌘}) sont relus (`relayout`).
pub fn watch_layout(cx: &mut App) {
    cx.on_keyboard_layout_change(relayout).detach();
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

    /// `com.apple.keylayout.French`, entrées utiles : table de `gpui_platform_macos`
    /// (`keyboard.rs:551-588`, Apache-2.0, Zed Industries) et son `map_key_equivalent`, reproduit.
    struct FrenchMapper(gpui_util::collections::FxHashMap<char, char>);

    impl FrenchMapper {
        fn new() -> Self {
            let table = [
                ('[', '^'),
                (']', '$'),
                ('{', '¨'),
                ('}', '*'),
                ('1', '&'),
                ('2', 'é'),
                ('3', '"'),
                ('4', '\''),
                ('5', '('),
                ('6', '§'),
                ('7', 'è'),
                ('8', '!'),
                ('9', 'ç'),
                ('0', 'à'),
            ];
            FrenchMapper(table.into_iter().collect())
        }
    }

    impl gpui::PlatformKeyboardMapper for FrenchMapper {
        fn map_key_equivalent(
            &self,
            mut keystroke: Keystroke,
            use_key_equivalents: bool,
        ) -> gpui::KeybindingKeystroke {
            let mut chars = keystroke.key.chars();
            if use_key_equivalents
                && let (Some(c), None) = (chars.next(), chars.next())
                && let Some(key) = self.0.get(&c)
            {
                keystroke.key = key.to_string();
            }
            gpui::KeybindingKeystroke::from_keystroke(keystroke)
        }

        fn get_key_equivalents(&self) -> Option<&gpui_util::collections::FxHashMap<char, char>> {
            Some(&self.0)
        }
    }

    /// La frappe `typed`, telle que macOS la livre, déclenche-t-elle la liaison `binding` (défauts
    /// macOS, équivalents selon `uses_key_equivalents`) lue avec `mapper` ?
    fn fires(
        typed: &'static str,
        binding: &'static str,
        mapper: &dyn gpui::PlatformKeyboardMapper,
    ) -> bool {
        let target = gpui::KeybindingKeystroke::new_with_mapper(
            Keystroke::parse(binding).unwrap(),
            uses_key_equivalents(Os::MacOs, binding),
            mapper,
        );
        Keystroke::parse(typed).unwrap().should_match(&target)
    }

    /// Frappes françaises dérivées des règles de `parse_keystroke` (`gpui_platform_macos`
    /// `events.rs:440-487`), pas enregistrées (C16) : ⌘⇧ sur ^ → `cmd-¨`, ⌘⇧ sur $ → `cmd-*` (avec
    /// Maj, macOS rapporte le caractère et retire Maj), ⌘ sur ^ → `cmd-^`, ⌘ sur $ → `cmd-$`, Ctrl
    /// sur & → `ctrl-&` ; ⌘⇧] US → `cmd-}`. D'où l'écriture `cmd-}` / `cmd-{` (C15). « ⌘⇧[ ] sous
    /// AZERTY » reste à la vérification manuelle.
    #[test]
    fn french_keystrokes_replay() {
        let fr = FrenchMapper::new();
        assert!(fires("cmd-*", "cmd-}", &fr));
        assert!(fires("cmd-¨", "cmd-{", &fr));
        assert!(fires("ctrl-&", "ctrl-1", &fr));
        assert!(fires("cmd-^", "cmd-[", &fr));
        assert!(fires("cmd-$", "cmd-]", &fr));
        // ⌘⌥ : `parse_keystroke` prend la touche de la disposition ⌘ sans Alt (`events.rs:445-460`).
        assert!(fires("cmd-alt-^", "cmd-alt-[", &fr));
        assert!(fires("cmd-alt-$", "cmd-alt-]", &fr));
        // Entrée n'est pas un caractère : Maj reste, la touche ne dépend pas de la disposition.
        assert!(fires("cmd-shift-enter", "cmd-shift-enter", &fr));
        // Tab non plus (Ctrl-Tab, Ctrl-Maj-Tab : onglets récents).
        assert!(fires("ctrl-tab", "ctrl-tab", &fr));
        assert!(fires("ctrl-shift-tab", "ctrl-shift-tab", &fr));
        // ⌘J (J4d) : une lettre, même touche en AZERTY.
        assert!(fires("cmd-j", "cmd-j", &fr));
        // ⌘⇧I (J5e) : une lettre, Maj gardée, même touche en AZERTY.
        assert!(fires("cmd-shift-i", "cmd-shift-i", &fr));
        assert!(fires("ctrl-n", "ctrl-n", &fr));
        // Menu de la barre d'état (J4d) : touche de fonction, hors disposition.
        assert!(fires("shift-f10", "shift-f10", &fr));
        assert!(fires("menu", "menu", &fr));
        // Zoom de l'interface (J4d) : ⌘0 par la rangée des chiffres (à), ⌘= et ⌘- sur leurs touches.
        assert!(fires("cmd-à", "cmd-0", &fr));
        assert!(fires("cmd-=", "cmd-=", &fr));
        assert!(fires("cmd--", "cmd--", &fr));
        // Menu « Fenêtre » (J4d) : des lettres, mêmes touches en AZERTY.
        assert!(fires("cmd-m", "cmd-m", &fr));
        assert!(fires("ctrl-cmd-f", "ctrl-cmd-f", &fr));
        // J5a : barre de droite, Modifications, annulation git ; des lettres, mêmes touches en AZERTY.
        assert!(fires("cmd-l", "cmd-l", &fr));
        assert!(fires("cmd-shift-g", "cmd-shift-g", &fr));
        assert!(fires("cmd-z", "cmd-z", &fr));
        // J5b : diff et conflit ; J5c : rechercher dans le graphe (`cmd-f`) ; des lettres et des touches de fonction, mêmes touches en AZERTY.
        assert!(fires("f7", "f7", &fr));
        assert!(fires("shift-f7", "shift-f7", &fr));
        assert!(fires("cmd-shift-a", "cmd-shift-a", &fr));
        assert!(fires("cmd-f", "cmd-f", &fr));
        assert!(fires("cmd-s", "cmd-s", &fr));
        assert!(!fires("cmd-*", "cmd-shift-]", &fr));
        let us = gpui::DummyKeyboardMapper;
        assert!(!fires("cmd-}", "cmd-shift-]", &us));
        assert!(fires("cmd-}", "cmd-}", &us));
        assert!(fires("cmd-alt-]", "cmd-alt-]", &us));
    }

    /// Frappes des défauts macOS de `action` dans `context`.
    fn mac_keys(action: &str, context: &str) -> Vec<&'static str> {
        default_bindings(Os::MacOs)
            .into_iter()
            .filter(|(_, a, c)| a.name() == action && *c == Some(context))
            .map(|(keys, ..)| keys)
            .collect()
    }

    /// J5b : chaque liaison du diff et du conflit part d'une frappe AZERTY lue dans les défauts (pas
    /// d'une chaîne recopiée) : une liaison absente ou changée fait échouer le test.
    #[test]
    fn j5b_bindings_fire_on_azerty() {
        let fr = FrenchMapper::new();
        for (typed, action, context) in [
            ("f7", "diff::DiffNextHunk", "Diff"),
            ("f7", "diff::DiffNextHunk", "Conflict"),
            ("shift-f7", "diff::DiffPrevHunk", "Diff"),
            ("shift-f7", "diff::DiffPrevHunk", "Conflict"),
            ("cmd-shift-a", "diff::DiffAddNote", "Diff"),
            ("cmd-f", "diff::DiffFind", "Diff"),
            ("cmd-s", "conflict::ConflictSave", "Conflict"),
        ] {
            let keys = mac_keys(action, context);
            assert_eq!(keys, [typed], "{action} en {context}");
            assert!(fires(typed, keys[0], &fr), "{typed} → {action}");
        }
    }

    /// Option-Z sur un Mac français : la touche Z sans Option est `z`, le caractère de la frappe
    /// « Â » (spec J5 §5.19) ; gpui rapporte `alt-z` (`parse_keystroke` de `gpui_platform_macos`, `events.rs`), donc la
    /// liaison `alt-z` répond. Frappe dérivée des règles de gpui, comme les autres (C16), pas
    /// enregistrée sur un clavier : la vérification sur un vrai Mac AZERTY reste manuelle.
    #[test]
    fn alt_z_azerty_recorded() {
        let fr = FrenchMapper::new();
        let keys = mac_keys("diff::DiffToggleWrap", "Diff");
        assert_eq!(keys, ["alt-z"]);
        assert!(fires("alt-z->Â", keys[0], &fr));
        // Sans disposition de remplacement (QWERTY) : la même frappe, `Ω` pour caractère.
        let us = gpui::DummyKeyboardMapper;
        assert!(fires("alt-z->Ω", keys[0], &us));
    }

    /// ⌘⌥T sur un Mac français (J6b) : avec ⌘, `parse_keystroke` prend la touche de la disposition
    /// sans Option (`events.rs:445-460`), `t` ; Option-T seule y produit « † », jamais lu ici. Lettre
    /// hors des équivalents de touche : même frappe qu'en QWERTY. Dérivée des règles de gpui (C16),
    /// la vérification sur un vrai Mac AZERTY reste manuelle.
    #[test]
    fn cmd_alt_t_azerty() {
        let fr = FrenchMapper::new();
        let keys: Vec<&str> = default_bindings(Os::MacOs)
            .into_iter()
            .filter(|(_, a, c)| a.name() == "nyris::NewAgentTab" && c.is_none())
            .map(|(keys, ..)| keys)
            .collect();
        assert_eq!(keys, ["cmd-alt-t"]);
        assert!(!uses_key_equivalents(Os::MacOs, keys[0]));
        assert!(fires("cmd-alt-t", keys[0], &fr));
        assert!(fires("cmd-alt-t->†", keys[0], &fr));
        assert!(fires("cmd-alt-t", keys[0], &gpui::DummyKeyboardMapper));
    }

    #[test]
    fn function_keys_display_uppercase() {
        let mac = gpui::OperatingSystem::Mac;
        assert_eq!(key_label("⇧f6", "f6", mac), "⇧F6");
        assert_eq!(key_label("f12", "f12", mac), "F12");
        assert_eq!(key_label("⌘K", "k", mac), "⌘K");
        assert_eq!(key_label("⌘f", "f", mac), "⌘f");
    }

    /// Entrée : le glyphe des menus de macOS (éditeur de raccourcis compris, qui passe par
    /// `key_label`) ; ailleurs, le nom de gpui.
    #[test]
    fn enter_shows_return_glyph_on_mac() {
        let stroke = Keystroke::parse("cmd-shift-enter").unwrap();
        let mac = gpui::OperatingSystem::Mac;
        assert_eq!(key_label(stroke.display(mac), &stroke.key, mac), "⌘⇧↩");
        let stroke = Keystroke::parse("enter").unwrap();
        assert_eq!(key_label(stroke.display(mac), &stroke.key, mac), "↩");
        let linux = gpui::OperatingSystem::Linux;
        let stroke = Keystroke::parse("ctrl-shift-enter").unwrap();
        assert_eq!(
            key_label(stroke.display(linux), &stroke.key, linux),
            "ctrl-shift-enter"
        );
    }

    /// Sous macOS seulement, sans Maj écrite : chiffre avec ⌘ ou Ctrl, crochets et accolades avec ⌘
    /// (Alt permis) ; ni ⌘-, ni Ctrl+crochet, ni un autre OS.
    #[test]
    fn key_equivalents_on_mac_only() {
        for keys in [
            "cmd-1",
            "cmd-9",
            "cmd-0",
            "cmd-alt-1",
            "cmd-1 cmd-2",
            "ctrl-1",
            "ctrl-9",
            "cmd-[",
            "cmd-]",
            "cmd-{",
            "cmd-}",
            "cmd-alt-[",
            "cmd-alt-]",
        ] {
            assert!(uses_key_equivalents(Os::MacOs, keys), "{keys}");
        }
        for keys in [
            "cmd--",
            "cmd-=",
            "cmd-k",
            "cmd-shift-1",
            "cmd-shift-]",
            "ctrl-[",
            "alt-1",
            "1",
            "[",
            "cmd-f1",
            "cmd-k cmd-1",
            "",
            "cmd-",
        ] {
            assert!(!uses_key_equivalents(Os::MacOs, keys), "{keys}");
        }
        assert!(!uses_key_equivalents(Os::Linux, "cmd-1"));
        assert!(!uses_key_equivalents(Os::Windows, "ctrl-1"));
        assert!(!uses_key_equivalents(Os::Linux, "cmd-}"));
        // Les défauts concernés : ⌘0 (zoom, police), ⌘1–9 (espaces), Ctrl-1–9 (onglets), ⌘{ ⌘} (onglet
        // précédent, suivant), ⌘[ ⌘] (panneau, dans un terminal et dans une vue), ⌘⌥[ ⌘⌥] (onglet de
        // même sorte) ; aucun hors macOS.
        let mapped = |os| {
            let mut keys: Vec<&str> = default_bindings(os)
                .into_iter()
                .map(|(keys, ..)| keys)
                .filter(|keys| uses_key_equivalents(os, keys))
                .collect();
            keys.sort();
            keys
        };
        let mut expected: Vec<String> = (0..10).map(|n| format!("cmd-{n}")).collect();
        // ⌘0 deux fois : `ZoomReset` partout, `FontSizeReset` dans un terminal.
        expected.push("cmd-0".into());
        expected.extend((1..10).map(|n| format!("ctrl-{n}")));
        expected.extend(
            [
                "cmd-{",
                "cmd-}",
                "cmd-[",
                "cmd-]",
                "cmd-[",
                "cmd-]",
                "cmd-alt-[",
                "cmd-alt-]",
            ]
            .map(String::from),
        );
        expected.sort();
        assert_eq!(mapped(Os::MacOs), expected);
        assert_eq!(mapped(Os::Linux), Vec::<&str>::new());
        assert_eq!(mapped(Os::Windows), Vec::<&str>::new());
    }

    /// Raccourci montré (palette, menus) : le dernier lié l'emporte. Sous macOS ⌘} ⌘{, ailleurs
    /// Ctrl-PgSuiv / PgPréc.
    #[test]
    fn next_tab_shows_cmd_braces_on_mac() {
        for (os, next, prev) in [
            (Os::MacOs, "cmd-}", "cmd-{"),
            (Os::Linux, "ctrl-pagedown", "ctrl-pageup"),
            (Os::Windows, "ctrl-pagedown", "ctrl-pageup"),
        ] {
            let shown = |name: &str| {
                default_bindings(os)
                    .into_iter()
                    .filter(|(_, action, context)| context.is_none() && action.name() == name)
                    .map(|(keys, ..)| keys)
                    .next_back()
            };
            assert_eq!(shown("nyris::NextTab"), Some(next), "{os:?}");
            assert_eq!(shown("nyris::PrevTab"), Some(prev), "{os:?}");
        }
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
