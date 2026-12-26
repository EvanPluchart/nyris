//! Section « Raccourcis » : chaque commande du registre avec ses raccourcis effectifs, recherche,
//! capture d'un nouveau raccourci. L'éditeur réécrit `keybindings.json` puis le recharge par la
//! fonction du rechargement à chaud (`reload_and_report`) : une seule voie d'application, sans
//! dépendre du watcher.

use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, IntoElement, KeyBinding, Keystroke,
    OperatingSystem, Render, Role, Subscription, Task, Window, div, prelude::*, px, size,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, VirtualListScrollHandle, h_flex, v_flex,
    v_virtual_list,
};
use serde_json::Value;

use super::open_keymap_file;
use crate::commands::{
    commands, diff_commands, jump_commands, sidebar_commands, source_control_commands,
    status_bar_commands, tab_bar_commands,
};
use crate::keymap::conflicts::{BindingRef, Source, conflicts, normalize_keys};
use crate::keymap::edit::{
    EditError, disable_binding, read_doc, remove_binding, set_binding, write_keymap,
};
use crate::keymap::{KeymapBase, KeymapPath, Os, key_label, reload_and_report};
use crate::palette::fuzzy::score;
use nyris_ui::zoom::scaled;

// Hauteurs et colonnes à 100 % : peintes au zoom de l'interface (`scaled`), le texte qu'elles
// tiennent étant en rem.
const ROW_H: f32 = 36.;
/// Panneau de capture sous la ligne : état annoncé, puis les boutons.
const CAPTURE_H: f32 = 72.;
/// Colonnes fixes ; la commande prend le reste.
const SHORTCUT_W: f32 = 110.;
const CONTEXT_W: f32 = 72.;
const SOURCE_W: f32 = 52.;
const ACTIONS_W: f32 = 190.;
/// Une ligne de conflit.
const CONFLICT_H: f32 = 20.;
/// Attente d'une seconde frappe, comme gpui pour un chord ; ensuite la frappe seule est finie.
const CHORD_WAIT: Duration = Duration::from_secs(1);

/// Une commande et l'un de ses raccourcis effectifs, ou aucun.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    action: &'static str,
    label: &'static str,
    category: &'static str,
    /// Une frappe par élément, écrite comme gpui (`cmd-k`) ; vide : sans raccourci.
    keys: Vec<String>,
    /// La même chose pour l'œil (`⌘K`).
    display: Vec<String>,
    context: Option<String>,
    /// `None` : sans raccourci.
    source: Option<Source>,
}

impl Row {
    fn keys_text(&self) -> String {
        self.keys.join(" ")
    }

    fn display_text(&self) -> String {
        self.display.join(" ")
    }
}

struct Capture {
    /// La ligne modifiée, copiée : un rechargement peut renuméroter les lignes pendant la capture.
    row: Row,
    keystrokes: Vec<Keystroke>,
    /// Saisie en cours : toutes les frappes de la fenêtre sont prises. Fausse une fois la frappe
    /// finie (deux frappes, ou une seule suivie de [`CHORD_WAIT`] sans rien) : seule Échap est
    /// encore interceptée, pour fermer le panneau.
    recording: bool,
    _intercept: Subscription,
    /// Attente de la seconde frappe.
    chord_wait: Task<()>,
}

pub struct KeybindingsEditor {
    search: Entity<InputState>,
    query: String,
    capture: Option<Capture>,
    /// Échec du dernier enregistrement (fichier invalide, écriture), affiché en tête.
    error: Option<String>,
    validate_focus: FocusHandle,
    cancel_focus: FocusHandle,
    scroll: VirtualListScrollHandle,
    _search: Subscription,
}

