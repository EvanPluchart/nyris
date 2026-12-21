//! Réécriture de `keybindings.json` sans perte : on modifie le document JSON tel qu'il a été lu
//! (entrées invalides, clés inconnues et ordre des clés compris), jamais une version reconstruite
//! depuis les raccourcis compris.

use std::io;
use std::path::Path;

use serde_json::{Map, Value, json};

use gpui::KeyBindingContextPredicate;

use super::Os;
use super::conflicts::normalize_keys;
use crate::settings::write_atomic;

#[derive(Debug)]
pub enum EditError {
    /// JSON invalide ou structure inattendue : on n'enregistre rien.
    Invalid(String),
    /// Le raccourci à retirer n'est pas dans le fichier : on n'enregistre rien.
    NotFound(String),
    Io(io::Error),
}

impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EditError::Invalid(message) | EditError::NotFound(message) => f.write_str(message),
            EditError::Io(e) => write!(f, "lecture impossible : {e}"),
        }
    }
}

impl std::error::Error for EditError {}

/// Le document de `path` ; fichier absent (ou vide) = `[]`.
pub fn read_doc(path: &Path) -> Result<Value, EditError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(json!([])),
        Err(e) => return Err(EditError::Io(e)),
    };
    // Comme `file::parse` : certains éditeurs écrivent un BOM UTF-8, que `serde_json` refuse.
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    if text.trim().is_empty() {
        return Ok(json!([]));
    }
    // L'erreur de serde_json donne déjà la ligne et la colonne.
    serde_json::from_str(text).map_err(|e| EditError::Invalid(format!("JSON invalide : {e}")))
}

fn entries(doc: &mut Value) -> Result<&mut Vec<Value>, EditError> {
    doc.as_array_mut()
        .ok_or_else(|| EditError::Invalid("la racine doit être un tableau d'entrées".into()))
}

/// Les `bindings` d'une entrée du contexte voulu (absent = absent). Une entrée qui n'est pas
/// un objet, au `context` qui n'est pas une chaîne ou sans `bindings` objet est invalide :
/// ignorée ici, donc jamais modifiée.
fn context_bindings<'a>(
    entry: &'a mut Value,
    context: Option<&str>,
) -> Option<&'a mut Map<String, Value>> {
    let entry = entry.as_object_mut()?;
    let entry_context = match entry.get("context") {
        // `"context": null` vaut « global » pour le chargeur (`file::parse`) : même règle ici.
        None | Some(Value::Null) => None,
        Some(Value::String(context)) => Some(context.as_str()),
        Some(_) => return None,
    };
    if !same_context(entry_context, context) {
        return None;
    }
    entry.get_mut("bindings")?.as_object_mut()
}

/// Mêmes contextes au sens de gpui (`a&&b` vaut `a && b`) ; texte brut si l'un ne se lit pas.
fn same_context(a: Option<&str>, b: Option<&str>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            match (
                KeyBindingContextPredicate::parse(a),
                KeyBindingContextPredicate::parse(b),
            ) {
                (Ok(a), Ok(b)) => a == b,
                _ => a == b,
            }
        }
        _ => false,
    }
}

/// La valeur désigne-t-elle `action` (`"nom"` ou `["nom", {…}]`) ?
fn names(value: &Value, action: &str) -> bool {
    match value {
        Value::String(name) => name == action,
        Value::Array(items) => items.first().and_then(Value::as_str) == Some(action),
        _ => false,
    }
}

fn wanted_keys(keys: &str) -> Result<Vec<String>, EditError> {
    let wanted = normalize_keys(keys, Os::current());
    if wanted.is_empty() {
        return Err(EditError::Invalid("aucune frappe".into()));
    }
    Ok(wanted)
}

