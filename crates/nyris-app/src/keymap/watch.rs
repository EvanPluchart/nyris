//! `keybindings.json` : application par-dessus les défauts, rechargement à chaud, erreurs en toast.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{AnyWindowHandle, App, Global};
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use notify::Watcher as _;

use super::KeymapBase;
use super::file::{self, KeymapError};

/// Délai laissé aux enregistrements en rafale (éditeur qui écrit puis renomme) avant de relire.
const DEBOUNCE: Duration = Duration::from_millis(100);
/// Erreurs détaillées dans le toast ; les suivantes sont comptées.
const MAX_LISTED: usize = 3;

/// Remplace tout le keymap : copie de base (gpui-kit + défauts Nyris), puis les raccourcis de
/// `text` en dernier, donc prioritaires. `None`, ou un texte blanc (comme dans l'éditeur) = pas de
/// fichier : la base seule. Une entrée invalide est signalée et ignorée, les autres s'appliquent.
///
/// Une erreur qui touche tout le fichier (JSON invalide, racine qui n'est pas un tableau) ne
/// change **rien** : le keymap en place, valide, reste actif (au démarrage : les défauts). Un
/// enregistrement en cours de frappe ne fait ainsi perdre aucun raccourci. Jamais de keymap vide.
///
/// `KeymapBase` doit exister (`install_defaults`) : `clear_key_bindings` vide aussi les raccourcis
/// internes des composants, que seule cette copie permet de remettre.
pub fn apply_user_keymap(text: Option<&str>, cx: &mut App) -> Vec<KeymapError> {
    // BOM d'abord : un BOM seul est un fichier vide, comme pour `edit::read_doc`.
    let text = text.map(|text| text.strip_prefix('\u{feff}').unwrap_or(text));
    let (user, errors) = match text.filter(|text| !text.trim().is_empty()) {
        None => (Vec::new(), Vec::new()),
        Some(text) => {
            let (entries, mut errors) = file::parse(text);
            if errors.iter().any(|e| e.entry.is_none()) {
                return errors;
            }
            let (bindings, build_errors) = file::build(&entries, cx);
            errors.extend(build_errors);
            (bindings, errors)
        }
    };
    let base = cx.global::<KeymapBase>().0.clone();
    cx.clear_key_bindings();
    cx.bind_keys(base);
    cx.bind_keys(user);
    errors
}

/// Dernier contenu du fichier lu et appliqué (`Some(None)` : fichier absent) ; `None` : rien à
/// comparer, le prochain rechargement s'applique toujours.
#[derive(Default)]
struct LastText(Option<Option<String>>);

impl Global for LastText {}

/// Lit `path` et l'applique. Fichier absent : défauts seuls, sans erreur. Fichier illisible
/// (droits, pas de l'UTF-8) : une erreur, le keymap actif reste en place.
pub fn load_keymap(path: &Path, cx: &mut App) -> Vec<KeymapError> {
    load(path, false, cx).unwrap_or_default()
}

/// Comme [`load_keymap`], mais `None` quand le texte n'a pas changé depuis le dernier chargement :
/// les événements de métadonnées (Spotlight, `touch`) ne doivent ni tout réappliquer, ni refaire
/// les menus, ni relancer le toast.
fn reload(path: &Path, cx: &mut App) -> Option<Vec<KeymapError>> {
    load(path, true, cx)
}

fn load(path: &Path, only_if_changed: bool, cx: &mut App) -> Option<Vec<KeymapError>> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => {
            tracing::warn!("{} illisible : {e}", path.display());
            // Rien d'appliqué : le prochain texte lisible doit l'être, même identique au dernier,
            // pour que son chargement remplace le toast de cette erreur.
            cx.default_global::<LastText>().0 = None;
            return Some(vec![KeymapError {
                entry: None,
                keys: None,
                message: format!("fichier illisible : {e}"),
            }]);
        }
    };
    let last = cx.default_global::<LastText>();
    if only_if_changed && last.0.as_ref() == Some(&text) {
        return None;
    }
    last.0 = Some(text.clone());
    let errors = apply_user_keymap(text.as_deref(), cx);
    for e in &errors {
        tracing::warn!("{} : {}", path.display(), describe(e));
    }
    Some(errors)
}

/// Identifie le toast des raccourcis : un nouveau remplace l'ancien au lieu de s'empiler.
struct KeymapToast;

/// Un seul toast d'avertissement dans `window` pour tous les `errors` d'un chargement ; sans
/// erreur, retire celui d'un chargement précédent (le fichier vient d'être corrigé).
pub fn show_errors(errors: &[KeymapError], window: AnyWindowHandle, cx: &mut App) {
    let shown = window.update(cx, |_, window, cx| {
        if errors.is_empty() {
            window.remove_notification::<KeymapToast>(cx);
        } else {
            // Pas d'autohide : on édite le fichier dans un autre logiciel, fenêtre inactive, et le
            // délai de 5 s courrait sans qu'on voie le toast. Le chargement suivant le remplace
            // ou, s'il est propre, le retire.
            let toast = Notification::warning(message(errors))
                .title(title(errors))
                .autohide(false)
                .id::<KeymapToast>();
            window.push_notification(toast, cx);
        }
    });
    if let Err(e) = shown {
        tracing::warn!("erreurs de raccourcis non affichées : {e}");
    }
}