impl KeybindingsEditor {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Rechercher une commande ou un raccourci")
        });
        let _search = cx.subscribe_in(&search, window, |editor, search, event, _, cx| {
            if let InputEvent::Change = event {
                editor.query = search.read(cx).value().to_string();
                cx.notify();
            }
        });
        Self {
            search,
            query: String::new(),
            capture: None,
            error: None,
            validate_focus: cx.focus_handle(),
            cancel_focus: cx.focus_handle(),
            scroll: VirtualListScrollHandle::new(),
            _search,
        }
    }

    pub fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |search, cx| search.focus(window, cx));
    }

    /// « Modifier » : toutes les frappes de cette fenêtre sont capturées (⌘Q et Entrée comprises)
    /// et ne déclenchent rien, jusqu'à deux frappes, une seule suivie d'une pause, ou Échap.
    fn start_capture(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        let editor = cx.weak_entity();
        let window_id = window.window_handle().window_id();
        // L'interception vaut pour toute l'app : la fenêtre principale garde ses frappes.
        let intercept = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle().window_id() != window_id {
                return;
            }
            let Ok(Some(recording)) =
                editor.read_with(cx, |editor, _| editor.capture.as_ref().map(|c| c.recording))
            else {
                return;
            };
            // Saisie finie : les frappes reprennent leur cours, sauf Échap qui ferme le panneau.
            if !recording && event.keystroke.key != "escape" {
                return;
            }
            cx.stop_propagation();
            let keystroke = event.keystroke.clone();
            editor
                .update(cx, |editor, cx| editor.record(keystroke, window, cx))
                .ok();
        });
        self.capture = Some(Capture {
            row,
            keystrokes: Vec::new(),
            recording: true,
            _intercept: intercept,
            chord_wait: Task::ready(()),
        });
        self.error = None;
        cx.notify();
    }

    fn record(&mut self, keystroke: Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        // Échap, avec ou sans modificateur, annule la capture et n'est jamais liée.
        if keystroke.key == "escape" {
            self.close_capture(window, cx);
            return;
        }
        let Some(capture) = &mut self.capture else {
            return;
        };
        // gpui envoie aussi un modificateur relâché seul (`platform`…) : ce n'est pas une frappe.
        if !capture.recording || (keystroke.is_modifier_key() && !keystroke.modifiers.modified()) {
            return;
        }
        capture.keystrokes.push(keystroke);
        // La capture s'arrête seule, et rend le clavier (Tab, Entrée) pour atteindre « Valider » :
        // après deux frappes, ou après une seule et une pause.
        if capture.keystrokes.len() == 2 {
            self.stop_recording(window, cx);
        } else {
            capture.chord_wait = cx.spawn_in(window, async move |editor, cx| {
                cx.background_executor().timer(CHORD_WAIT).await;
                editor
                    .update_in(cx, |editor, window, cx| {
                        let single = editor
                            .capture
                            .as_ref()
                            .is_some_and(|c| c.recording && c.keystrokes.len() == 1);
                        if single {
                            editor.stop_recording(window, cx);
                            cx.notify();
                        }
                    })
                    .ok();
            });
        }
        cx.notify();
    }

    /// Fin de la frappe : le clavier reprend son cours, le focus passe sur « Valider », ou sur
    /// « Annuler » en cas de conflit (on ne confirme pas un conflit d'un Entrée machinal).
    fn stop_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(capture) = &mut self.capture {
            capture.recording = false;
        }
        let conflicted = !self.capture_conflicts(&rows(cx), cx).is_empty();
        let target = if conflicted {
            &self.cancel_focus
        } else {
            &self.validate_focus
        };
        window.focus(target, cx);
    }

    /// Ferme le panneau sans rien changer (changement de section).
    pub(super) fn cancel(&mut self, cx: &mut Context<Self>) {
        self.capture = None;
        cx.notify();
    }

    /// Ferme le panneau (Annuler, Échap, enregistré) : ses boutons quittent l'arbre, le focus
    /// revient à la recherche.
    fn close_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.capture = None;
        self.focus_search(window, cx);
        cx.notify();
    }

    /// « Effacer » : on recommence la frappe.
    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(capture) = self.capture.take() {
            self.start_capture(capture.row, window, cx);
        }
    }

    /// « Valider » : donne les frappes capturées à la commande. L'ancien raccourci de la ligne
    /// est retiré (perso) ou désactivé par `null` (défaut, sinon il marcherait encore).
    fn validate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(capture) = &self.capture else {
            return;
        };
        let os = cx.platform_info().os;
        let mut keys = Vec::new();
        for keystroke in &capture.keystrokes {
            // Jamais `Keystroke::parse` sur une frappe capturée : il panique.
            let text = keystroke.unparse(os);
            if Keystroke::parse_with_os(&text, os).is_err() {
                self.error = Some(format!(
                    "Frappe « {text} » non reconnue : rien n'a été enregistré."
                ));
                cx.notify();
                return;
            }
            keys.push(text);
        }
        if keys.is_empty() {
            return;
        }
        // `SidebarEdit`/`SidebarMenu` neutralisent les touches de liste, pas les caractères : une
        // ligne `sidebar::` ou du contexte `Sidebar` (F2 « Renommer ») refuse une touche imprimable
        // seule, ou en tête d'un accord (« j k » ; « ctrl-k j » passe).
        let first = &capture.keystrokes[0];
        let m = first.modifiers;
        let sidebar = capture.row.action.starts_with("sidebar::")
            || capture.row.context.as_deref() == Some("Sidebar");
        if sidebar
            && first.key.chars().count() == 1
            && !(m.control || m.alt || m.platform || m.function)
        {
            self.error = Some(
                "Une touche seule taperait dans le champ de renommage : ajoutez un modificateur"
                    .to_owned(),
            );
            cx.notify();
            return;
        }
        let new_keys = keys.join(" ");
        let row = capture.row.clone();
        let saved = self.edit(cx, |doc| {
            let context = row.context.as_deref();
            set_binding(doc, context, &new_keys, Some(row.action))?;
            let old_keys = row.keys_text();
            let same = normalize_keys(&old_keys, Os::current())
                == normalize_keys(&new_keys, Os::current());
            if !row.keys.is_empty() && !same {
                match row.source {
                    Some(Source::User) => {
                        if !remove_binding(doc, context, &old_keys, row.action)? {
                            return Err(not_found(&row));
                        }
                    }
                    // Une clé d'une autre action sur ces frappes masque déjà le défaut : gardée.
                    _ => disable_binding(doc, context, &old_keys, row.action)?,
                }
            }
            Ok(())
        });
        if saved {
            self.close_capture(window, cx);
        }
        cx.notify();
    }

    /// « Rétablir le défaut » : retire ce raccourci perso et les `null` qui masquent les défauts
    /// de la commande (posés par « Modifier » sur une ligne par défaut).
    fn reset(&mut self, row: Row, cx: &mut Context<Self>) {
        let hidden = hidden_defaults(row.action, cx);
        self.edit(cx, |doc| {
            if !remove_binding(doc, row.context.as_deref(), &row.keys_text(), row.action)? {
                return Err(not_found(&row));
            }
            for (keys, context) in &hidden {
                if !remove_binding(doc, context.as_deref(), keys, row.action)? {
                    return Err(EditError::NotFound(format!(
                        "Le défaut « {keys} » de « {} » est masqué autrement que par null dans keybindings.json : rien n'a été enregistré.",
                        row.label
                    )));
                }
            }
            Ok(())
        });
        cx.notify();
    }

    /// Relit `keybindings.json`, applique `change` et réécrit (atomique). Fichier invalide ou
    /// illisible : rien n'est écrit, l'erreur s'affiche. `true` si c'est enregistré, et alors le
    /// nouveau texte est appliqué tout de suite : l'éditeur ne dépend pas du rechargement à chaud.
    fn edit(
        &mut self,
        cx: &mut App,
        change: impl FnOnce(&mut Value) -> Result<(), EditError>,
    ) -> bool {
        let Some(path) = cx.try_global::<KeymapPath>().map(|p| p.0.clone()) else {
            return false;
        };
        let written = read_doc(&path).and_then(|mut doc| {
            change(&mut doc)?;
            write_keymap(&path, &doc).map_err(EditError::Io)
        });
        self.error = match written {
            Ok(()) => None,
            Err(EditError::Invalid(reason)) => Some(format!(
                "keybindings.json est invalide ({reason}). Corrige-le d'abord : rien n'a été enregistré."
            )),
            Err(EditError::NotFound(message)) => Some(message),
            Err(EditError::Io(e)) => {
                Some(format!("keybindings.json n'a pas pu être enregistré : {e}"))
            }
        };
        if self.error.is_none() {
            // Différé : on est dans la mise à jour de la fenêtre Réglages, et le rechargement peut
            // toucher à toutes les fenêtres (menus, toasts). Le texte déjà appliqué rend
            // l'événement du watcher qui suit sans effet.
            cx.defer(move |cx| reload_and_report(&path, cx));
        }
        self.error.is_none()
    }

    /// Raccourcis des autres commandes que gêneraient les frappes capturées : « libellé (⌘K) ».
    fn capture_conflicts(&self, rows: &[Row], cx: &App) -> Vec<String> {
        let Some(capture) = &self.capture else {
            return Vec::new();
        };
        if capture.keystrokes.is_empty() {
            return Vec::new();
        }
        let os = cx.platform_info().os;
        let keys: Vec<String> = capture.keystrokes.iter().map(|k| k.unparse(os)).collect();
        let candidate = BindingRef {
            keys: normalize_keys(&keys.join(" "), Os::current()),
            context: capture.row.context.clone(),
            action: capture.row.action.to_owned(),
            source: Source::User,
        };
        let all: Vec<(BindingRef, &Row)> = rows
            .iter()
            .filter(|row| !row.keys.is_empty())
            .map(|row| {
                let binding = BindingRef {
                    keys: normalize_keys(&row.keys_text(), Os::current()),
                    context: row.context.clone(),
                    action: row.action.to_owned(),
                    source: row.source.unwrap_or(Source::Default),
                };
                (binding, row)
            })
            .collect();
        let refs: Vec<BindingRef> = all.iter().map(|(b, _)| b.clone()).collect();
        let hits = conflicts(&candidate, &refs);
        all.iter()
            .filter(|(b, _)| hits.contains(b))
            .map(|(_, row)| format!("« {} » ({})", row.label, row.display_text()))
            .collect()
    }

    fn render_row(
        &self,
        ix: usize,
        row: &Row,
        conflicts: &[String],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let shortcut = if row.keys.is_empty() {
            "Aucun raccourci".to_owned()
        } else {
            row.display_text()
        };
        let source = match row.source {
            Some(Source::Default) => "Défaut",
            Some(Source::User) => "Perso",
            None => "",
        };
        let capture = self.capture.as_ref().filter(|c| c.row == *row);
        let label = row.label;
        v_flex()
            .id(("binding-row", ix))
            .role(Role::Row)
            .aria_label(format!("{label}, {shortcut}"))
            .w_full()
            .px_4()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .h(scaled(ROW_H, cx) - px(1.))
                    .gap_3()
                    .text_sm()
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .child(
                        div()
                            .w(scaled(SHORTCUT_W, cx))
                            .truncate()
                            .when(row.keys.is_empty(), |d| d.text_color(muted))
                            .child(shortcut),
                    )
                    .child(
                        div()
                            .w(scaled(CONTEXT_W, cx))
                            .truncate()
                            .text_color(muted)
                            .child(row.context.clone().unwrap_or_else(|| "Partout".into())),
                    )
                    .child(
                        div()
                            .w(scaled(SOURCE_W, cx))
                            .text_color(muted)
                            .child(source),
                    )
                    .child(
                        h_flex()
                            .w(scaled(ACTIONS_W, cx))
                            .justify_end()
                            .gap_1()
                            .when(row.source == Some(Source::User), |actions| {
                                let reset_row = row.clone();
                                actions.child(
                                    Button::new(("reset", ix))
                                        .label("Rétablir le défaut")
                                        .accessibility_label(format!(
                                            "Rétablir le raccourci par défaut de « {label} »"
                                        ))
                                        .ghost()
                                        .xsmall()
                                        .on_click(cx.listener(move |editor, _, _, cx| {
                                            editor.reset(reset_row.clone(), cx)
                                        })),
                                )
                            })
                            .child({
                                let edit_row = row.clone();
                                Button::new(("edit", ix))
                                    .label("Modifier")
                                    .accessibility_label(format!(
                                        "Modifier le raccourci de « {label} »"
                                    ))
                                    .ghost()
                                    .xsmall()
                                    .on_click(cx.listener(move |editor, _, window, cx| {
                                        editor.start_capture(edit_row.clone(), window, cx)
                                    }))
                            }),
                    ),
            )
            .when_some(capture, |row_el, capture| {
                row_el.child(self.render_capture(capture, conflicts, cx))
            })
    }

    fn render_capture(
        &self,
        capture: &Capture,
        conflicts: &[String],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let os = cx.platform_info().os;
        let typed: Vec<String> = capture
            .keystrokes
            .iter()
            .map(|k| key_label(k.display(os), &k.key, os))
            .collect();
        let status = capture_status(&typed, capture.recording, conflicts);
        let has_conflicts = !conflicts.is_empty();
        v_flex()
            .h(scaled(CAPTURE_H + CONFLICT_H * conflicts.len() as f32, cx))
            .pl_4()
            .gap_1()
            .text_sm()
            .child(
                // Conflits compris : un lecteur d'écran les entend avant de confirmer.
                LiveRegion::new("capture-status", status)
                    .h(scaled(24. + CONFLICT_H * conflicts.len() as f32, cx))
                    .flex()
                    .items_center()
                    .when(has_conflicts, |region| region.text_color(cx.theme().danger)),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("capture-validate")
                            .label(validate_label(has_conflicts))
                            .accessibility_label(validate_label(has_conflicts))
                            .primary()
                            .small()
                            .track_focus(&self.validate_focus)
                            .disabled(typed.is_empty())
                            .on_click(
                                cx.listener(|editor, _, window, cx| editor.validate(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("capture-cancel")
                            .label("Annuler")
                            .accessibility_label("Annuler la modification du raccourci")
                            .ghost()
                            .small()
                            .track_focus(&self.cancel_focus)
                            .on_click(cx.listener(|editor, _, window, cx| {
                                editor.close_capture(window, cx)
                            })),
                    )
                    .child(
                        Button::new("capture-clear")
                            .label("Effacer")
                            .accessibility_label("Effacer les frappes et recommencer")
                            .ghost()
                            .small()
                            .on_click(
                                cx.listener(|editor, _, window, cx| editor.clear(window, cx)),
                            ),
                    ),
            )
    }
}

impl Render for KeybindingsEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let all = rows(cx);
        let conflicts = self.capture_conflicts(&all, cx);
        let os = Os::current();
        let visible: Vec<Row> = all
            .into_iter()
            .filter(|row| {
                // La ligne en capture reste visible quoi qu'on cherche.
                self.capture.as_ref().is_some_and(|c| c.row == *row)
                    || search_matches(
                        &self.query,
                        row.label,
                        row.category,
                        &row.keys_text(),
                        &row.display_text(),
                        os,
                    )
            })
            .collect();
        let sizes: Rc<Vec<_>> = Rc::new(
            visible
                .iter()
                .map(|row| {
                    let capturing = self.capture.as_ref().is_some_and(|c| c.row == *row);
                    let extra = if capturing {
                        CAPTURE_H + CONFLICT_H * conflicts.len() as f32
                    } else {
                        0.
                    };
                    size(px(1.), scaled(ROW_H + extra, cx))
                })
                .collect(),
        );
        let muted = cx.theme().muted_foreground;
        let empty = visible.is_empty();

        v_flex()
            .size_full()
            .child(
                v_flex()
                    .p_4()
                    .gap_3()
                    .child(
                        h_flex()
                            .justify_between()
                            .child(div().text_lg().child("Raccourcis"))
                            .child(
                                Button::new("open-keymap-file")
                                    .label("Ouvrir keybindings.json")
                                    .accessibility_label(
                                        "Ouvrir keybindings.json dans l'éditeur du système",
                                    )
                                    .outline()
                                    .small()
                                    .on_click(|_, _, cx| open_keymap_file(cx)),
                            ),
                    )
                    .child(Input::new(&self.search).aria_label("Rechercher un raccourci"))
                    .when_some(self.error.clone(), |header, error| {
                        header.child(
                            h_flex()
                                .gap_2()
                                .text_sm()
                                .text_color(cx.theme().danger)
                                .child(
                                    LiveRegion::new("keymap-error", error)
                                        .assertive()
                                        .flex_1()
                                        .min_w_0(),
                                )
                                .child(
                                    Button::new("error-open-file")
                                        .label("Ouvrir le fichier")
                                        .accessibility_label(
                                            "Ouvrir keybindings.json pour le corriger",
                                        )
                                        .outline()
                                        .small()
                                        .on_click(|_, _, cx| open_keymap_file(cx)),
                                ),
                        )
                    }),
            )
            .child(
                h_flex()
                    .px_4()
                    .h(scaled(28., cx))
                    .gap_3()
                    .text_xs()
                    .text_color(muted)
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(div().px_4().flex_1().child("Commande"))
                    .child(div().w(scaled(SHORTCUT_W, cx)).child("Raccourci"))
                    .child(div().w(scaled(CONTEXT_W, cx)).child("Contexte"))
                    .child(div().w(scaled(SOURCE_W, cx)).child("Source"))
                    // 16 px : la barre de défilement de la liste, fixe.
                    .child(div().w(scaled(ACTIONS_W, cx) + px(16.))),
            )
            .child(
                div()
                    .id("keybindings-table")
                    .role(Role::Table)
                    .aria_label("Raccourcis des commandes")
                    .flex_1()
                    .min_h_0()
                    .when(empty, |table| {
                        table.child(
                            div()
                                .p_4()
                                .text_sm()
                                .text_color(muted)
                                .child("Aucune commande ne correspond à la recherche."),
                        )
                    })
                    .when(!empty, |table| {
                        table.child(
                            v_virtual_list(
                                cx.entity(),
                                "keybindings-rows",
                                sizes,
                                move |editor, range, _, cx| {
                                    range
                                        .map(|ix| {
                                            editor
                                                .render_row(ix, &visible[ix], &conflicts, cx)
                                                .into_any_element()
                                        })
                                        .collect::<Vec<_>>()
                                },
                            )
                            .track_scroll(&self.scroll)
                            .size_full(),
                        )
                    }),
            )
    }
}