/// Donne l'action `action` (`None` = `null`, désactive) à `keys` pour `context`.
///
/// Une clé déjà présente garde son écriture ; une nouvelle clé est écrite telle que passée : l'appelant
/// doit fournir des frappes gpui valides (la tâche 6 les vérifie avec `Keystroke::parse_with_os`).
pub fn set_binding(
    doc: &mut Value,
    context: Option<&str>,
    keys: &str,
    action: Option<&str>,
) -> Result<(), EditError> {
    let entries = entries(doc)?;
    let wanted = wanted_keys(keys)?;
    let value = action.map_or(Value::Null, |action| Value::String(action.to_owned()));

    // Le dernier doublon gagne dans GPUI : on les met tous à jour, avec l'écriture de l'utilisateur.
    let mut found = false;
    for entry in entries.iter_mut() {
        let Some(bindings) = context_bindings(entry, context) else {
            continue;
        };
        for (key, slot) in bindings.iter_mut() {
            if normalize_keys(key, Os::current()) == wanted {
                *slot = value.clone();
                found = true;
            }
        }
    }
    if found {
        return Ok(());
    }

    for entry in entries.iter_mut() {
        if let Some(bindings) = context_bindings(entry, context) {
            bindings.insert(keys.to_owned(), value);
            return Ok(());
        }
    }
    let mut entry = Map::new();
    if let Some(context) = context {
        entry.insert("context".into(), context.into());
    }
    entry.insert("bindings".into(), json!({ keys: value }));
    entries.push(entry.into());
    Ok(())
}

/// Retire `keys` de `context` quand la clé vaut `action` ou `null` : celle d'une autre action
/// n'est jamais touchée. `false` si rien n'a été retiré.
pub fn remove_binding(
    doc: &mut Value,
    context: Option<&str>,
    keys: &str,
    action: &str,
) -> Result<bool, EditError> {
    let entries = entries(doc)?;
    let wanted = wanted_keys(keys)?;

    // Une entrée vidée reste : on ne supprime que la clé demandée.
    let mut removed = false;
    for entry in entries.iter_mut() {
        if let Some(bindings) = context_bindings(entry, context) {
            let before = bindings.len();
            bindings.retain(|key, value| {
                normalize_keys(key, Os::current()) != wanted
                    || !(value.is_null() || names(value, action))
            });
            removed |= bindings.len() != before;
        }
    }
    Ok(removed)
}

/// Désactive (`null`) le raccourci `keys` de `action` dans `context`. Une clé qui donne déjà ces
/// frappes à une autre action reste telle quelle : elle masque déjà le défaut.
pub fn disable_binding(
    doc: &mut Value,
    context: Option<&str>,
    keys: &str,
    action: &str,
) -> Result<(), EditError> {
    let wanted = wanted_keys(keys)?;
    let mut owned_elsewhere = false;
    let mut found = false;
    for entry in entries(doc)?.iter_mut() {
        if let Some(bindings) = context_bindings(entry, context) {
            for (key, value) in bindings.iter_mut() {
                if normalize_keys(key, Os::current()) != wanted {
                    continue;
                }
                if value.is_null() || names(value, action) {
                    *value = Value::Null;
                    found = true;
                } else {
                    owned_elsewhere = true;
                }
            }
        }
    }
    if found || owned_elsewhere {
        return Ok(());
    }
    set_binding(doc, context, keys, None)
}

/// Crée `path` avec `initial` s'il n'existe pas (un éditeur du système ouvre mal un fichier
/// absent). Un fichier présent n'est jamais touché, même invalide.
pub fn ensure_file(path: &Path, initial: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(mut file) => io::Write::write_all(&mut file, initial),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}

