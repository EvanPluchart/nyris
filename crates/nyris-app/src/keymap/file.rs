//! `keybindings.json` : lecture tolérante (`parse`, pure) puis construction des raccourcis GPUI
//! (`build`). Une entrée invalide est ignorée et signalée, les autres s'appliquent ; rien ne
//! panique sur le contenu du fichier.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    Action, ActionBuildError, App, KeyBinding, KeyBindingContextPredicate, Keystroke, NoAction,
    SharedString,
};
use serde_json::Value;

/// Un raccourci du fichier : `bindings` d'un bloc aplati, un `UserEntry` par frappe.
#[derive(Debug, Clone, PartialEq)]
pub struct UserEntry {
    /// Position du bloc dans le tableau du fichier.
    pub index: usize,
    /// Prédicat de contexte du bloc (`None` = global), tel qu'écrit.
    pub context: Option<String>,
    /// Frappes telles qu'écrites (`"cmd-k cmd-t"` = chord).
    pub keys: String,
    pub action: UserAction,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UserAction {
    /// Nom d'action (`"nyris::OpenPalette"`) et paramètres éventuels.
    Named(String, Option<Value>),
    /// `null` : désactive ces frappes (`gpui::NoAction`).
    Disable,
}

/// Un problème du fichier, à montrer tel quel à l'utilisateur.
#[derive(Debug, Clone, PartialEq)]
pub struct KeymapError {
    /// Bloc concerné ; `None` = le fichier entier (JSON invalide, racine qui n'est pas un tableau).
    pub entry: Option<usize>,
    /// Frappes concernées, quand l'erreur porte sur un raccourci précis.
    pub keys: Option<String>,
    pub message: String,
}

pub fn parse(text: &str) -> (Vec<UserEntry>, Vec<KeymapError>) {
    let mut entries = Vec::new();
    let mut errors = Vec::new();
    // Certains éditeurs écrivent un BOM UTF-8, que `serde_json` refuse.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match serde_json::from_str::<Value>(text) {
        Err(e) => errors.push(error(None, None, format!("JSON invalide : {e}"))),
        Ok(Value::Array(blocks)) => {
            for (index, block) in blocks.into_iter().enumerate() {
                parse_block(index, block, &mut entries, &mut errors);
            }
        }
        Ok(_) => errors.push(error(
            None,
            None,
            "la racine doit être un tableau d'entrées".into(),
        )),
    }
    (entries, errors)
}

fn error(entry: Option<usize>, keys: Option<String>, message: String) -> KeymapError {
    KeymapError {
        entry,
        keys,
        message,
    }
}

/// Un bloc cassé (pas un objet, `context` qui n'est pas une chaîne, `bindings` absent) est
/// ignoré en entier ; une valeur d'action invalide n'écarte que son raccourci.
fn parse_block(
    index: usize,
    block: Value,
    entries: &mut Vec<UserEntry>,
    errors: &mut Vec<KeymapError>,
) {
    let mut fail = |message: &str| errors.push(error(Some(index), None, message.to_owned()));
    let Value::Object(mut block) = block else {
        return fail("l'entrée doit être un objet { \"bindings\": {…} }");
    };
    let context = match block.remove("context") {
        None | Some(Value::Null) => None,
        Some(Value::String(context)) => Some(context),
        Some(_) => return fail("« context » doit être une chaîne"),
    };
    let Some(Value::Object(bindings)) = block.remove("bindings") else {
        return fail("« bindings » est absent ou n'est pas un objet");
    };
    for (keys, value) in bindings {
        match parse_action(value) {
            Ok(action) => entries.push(UserEntry {
                index,
                context: context.clone(),
                keys,
                action,
            }),
            Err(message) => errors.push(error(Some(index), Some(keys), message)),
        }
    }
}

fn parse_action(value: Value) -> Result<UserAction, String> {
    match value {
        Value::Null => Ok(UserAction::Disable),
        Value::String(name) => Ok(UserAction::Named(name, None)),
        Value::Array(parts) => match <[Value; 2]>::try_from(parts) {
            Ok([Value::String(name), data]) => {
                Ok(UserAction::Named(name, (!data.is_null()).then_some(data)))
            }
            _ => Err(BAD_ACTION.into()),
        },
        _ => Err(BAD_ACTION.into()),
    }
}

const BAD_ACTION: &str = "action attendue : \"nom\", [\"nom\", {…}] ou null";