/// Texte annoncé du panneau de capture : l'état de la saisie, puis un conflit par ligne.
fn capture_status(typed: &[String], recording: bool, conflicts: &[String]) -> String {
    let mut status = match (recording, typed.len()) {
        (true, 0) => "En attente d'une frappe… (Échap pour annuler)".to_owned(),
        (true, _) => format!("« {} », en attente d'une seconde frappe…", typed.join(" ")),
        (false, _) => format!("Nouveau raccourci : « {} »", typed.join(" ")),
    };
    for conflict in conflicts {
        status.push_str(&format!("\nConflit : déjà utilisé par {conflict}"));
    }
    status
}

/// Libellé, visible et accessible, du bouton qui enregistre.
fn validate_label(conflicted: bool) -> &'static str {
    if conflicted {
        "Enregistrer quand même"
    } else {
        "Valider"
    }
}

/// Le raccourci perso de `row` n'est pas dans le fichier tel que l'éditeur l'y cherche.
fn not_found(row: &Row) -> EditError {
    EditError::NotFound(format!(
        "« {} » de « {} » introuvable dans keybindings.json (écrit autrement ?) : rien n'a été enregistré.",
        row.keys_text(),
        row.label
    ))
}

/// Signature d'un binding pour reconnaître un défaut : frappes, contexte, action.
type Signature = (Vec<String>, Option<String>, String);