fn title(errors: &[KeymapError]) -> String {
    match errors.len() {
        1 => "keybindings.json : 1 problème".to_owned(),
        n => format!("keybindings.json : {n} problèmes"),
    }
}

fn message(errors: &[KeymapError]) -> String {
    let mut lines: Vec<String> = errors.iter().take(MAX_LISTED).map(describe).collect();
    match errors.len().saturating_sub(MAX_LISTED) {
        0 => {}
        1 => lines.push("… et 1 autre".to_owned()),
        n => lines.push(format!("… et {n} autres")),
    }
    // Une erreur de fichier entier n'applique rien : ce qui était actif le reste.
    lines.push(
        if errors.iter().any(|e| e.entry.is_none()) {
            "Les raccourcis précédents restent actifs."
        } else {
            "Les autres raccourcis restent actifs."
        }
        .to_owned(),
    );
    lines.join("\n")
}

/// « Entrée 3, « cmd-k » : … » ; les numéros comptent à partir de 1, comme l'utilisateur.
fn describe(error: &KeymapError) -> String {
    match (error.entry, &error.keys) {
        (Some(entry), Some(keys)) => {
            format!("Entrée {}, « {keys} » : {}", entry + 1, error.message)
        }
        (Some(entry), None) => format!("Entrée {} : {}", entry + 1, error.message),
        (None, _) => error.message.clone(),
    }
}

/// Surveille le **dossier** de `path` (un éditeur remplace le fichier par renommage : un watcher
/// posé sur le fichier perdrait l'inode) et recharge, anti-rebond de [`DEBOUNCE`], sur le thread
/// UI. Les erreurs vont en toast (voir `menus::toast_window`). Ne charge pas le fichier lui-même :
/// voir [`load_keymap`]. Si la surveillance échoue, le fichier n'est relu qu'au démarrage et après
/// chaque enregistrement de l'éditeur de raccourcis (`reload_and_report`).
///
/// Rend `false` si la surveillance n'a pas pu démarrer : l'appelant prévient alors l'utilisateur
/// avec [`show_watch_off`] une fois sa fenêtre ouverte.
pub fn watch_keymap(path: PathBuf, cx: &mut App) -> bool {
    match start_watching(path, cx) {
        Ok(()) => true,
        Err(e) => {
            tracing::error!("rechargement à chaud de keybindings.json désactivé : {e}");
            false
        }
    }
}

/// Toast d'avertissement quand la surveillance de `keybindings.json` est coupée.
const WATCH_OFF: &str = "Rechargement automatique de keybindings.json indisponible : les modifications faites hors de Nyris demandent un redémarrage.";

/// Identifie le toast de [`WATCH_OFF`] (distinct de celui des erreurs de raccourcis).
struct WatchOffToast;

/// Prévient, dans `window`, que le rechargement automatique est coupé. Sans fermeture automatique :
/// c'est une information unique, à lire.
pub fn show_watch_off(window: AnyWindowHandle, cx: &mut App) {
    let toast = Notification::warning(WATCH_OFF)
        .autohide(false)
        .id::<WatchOffToast>();
    let shown = window.update(cx, |_, window, cx| window.push_notification(toast, cx));
    if let Err(e) = shown {
        tracing::warn!("avertissement de surveillance non affiché : {e}");
    }
}

fn start_watching(path: PathBuf, cx: &mut App) -> notify::Result<()> {
    let (Some(dir), Some(name)) = (
        path.parent().map(Path::to_owned),
        path.file_name().map(ToOwned::to_owned),
    ) else {
        return Err(notify::Error::generic(
            "chemin sans dossier ni nom de fichier",
        ));
    };
    let dir = if dir.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        dir
    };
    // Pas encore de dossier de configuration : le créer pour pouvoir le surveiller.
    std::fs::create_dir_all(&dir)?;

    let (tx, rx) = async_channel::bounded(1);
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        match event {
            // Hors `Access` : lire le fichier ne doit pas relancer un rechargement.
            Ok(event) if concerns(&event, &name) => {
                let _ = tx.try_send(());
            }
            Ok(_) => {}
            Err(e) => tracing::error!("surveillance de keybindings.json : {e}"),
        }
    })?;
    watcher.watch(&dir, notify::RecursiveMode::NonRecursive)?;

    cx.spawn(async move |cx| {
        // Le watcher s'arrête avec la tâche : le garder en vie ici.
        let _watcher = watcher;
        while rx.recv().await.is_ok() {
            cx.background_executor().timer(DEBOUNCE).await;
            // Rafale : un seul rechargement pour tous les événements arrivés pendant l'attente.
            while rx.try_recv().is_ok() {}
            cx.update(|cx| reload_and_report(&path, cx));
        }
    })
    .detach();
    Ok(())
}