/// Construit un `KeyBinding` par entrée ; une entrée qui échoue est signalée, jamais fatale.
/// Un contexte invalide écarte tout son bloc, avec une seule erreur (sans frappe).
pub fn build(entries: &[UserEntry], cx: &App) -> (Vec<KeyBinding>, Vec<KeymapError>) {
    let mut bindings = Vec::new();
    let mut errors = Vec::new();
    let mut bad_blocks = HashSet::new();
    for entry in entries {
        let context = match parse_context(entry.context.as_deref()) {
            Ok(context) => context,
            Err(message) => {
                if bad_blocks.insert(entry.index) {
                    errors.push(error(Some(entry.index), None, message));
                }
                continue;
            }
        };
        match build_one(entry, context, cx) {
            Ok(binding) => bindings.push(binding),
            Err(message) => {
                errors.push(error(Some(entry.index), Some(entry.keys.clone()), message))
            }
        }
    }
    (bindings, errors)
}

fn parse_context(context: Option<&str>) -> Result<Option<Rc<KeyBindingContextPredicate>>, String> {
    context
        .map(|context| {
            KeyBindingContextPredicate::parse(context)
                .map(Rc::new)
                .map_err(|e| format!("contexte invalide « {context} » : {e}"))
        })
        .transpose()
}

fn build_one(
    entry: &UserEntry,
    context: Option<Rc<KeyBindingContextPredicate>>,
    cx: &App,
) -> Result<KeyBinding, String> {
    check_keystrokes(&entry.keys, cx)?;
    let (action, input): (Box<dyn Action>, _) = match &entry.action {
        UserAction::Disable => (Box::new(NoAction), None),
        UserAction::Named(name, data) => {
            let action = cx.build_action(name, data.clone()).map_err(|e| match e {
                ActionBuildError::NotFound { .. } => format!("action inconnue : « {name} »"),
                ActionBuildError::BuildError { error, .. } => {
                    format!("paramètres invalides pour « {name} » : {error}")
                }
            })?;
            (
                action,
                data.as_ref().map(|d| SharedString::from(d.to_string())),
            )
        }
    };
    let equivalents = super::uses_key_equivalents(super::Os::current(), &entry.keys);
    KeyBinding::load(&entry.keys, action, context, equivalents, input, cx)
        .map_err(|e| bad_stroke(&e.keystroke))
}

fn bad_stroke(stroke: &str) -> String {
    format!("frappe invalide : « {stroke} »")
}