fn signature(binding: &KeyBinding, os: OperatingSystem) -> Signature {
    (
        binding.keystrokes().iter().map(|k| k.unparse(os)).collect(),
        binding.predicate().map(|p| p.to_string()),
        binding.action().name().to_owned(),
    )
}

/// Une ligne par commande du registre et par raccourci effectif (non désactivé par `null`) ;
/// une ligne « sans raccourci » pour les commandes qui n'en ont pas.
fn rows(cx: &App) -> Vec<Row> {
    let os = cx.platform_info().os;
    let defaults: HashSet<Signature> = cx
        .try_global::<KeymapBase>()
        .map(|base| base.0.iter().map(|b| signature(b, os)).collect())
        .unwrap_or_default();
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    let mut rows = Vec::new();
    for command in commands()
        .into_iter()
        .chain(sidebar_commands())
        .chain(source_control_commands())
        .chain(diff_commands())
        .chain(tab_bar_commands())
        .chain(jump_commands())
        .chain(status_bar_commands())
    {
        let first = rows.len();
        for binding in keymap.bindings_for_action(command.action.as_ref()) {
            let sig = signature(binding, os);
            let source = if defaults.contains(&sig) {
                Source::Default
            } else {
                Source::User
            };
            let (keys, context, _) = sig;
            // Le fichier redonne un défaut à l'identique : une seule ligne, la dernière gagne.
            if let Some(row) = rows[first..]
                .iter_mut()
                .find(|r: &&mut Row| r.keys == keys && r.context == context)
            {
                row.source = Some(source);
                continue;
            }
            rows.push(Row {
                action: command.action.name(),
                label: command.label,
                category: command.category,
                display: binding
                    .keystrokes()
                    .iter()
                    .map(|k| key_label(k.display(os), k.key(), os))
                    .collect(),
                keys,
                context,
                source: Some(source),
            });
        }
        if rows.len() == first {
            let name = command.action.name();
            rows.push(Row {
                action: name,
                label: command.label,
                category: command.category,
                keys: Vec::new(),
                display: Vec::new(),
                // Une action de la liste reliée sans contexte serait globale.
                context: [
                    ("sidebar::", "Sidebar"),
                    ("jump::", "JumpPalette"),
                    ("status_bar::", "StatusBar"),
                ]
                .into_iter()
                .find(|(prefix, _)| name.starts_with(prefix))
                .map(|(_, context)| context.to_owned()),
                source: None,
            });
        }
    }
    rows
}

/// Défauts de `action` désactivés aujourd'hui (par un `null` du fichier) : frappes, contexte.
fn hidden_defaults(action: &str, cx: &App) -> Vec<(String, Option<String>)> {
    let Some(base) = cx.try_global::<KeymapBase>() else {
        return Vec::new();
    };
    let os = cx.platform_info().os;
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    base.0
        .iter()
        .filter(|b| b.action().name() == action)
        .filter(|b| {
            let sig = signature(b, os);
            !keymap
                .bindings_for_action(b.action())
                .any(|active| signature(active, os) == sig)
        })
        .map(|b| {
            let (keys, context, _) = signature(b, os);
            (keys.join(" "), context)
        })
        .collect()
}