/// Relit `path` ; si le texte a changé, l'applique, refait les menus et montre les erreurs en
/// toast. Appelé par le watcher, et par l'éditeur de raccourcis juste après son écriture (sans
/// dépendre du watcher) : le texte déjà appliqué rend l'événement du watcher qui suit sans effet.
pub(crate) fn reload_and_report(path: &Path, cx: &mut App) {
    // Texte inchangé (métadonnées touchées seulement) : rien à refaire.
    let Some(errors) = reload(path, cx) else {
        return;
    };
    // macOS fige les raccourcis des menus à leur pose : sans cela, un raccourci
    // changé ou désactivé (`null`) resterait celui du menu.
    crate::menus::set_menus(cx);
    // Toast dans la fenêtre active (on enregistre peut-être depuis les réglages),
    // retiré des autres : un seul à la fois, et aucun périmé une fois le fichier réparé.
    let target = crate::menus::toast_window(cx);
    for window in cx.windows() {
        // Sans `Root`, retirer ou poser un toast panique.
        if !crate::menus::has_root(window, cx) {
            continue;
        }
        let shown = if Some(window) == target {
            &errors[..]
        } else {
            &[]
        };
        show_errors(shown, window, cx);
    }
}

/// Disposition du clavier changée : copie de base refaite (⌘0–9 suivent la nouvelle), puis le
/// fichier réappliqué même inchangé, menus compris. Sans fichier connu : la base seule.
pub(crate) fn relayout(cx: &mut App) {
    super::rebuild_base(cx);
    match cx.try_global::<super::KeymapPath>().map(|p| p.0.clone()) {
        Some(path) => {
            cx.default_global::<LastText>().0 = None;
            reload_and_report(&path, cx);
        }
        None => {
            apply_user_keymap(None, cx);
        }
    }
}