/// `KeyBinding::load` accepte `"cmd-"` (touche vide) et une chaîne sans frappe : on les refuse
/// ici, avant, avec `Keystroke::parse_with_os` (le seul parseur sûr sur du texte utilisateur).
fn check_keystrokes(keys: &str, cx: &App) -> Result<(), String> {
    let os = cx.platform_info().os;
    if keys.split_whitespace().next().is_none() {
        return Err("aucune frappe".into());
    }
    for stroke in keys.split_whitespace() {
        match Keystroke::parse_with_os(stroke, os) {
            // « ctrl+k » (style VS Code) n'a pas de tiret : gpui y lit une touche nommée
            // « ctrl+k », qui ne se déclencherait jamais.
            Ok(parsed) if parsed.key.chars().count() > 1 && parsed.key.contains('+') => {
                return Err(format!(
                    "{} ; les touches se joignent par un tiret : « {} »",
                    bad_stroke(stroke),
                    stroke.replace('+', "-")
                ));
            }
            Ok(parsed) if !parsed.key.is_empty() => {}
            _ => return Err(bad_stroke(stroke)),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use serde_json::json;

    use super::*;

    fn entry(index: usize, context: Option<&str>, keys: &str, action: UserAction) -> UserEntry {
        UserEntry {
            index,
            context: context.map(str::to_owned),
            keys: keys.to_owned(),
            action,
        }
    }

    fn named(name: &str) -> UserAction {
        UserAction::Named(name.to_owned(), None)
    }

    #[test]
    fn parse_valid_entries() {
        let text = r#"[
            { "bindings": { "cmd-k": "nyris::OpenPalette", "cmd-k cmd-t": "nyris::ThemeDark" } },
            { "context": "Workspace", "bindings": {
                "cmd-o": ["nyris::OpenProject", {}],
                "cmd-w": null
            } }
        ]"#;
        let (entries, errors) = parse(text);
        assert_eq!(errors, []);
        assert_eq!(
            entries,
            [
                entry(0, None, "cmd-k", named("nyris::OpenPalette")),
                entry(0, None, "cmd-k cmd-t", named("nyris::ThemeDark")),
                entry(
                    1,
                    Some("Workspace"),
                    "cmd-o",
                    UserAction::Named("nyris::OpenProject".into(), Some(json!({})))
                ),
                entry(1, Some("Workspace"), "cmd-w", UserAction::Disable),
            ]
        );
    }

    #[test]
    fn parse_invalid_json() {
        for text in ["[{", "", "nope"] {
            let (entries, errors) = parse(text);
            assert_eq!(entries, [], "{text:?}");
            assert_eq!(errors.len(), 1, "{text:?}");
            assert_eq!((errors[0].entry, &errors[0].keys), (None, &None));
            assert!(errors[0].message.starts_with("JSON invalide"), "{errors:?}");
        }
    }

    #[test]
    fn parse_bad_entries_skipped() {
        let text = r#"[
            { "bindings": { "cmd-k": "nyris::OpenPalette" } },
            42,
            { "bindings": { "cmd-b": "nyris::ToggleSidebar" } }
        ]"#;
        let (entries, errors) = parse(text);
        let indexes: Vec<usize> = entries.iter().map(|e| e.index).collect();
        assert_eq!(indexes, [0, 2]);
        assert_eq!(errors.len(), 1);
        assert_eq!((errors[0].entry, &errors[0].keys), (Some(1), &None));
    }

    #[test]
    fn parse_bad_shapes() {
        // Racine qui n'est pas un tableau : une erreur globale.
        let (entries, errors) = parse(r#"{ "bindings": {} }"#);
        assert_eq!((entries, errors.len(), errors[0].entry), (vec![], 1, None));

        // Bloc cassé : tout le bloc est ignoré, avec son index.
        for block in [
            r#"{ "context": "Workspace" }"#,
            r#"{ "bindings": [] }"#,
            r#"{ "context": 3, "bindings": { "cmd-k": "a::B" } }"#,
        ] {
            let (entries, errors) = parse(&format!("[{block}]"));
            assert_eq!(entries, [], "{block}");
            assert_eq!(errors.len(), 1, "{block}");
            assert_eq!((errors[0].entry, &errors[0].keys), (Some(0), &None));
        }

        // Valeur d'action de mauvais type : seul ce raccourci saute, ses voisins restent.
        let text = r#"[{ "bindings": {
            "cmd-a": 3,
            "cmd-b": ["a::B", 1, 2],
            "cmd-c": [1],
            "cmd-d": "a::D"
        } }]"#;
        let (entries, errors) = parse(text);
        assert_eq!(entries, [entry(0, None, "cmd-d", named("a::D"))]);
        let keys: Vec<_> = errors
            .iter()
            .map(|e| (e.entry, e.keys.as_deref()))
            .collect();
        assert_eq!(
            keys,
            [
                (Some(0), Some("cmd-a")),
                (Some(0), Some("cmd-b")),
                (Some(0), Some("cmd-c"))
            ]
        );
    }

    #[gpui::test]
    fn build_reports_unknown_action_and_bad_keys(cx: &mut TestAppContext) {
        let entries = [
            entry(0, None, "cmd-k", named("nyris::OpenPalette")),
            entry(1, None, "cmd-j", named("nyris::Inexistant")),
            entry(2, None, "cmd-", named("nyris::OpenSettings")),
            entry(3, Some("a &&"), "cmd-b", named("nyris::ToggleSidebar")),
            entry(
                4,
                Some("Workspace && !Input"),
                "secondary-k secondary-t",
                named("nyris::ThemeDark"),
            ),
        ];
        cx.update(|cx| {
            let (bindings, errors) = build(&entries, cx);
            let failed: Vec<_> = errors
                .iter()
                .map(|e| (e.entry, e.keys.as_deref()))
                .collect();
            assert_eq!(
                failed,
                [
                    (Some(1), Some("cmd-j")),
                    (Some(2), Some("cmd-")),
                    // Contexte invalide : erreur du bloc, sans frappe.
                    (Some(3), None),
                ],
                "{errors:?}"
            );
            let built: Vec<_> = bindings.iter().map(|b| b.action().name()).collect();
            assert_eq!(built, ["nyris::OpenPalette", "nyris::ThemeDark"]);
            // Le chord a deux frappes et le contexte est gardé.
            assert_eq!(bindings[1].keystrokes().len(), 2);
            assert!(bindings[1].predicate().is_some());
            assert!(bindings[0].predicate().is_none());
        });
    }

    /// Du texte utilisateur ne doit jamais faire paniquer le parseur de frappes.
    #[gpui::test]
    fn build_odd_keystrokes_never_panic(cx: &mut TestAppContext) {
        let ok = [
            "-",
            "cmd--",
            "shift",
            "cmd-é",
            "secondary-k",
            "f6 f7",
            "  cmd-k   cmd-j ",
        ];
        let bad = ["", "   ", "ctrl-shift-", "cmd-", "a-b"];
        let entries: Vec<_> = ok
            .iter()
            .chain(&bad)
            .enumerate()
            .map(|(i, keys)| entry(i, None, keys, named("nyris::Quit")))
            .collect();
        cx.update(|cx| {
            let (bindings, errors) = build(&entries, cx);
            assert_eq!(bindings.len(), ok.len(), "{errors:?}");
            let failed: Vec<_> = errors.iter().filter_map(|e| e.keys.as_deref()).collect();
            assert_eq!(failed, bad);
        });
    }

    #[gpui::test]
    fn build_disable_uses_no_action(cx: &mut TestAppContext) {
        let entries = [entry(0, None, "cmd-q", UserAction::Disable)];
        cx.update(|cx| {
            let (bindings, errors) = build(&entries, cx);
            assert_eq!(errors, []);
            assert_eq!(bindings.len(), 1);
            assert!(gpui::is_no_action(bindings[0].action()));
        });
    }

    /// Un éditeur ajoute parfois un BOM UTF-8 : `serde_json` le refuse, pas nous.
    #[test]
    fn parse_strips_utf8_bom() {
        let text = "\u{feff}[{ \"bindings\": { \"cmd-k\": \"nyris::OpenPalette\" } }]";
        let (entries, errors) = parse(text);
        assert_eq!(errors, []);
        assert_eq!(entries.len(), 1);
    }

    /// Un contexte invalide casse tout son bloc : une seule erreur, pas une par raccourci.
    #[gpui::test]
    fn build_bad_context_is_one_error_per_block(cx: &mut TestAppContext) {
        let entries = [
            entry(0, Some("a &&"), "cmd-a", named("nyris::OpenPalette")),
            entry(0, Some("a &&"), "cmd-b", named("nyris::OpenPalette")),
            entry(0, Some("a &&"), "cmd-c", named("nyris::OpenPalette")),
            entry(1, Some("b ||"), "cmd-d", named("nyris::OpenPalette")),
            entry(2, Some("Workspace"), "cmd-e", named("nyris::OpenPalette")),
        ];
        cx.update(|cx| {
            let (bindings, errors) = build(&entries, cx);
            let failed: Vec<_> = errors
                .iter()
                .map(|e| (e.entry, e.keys.as_deref()))
                .collect();
            assert_eq!(failed, [(Some(0), None), (Some(1), None)], "{errors:?}");
            assert!(errors[0].message.contains("a &&"), "{errors:?}");
            assert_eq!(bindings.len(), 1);
        });
    }

    /// `ctrl+k` (style VS Code) passerait pour une touche nommée « ctrl+k » : on le refuse et on
    /// propose `ctrl-k`. Un `+` seul, ou comme touche (`ctrl-+`), reste une frappe valide.
    #[gpui::test]
    fn build_rejects_plus_separated_keystrokes(cx: &mut TestAppContext) {
        let entries = [
            entry(0, None, "ctrl+k", named("nyris::Quit")),
            entry(1, None, "cmd+shift+p", named("nyris::Quit")),
            entry(2, None, "+", named("nyris::Quit")),
            entry(3, None, "ctrl-+", named("nyris::Quit")),
        ];
        cx.update(|cx| {
            let (bindings, errors) = build(&entries, cx);
            assert_eq!(bindings.len(), 2, "{errors:?}");
            assert_eq!(errors.len(), 2, "{errors:?}");
            assert_eq!(errors[0].keys.as_deref(), Some("ctrl+k"));
            assert!(errors[0].message.contains("« ctrl-k »"), "{errors:?}");
            assert!(errors[1].message.contains("« cmd-shift-p »"), "{errors:?}");
        });
    }
}
