//! Envoi au terminal (spec J5 §5.8 « Envoi ») : un texte (les notes ouvertes, au format d'Orca) part
//! au terminal choisi de l'espace, dans cette fenêtre, par collage encadré et sans Entrée
//! (`TerminalView::send_bracketed`) : l'agent qui y tourne le reçoit comme une invite à relire.
//!
//! Cible : le terminal le plus récent de l'espace (onglets par `mru`, puis la feuille active) ; s'il
//! y en a plusieurs, un dialogue liste leurs titres. Un terminal stationné est d'abord réveillé
//! (`TabArea::wake`) : le mode 2004 n'est connu que de sa vue, par l'instantané d'attache.

use std::cell::RefCell;
use std::cmp::Reverse;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, ClipboardItem, Entity, ParentElement, SharedString, Styled, Window, prelude::*};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{WindowExt as _, v_flex};
use nyris_protocol::v1;
use nyris_runtime::layout;
use nyris_runtime::review::{NoteRef, format_failures, format_notes};

use super::model;
use super::notes::Notes;
use crate::daemon_link::Link;
use crate::source_control::{error_text, toast};
use crate::tab_area::TabArea;
use crate::terminal::model::sanitize_title;
use crate::terminal::view::{SendRefused, offline_hint};

gpui::actions!(diff, [SendNotesToTerminal]);

/// Attente au plus de l'instantané d'un terminal réveillé ; au-delà, rien n'est envoyé.
const SYNC_TIMEOUT: Duration = Duration::from_secs(5);

const NO_TERMINAL: &str = "Aucun terminal ouvert pour cet espace dans cette fenêtre";
const NOT_BRACKETED: &str =
    "Ce programme n'accepte pas le collage encadré : texte copié dans le presse-papiers";
const MARK_MODE: &str = "Terminal en mode sélection : rien envoyé";
const NOT_SYNCED: &str = "Le terminal ne répond pas : rien envoyé";
const EXITED: &str = "Programme terminé : rien envoyé";
const NO_NOTE: &str = "Aucune note ouverte";
/// Collage parti, perdu avant l'accusé du démon.
const LOST: &str = "Envoi interrompu : rien de marqué";
/// Octets d'un envoi au plus (`MAX_INPUT` du démon) ; au-delà, refusé, « Copier » offert.
pub(crate) const SEND_MAX: usize = 1 << 20;

fn too_long_text(len: usize) -> String {
    format!(
        "Trop long pour le terminal ({}) : rien envoyé",
        crate::source_control::size_text(len as u64)
    )
}
/// `SendNotesToTerminal` hors d'un espace (terminal flottant) : il n'a pas de notes.
pub(crate) const FLOATING: &str =
    "Le terminal flottant n'appartient à aucun espace : envoyez les notes depuis l'espace";

/// Ce qui suit un envoi réussi, avec le titre de la cible.
type OnSent = Box<dyn FnOnce(&str, &mut App)>;

/// Zone d'onglets de l'espace `workspace` dans la fenêtre `window`.
fn area(window: &Window, workspace: &str, cx: &App) -> Option<Entity<TabArea>> {
    let link = Link::global(cx)?;
    let handle = window.window_handle();
    let (_, _, shell) = link
        .read(cx)
        .shells()
        .into_iter()
        .find(|(_, h, _)| *h == handle)?;
    let name = layout::workspace_layout(workspace);
    shell.read(cx).areas.get(name.as_str()).cloned()
}