/// La ligne répond-elle à `query` ? Libellé ou catégorie (approximatif, comme la palette), ou
/// raccourci : « cmd k » se lit comme la frappe `cmd-k` ou comme un chord ; « ⌘K » comme affiché.
fn search_matches(
    query: &str,
    label: &str,
    category: &str,
    keys: &str,
    display: &str,
    os: Os,
) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    if score(query, label).is_some() || score(query, category).is_some() {
        return true;
    }
    if keys.is_empty() {
        return false;
    }
    let row = normalize_keys(keys, os);
    // En minuscules : « CMD K » ne veut pas dire Maj.
    let lower = query.to_lowercase();
    let as_stroke = normalize_keys(&lower.split_whitespace().collect::<Vec<_>>().join("-"), os);
    let as_chord = normalize_keys(&lower, os);
    let squash = |s: &str| s.to_lowercase().replace(char::is_whitespace, "");
    [as_stroke, as_chord].iter().any(|q| row.starts_with(q))
        || squash(display).contains(&squash(query))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::Path;
    use std::time::{Duration, Instant};

    use gpui::{Focusable as _, TestAppContext, VisualTestContext};
    use gpui_kit::component::Root;
    use nyris_ui::ThemeChoice;

    use super::*;
    use crate::commands::{CloseWindow, OpenSettings, Quit};
    use crate::keymap::{app_key, install_defaults, load_keymap, watch_keymap};
    use crate::menus::AppSettings;
    use crate::settings::Settings;

    #[test]
    fn search_matches_keys() {
        let mac = Os::MacOs;
        let matches = |query: &str, keys: &str| {
            search_matches(query, "Ouvrir la palette", "Général", keys, "", mac)
        };
        assert!(matches("cmd k", "cmd-k"));
        assert!(matches("cmd-k", "cmd-k"));
        assert!(matches("secondary k", "cmd-k"));
        assert!(matches("CMD K", "cmd-k"));
        // Début d'un chord.
        assert!(matches("cmd k", "cmd-k cmd-t"));
        assert!(matches("cmd-k cmd-t", "cmd-k cmd-t"));
        assert!(!matches("cmd j", "cmd-k"));
        assert!(!matches("cmd k", "shift-cmd-k"));
        assert!(!matches("cmd k", ""));
        // Libellé, catégorie (accents ignorés), affichage.
        assert!(matches("palette", ""));
        assert!(matches("general", ""));
        assert!(search_matches("⌘K", "x", "y", "cmd-k", "⌘K", mac));
        assert!(matches("", ""));
    }

    struct Harness {
        editor: Entity<KeybindingsEditor>,
        _dir: tempfile::TempDir,
    }

    /// Une fenêtre à `Root` avec l'éditeur, `keybindings.json` dans un dossier temporaire.
    fn setup<'a>(
        cx: &'a mut TestAppContext,
        file: Option<&str>,
        watch: bool,
    ) -> (Harness, std::path::PathBuf, &'a mut VisualTestContext) {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keybindings.json");
        if let Some(text) = file {
            std::fs::write(&path, text).unwrap();
        }
        cx.update(|cx| {
            nyris_ui::init(cx, ThemeChoice::System, &dir.path().join("themes"));
            cx.set_global(AppSettings {
                settings: Settings::default(),
                path: None,
            });
            install_defaults(cx);
            cx.set_global(KeymapPath(path.clone()));
            load_keymap(&path, cx);
            if watch {
                watch_keymap(path.clone(), cx);
            }
        });
        let mut editor = None;
        let (_, vcx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| KeybindingsEditor::new(window, cx));
            editor = Some(view.clone());
            Root::new(view, window, cx)
        });
        frame(vcx);
        (
            Harness {
                editor: editor.unwrap(),
                _dir: dir,
            },
            path,
            vcx,
        )
    }

    fn frame(cx: &mut VisualTestContext) {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    fn row(cx: &mut VisualTestContext, action: &str, source: Option<Source>) -> Row {
        cx.update(|_, cx| {
            rows(cx)
                .into_iter()
                .find(|r| r.action == action && r.source == source)
                .unwrap_or_else(|| panic!("ligne {action} {source:?} absente"))
        })
    }

    fn capture(h: &Harness, cx: &mut VisualTestContext, row: Row, keys: &str) {
        let editor = h.editor.clone();
        cx.update(|window, cx| editor.update(cx, |e, cx| e.start_capture(row, window, cx)));
        frame(cx);
        cx.simulate_keystrokes(keys);
        frame(cx);
    }

    /// Une seule frappe, puis la pause qui la termine.
    fn capture_one(h: &Harness, cx: &mut VisualTestContext, row: Row, key: &str) {
        capture(h, cx, row, key);
        cx.executor().advance_clock(CHORD_WAIT);
        frame(cx);
    }

    fn captured(h: &Harness, cx: &mut VisualTestContext) -> Option<Vec<String>> {
        cx.update(|_, cx| {
            let os = cx.platform_info().os;
            h.editor
                .read(cx)
                .capture
                .as_ref()
                .map(|c| c.keystrokes.iter().map(|k| k.unparse(os)).collect())
        })
    }

    fn recording(h: &Harness, cx: &mut VisualTestContext) -> bool {
        cx.update(|_, cx| {
            h.editor
                .read(cx)
                .capture
                .as_ref()
                .is_some_and(|c| c.recording)
        })
    }

    /// Frappes littérales (`secondary-u`) écrites comme gpui sur l'OS courant (`cmd-u`, `ctrl-u`).
    fn keys(cx: &mut VisualTestContext, literal: &str) -> String {
        cx.update(|_, cx| {
            let os = cx.platform_info().os;
            literal
                .split_whitespace()
                .map(|k| Keystroke::parse_with_os(k, os).unwrap().unparse(os))
                .collect::<Vec<_>>()
                .join(" ")
        })
    }

    /// Touche de sortie de l'OS : Quitter, ou Fermer la fenêtre sous Windows, qui n'a pas de touche
    /// Quitter (`alt-f4`, spec J4 §5.10).
    fn quit_key() -> &'static str {
        match Os::current() {
            Os::MacOs => "cmd-q",
            Os::Linux => "ctrl-shift-q",
            Os::Windows => "alt-f4",
        }
    }

    /// En capture, la touche de sortie et Entrée sont des frappes comme les autres : rien ne quitte,
    /// ne ferme ni ne valide. Échap annule la capture et n'est jamais capturé.
    #[gpui::test]
    fn capture_swallows_quit(cx: &mut TestAppContext) {
        let (h, _, cx) = setup(cx, None, false);
        let quits = Rc::new(Cell::new(0));
        let counter = quits.clone();
        cx.update(|_, cx| {
            let other = counter.clone();
            cx.on_action(move |_: &Quit, _| counter.set(counter.get() + 1));
            cx.on_action(move |_: &CloseWindow, _| other.set(other.get() + 1));
        });
        // Hors capture, la touche quitte (ici : compte).
        cx.simulate_keystrokes(quit_key());
        frame(cx);
        assert_eq!(quits.get(), 1);

        let settings = row(cx, "nyris::OpenSettings", Some(Source::Default));
        capture(&h, cx, settings.clone(), &format!("{} enter", quit_key()));
        assert_eq!(quits.get(), 1, "Quit dispatché pendant la capture");
        let expected = keys(cx, &format!("{} enter", quit_key()));
        assert_eq!(captured(&h, cx).map(|k| k.join(" ")), Some(expected));
        // Deux frappes : la capture s'arrête, le clavier revient (la touche quitte de nouveau).
        assert!(!recording(&h, cx));
        cx.simulate_keystrokes(quit_key());
        frame(cx);
        assert_eq!(quits.get(), 2);

        // Échap annule, avec ou sans frappe déjà tapée.
        capture(&h, cx, settings.clone(), "escape");
        assert_eq!(captured(&h, cx), None, "Échap sans frappe");
        capture(&h, cx, settings, "secondary-u escape");
        assert_eq!(captured(&h, cx), None, "Échap après une frappe");
        assert_eq!(quits.get(), 2);
    }

    /// Une frappe seule se termine après une pause : la capture rend le clavier et met le focus
    /// sur « Valider » (Tab et Entrée redeviennent utilisables sans souris).
    #[gpui::test]
    fn single_keystroke_ends_after_a_pause(cx: &mut TestAppContext) {
        let (h, _, cx) = setup(cx, None, false);
        let settings = row(cx, "nyris::OpenSettings", Some(Source::Default));
        capture(&h, cx, settings, "secondary-u");
        assert!(recording(&h, cx));
        cx.executor().advance_clock(CHORD_WAIT);
        frame(cx);
        assert!(!recording(&h, cx));
        assert_eq!(captured(&h, cx), Some(vec![keys(cx, "secondary-u")]));
        cx.update(|window, cx| {
            assert!(h.editor.read(cx).validate_focus.is_focused(window));
        });
    }

    /// Le focus dans la recherche (cas réel : la section l'y met) : la frappe capturée n'y
    /// entre pas.
    #[gpui::test]
    fn capture_keeps_keys_out_of_the_search_field(cx: &mut TestAppContext) {
        let (h, _, cx) = setup(cx, None, false);
        cx.update(|window, cx| h.editor.update(cx, |e, cx| e.focus_search(window, cx)));
        frame(cx);
        let settings = row(cx, "nyris::OpenSettings", Some(Source::Default));
        capture(&h, cx, settings, "a");
        assert_eq!(captured(&h, cx), Some(vec!["a".into()]));
        cx.update(|_, cx| {
            let search = h.editor.read(cx).search.read(cx).value();
            assert_eq!(search, "", "frappe arrivée dans la recherche");
        });
    }

    fn validate(h: &Harness, cx: &mut VisualTestContext) {
        cx.update(|window, cx| h.editor.update(cx, |e, cx| e.validate(window, cx)));
        frame(cx);
    }

    fn read(path: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// Les raccourcis effectifs de `OpenSettings`, écrits comme gpui.
    fn settings_keys(cx: &mut VisualTestContext) -> Vec<String> {
        cx.update(|_, cx| {
            let os = cx.platform_info().os;
            let keymap = cx.key_bindings();
            let keymap = keymap.borrow();
            keymap
                .bindings_for_action(&OpenSettings)
                .map(|b| {
                    let keys: Vec<String> = b.keystrokes().iter().map(|k| k.unparse(os)).collect();
                    keys.join(" ")
                })
                .collect()
        })
    }

    /// Attend jusqu'à 5 s (temps réel : le watcher réveille l'exécuteur depuis son thread).
    async fn wait_for(
        cx: &mut VisualTestContext,
        what: &str,
        mut ready: impl FnMut(&mut VisualTestContext) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !ready(cx) {
            assert!(Instant::now() < deadline, "délai dépassé : {what}");
            cx.executor().timer(Duration::from_millis(20)).await;
        }
    }

    /// « Modifier » sur un défaut puis « Valider » : le fichier garde tout le reste, le défaut
    /// est désactivé, le rechargement à chaud applique. « Rétablir le défaut » défait tout.
    #[gpui::test]
    async fn save_from_editor_rewrites_file_and_reloads(cx: &mut TestAppContext) {
        let hand =
            r#"[{"context":"Workspace","bindings":{"cmd-j":"nyris::ThemeDark"},"note":"gardée"}]"#;
        let (h, path, cx) = setup(cx, Some(hand), true);
        let (old, new) = (keys(cx, "secondary-,"), keys(cx, "secondary-u"));
        assert_eq!(settings_keys(cx), std::slice::from_ref(&old));

        let settings = row(cx, "nyris::OpenSettings", Some(Source::Default));
        capture_one(&h, cx, settings, "secondary-u");
        assert_eq!(captured(&h, cx), Some(vec![new.clone()]));
        cx.update(|window, cx| h.editor.update(cx, |e, cx| e.validate(window, cx)));
        assert_eq!(captured(&h, cx), None);
        let doc = read(&path);
        assert_eq!(doc[0]["note"], "gardée");
        assert_eq!(doc[0]["bindings"]["cmd-j"], "nyris::ThemeDark");
        assert_eq!(doc[1]["bindings"][&new], "nyris::OpenSettings");
        assert_eq!(doc[1]["bindings"][&old], Value::Null);

        wait_for(cx, "rechargement", |cx| settings_keys(cx) == [new.clone()]).await;
        frame(cx);

        let user = row(cx, "nyris::OpenSettings", Some(Source::User));
        assert_eq!(user.keys, std::slice::from_ref(&new));
        cx.update(|_, cx| h.editor.update(cx, |e, cx| e.reset(user, cx)));
        let doc = read(&path);
        assert_eq!(doc[1]["bindings"], serde_json::json!({}));
        assert_eq!(doc[0]["note"], "gardée");
        wait_for(cx, "retour au défaut", |cx| {
            settings_keys(cx) == [old.clone()]
        })
        .await;
    }

    /// Sans watcher (surveillance impossible), « Valider » applique quand même, tout de suite :
    /// l'éditeur ne dépend pas du rechargement à chaud.
    #[gpui::test]
    fn validate_applies_without_a_watcher(cx: &mut TestAppContext) {
        let (h, _, cx) = setup(cx, None, false);
        let (old, new) = (keys(cx, "secondary-,"), keys(cx, "secondary-u"));
        assert_eq!(settings_keys(cx), std::slice::from_ref(&old));

        let settings = row(cx, "nyris::OpenSettings", Some(Source::Default));
        capture_one(&h, cx, settings, "secondary-u");
        validate(&h, cx);
        assert_eq!(settings_keys(cx), std::slice::from_ref(&new));

        let user = row(cx, "nyris::OpenSettings", Some(Source::User));
        cx.update(|_, cx| h.editor.update(cx, |e, cx| e.reset(user, cx)));
        frame(cx);
        assert_eq!(settings_keys(cx), [old]);
    }

    fn search_focused(h: &Harness, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| {
            let search = h.editor.read(cx).search.clone();
            search.read(cx).focus_handle(cx).is_focused(window)
        })
    }

    /// Conflit : il est dans le texte annoncé, et le focus va sur « Annuler », pas sur
    /// « Enregistrer quand même ».
    #[gpui::test]
    fn conflict_is_announced_and_focuses_cancel(cx: &mut TestAppContext) {
        let (h, _, cx) = setup(cx, None, false);
        let settings = row(cx, "nyris::OpenSettings", Some(Source::Default));
        capture_one(&h, cx, settings, &app_key("k"));
        cx.update(|window, cx| {
            let editor = h.editor.read(cx);
            assert!(editor.cancel_focus.is_focused(window));
            let all = rows(cx);
            let conflicts = editor.capture_conflicts(&all, cx);
            let status = capture_status(&["⌘K".into()], false, &conflicts);
            assert!(status.contains("Conflit"), "{status}");
            assert!(status.contains("palette"), "{status}");
        });
        assert_eq!(validate_label(true), "Enregistrer quand même");
    }

    /// Échap, avec ou sans modificateur, ferme le panneau, même après la fin de la saisie ; le
    /// focus revient à la recherche.
    #[gpui::test]
    fn escape_closes_the_panel_after_capture(cx: &mut TestAppContext) {
        let (h, _, cx) = setup(cx, None, false);
        let settings = row(cx, "nyris::OpenSettings", Some(Source::Default));
        capture_one(&h, cx, settings.clone(), "secondary-u");
        assert!(!recording(&h, cx));
        cx.simulate_keystrokes("escape");
        frame(cx);
        assert_eq!(captured(&h, cx), None);
        assert!(search_focused(&h, cx));

        capture(&h, cx, settings.clone(), "shift-escape");
        assert_eq!(captured(&h, cx), None, "maj-Échap");

        // Après « Valider », le focus revient aussi à la recherche.
        capture_one(&h, cx, settings, "secondary-u");
        validate(&h, cx);
        assert!(search_focused(&h, cx));
    }

    /// Revue, perte de données : ⌘, donné à la palette (« Enregistrer quand même »), puis le
    /// défaut ⌘, des réglages changé en ⌘L. La clé de la palette ne doit pas devenir `null`.
    #[gpui::test]
    fn disabling_a_default_keeps_another_actions_key(cx: &mut TestAppContext) {
        let (h, path, cx) = setup(cx, None, false);
        let (comma, k) = (keys(cx, "secondary-,"), keys(cx, &app_key("k")));
        let palette = cx.update(|_, cx| {
            rows(cx)
                .into_iter()
                .find(|r| r.action == "nyris::OpenPalette" && r.keys == [k.clone()])
                .unwrap()
        });
        capture_one(&h, cx, palette, "secondary-,");
        validate(&h, cx);
        assert_eq!(read(&path)[0]["bindings"][&comma], "nyris::OpenPalette");
        cx.update(|_, cx| load_keymap(&path, cx));
        frame(cx);

        let settings = row(cx, "nyris::OpenSettings", Some(Source::Default));
        assert_eq!(settings.keys, std::slice::from_ref(&comma));
        capture_one(&h, cx, settings, "secondary-u");
        validate(&h, cx);
        let doc = read(&path);
        assert_eq!(doc[0]["bindings"][&comma], "nyris::OpenPalette", "{doc}");
        assert_eq!(
            doc[0]["bindings"][&keys(cx, "secondary-u")],
            "nyris::OpenSettings"
        );
    }

    /// Fichier invalide : rien n'est écrit (octet pour octet), le message s'affiche, la capture
    /// reste ouverte pour réessayer après correction.
    #[gpui::test]
    fn editor_refuses_invalid_file(cx: &mut TestAppContext) {
        let broken = "[{ \"bindings\": ";
        let (h, path, cx) = setup(cx, Some(broken), false);
        let settings = row(cx, "nyris::OpenSettings", Some(Source::Default));
        capture_one(&h, cx, settings, "secondary-u");
        cx.update(|window, cx| h.editor.update(cx, |e, cx| e.validate(window, cx)));
        assert_eq!(std::fs::read(&path).unwrap(), broken.as_bytes());
        cx.update(|_, cx| {
            let editor = h.editor.read(cx);
            let error = editor.error.as_deref().unwrap_or_default();
            assert!(error.contains("invalide"), "{error}");
            assert!(editor.capture.is_some());
        });
    }

    /// Les frappes déjà prises par une autre commande sont signalées avant l'enregistrement.
    #[gpui::test]
    fn conflicts_are_listed_while_capturing(cx: &mut TestAppContext) {
        let (h, _, cx) = setup(cx, None, false);
        let settings = row(cx, "nyris::OpenSettings", Some(Source::Default));
        capture_one(&h, cx, settings, &app_key("k"));
        cx.update(|_, cx| {
            let all = rows(cx);
            let found = h.editor.read(cx).capture_conflicts(&all, cx);
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(found[0].contains("palette"), "{found:?}");
        });
    }

    /// Chaque commande a une ligne, même sans raccourci ; les défauts sont marqués comme tels.
    #[gpui::test]
    fn every_command_has_a_row(cx: &mut TestAppContext) {
        let (_h, _, cx) = setup(cx, None, false);
        cx.update(|_, cx| {
            let all = rows(cx);
            for command in commands() {
                assert!(all.iter().any(|r| r.action == command.action.name()));
            }
            let dark = all.iter().find(|r| r.action == "nyris::ThemeDark").unwrap();
            assert_eq!((dark.keys.len(), dark.source), (0, None));
            let palette: Vec<_> = all
                .iter()
                .filter(|r| r.action == "nyris::OpenPalette")
                .collect();
            assert_eq!(palette.len(), 2);
            assert!(palette.iter().all(|r| r.source == Some(Source::Default)));
        });
    }

    /// Toute action `sidebar::` enregistrée a sa ligne, rangée sous « Barre de gauche ».
    #[gpui::test]
    fn every_sidebar_action_has_a_row(cx: &mut TestAppContext) {
        let (_h, _, cx) = setup(cx, None, false);
        cx.update(|_, cx| {
            let all = rows(cx);
            let registered: Vec<_> = gpui::generate_list_of_all_registered_actions()
                .filter(|a| a.name.starts_with("sidebar::"))
                .map(|a| a.name)
                .collect();
            assert_eq!(registered.len(), 14, "{registered:?}");
            for name in registered {
                let row = all.iter().find(|r| r.action == name);
                assert_eq!(
                    row.map(|r| r.category),
                    Some("Barre de gauche"),
                    "{name} sans ligne"
                );
            }
        });
    }

    /// Les actions de la liste ne sont pas dans la palette, et réciproquement.
    #[test]
    fn sidebar_rows_not_in_palette() {
        let palette: HashSet<&str> = commands().iter().map(|c| c.action.name()).collect();
        assert!(palette.iter().all(|name| !name.starts_with("sidebar::")));
        let sidebar = sidebar_commands();
        assert_eq!(sidebar.len(), 14);
        for c in &sidebar {
            assert!(!palette.contains(c.action.name()), "{}", c.action.name());
        }
        assert!(palette.iter().all(|name| !name.starts_with("tab_bar::")));
        assert_eq!(tab_bar_commands().len(), 1);
        assert!(palette.iter().all(|name| !name.starts_with("jump::")));
        assert!(palette.iter().all(|name| !name.starts_with("status_bar::")));
    }

    /// Les touches de la liste des modifications (`source_control::`) ont leurs lignes, contexte
    /// `SourceControlList`, hors de la palette.
    #[gpui::test]
    fn source_control_keys_have_rows(cx: &mut TestAppContext) {
        let (_h, _, cx) = setup(cx, None, false);
        cx.update(|_, cx| {
            let all = rows(cx);
            for action in [
                "source_control::ToggleStage",
                "source_control::OpenEntryMenu",
            ] {
                let found: Vec<_> = all.iter().filter(|r| r.action == action).collect();
                assert!(!found.is_empty(), "{action}");
                assert!(
                    found
                        .iter()
                        .all(|r| r.context.as_deref() == Some("SourceControlList")),
                    "{action}"
                );
            }
        });
        let palette: HashSet<&str> = commands().iter().map(|c| c.action.name()).collect();
        assert!(
            palette
                .iter()
                .all(|name| !name.starts_with("source_control::"))
        );
    }

    /// `status_bar::OpenMenu` a ses lignes (Maj-F10, Menu), contexte `StatusBar`.
    #[gpui::test]
    fn status_menu_keys_have_rows(cx: &mut TestAppContext) {
        let (_h, _, cx) = setup(cx, None, false);
        cx.update(|_, cx| {
            let all = rows(cx);
            let found: Vec<_> = all
                .iter()
                .filter(|r| r.action == "status_bar::OpenMenu")
                .map(|r| r.context.clone())
                .collect();
            assert_eq!(found.len(), 2, "{found:?}");
            assert!(found.iter().all(|c| c.as_deref() == Some("StatusBar")));
        });
    }

    /// Chaque action `jump::` a sa ligne, rangée sous « Palette de saut ».
    #[gpui::test]
    fn every_jump_action_has_a_row(cx: &mut TestAppContext) {
        let (_h, _, cx) = setup(cx, None, false);
        cx.update(|_, cx| {
            let all = rows(cx);
            let registered: Vec<_> = gpui::generate_list_of_all_registered_actions()
                .filter(|a| a.name.starts_with("jump::"))
                .map(|a| a.name)
                .collect();
            assert_eq!(registered.len(), 4, "{registered:?}");
            for name in registered {
                let row = all.iter().find(|r| r.action == name);
                assert_eq!(
                    row.map(|r| r.category),
                    Some("Palette de saut"),
                    "{name} sans ligne"
                );
            }
        });
    }

    /// Le dernier objet de `keybindings.json` dont le contexte est `Sidebar`.
    fn sidebar_entry(path: &Path) -> Value {
        read(path)
            .as_array()
            .unwrap()
            .iter()
            .rfind(|e| e["context"] == "Sidebar")
            .cloned()
            .unwrap_or_else(|| panic!("pas d'entrée Sidebar : {}", read(path)))
    }

    /// Défaut retiré par `null` : la ligne reste, en contexte `Sidebar` (jamais `None`, qui
    /// écrirait une liaison globale), et la relier écrit dans ce contexte.
    #[gpui::test]
    fn unbound_sidebar_row_uses_sidebar_context(cx: &mut TestAppContext) {
        let file = r#"[{"context":"Sidebar","bindings":{"down":null}}]"#;
        let (h, path, cx) = setup(cx, Some(file), false);
        let next = row(cx, "sidebar::SelectNext", None);
        assert_eq!(next.context.as_deref(), Some("Sidebar"));
        assert_eq!(next.label, "Ligne suivante");
        capture_one(&h, cx, next, "ctrl-j");
        validate(&h, cx);
        let doc = read(&path);
        assert_eq!(doc.as_array().unwrap().len(), 1, "{doc}");
        assert_eq!(doc[0]["bindings"]["ctrl-j"], "sidebar::SelectNext", "{doc}");
    }

    /// Même règle pour la palette de saut et la barre d'état : une ligne désactivée par `null` garde
    /// son contexte, et la relier y écrit (jamais une liaison globale, qui prendrait Ctrl-N ou Maj-F10
    /// au terminal).
    #[gpui::test]
    fn unbound_jump_and_status_rows_keep_context(cx: &mut TestAppContext) {
        let file = r#"[{"context":"JumpPalette","bindings":{"ctrl-n":null}},
            {"context":"StatusBar","bindings":{"shift-f10":null,"menu":null}}]"#;
        let (h, path, cx) = setup(cx, Some(file), false);
        for (action, context, key) in [
            ("jump::SelectNext", "JumpPalette", "ctrl-j"),
            ("status_bar::OpenMenu", "StatusBar", "ctrl-shift-m"),
        ] {
            let unbound = row(cx, action, None);
            assert_eq!(unbound.context.as_deref(), Some(context), "{action}");
            capture_one(&h, cx, unbound, key);
            validate(&h, cx);
            let doc = read(&path);
            let entry = doc
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["bindings"][key] == action)
                .unwrap_or_else(|| panic!("{action} non écrit : {doc}"));
            assert_eq!(entry["context"], context, "{doc}");
        }
    }

    /// Relier une ligne par défaut de la liste : la nouvelle clé va dans le contexte `Sidebar`,
    /// l'ancienne y est désactivée.
    #[gpui::test]
    fn rebinding_sidebar_row_writes_context(cx: &mut TestAppContext) {
        let (h, path, cx) = setup(cx, None, false);
        let next = row(cx, "sidebar::SelectNext", Some(Source::Default));
        assert_eq!(next.keys, ["down"]);
        capture_one(&h, cx, next, "ctrl-j");
        validate(&h, cx);
        let entry = sidebar_entry(&path);
        assert_eq!(
            entry["bindings"]["ctrl-j"], "sidebar::SelectNext",
            "{entry}"
        );
        assert_eq!(entry["bindings"]["down"], Value::Null, "{entry}");
    }

    /// Les conflits se cherchent dans le contexte de la ligne : Alt-↑ y est déjà « Monter ».
    #[gpui::test]
    fn sidebar_rebind_conflicts_in_context(cx: &mut TestAppContext) {
        let (h, _, cx) = setup(cx, None, false);
        let prev = row(cx, "sidebar::SelectPrev", Some(Source::Default));
        capture_one(&h, cx, prev, "alt-up");
        cx.update(|_, cx| {
            let all = rows(cx);
            let found = h.editor.read(cx).capture_conflicts(&all, cx);
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(found[0].contains("Monter l'élément"), "{found:?}");
        });
    }

    /// Une touche imprimable seule, même avec Maj, taperait dans le champ de renommage : refusée,
    /// rien n'est écrit, la capture reste ouverte. Un modificateur ou une touche de liste passe.
    #[gpui::test]
    fn sidebar_row_refuses_bare_printable_key(cx: &mut TestAppContext) {
        let (h, path, cx) = setup(cx, None, false);
        let before = std::fs::read(&path).ok();
        for key in ["j", "shift-j"] {
            let next = row(cx, "sidebar::SelectNext", Some(Source::Default));
            capture_one(&h, cx, next, key);
            validate(&h, cx);
            assert_eq!(std::fs::read(&path).ok(), before, "{key} écrit");
            cx.update(|_, cx| {
                let editor = h.editor.read(cx);
                assert_eq!(
                    editor.error.as_deref(),
                    Some(
                        "Une touche seule taperait dans le champ de renommage : ajoutez un modificateur"
                    ),
                    "{key}"
                );
                assert!(editor.capture.is_some(), "{key}");
            });
        }
        // Toute ligne du contexte `Sidebar` (F2 « Renommer » compris), et la première frappe d'un
        // accord.
        let rename = cx.update(|_, cx| {
            rows(cx).into_iter().find(|r| {
                r.action == "nyris::RenameWorkspace" && r.context.as_deref() == Some("Sidebar")
            })
        });
        let next = row(cx, "sidebar::SelectNext", Some(Source::Default));
        for (target, keys) in [(rename.expect("F2 de la barre"), "r"), (next, "j k")] {
            capture(&h, cx, target, keys);
            cx.executor().advance_clock(CHORD_WAIT);
            frame(cx);
            validate(&h, cx);
            assert_eq!(std::fs::read(&path).ok(), before, "{keys} écrit");
            cx.update(|_, cx| assert!(h.editor.read(cx).error.is_some(), "{keys}"));
        }
        let target = row(cx, "sidebar::SelectNext", Some(Source::Default));
        capture(&h, cx, target, "ctrl-k j");
        validate(&h, cx);
        cx.update(|_, cx| assert_eq!(h.editor.read(cx).error, None, "ctrl-k j"));
        assert_eq!(
            sidebar_entry(&path)["bindings"]["ctrl-k j"],
            "sidebar::SelectNext"
        );
        for (action, key) in [
            ("sidebar::SelectFirst", "ctrl-j"),
            ("sidebar::SelectLast", "pagedown"),
        ] {
            let target = row(cx, action, Some(Source::Default));
            capture_one(&h, cx, target, key);
            validate(&h, cx);
            cx.update(|_, cx| assert_eq!(h.editor.read(cx).error, None, "{key}"));
            assert_eq!(sidebar_entry(&path)["bindings"][key], action, "{key}");
        }
    }
}