/// L'événement touche-t-il `name` ? Un rescan (événements perdus) ou un événement sans chemin
/// comptent aussi : un rechargement de trop coûte moins qu'un raccourci resté périmé.
fn concerns(event: &notify::Event, name: &std::ffi::OsStr) -> bool {
    use notify::EventKind::{Any, Create, Modify, Remove};
    let kind = matches!(event.kind, Any | Create(_) | Modify(_) | Remove(_));
    let path = event.paths.is_empty() || event.paths.iter().any(|p| p.file_name() == Some(name));
    event.need_rescan() || (kind && path)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use gpui::{
        AppContext as _, Context, EmptyView, IntoElement, Keystroke, Render, TestAppContext, Window,
    };
    use gpui_kit::component::Root;

    use super::*;
    use crate::keymap::{KeymapBase, app_key, install_defaults};
    use crate::menus::AppSettings;
    use crate::settings::Settings;

    fn setup(cx: &mut App) {
        gpui_kit::init(cx);
        cx.set_global(AppSettings {
            settings: Settings::default(),
            path: None,
        });
        install_defaults(cx);
    }

    /// Actions que `keys` déclenche (la gagnante d'abord), sans contexte de focus.
    fn resolve(cx: &App, keys: &str) -> Vec<String> {
        let stroke = Keystroke::parse_with_os(keys, cx.platform_info().os).unwrap();
        let (bindings, _) = cx
            .key_bindings()
            .borrow()
            .bindings_for_input(&[stroke], &[]);
        bindings
            .iter()
            .map(|b| b.action().name().to_owned())
            .collect()
    }

    fn count_prefix(cx: &App, prefix: &str) -> usize {
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        keymap
            .bindings()
            .filter(|b| b.action().name().starts_with(prefix))
            .count()
    }

    const QUIT_ON_K: &str = r#"[{ "bindings": { "secondary-k": "nyris::Quit" } }]"#;

    /// `json` avec le raccourci de la palette (⌘K, Ctrl+Maj+K hors macOS) à la place de `secondary-k`.
    fn with_app_k(json: &str) -> String {
        json.replace("secondary-k", &app_key("k"))
    }

    #[gpui::test]
    fn reload_keeps_internal_bindings(cx: &mut TestAppContext) {
        cx.update(|cx| {
            setup(cx);
            let internal = count_prefix(cx, "input::");
            assert!(internal > 0, "aucun binding input:: de gpui-kit");
            let total = cx.key_bindings().borrow().bindings().len();

            assert_eq!(
                apply_user_keymap(Some(with_app_k(QUIT_ON_K).as_str()), cx),
                []
            );
            assert_eq!(resolve(cx, &app_key("k"))[0], "nyris::Quit");
            assert_eq!(count_prefix(cx, "input::"), internal);
            assert_eq!(apply_user_keymap(None, cx), []);
            assert_eq!(count_prefix(cx, "input::"), internal);
            // Sans fichier : exactement la base, rien de plus (pas d'accumulation).
            assert_eq!(cx.key_bindings().borrow().bindings().len(), total);
            assert_eq!(total, cx.global::<KeymapBase>().0.len());
        });
    }

    #[gpui::test]
    fn user_binding_wins_over_default(cx: &mut TestAppContext) {
        cx.update(|cx| {
            setup(cx);
            assert_eq!(resolve(cx, &app_key("k")), ["nyris::OpenPalette"]);
            assert_eq!(
                apply_user_keymap(Some(with_app_k(QUIT_ON_K).as_str()), cx),
                []
            );
            assert_eq!(
                resolve(cx, &app_key("k")),
                ["nyris::Quit", "nyris::OpenPalette"]
            );
        });
    }

    #[gpui::test]
    fn null_disables_default(cx: &mut TestAppContext) {
        cx.update(|cx| {
            setup(cx);
            let text = with_app_k(r#"[{ "bindings": { "secondary-k": null } }]"#);
            assert_eq!(apply_user_keymap(Some(text.as_str()), cx), []);
            assert_eq!(resolve(cx, &app_key("k")), [] as [&str; 0]);
            // Les autres frappes de la même action restent liées.
            assert_eq!(resolve(cx, "secondary-shift-p"), ["nyris::OpenPalette"]);
        });
    }

    #[gpui::test]
    fn invalid_file_keeps_defaults(cx: &mut TestAppContext) {
        cx.update(|cx| {
            setup(cx);
            let total = cx.key_bindings().borrow().bindings().len();
            let errors = apply_user_keymap(Some("[{ \"bindings\": "), cx);
            assert_eq!(errors.len(), 1, "{errors:?}");
            assert_eq!(errors[0].entry, None);
            assert_eq!(cx.key_bindings().borrow().bindings().len(), total);
            assert_eq!(resolve(cx, &app_key("k")), ["nyris::OpenPalette"]);
        });
    }

    #[gpui::test]
    fn invalid_entries_are_skipped_valid_ones_apply(cx: &mut TestAppContext) {
        cx.update(|cx| {
            setup(cx);
            let text = with_app_k(
                r#"[
                { "bindings": { "secondary-u": "nyris::Inexistant", "secondary-k": "nyris::Quit" } },
                { "context": "a &&", "bindings": { "secondary-l": "nyris::Quit" } }
            ]"#,
            );
            let errors = apply_user_keymap(Some(text.as_str()), cx);
            assert_eq!(errors.len(), 2, "{errors:?}");
            assert_eq!(resolve(cx, "secondary-u"), [] as [&str; 0]);
            assert_eq!(resolve(cx, &app_key("k"))[0], "nyris::Quit");
            assert_eq!(resolve(cx, &app_key("b")), ["nyris::ToggleSidebar"]);
        });
    }

    #[gpui::test]
    fn missing_file_means_defaults_and_no_error(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keybindings.json");
        cx.update(|cx| {
            setup(cx);
            std::fs::write(&path, with_app_k(QUIT_ON_K)).unwrap();
            assert_eq!(load_keymap(&path, cx), []);
            assert_eq!(resolve(cx, &app_key("k"))[0], "nyris::Quit");
            std::fs::remove_file(&path).unwrap();
            assert_eq!(load_keymap(&path, cx), []);
            assert_eq!(resolve(cx, &app_key("k")), ["nyris::OpenPalette"]);
            // Illisible (ici : un dossier) : une erreur, le keymap actif reste en place.
            std::fs::create_dir(&path).unwrap();
            let errors = load_keymap(&path, cx);
            assert_eq!(errors.len(), 1, "{errors:?}");
            assert_eq!(resolve(cx, &app_key("k")), ["nyris::OpenPalette"]);
        });
    }

    #[test]
    fn toast_text_lists_three_errors_then_counts_the_rest() {
        let error = |entry, keys: Option<&str>, message: &str| KeymapError {
            entry,
            keys: keys.map(str::to_owned),
            message: message.to_owned(),
        };
        let errors = [
            error(Some(0), Some("cmd-j"), "action inconnue : « a::B »"),
            error(Some(2), None, "contexte invalide « a && »"),
            error(Some(1), Some("cmd-z"), "troisième"),
            error(Some(3), Some("cmd-x"), "quatrième"),
            error(Some(4), Some("cmd-y"), "cinquième"),
        ];
        assert_eq!(title(&errors[..1]), "keybindings.json : 1 problème");
        assert_eq!(title(&errors), "keybindings.json : 5 problèmes");
        let text = message(&errors);
        assert_eq!(
            text.lines().collect::<Vec<_>>(),
            [
                "Entrée 1, « cmd-j » : action inconnue : « a::B »",
                "Entrée 3 : contexte invalide « a && »",
                "Entrée 2, « cmd-z » : troisième",
                "… et 2 autres",
                "Les autres raccourcis restent actifs.",
            ]
        );
        assert!(message(&errors[..4]).contains("… et 1 autre\n"));
        assert!(!message(&errors[..3]).contains('…'));
    }

    #[gpui::test]
    fn errors_show_a_single_toast(cx: &mut TestAppContext) {
        cx.update(setup);
        let window = cx.add_window(|window, cx| Root::new(cx.new(|_| EmptyView), window, cx));
        let errors: Vec<_> = (0..6)
            .map(|i| KeymapError {
                entry: Some(i),
                keys: Some(format!("cmd-{i}")),
                message: "action inconnue".into(),
            })
            .collect();
        let toasts = |cx: &mut TestAppContext| {
            window
                .update(cx, |_, window, cx| window.notifications(cx).len())
                .unwrap()
        };
        cx.update(|cx| show_errors(&errors, window.into(), cx));
        assert_eq!(toasts(cx), 1);
        // Un nouveau chargement remplace le toast précédent au lieu de s'empiler.
        cx.update(|cx| show_errors(&errors[..2], window.into(), cx));
        assert_eq!(toasts(cx), 1);
    }

    /// Une erreur qui touche tout le fichier laisse le keymap en place : le texte du toast le dit.
    #[test]
    fn toast_text_for_file_level_error_says_previous_shortcuts_stay() {
        let errors = [KeymapError {
            entry: None,
            keys: None,
            message: "JSON invalide : oups".into(),
        }];
        assert_eq!(
            message(&errors).lines().collect::<Vec<_>>(),
            [
                "JSON invalide : oups",
                "Les raccourcis précédents restent actifs."
            ]
        );
    }

    #[gpui::test]
    fn file_level_error_keeps_the_previous_keymap(cx: &mut TestAppContext) {
        cx.update(|cx| {
            setup(cx);
            // Un utilisateur a lié `secondary-u` et désactivé le défaut `secondary-k`.
            let text = with_app_k(
                r#"[{ "bindings": { "secondary-u": "nyris::Quit", "secondary-k": null } }]"#,
            );
            assert_eq!(apply_user_keymap(Some(text.as_str()), cx), []);
            let total = cx.key_bindings().borrow().bindings().len();

            for broken in ["[{ \"bindings\": ", r#"{ "bindings": {} }"#, "nope"] {
                let errors = apply_user_keymap(Some(broken), cx);
                assert_eq!(errors.len(), 1, "{broken:?} : {errors:?}");
                assert_eq!(errors[0].entry, None);
                assert_eq!(cx.key_bindings().borrow().bindings().len(), total);
                assert_eq!(resolve(cx, "secondary-u")[0], "nyris::Quit");
                assert_eq!(resolve(cx, &app_key("k")), [] as [&str; 0]);
            }
        });
    }

    /// Un fichier vide (ou blanc) est une config vide, comme dans l'éditeur : défauts, sans erreur.
    #[gpui::test]
    fn blank_file_means_defaults_and_no_error(cx: &mut TestAppContext) {
        cx.update(|cx| {
            setup(cx);
            assert_eq!(
                apply_user_keymap(Some(with_app_k(QUIT_ON_K).as_str()), cx),
                []
            );
            assert_eq!(apply_user_keymap(Some(" \n\t"), cx), []);
            assert_eq!(resolve(cx, &app_key("k")), ["nyris::OpenPalette"]);
        });
    }

    /// Un BOM seul (ou suivi de blancs) est un fichier vide, comme dans l'éditeur (`read_doc`).
    #[gpui::test]
    fn bom_only_file_means_defaults_and_no_error(cx: &mut TestAppContext) {
        cx.update(|cx| {
            setup(cx);
            for blank in ["\u{feff}", "\u{feff} \n"] {
                assert_eq!(
                    apply_user_keymap(Some(with_app_k(QUIT_ON_K).as_str()), cx),
                    []
                );
                assert_eq!(apply_user_keymap(Some(blank), cx), [], "{blank:?}");
                assert_eq!(resolve(cx, &app_key("k")), ["nyris::OpenPalette"]);
            }
        });
    }

    /// Le toast ne se retire pas tout seul (on édite dans un autre logiciel, souvent fenêtre
    /// inactive) : il reste jusqu'au prochain chargement, qui le remplace ou le retire.
    #[gpui::test]
    fn toast_stays_until_a_clean_reload(cx: &mut TestAppContext) {
        cx.update(setup);
        let window = cx.add_window(|window, cx| Root::new(cx.new(|_| EmptyView), window, cx));
        let toasts = |cx: &mut TestAppContext| {
            window
                .update(cx, |_, window, cx| window.notifications(cx).len())
                .unwrap()
        };
        let errors = [KeymapError {
            entry: Some(0),
            keys: Some("cmd-j".into()),
            message: "action inconnue".into(),
        }];
        cx.update(|cx| show_errors(&errors, window.into(), cx));
        assert_eq!(toasts(cx), 1);

        // Bien plus que les 5 s de l'autohide par défaut, par paliers : la fenêtre n'est pas active.
        for _ in 0..4 {
            cx.executor().advance_clock(Duration::from_secs(5));
            cx.run_until_parked();
        }
        assert_eq!(toasts(cx), 1, "le toast a disparu tout seul");

        // Chargement propre : le toast est retiré (après sa sortie animée).
        cx.update(|cx| show_errors(&[], window.into(), cx));
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(toasts(cx), 0, "le toast d'un chargement propre reste");
    }

    /// Les événements de métadonnées (Spotlight, `touch`) ne réappliquent rien, ne refont pas les
    /// menus et ne relancent pas le toast : un rechargement ne se fait que si le texte a changé.
    #[gpui::test]
    fn unchanged_text_is_not_reapplied(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keybindings.json");
        cx.update(|cx| {
            setup(cx);
            let version = |cx: &App| cx.key_bindings().borrow().version();
            std::fs::write(&path, with_app_k(QUIT_ON_K)).unwrap();
            // Le chargement du démarrage compte comme dernier texte appliqué.
            assert_eq!(load_keymap(&path, cx), []);
            let applied = version(cx);
            assert!(reload(&path, cx).is_none());
            assert!(version(cx) == applied);

            // Texte changé : appliqué. Un texte invalide l'est aussi, une fois.
            let other = with_app_k(r#"[{ "bindings": { "secondary-k": "nyris::ThemeDark" } }]"#);
            std::fs::write(&path, other).unwrap();
            assert_eq!(reload(&path, cx), Some(vec![]));
            assert_eq!(resolve(cx, &app_key("k"))[0], "nyris::ThemeDark");
            std::fs::write(&path, "nope").unwrap();
            assert_eq!(reload(&path, cx).map(|e| e.len()), Some(1));
            assert!(reload(&path, cx).is_none(), "l'erreur n'est pas remontrée");

            // Fichier supprimé : défauts, une fois.
            std::fs::remove_file(&path).unwrap();
            assert_eq!(reload(&path, cx), Some(vec![]));
            assert_eq!(resolve(cx, &app_key("k")), ["nyris::OpenPalette"]);
            assert!(reload(&path, cx).is_none());

            // Illisible : l'erreur n'est pas mémorisée, donc le même texte, relisible ensuite,
            // est réappliqué (sinon le toast d'erreur de lecture resterait).
            std::fs::write(&path, "nope").unwrap();
            assert_eq!(reload(&path, cx).map(|e| e.len()), Some(1));
            std::fs::remove_file(&path).unwrap();
            std::fs::create_dir(&path).unwrap();
            assert_eq!(reload(&path, cx).map(|e| e.len()), Some(1));
            std::fs::remove_dir(&path).unwrap();
            std::fs::write(&path, "nope").unwrap();
            assert_eq!(reload(&path, cx).map(|e| e.len()), Some(1));
        });
    }

    fn event(kind: notify::EventKind, paths: &[&str]) -> notify::Event {
        paths.iter().fold(notify::Event::new(kind), |event, path| {
            event.add_path(path.into())
        })
    }

    #[test]
    fn concerns_only_touches_to_our_file() {
        use notify::EventKind::{Access, Create, Modify};
        use notify::event::{AccessKind, AccessMode, CreateKind, ModifyKind, RenameMode};
        let name = std::ffi::OsStr::new("keybindings.json");
        let ours = "/cfg/keybindings.json";
        let concerns = |event| concerns(&event, name);

        // Lire le fichier (ouverture, fermeture) ne relance pas un rechargement.
        assert!(!concerns(event(Access(AccessKind::Any), &[ours])));
        assert!(!concerns(event(
            Access(AccessKind::Close(AccessMode::Read)),
            &[ours]
        )));
        // Un autre fichier du même dossier (dont le temporaire d'une écriture atomique).
        assert!(!concerns(event(
            Create(CreateKind::File),
            &["/cfg/settings.json"]
        )));
        assert!(!concerns(event(
            Modify(ModifyKind::Any),
            &["/cfg/.keybindings.json.42.tmp"]
        )));
        // Modification, création, et cible d'un renommage (écriture atomique, `mv` d'un éditeur).
        assert!(concerns(event(Modify(ModifyKind::Any), &[ours])));
        assert!(concerns(event(Create(CreateKind::File), &[ours])));
        let to = Modify(ModifyKind::Name(RenameMode::To));
        assert!(concerns(event(to, &[ours])));
        let both = Modify(ModifyKind::Name(RenameMode::Both));
        assert!(concerns(event(
            both,
            &["/cfg/.keybindings.json.42.tmp", ours]
        )));
        // Événements perdus : on recharge par prudence ; sans chemin aussi.
        let rescan = event(Access(AccessKind::Any), &[]).set_flag(notify::event::Flag::Rescan);
        assert!(concerns(rescan));
        assert!(concerns(event(Modify(ModifyKind::Any), &[])));
    }

    /// Attend jusqu'à 5 s (temps réel : le watcher réveille l'exécuteur depuis son thread).
    async fn wait_for(
        cx: &mut TestAppContext,
        what: &str,
        mut ready: impl FnMut(&mut TestAppContext) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !ready(cx) {
            assert!(Instant::now() < deadline, "délai dépassé : {what}");
            cx.executor().timer(Duration::from_millis(20)).await;
        }
    }

    /// Un utilisateur qui tape dans son éditeur enregistre des états intermédiaires : aucun
    /// plantage, les entrées valides s'appliquent, un seul toast, même quand le fichier se répare.
    #[gpui::test]
    async fn watcher_saves_in_progress_show_one_toast(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keybindings.json");
        cx.update(|cx| {
            setup(cx);
            watch_keymap(path.clone(), cx);
        });
        let window = cx.add_window(|window, cx| Root::new(cx.new(|_| EmptyView), window, cx));
        let first =
            |cx: &mut TestAppContext| cx.update(|cx| resolve(cx, "secondary-u").first().cloned());
        let toast_ids = |cx: &mut TestAppContext| {
            window
                .update(cx, |_, window, cx| {
                    let notes = window.notifications(cx);
                    notes.iter().map(|n| n.entity_id()).collect::<Vec<_>>()
                })
                .unwrap()
        };
        let toasts = |cx: &mut TestAppContext| toast_ids(cx).len();

        // Trois erreurs d'entrée (dont une de bloc) et une entrée valide.
        let partial = r#"[
            { "bindings": { "secondary-u": "nyris::Quit", "secondary-x": "nyris::Inexistant" } },
            { "context": "a &&", "bindings": { "secondary-y": "nyris::Quit", "secondary-z": "nyris::Quit" } },
            42
        ]"#;
        std::fs::write(&path, partial).unwrap();
        wait_for(cx, "entrées valides", |cx| {
            first(cx).as_deref() == Some("nyris::Quit")
        })
        .await;
        assert_eq!(toasts(cx), 1);

        // JSON coupé en pleine frappe : le keymap précédent reste en place (ici `secondary-u`
        // appliqué par l'enregistrement d'avant), toujours un seul toast, remplacé.
        let before = toast_ids(cx);
        std::fs::write(&path, "[{ \"bindings\": { \"secondary-u\": ").unwrap();
        wait_for(cx, "JSON invalide", |cx| toast_ids(cx) != before).await;
        assert_eq!(toasts(cx), 1);
        assert_eq!(first(cx).as_deref(), Some("nyris::Quit"));
        assert_eq!(
            cx.update(|cx| resolve(cx, &app_key("k"))),
            ["nyris::OpenPalette"]
        );

        // Le fichier se répare : appliqué normalement.
        let fixed = r#"[{ "bindings": { "secondary-u": "nyris::ThemeDark" } }]"#;
        std::fs::write(&path, fixed).unwrap();
        wait_for(cx, "réparation", |cx| {
            first(cx).as_deref() == Some("nyris::ThemeDark")
        })
        .await;
    }

    /// Deux fenêtres : le toast va dans l'active (on enregistre peut-être depuis les réglages)
    /// et quitte l'autre ; un fichier réparé le retire partout.
    #[gpui::test]
    async fn watcher_toast_follows_active_window(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keybindings.json");
        cx.update(|cx| {
            setup(cx);
            watch_keymap(path.clone(), cx);
        });
        let main = cx.add_window(|window, cx| Root::new(cx.new(|_| EmptyView), window, cx));
        let other = cx.add_window(|window, cx| Root::new(cx.new(|_| EmptyView), window, cx));
        cx.update(|cx| cx.set_global(crate::menus::MainWindow(main.into())));
        let counts = |cx: &mut TestAppContext| {
            [main, other].map(|w| {
                w.update(cx, |_, window, cx| window.notifications(cx).len())
                    .unwrap()
            })
        };

        other
            .update(cx, |_, window, _| window.activate_window())
            .unwrap();
        std::fs::write(
            &path,
            r#"[{ "bindings": { "secondary-u": "nyris::Inexistant" } }]"#,
        )
        .unwrap();
        wait_for(cx, "toast dans l'active", |cx| counts(cx) == [0, 1]).await;

        main.update(cx, |_, window, _| window.activate_window())
            .unwrap();
        std::fs::write(
            &path,
            r#"[{ "bindings": { "secondary-y": "nyris::Inexistant" } }]"#,
        )
        .unwrap();
        wait_for(cx, "toast déplacé", |cx| counts(cx) == [1, 0]).await;

        std::fs::write(&path, "[]").unwrap();
        wait_for(cx, "toast retiré", |cx| counts(cx) == [0, 0]).await;
    }

    /// Disposition du clavier changée : la base est refaite à l'identique (composants, défauts de
    /// chaque OS lié) et le fichier réappliqué, même inchangé.
    #[gpui::test]
    fn relayout_reinstalls_base_and_user_file(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keybindings.json");
        std::fs::write(&path, with_app_k(QUIT_ON_K)).unwrap();
        cx.update(|cx| {
            setup(cx);
            crate::keymap::install_defaults_for(crate::keymap::Os::Linux, cx);
            cx.set_global(crate::keymap::KeymapPath(path.clone()));
            assert_eq!(load_keymap(&path, cx), []);
            let base = cx.global::<KeymapBase>().0.len();
            let total = cx.key_bindings().borrow().bindings().len();
            let internal = count_prefix(cx, "input::");
            relayout(cx);
            assert_eq!(cx.global::<KeymapBase>().0.len(), base);
            assert_eq!(cx.key_bindings().borrow().bindings().len(), total);
            assert_eq!(
                resolve(cx, &app_key("k"))[0],
                "nyris::Quit",
                "fichier gardé"
            );
            assert_eq!(count_prefix(cx, "input::"), internal, "composants gardés");
            assert!(
                resolve(cx, "ctrl-shift-t").contains(&"nyris::NewTerminal".to_owned()),
                "défauts Linux gardés"
            );
        });
    }

    /// Une fenêtre sans `Root` (un toast y paniquerait) est laissée de côté, même active : le
    /// toast va dans la fenêtre qui en a une, et rien ne plante.
    #[gpui::test]
    fn reload_and_report_skips_windows_without_root(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keybindings.json");
        cx.update(setup);
        let main = cx.add_window(|window, cx| Root::new(cx.new(|_| EmptyView), window, cx));
        let plain = cx.add_window(|_, _| EmptyView);
        cx.update(|cx| cx.set_global(crate::menus::MainWindow(plain.into())));
        plain
            .update(cx, |_, window, _| window.activate_window())
            .unwrap();

        std::fs::write(
            &path,
            r#"[{ "bindings": { "secondary-u": "nyris::Inexistant" } }]"#,
        )
        .unwrap();
        cx.update(|cx| reload_and_report(&path, cx));
        let toasts = main
            .update(cx, |_, window, cx| window.notifications(cx).len())
            .unwrap();
        assert_eq!(toasts, 1);
    }

    /// Les fenêtres se redessinent après un rechargement : leurs indications de raccourcis
    /// (barre de titre, état vide) lisent le keymap à chaque image.
    #[gpui::test]
    fn reload_and_report_redraws_windows(cx: &mut TestAppContext) {
        struct Counter(Rc<Cell<usize>>);
        impl Render for Counter {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                self.0.set(self.0.get() + 1);
                gpui::div()
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keybindings.json");
        cx.update(setup);
        let renders = Rc::new(Cell::new(0));
        let counter = renders.clone();
        cx.add_window(|window, cx| Root::new(cx.new(|_| Counter(counter)), window, cx));
        cx.run_until_parked();
        let before = renders.get();

        std::fs::write(&path, with_app_k(QUIT_ON_K)).unwrap();
        cx.update(|cx| reload_and_report(&path, cx));
        cx.run_until_parked();
        assert!(renders.get() > before, "fenêtre non redessinée");
    }

    /// Surveillance impossible (ici : le « dossier » est un fichier) : `watch_keymap` le dit, et
    /// le toast prévient une fois que le rechargement automatique est coupé.
    #[gpui::test]
    fn failed_watch_is_reported_with_a_toast(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("fichier");
        std::fs::write(&blocker, "").unwrap();
        cx.update(setup);
        let ok = dir.path().join("keybindings.json");
        assert!(cx.update(|cx| watch_keymap(ok, cx)));
        assert!(!cx.update(|cx| watch_keymap(blocker.join("keybindings.json"), cx)));

        let window = cx.add_window(|window, cx| Root::new(cx.new(|_| EmptyView), window, cx));
        cx.update(|cx| show_watch_off(window.into(), cx));
        let toasts = window
            .update(cx, |_, window, cx| window.notifications(cx).len())
            .unwrap();
        assert_eq!(toasts, 1);
        assert!(WATCH_OFF.starts_with("Rechargement automatique de keybindings.json indisponible"));
    }

    #[gpui::test]
    async fn watcher_reloads_on_replace(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keybindings.json");
        cx.update(|cx| {
            setup(cx);
            watch_keymap(path.clone(), cx);
        });
        let first =
            |cx: &mut TestAppContext| cx.update(|cx| resolve(cx, "secondary-u").first().cloned());

        std::fs::write(
            &path,
            r#"[{ "bindings": { "secondary-u": "nyris::Quit" } }]"#,
        )
        .unwrap();
        wait_for(cx, "création", |cx| {
            first(cx).as_deref() == Some("nyris::Quit")
        })
        .await;
        // macOS fige le raccourci affiché (et actif) d'un menu quand on le pose : il faut le refaire.
        let menus = cx.update(|cx| cx.get_menus()).unwrap();
        assert!(
            !menus.is_empty(),
            "menus non reconstruits après rechargement"
        );

        // Un éditeur remplace le fichier par renommage : le dossier est surveillé, pas le fichier.
        let next = br#"[{ "bindings": { "secondary-u": "nyris::ThemeDark" } }]"#;
        crate::settings::write_atomic(&path, next).unwrap();
        wait_for(cx, "remplacement", |cx| {
            first(cx).as_deref() == Some("nyris::ThemeDark")
        })
        .await;

        // Suppression : retour aux défauts, sans erreur ; recréation : de nouveau appliqué.
        std::fs::remove_file(&path).unwrap();
        wait_for(cx, "suppression", |cx| first(cx).is_none()).await;
        std::fs::write(
            &path,
            r#"[{ "bindings": { "secondary-u": "nyris::Quit" } }]"#,
        )
        .unwrap();
        wait_for(cx, "recréation", |cx| {
            first(cx).as_deref() == Some("nyris::Quit")
        })
        .await;
    }
}