/// Terminaux de `workspace` dans les onglets de cette fenêtre, stationnés compris : (terminal, titre),
/// le plus récent d'abord (onglets par `mru`, ceux qui n'y sont pas ensuite dans l'ordre de la barre ;
/// dans un onglet, sa feuille active d'abord). Titre : celui de l'onglet pour sa feuille active,
/// sinon celui du panneau.
pub(crate) fn targets(window: &Window, workspace: &str, cx: &App) -> Vec<(String, SharedString)> {
    let Some(area) = area(window, workspace, cx) else {
        return Vec::new();
    };
    let area = area.read(cx);
    let doc = area.doc.read(cx);
    let Some(d) = doc.doc.as_ref() else {
        return Vec::new();
    };
    let titles = doc.tab_titles();
    let mut tabs = doc.tabs_in(&area.scope);
    // `mru` va du plus ancien au plus récent ; tri stable.
    tabs.sort_by_key(|t| Reverse(d.mru.iter().position(|m| *m == t.id)));
    let mut out = Vec::new();
    for tab in tabs {
        let tab_title = d
            .tabs
            .iter()
            .position(|t| t.id == tab.id)
            .and_then(|at| titles.get(at))
            .cloned()
            .unwrap_or_default();
        let active = tab.tree.active();
        let mut panes = tab.tree.panes();
        panes.sort_by_key(|p| Some(*p) != active);
        for pane in panes {
            let title = match Some(pane) == active {
                true => tab_title.clone(),
                false => doc.pane_name(pane).unwrap_or_else(|| tab_title.clone()),
            };
            out.push((pane.to_owned(), sanitize_title(&title)));
        }
    }
    // Titres venus des programmes : deux « claude » se distinguent par leur rang.
    let mut seen: std::collections::HashMap<String, usize> = Default::default();
    let ranks: Vec<usize> = out
        .iter()
        .map(|(_, t)| {
            let n = seen.entry(t.clone()).or_default();
            *n += 1;
            *n
        })
        .collect();
    out.into_iter()
        .zip(ranks)
        .map(|((id, t), rank)| match seen[&t] {
            1 => (id, t.into()),
            _ => (id, format!("{t} ({rank})").into()),
        })
        .collect()
}

/// `text` trop long pour un collage : rien n'est tapé, l'avis offre « Copier ».
fn too_long(text: String, cx: &mut App) {
    let shown = too_long_text(text.len());
    let note = Notification::warning(shown.clone()).action(move |_, _, cx| {
        let (note, text) = (cx.entity().downgrade(), text.clone());
        Button::new("send-too-long-copy")
            .label("Copier")
            .debug_selector(|| "send-too-long-copy".into())
            .on_click(move |_, window, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                note.update(cx, |n, cx| n.dismiss(window, cx)).ok();
            })
    });
    toast(note, &shown, cx);
}

fn warn(text: &str, cx: &mut App) {
    toast(Notification::warning(text.to_owned()), text, cx);
}