/// Écriture atomique (fichier temporaire voisin puis `rename`).
pub fn write_keymap(path: &Path, doc: &Value) -> io::Result<()> {
    let mut json = serde_json::to_string_pretty(doc)?;
    json.push('\n');
    write_atomic(path, json.as_bytes())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn ensure_file_creates_empty_array_and_keeps_existing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sous-dossier").join("keybindings.json");
        ensure_file(&path, b"[]\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[]\n");
        std::fs::write(&path, "{ invalide").unwrap();
        ensure_file(&path, b"[]\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ invalide");
    }

    /// Un fichier écrit à la main : entrée invalide, clé inconnue, autre contexte, paramètres.
    fn hand_written() -> Value {
        json!([
            "pas une entrée",
            {
                "context": "Workspace",
                "bindings": { "cmd-j": "nyris::OpenSettings", "cmd-k": ["nyris::OpenPalette", {"x": 1}] },
                "note": "gardée"
            },
            { "context": "Editor", "bindings": { "cmd-k": null } },
            { "context": 12, "bindings": { "cmd-k": "nyris::Quit" } },
            { "bindings": { "f6": "nyris::FocusNextRegion" }, "inconnue": [1, 2] }
        ])
    }

    #[test]
    fn set_preserves_everything_else() {
        let mut doc = hand_written();
        set_binding(
            &mut doc,
            Some("Workspace"),
            "cmd-k",
            Some("nyris::OpenSettings"),
        )
        .unwrap();

        let mut expected = hand_written();
        expected[1]["bindings"]["cmd-k"] = json!("nyris::OpenSettings");
        assert_eq!(doc, expected);
    }

    #[test]
    fn set_null_disables() {
        let mut doc = hand_written();
        set_binding(&mut doc, None, "f6", None).unwrap();
        assert_eq!(doc[4]["bindings"]["f6"], Value::Null);
        assert_eq!(doc[4]["inconnue"], json!([1, 2]));
    }

    #[test]
    fn set_adds_key_to_the_first_entry_of_the_context() {
        let mut doc = hand_written();
        set_binding(&mut doc, Some("Editor"), "cmd-l", Some("nyris::Quit")).unwrap();
        assert_eq!(
            doc[2]["bindings"],
            json!({ "cmd-k": null, "cmd-l": "nyris::Quit" })
        );
        assert_eq!(doc.as_array().unwrap().len(), 5);
    }

    #[test]
    fn set_adds_entry_for_new_context() {
        let mut doc = hand_written();
        set_binding(&mut doc, Some("Palette"), "enter", Some("nyris::Quit")).unwrap();

        let mut expected = hand_written();
        expected
            .as_array_mut()
            .unwrap()
            .push(json!({ "context": "Palette", "bindings": { "enter": "nyris::Quit" } }));
        assert_eq!(doc, expected);
    }

    #[test]
    fn set_global_on_empty_document() {
        let mut doc = json!([]);
        set_binding(&mut doc, None, "cmd-k", Some("nyris::OpenPalette")).unwrap();
        assert_eq!(
            doc.to_string(),
            r#"[{"bindings":{"cmd-k":"nyris::OpenPalette"}}]"#
        );
    }

    #[test]
    fn set_matches_the_same_keys_spelled_differently() {
        let mut doc = json!([{ "bindings": { "shift-cmd-p": "a::One" } }]);
        set_binding(&mut doc, None, "cmd-shift-p", Some("a::Two")).unwrap();
        assert_eq!(doc, json!([{ "bindings": { "shift-cmd-p": "a::Two" } }]));
    }

    #[test]
    fn set_updates_every_duplicate_of_the_context() {
        // Le dernier gagne dans GPUI : modifier seulement le premier n'aurait aucun effet.
        let mut doc = json!([
            { "bindings": { "cmd-k": "a::One" } },
            { "bindings": { "cmd-k": "a::Two" } }
        ]);
        set_binding(&mut doc, None, "cmd-k", Some("a::Three")).unwrap();
        assert_eq!(
            doc,
            json!([{ "bindings": { "cmd-k": "a::Three" } }, { "bindings": { "cmd-k": "a::Three" } }])
        );
    }

    #[test]
    fn set_writes_a_chord_as_given() {
        let mut doc = json!([]);
        set_binding(&mut doc, Some("Workspace"), "cmd-k cmd-t", Some("a::One")).unwrap();
        // Retrouvé malgré une autre écriture des modificateurs et des espaces en trop.
        set_binding(&mut doc, Some("Workspace"), "cmd-k  Cmd-t", Some("a::Two")).unwrap();
        // Une frappe seule n'est pas le chord : clé distincte.
        set_binding(&mut doc, Some("Workspace"), "cmd-k", Some("a::Three")).unwrap();
        assert_eq!(
            doc,
            json!([{
                "context": "Workspace",
                "bindings": { "cmd-k cmd-t": "a::Two", "cmd-k": "a::Three" }
            }])
        );
    }

    #[test]
    fn null_context_is_global() {
        // Le chargeur lit `"context": null` comme global : l'éditeur aussi.
        let mut doc = json!([
            { "bindings": { "f6": "a::One" } },
            { "context": null, "bindings": { "f6": "a::Two", "cmd-k": "a::Three" } }
        ]);
        // Les deux entrées globales sont mises à jour : celle du null-context gagnait, sinon.
        set_binding(&mut doc, None, "f6", Some("a::New")).unwrap();
        assert_eq!(
            doc,
            json!([
                { "bindings": { "f6": "a::New" } },
                { "context": null, "bindings": { "f6": "a::New", "cmd-k": "a::Three" } }
            ])
        );
        // Une clé absente est ajoutée à la première entrée globale, pas à une entrée à contexte.
        set_binding(&mut doc, None, "cmd-j", Some("a::J")).unwrap();
        assert_eq!(doc[0]["bindings"]["cmd-j"], "a::J");
        assert_eq!(doc.as_array().unwrap().len(), 2);
        // `remove` voit aussi l'entrée null-context.
        assert!(remove_binding(&mut doc, None, "cmd-k", "a::Three").unwrap());
        assert_eq!(doc[1]["bindings"], json!({ "f6": "a::New" }));
        // Et un contexte nommé ne la touche pas.
        assert!(!remove_binding(&mut doc, Some("Workspace"), "f6", "a::New").unwrap());
    }

    #[test]
    fn set_on_a_non_array_is_refused() {
        let mut doc = json!({ "bindings": {} });
        assert!(matches!(
            set_binding(&mut doc, None, "cmd-k", None),
            Err(EditError::Invalid(_))
        ));
        assert_eq!(doc, json!({ "bindings": {} }));
    }

    #[test]
    fn rewrite_keeps_the_key_order_of_untouched_entries() {
        let text = r#"[{"context":"Z","bindings":{"z":"a::Z","a":"a::A","m":"a::M"},"note":1},{"bindings":{"b":"a::B","a":"a::A"}}]"#;
        let mut doc: Value = serde_json::from_str(text).unwrap();
        set_binding(&mut doc, Some("Z"), "a", Some("a::New")).unwrap();
        assert_eq!(
            doc.to_string(),
            text.replacen(r#""a":"a::A""#, r#""a":"a::New""#, 1)
        );
    }

    #[test]
    fn remove_returns_false_when_absent() {
        let mut doc = hand_written();
        assert!(!remove_binding(&mut doc, Some("Workspace"), "cmd-q", "nyris::Quit").unwrap());
        assert!(!remove_binding(&mut doc, Some("Autre"), "cmd-k", "nyris::OpenPalette").unwrap());
        assert_eq!(doc, hand_written());
    }

    #[test]
    fn remove_keeps_the_order_and_the_rest() {
        let text = r#"[{"context":"X","bindings":{"c":"a::C","a":"a::A","b":"a::B"}}]"#;
        let mut doc: Value = serde_json::from_str(text).unwrap();
        assert!(remove_binding(&mut doc, Some("X"), "a", "a::A").unwrap());
        assert_eq!(
            doc.to_string(),
            r#"[{"context":"X","bindings":{"c":"a::C","b":"a::B"}}]"#
        );
    }

    /// La clé d'une autre action n'est jamais retirée ni désactivée ; celle de l'action
    /// (paramètres compris) ou un `null`, si.
    #[test]
    fn remove_and_disable_leave_other_actions_alone() {
        let mut doc = hand_written();
        assert!(!remove_binding(&mut doc, Some("Workspace"), "cmd-j", "nyris::Quit").unwrap());
        disable_binding(&mut doc, Some("Workspace"), "cmd-j", "nyris::Quit").unwrap();
        assert_eq!(doc, hand_written());

        assert!(
            remove_binding(&mut doc, Some("Workspace"), "cmd-k", "nyris::OpenPalette").unwrap()
        );
        disable_binding(&mut doc, Some("Workspace"), "cmd-j", "nyris::OpenSettings").unwrap();
        assert_eq!(doc[1]["bindings"], json!({ "cmd-j": null }));
        // Frappes absentes : un `null` est ajouté pour masquer le défaut.
        disable_binding(&mut doc, None, "cmd-,", "nyris::OpenSettings").unwrap();
        assert_eq!(doc[4]["bindings"]["cmd-,"], Value::Null);
    }

    /// Un contexte écrit autrement (`a&&b`) est le même pour gpui, donc pour l'éditeur.
    #[test]
    fn contexts_compare_as_predicates() {
        let mut doc = json!([{ "context": "Workspace&&!Input", "bindings": { "f6": "a::One" } }]);
        assert!(remove_binding(&mut doc, Some("Workspace && !Input"), "f6", "a::One").unwrap());
        assert_eq!(doc[0]["bindings"], json!({}));
    }

    #[test]
    fn remove_only_touches_the_matching_context() {
        let mut doc = hand_written();
        // `null` : retiré quelle que soit l'action demandée.
        assert!(remove_binding(&mut doc, Some("Editor"), "cmd-k", "nyris::Quit").unwrap());
        let mut expected = hand_written();
        expected[2]["bindings"] = json!({});
        assert_eq!(doc, expected);
    }

    #[test]
    fn read_doc_missing_is_an_empty_array() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            read_doc(&dir.path().join("keybindings.json")).unwrap(),
            json!([])
        );
    }

    #[test]
    fn read_doc_blank_is_an_empty_array() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keybindings.json");
        std::fs::write(&path, " \n").unwrap();
        assert_eq!(read_doc(&path).unwrap(), json!([]));
    }

    /// Un BOM UTF-8 (certains éditeurs en écrivent un) ne rend pas le fichier invalide : le
    /// chargeur (`file::parse`) l'accepte, l'éditeur aussi.
    #[test]
    fn read_doc_strips_a_utf8_bom() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keybindings.json");
        std::fs::write(&path, format!("\u{feff}{}", hand_written())).unwrap();
        assert_eq!(read_doc(&path).unwrap(), hand_written());
        std::fs::write(&path, "\u{feff}").unwrap();
        assert_eq!(read_doc(&path).unwrap(), json!([]));
    }

    #[test]
    fn read_doc_invalid_reports_position() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keybindings.json");
        std::fs::write(&path, "[\n  { \"bindings\": ,}\n]").unwrap();
        let Err(EditError::Invalid(message)) = read_doc(&path) else {
            panic!("JSON invalide attendu");
        };
        assert!(message.starts_with("JSON invalide"), "{message}");
        assert!(message.contains("line 2 column"), "{message}");
    }

    #[test]
    fn write_then_read_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config").join("keybindings.json");
        write_keymap(&path, &hand_written()).unwrap();
        assert_eq!(read_doc(&path).unwrap(), hand_written());
        assert!(std::fs::read_to_string(&path).unwrap().ends_with('\n'));
    }

    #[test]
    fn write_is_atomic() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keybindings.json");
        std::fs::write(&path, "[]").unwrap();
        write_keymap(&path, &hand_written()).unwrap();

        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["keybindings.json"], "fichier temporaire resté");
    }

    #[test]
    fn failed_write_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        // Le `rename` d'un fichier sur un dossier échoue : il faut ranger le temporaire.
        let path = dir.path().join("keybindings.json");
        std::fs::create_dir(&path).unwrap();
        assert!(write_keymap(&path, &json!([])).is_err());

        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["keybindings.json"]);
    }
}