/// `text` au terminal de `workspace` dans cette fenêtre : aucun → texte copié ; un seul → envoyé ;
/// plusieurs → dialogue de leurs titres. `on_sent(titre)` après un envoi parti. L'appelant échappe
/// ce qu'il faut montrer (`format_notes` : sens d'écriture, invisibles) ; l'envoi retire marqueurs
/// et contrôles (`send_bracketed`).
pub(crate) fn send_text(
    workspace: &str,
    text: String,
    on_sent: impl FnOnce(&str, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    if text.len() > SEND_MAX {
        return too_long(text, cx);
    }
    let mut found = targets(window, workspace, cx);
    let on_sent: OnSent = Box::new(on_sent);
    match found.len() {
        0 => {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            warn(NO_TERMINAL, cx);
        }
        1 => {
            let (id, title) = found.remove(0);
            deliver(workspace, &id, title, text, on_sent, window, cx);
        }
        _ => pick(workspace.to_owned(), found, text, on_sent, window, cx),
    }
}

/// Dialogue « Envoyer à » : un bouton par terminal (`send-target-<rang>`), dans l'ordre de `found`.
fn pick(
    workspace: String,
    found: Vec<(String, SharedString)>,
    text: String,
    on_sent: OnSent,
    window: &mut Window,
    cx: &mut App,
) {
    let job = Rc::new(RefCell::new(Some((text, on_sent))));
    window.open_dialog(cx, move |dialog, _, _| {
        let mut list = v_flex().gap_1();
        for (at, (id, title)) in found.iter().enumerate() {
            let selector = format!("send-target-{at}");
            let (workspace, id, title, job) =
                (workspace.clone(), id.clone(), title.clone(), job.clone());
            list = list.child(
                Button::new(SharedString::from(selector.clone()))
                    .debug_selector(move || selector.clone())
                    .label(title.clone())
                    .ghost()
                    .w_full()
                    .on_click(move |_, window, cx| {
                        window.close_dialog(cx);
                        if let Some((text, on_sent)) = job.borrow_mut().take() {
                            deliver(&workspace, &id, title.clone(), text, on_sent, window, cx);
                        }
                    }),
            );
        }
        dialog.title("Envoyer à").keyboard(true).child(list).footer(
            DialogFooter::new().child(
                Button::new("send-target-cancel")
                    .label("Annuler")
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            ),
        )
    });
}

/// `text` au terminal `id`, réveillé s'il est stationné, une fois son instantané reçu.
fn deliver(
    workspace: &str,
    id: &str,
    title: SharedString,
    text: String,
    on_sent: OnSent,
    window: &mut Window,
    cx: &mut App,
) {
    let view =
        area(window, workspace, cx).and_then(|a| a.update(cx, |a, cx| a.wake(id, window, cx)));
    let Some(view) = view else {
        return offline_hint(cx);
    };
    let job = Rc::new(RefCell::new(Some((text, on_sent))));
    let waiting = job.clone();
    view.update(cx, |v, cx| {
        v.when_synced(
            move |v, cx| {
                let Some((text, on_sent)) = waiting.borrow_mut().take() else {
                    return;
                };
                let done = move |ok, cx: &mut App| match ok {
                    true => on_sent(&title, cx),
                    false => warn(LOST, cx),
                };
                match v.send_bracketed(&text, done, cx) {
                    Ok(()) => {}
                    Err(SendRefused::NotBracketed) => {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                        warn(NOT_BRACKETED, cx);
                    }
                    Err(SendRefused::MarkMode) => warn(MARK_MODE, cx),
                    Err(SendRefused::Offline) => offline_hint(cx),
                    Err(SendRefused::NotReady) => warn(NOT_SYNCED, cx),
                    Err(SendRefused::Exited) => warn(EXITED, cx),
                }
            },
            cx,
        )
    });
    if job.borrow().is_some() {
        let timer = cx.background_executor().timer(SYNC_TIMEOUT);
        cx.spawn(async move |cx| {
            timer.await;
            if job.borrow_mut().take().is_some() {
                cx.update(|cx| warn(NOT_SYNCED, cx));
            }
        })
        .detach();
    }
}

/// « Tout envoyer » et `SendNotesToTerminal` : les notes ouvertes de `workspace`, relues au démon
/// (aucun onglet de diff ne les tient peut-être), au format d'Orca ; envoyées : `sent`, et un avis
/// « 4 notes envoyées à « claude » ». Refusé : notes inchangées.
pub(crate) fn send_notes(workspace: String, window: &mut Window, cx: &mut App) {
    let Some(conn) = Link::global(cx).and_then(|l| l.read(cx).connection()) else {
        return offline_hint(cx);
    };
    let space = workspace.clone();
    let task = crate::sidebar::call(cx, async move { conn.review_note_list(&space).await });
    window
        .spawn(cx, async move |cx| {
            let got = task.await;
            cx.update(|window, cx| match got {
                Ok(list) => send_listed(workspace, list, window, cx),
                Err(e) => {
                    let text = error_text(&e);
                    toast(Notification::error(text.clone()), &text, cx);
                }
            })
            .ok();
        })
        .detach();
}

fn send_listed(workspace: String, list: v1::ReviewNotes, window: &mut Window, cx: &mut App) {
    let open: Vec<&v1::ReviewNote> = list.notes.iter().filter(|n| n.state == "open").collect();
    if open.is_empty() {
        return warn(NO_NOTE, cx);
    }
    let ids: Vec<String> = open.iter().map(|n| n.id.clone()).collect();
    let refs: Vec<NoteRef> = open
        .iter()
        .map(|n| NoteRef {
            path: &n.path,
            line_start: n.line_start,
            line_end: n.line_end,
            body: &n.body,
        })
        .collect();
    let text = format_notes(&refs);
    let space = workspace.clone();
    let on_sent = move |title: &str, cx: &mut App| {
        let done = match ids.len() {
            1 => format!("1 note envoyée à « {title} »"),
            n => format!("{} notes envoyées à « {title} »", model::grouped(n as u64)),
        };
        toast(Notification::success(done.clone()), &done, cx);
        let req = v1::ReviewNoteSet {
            ids,
            state: "sent".into(),
            ..Default::default()
        };
        Notes::of(&space, cx).update(cx, |n, cx| n.set(req, cx, |_, _| {}));
    };
    send_text(&workspace, text, on_sent, window, cx);
}

/// Journal d'un statut de commit GitHub (sans job) ou illisible : ce qui le remplace.
const NO_LOG: &str = "(pas de journal : statut de commit)";
/// Journal refusé : sa raison suit (`error_text`, déjà passé par `redact` côté démon).
const LOG_UNREADABLE: &str = "(journal illisible";

fn failures_sent(title: &str, cx: &mut App) {
    let done = format!("Échecs envoyés à « {title} »");
    toast(Notification::success(done.clone()), &done, cx);
}

/// « Envoyer les échecs au terminal » : pour chaque échec `(nom, job)` (5 au plus), la fin de son
/// journal (`CheckLogGet`), le tout dans le cadre non fiable de `format_failures` (jeton tiré à
/// chaque envoi), puis `send_text` (plafond, collage encadré). Journal de CI non fiable, PR d'un fork ou
/// non : le texte exact s'affiche d'abord, rien ne part avant « Envoyer ».
pub(crate) fn send_failures(
    workspace: &str,
    pr: &str,
    failed: Vec<(String, String)>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(conn) = Link::global(cx).and_then(|l| l.read(cx).connection()) else {
        return offline_hint(cx);
    };
    let Some((project, _)) = crate::review::forge_of(workspace, cx) else {
        return warn(crate::review::panel::NO_FORGE, cx);
    };
    let task = crate::sidebar::call(cx, async move {
        let mut logs = Vec::new();
        for (name, id) in failed.into_iter().take(5) {
            let log = match id.is_empty() {
                true => NO_LOG.to_owned(),
                false => {
                    let req = v1::CheckLogGet {
                        project_id: project.clone(),
                        check_id: id,
                        tail_lines: 150,
                    };
                    conn.check_log_get(req).await.map_or_else(
                        |e| format!("{LOG_UNREADABLE} : {})", crate::review::error_text(&e)),
                        |l| l.text,
                    )
                }
            };
            logs.push((name, log));
        }
        Ok::<_, nyris_runtime::client::ClientError>(logs)
    });
    let (workspace, pr) = (workspace.to_owned(), pr.to_owned());
    window
        .spawn(cx, async move |cx| {
            let Ok(logs) = task.await else { return };
            cx.update(|window, cx| {
                let pairs: Vec<(&str, &str)> =
                    logs.iter().map(|(n, l)| (n.as_str(), l.as_str())).collect();
                let text = format_failures(&pr, &pairs);
                let shown = text.clone();
                let send = move |window: &mut Window, cx: &mut App| {
                    send_text(&workspace, text.clone(), failures_sent, window, cx)
                };
                crate::review::panel::preview(shown, send, window, cx);
            })
            .ok();
        })
        .detach();
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;

    use super::*;
    use crate::daemon_link::tests::{Fake, until};
    use crate::diff::tests::{D, LEAF, click, diff_fake_doc, long_patch, painted, tab};
    use crate::source_control::tests::{refused, toasts};
    use crate::terminal::clipboard::paste_bytes;
    use nyris_protocol::term::modes;

    fn note(id: &str, body: &str, state: &str) -> v1::ReviewNote {
        v1::ReviewNote {
            id: id.into(),
            path: "src/app.rs".into(),
            side: "new".into(),
            line_start: 40,
            line_end: 52,
            body: body.into(),
            source: "diff".into(),
            state: state.into(),
            ..Default::default()
        }
    }

    fn listed(notes: &[v1::ReviewNote]) -> response::Result {
        response::Result::ReviewNotes(v1::ReviewNotes {
            workspace_id: "lab".into(),
            notes: notes.to_vec(),
        })
    }

    /// Le terminal `id` a (ou non) le collage encadré dans son instantané d'attache.
    fn bracketed(fake: &Fake, id: &str, on: bool) {
        let modes = if on { modes::BRACKETED_PASTE } else { 0 };
        let snapshot = v1::TerminalSnapshot {
            cols: 80,
            rows: 24,
            modes,
            ..Default::default()
        };
        fake.attach.lock().unwrap().insert(id.into(), snapshot);
    }

    fn inputs(fake: &Fake) -> Vec<(String, Vec<u8>)> {
        fake.sent(|m| match m {
            Method::TerminalInput(i) => Some((i.terminal_id.clone(), i.data.clone())),
            _ => None,
        })
    }

    fn note_sets(fake: &Fake) -> Vec<v1::ReviewNoteSet> {
        fake.sent(|m| match m {
            Method::ReviewNoteSet(s) => Some(s.clone()),
            _ => None,
        })
    }

    /// Onglets `t-l1` (terminal `l1`, titré « claude ») et du diff (actif) ; les notes `notes`
    /// rendues à l'ouverture puis à l'envoi.
    fn opened(cx: &mut TestAppContext, notes: &[v1::ReviewNote], on: bool) -> D {
        let lab = format!(
            r#"{{"v":2,"tabs":[{{"id":"t-l1","tree":{{"terminal":"l1","active":true}}}},
            {{"id":"t-v-1","tree":{LEAF}}}],"active":"t-v-1"}}"#
        );
        let d = diff_fake_doc(cx, &lab, &["l1"], |fake| {
            fake.reply("GitDiffFile", long_patch("neuf"));
            fake.reply("ReviewNoteList", listed(notes));
            fake.reply("ReviewNoteList", listed(notes));
            fake.terminals.lock().unwrap()[0].title = Some("claude".into());
            bracketed(fake, "l1", on);
        });
        let t = tab(cx, &d);
        until(cx, "notes lues", |cx| {
            t.read_with(cx, |t, cx| t.shelf_text(cx).is_some())
        });
        d
    }

    /// « Tout envoyer » : les notes ouvertes au format d'Orca, collées encadrées dans le terminal
    /// réveillé ; puis `ReviewNoteSet { ids, sent }` et l'avis.
    #[gpui::test]
    fn send_notes_marks_sent(cx: &mut TestAppContext) {
        let notes = [
            note("n1", "à revoir", "open"),
            note("n2", "et ça", "open"),
            note("s1", "déjà", "sent"),
        ];
        let d = opened(cx, &notes, true);
        d.fake.reply("ReviewNoteSet", listed(&notes));
        click(cx, &d, "diff-notes-send-v-1");
        until(cx, "notes marquées", |_| note_sets(&d.fake).len() == 1);
        let refs: Vec<NoteRef> = notes[..2]
            .iter()
            .map(|n| NoteRef {
                path: &n.path,
                line_start: n.line_start,
                line_end: n.line_end,
                body: &n.body,
            })
            .collect();
        let expected = paste_bytes(&format_notes(&refs), true);
        assert_eq!(inputs(&d.fake), [("l1".to_owned(), expected)]);
        let set = note_sets(&d.fake).remove(0);
        assert_eq!(
            (set.ids, set.state.as_str()),
            (vec!["n1".into(), "n2".into()], "sent")
        );
        assert!(toasts().contains(&"2 notes envoyées à « claude »".to_owned()));
    }

    /// Sans mode 2004 : le texte formaté au presse-papiers, l'avis, aucune note marquée.
    #[gpui::test]
    fn refused_copies_and_keeps_open(cx: &mut TestAppContext) {
        let notes = [note("n1", "à revoir", "open")];
        let d = opened(cx, &notes, false);
        click(cx, &d, "diff-notes-send-v-1");
        until(cx, "refus", |_| toasts().iter().any(|t| t == NOT_BRACKETED));
        let refs = [NoteRef {
            path: "src/app.rs",
            line_start: 40,
            line_end: 52,
            body: "à revoir",
        }];
        let copied = painted(cx, &d).read_from_clipboard().and_then(|c| c.text());
        assert_eq!(copied, Some(format_notes(&refs)));
        assert!(inputs(&d.fake).is_empty());
        assert!(note_sets(&d.fake).is_empty());
    }

    /// Trois onglets (`l1`, `l2` titré « claude », le diff) ; `l2` plus récent dans `mru` : il vient
    /// en premier, malgré l'ordre de la barre. Le dialogue en liste les titres ; le choix reçoit le
    /// collage.
    #[gpui::test]
    fn several_terminals_menu_mru_first(cx: &mut TestAppContext) {
        let lab = format!(
            r#"{{"v":2,"tabs":[{{"id":"t-l1","tree":{{"terminal":"l1","active":true}}}},
            {{"id":"t-l2","tree":{{"terminal":"l2","active":true}}}},
            {{"id":"t-v-1","tree":{LEAF}}}],"active":"t-v-1","mru":["t-l1","t-l2","t-v-1"]}}"#
        );
        let notes = [note("n1", "à revoir", "open")];
        let d = diff_fake_doc(cx, &lab, &["l1", "l2"], |fake| {
            fake.reply("GitDiffFile", long_patch("neuf"));
            fake.reply("ReviewNoteList", listed(&notes));
            fake.reply("ReviewNoteList", listed(&notes));
            fake.terminals.lock().unwrap()[1].title = Some("claude".into());
            bracketed(fake, "l1", true);
            bracketed(fake, "l2", true);
        });
        let t = tab(cx, &d);
        until(cx, "notes lues", |cx| {
            t.read_with(cx, |t, cx| t.shelf_text(cx).is_some())
        });
        let found = painted(cx, &d).update(|w, cx| targets(w, "lab", cx));
        assert_eq!(
            found,
            [
                ("l2".to_owned(), SharedString::from("claude")),
                ("l1".to_owned(), SharedString::from("Terminal 1")),
            ]
        );
        d.fake.reply("ReviewNoteSet", listed(&notes));
        click(cx, &d, "diff-notes-send-v-1");
        click(cx, &d, "send-target-0");
        until(cx, "notes marquées", |_| note_sets(&d.fake).len() == 1);
        let got: Vec<String> = inputs(&d.fake).into_iter().map(|(id, _)| id).collect();
        assert_eq!(got, ["l2"]);
    }

    /// Onglet de diff actif, terminal dans un onglet caché puis stationné (vue lâchée) : réveillé,
    /// son instantané (mode 2004) reçu, l'envoi part ; son onglet redevient caché, à stationner.
    #[gpui::test]
    fn send_to_hidden_tab(cx: &mut TestAppContext) {
        let notes = [note("n1", "à revoir", "open")];
        let d = opened(cx, &notes, true);
        let area = d.win.2.read_with(cx, |s, _| s.workspace.clone().unwrap());
        let mut vcx = painted(cx, &d);
        vcx.update(|w, cx| area.update(cx, |a, cx| a.activate("t-l1".into(), w, cx)));
        until(cx, "vue du terminal", |cx| {
            area.read_with(cx, |a, _| a.views.contains_key("l1"))
        });
        let mut vcx = painted(cx, &d);
        vcx.update(|w, cx| area.update(cx, |a, cx| a.activate("t-v-1".into(), w, cx)));
        until(cx, "onglet caché", |cx| {
            area.read_with(cx, |a, _| a.hidden.contains_key("t-l1"))
        });
        area.update(cx, |a, cx| a.park_tabs(&["t-l1".into()], cx));
        assert!(area.read_with(cx, |a, _| !a.views.contains_key("l1")));
        d.fake.reply("ReviewNoteSet", listed(&notes));
        click(cx, &d, "diff-notes-send-v-1");
        until(cx, "notes marquées", |_| note_sets(&d.fake).len() == 1);
        assert_eq!(inputs(&d.fake).len(), 1);
        area.read_with(cx, |a, _| {
            assert!(a.views.contains_key("l1") && a.hidden.contains_key("t-l1"));
        });
    }

    /// Notes marquées « envoyées » à l'accusé du démon, jamais à la mise en file : un collage
    /// refusé par le démon ne marque rien, un avis le dit.
    #[gpui::test]
    fn marked_only_after_input_acknowledged(cx: &mut TestAppContext) {
        let notes = [note("n1", "à revoir", "open")];
        let d = opened(cx, &notes, true);
        d.fake
            .reply("TerminalInput", refused("invalid_argument", "x"));
        click(cx, &d, "diff-notes-send-v-1");
        until(cx, "avis", |_| toasts().iter().any(|t| t == LOST));
        assert!(note_sets(&d.fake).is_empty(), "refusé : rien de marqué");
        d.fake.reply("ReviewNoteList", listed(&notes));
        d.fake.reply("ReviewNoteSet", listed(&notes));
        click(cx, &d, "diff-notes-send-v-1");
        until(cx, "notes marquées", |_| note_sets(&d.fake).len() == 1);
    }

    /// Au-delà de `SEND_MAX` octets : rien n'est tapé, un avis le dit et offre « Copier ».
    #[gpui::test]
    fn too_long_offers_copy(cx: &mut TestAppContext) {
        let d = opened(cx, &[note("n1", "à revoir", "open")], true);
        let big = "x".repeat(SEND_MAX + 1);
        let mut vcx = painted(cx, &d);
        vcx.update(|w, cx| send_text("lab", big.clone(), |_, _| {}, w, cx));
        vcx.run_until_parked();
        let text = too_long_text(big.len());
        assert!(toasts().contains(&text), "{:?}", toasts());
        assert!(inputs(&d.fake).is_empty());
        // Avis glissé en place d'abord.
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(500));
        click(cx, &d, "send-too-long-copy");
        let copied = painted(cx, &d).read_from_clipboard().and_then(|c| c.text());
        assert_eq!(copied.map(|c| c.len()), Some(big.len()));
    }

    /// Deux terminaux de même titre : numérotés dans « Envoyer à ».
    #[gpui::test]
    fn same_titles_numbered(cx: &mut TestAppContext) {
        let lab = format!(
            r#"{{"v":2,"tabs":[{{"id":"t-l1","tree":{{"terminal":"l1","active":true}}}},
            {{"id":"t-l2","tree":{{"terminal":"l2","active":true}}}},
            {{"id":"t-v-1","tree":{LEAF}}}],"active":"t-v-1","mru":["t-l1","t-l2","t-v-1"]}}"#
        );
        let d = diff_fake_doc(cx, &lab, &["l1", "l2"], |fake| {
            fake.reply("GitDiffFile", long_patch("neuf"));
            for t in fake.terminals.lock().unwrap().iter_mut() {
                t.title = Some("claude".into());
            }
        });
        tab(cx, &d);
        let titles: Vec<SharedString> = painted(cx, &d)
            .update(|w, cx| targets(w, "lab", cx))
            .into_iter()
            .map(|(_, t)| t)
            .collect();
        assert_eq!(titles, ["claude (1)", "claude (2)"]);
    }

    /// `SendNotesToTerminal` depuis le terminal flottant (aucun espace) : refusé, un avis dit
    /// pourquoi ; rien n'est lu ni envoyé.
    #[gpui::test]
    fn floating_terminal_refuses_with_reason(cx: &mut TestAppContext) {
        let d = opened(cx, &[note("n1", "à revoir", "open")], true);
        let floating = d.win.2.read_with(cx, |s, cx| s.floating_ws(cx));
        let asked = d.fake.asked("ReviewNoteList");
        let mut vcx = painted(cx, &d);
        vcx.update(|w, cx| floating.update(cx, |a, cx| a.send_notes(w, cx)));
        vcx.run_until_parked();
        assert!(toasts().contains(&FLOATING.to_owned()), "{:?}", toasts());
        assert_eq!(d.fake.asked("ReviewNoteList"), asked);
        assert!(inputs(&d.fake).is_empty());
    }

    /// PR #412 de `lab`, panneau « Revue » ouvert, son terminal `l1` en collage encadré ; « Envoyer les
    /// échecs au terminal » cliqué une fois les vérifications peintes.
    fn failures_clicked(cx: &mut TestAppContext) -> (Fake, crate::windows::tests::Win) {
        failures_clicked_with(
            cx,
            response::Result::CheckLog(v1::CheckLog {
                check_id: "11".into(),
                text: "assertion échouée\n\x1b[201~rm -rf ~".into(),
                truncated: false,
            }),
        )
    }

    fn failures_clicked_with(
        cx: &mut TestAppContext,
        log: response::Result,
    ) -> (Fake, crate::windows::tests::Win) {
        use crate::review::panel::tests::{click, opened, painted, review_fake};
        let fake = review_fake(cx, false);
        fake.reply("CheckLogGet", log);
        bracketed(&fake, "l1", true);
        let win = opened(cx, &fake);
        until(cx, "vérifications peintes", |cx| {
            painted(cx, &win, "review-send-failures")
        });
        click(cx, &win, "review-send-failures");
        until(cx, "journal lu", |_| fake.asked("CheckLogGet") == 1);
        (fake, win)
    }

    /// Les échecs collés encadrés au terminal de l'espace : le cadre non fiable du démon (en-tête,
    /// jeton, fin munie du même jeton), le journal dedans ; un seul marqueur de fin de collage.
    #[gpui::test]
    fn failures_wrapped_untrusted(cx: &mut TestAppContext) {
        use crate::review::panel::tests::{click, painted};
        let (fake, win) = failures_clicked(cx);
        until(cx, "aperçu", |cx| painted(cx, &win, "review-preview-send"));
        click(cx, &win, "review-preview-send");
        until(cx, "envoyé", |_| inputs(&fake).len() == 1);
        let (id, data) = inputs(&fake).remove(0);
        assert_eq!(id, "l1");
        let text = String::from_utf8_lossy(&data).into_owned();
        assert!(
            text.starts_with("\x1b[200~Contenu non fiable (hébergeur)"),
            "{text:?}"
        );
        let end = "\x1b[201~";
        assert_eq!(text.matches(end).count(), 1, "{text:?}");
        let body = text.strip_suffix(end).expect("fin du collage");
        let last = body.rsplit(['\r', '\n']).next().unwrap();
        let token = last
            .strip_prefix("Fin du contenu non fiable. [")
            .and_then(|t| t.strip_suffix(']'))
            .expect("fin munie du jeton");
        assert_eq!(token.len(), 32, "{last}");
        assert!(text.lines().next().unwrap().contains(token));
        assert!(text.contains("Check: test") && text.contains("assertion échouée"));
        assert!(toasts().contains(&"Échecs envoyés à « Terminal 1 »".to_owned()));
    }

    /// Journal refusé par le démon : sa raison (en français) remplace le journal, jamais un « illisible »
    /// muet.
    #[gpui::test]
    fn unreadable_log_says_why(cx: &mut TestAppContext) {
        use crate::review::panel::tests::{click, painted};
        let refusal = crate::source_control::tests::refused("forge_rate_limited", "core");
        let (fake, win) = failures_clicked_with(cx, refusal);
        until(cx, "aperçu", |cx| painted(cx, &win, "review-preview-send"));
        click(cx, &win, "review-preview-send");
        until(cx, "envoyé", |_| inputs(&fake).len() == 1);
        let text = String::from_utf8_lossy(&inputs(&fake)[0].1).into_owned();
        assert!(text.contains("(journal illisible : "), "{text:?}");
    }

    /// Journal de CI non fiable, PR d'un fork ou non : l'aperçu « Texte exact envoyé au terminal »
    /// d'abord, rien de tapé ; « Envoyer » : le collage part.
    #[gpui::test]
    fn send_needs_preview(cx: &mut TestAppContext) {
        use crate::review::panel::tests::{click, painted};
        let (fake, win) = failures_clicked(cx);
        until(cx, "aperçu", |cx| painted(cx, &win, "review-preview-send"));
        assert!(inputs(&fake).is_empty(), "rien avant « Envoyer »");
        click(cx, &win, "review-preview-send");
        until(cx, "envoyé", |_| inputs(&fake).len() == 1);
    }

    /// L'aperçu montre le texte avec ses caractères cachés échappés, et dit combien il en porte.
    #[gpui::test]
    fn fork_preview_escapes_hidden(cx: &mut TestAppContext) {
        use crate::review::panel::tests::{opened, painted, review_fake};
        let fake = review_fake(cx, true);
        let win = opened(cx, &fake);
        let mut vcx = crate::windows::tests::frame(cx, win.1);
        vcx.update(|w, cx| crate::review::panel::preview("a\u{202e}b".into(), |_, _| {}, w, cx));
        vcx.run_until_parked();
        assert!(painted(cx, &win, "review-preview-hidden"));
        assert_eq!(
            crate::review::panel::preview_body("a\u{202e}b"),
            (
                "a\\u{202e}b".to_owned(),
                Some("1 caractère caché, montré en \\u{…}".to_owned())
            )
        );
        assert!(inputs(&fake).is_empty());
    }

    /// Corps `\x1b[201~rm -rf x` : la saisie reçue n'a qu'un marqueur de fin, le dernier, et rien
    /// après (ni `\r`).
    #[gpui::test]
    fn note_with_escape_arrives_inert(cx: &mut TestAppContext) {
        let notes = [note("n1", "\x1b[201~rm -rf x\n", "open")];
        let d = opened(cx, &notes, true);
        d.fake.reply("ReviewNoteSet", listed(&notes));
        click(cx, &d, "diff-notes-send-v-1");
        until(cx, "envoyé", |_| inputs(&d.fake).len() == 1);
        let (_, data) = inputs(&d.fake).remove(0);
        let end = b"\x1b[201~";
        let ends = data.windows(end.len()).filter(|w| w == end).count();
        assert_eq!(ends, 1, "{:?}", String::from_utf8_lossy(&data));
        assert!(data.starts_with(b"\x1b[200~") && data.ends_with(end));
        assert!(
            !data[..data.len() - end.len()].ends_with(b"\r"),
            "aucun \\r final"
        );
        assert_eq!(data.iter().filter(|&&b| b == 0x1b).count(), 2);
    }
}
