//! Notes de revue (spec J5 §5.8). `Notes` : celles d'un espace, gardées par le démon, relues à
//! l'ouverture, à la connexion et sur `GitChanged{notes}`, partagées par les onglets de diff de
//! l'espace. Dans l'onglet : la saisie (⌘⇧A sur la sélection ou la ligne courante, le « + » de la
//! gouttière), les notes ouvertes et envoyées en annotations sous leur ligne, avec un marqueur de
//! gouttière, et l'étagère (« 4 notes ouvertes », « Tout envoyer », « Copier », « Tout résoudre »).
//!
//! Chemins : le diff montre les chemins échappés (`escape_hidden`), le démon garde le chemin du dépôt ;
//! le passage de l'un à l'autre se fait par le rang du fichier (`file_ix`, `patch_of`).

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, ClipboardItem, Context, Entity, Focusable as _, IntoElement,
    ParentElement, Role, SharedString, Styled, Subscription, Task, WeakEntity, Window, div,
    prelude::*,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::diff::{
    DiffAnnotation, DiffGutterMarker, DiffLinePosition, DiffLineRange, DiffSide,
};
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_runtime::review::{NoteRef, format_notes};
use nyris_ui::zoom::scaled;

use super::{BAR_HEIGHT, DiffTab, model};
use crate::daemon_link::{Link, LinkEvent};
use crate::source_control::{error_text, toast};

gpui::actions!(diff, [DiffAddNote]);

/// Marge et retrait d'une annotation de note.
const CARD_SPACE: f32 = 8.;

/// Notes d'un espace, telles que le démon les a rendues.
pub(crate) struct Notes {
    space: String,
    pub(crate) list: Vec<v1::ReviewNote>,
    _link: Option<Subscription>,
    _read: Task<()>,
}

/// Une entité `Notes` par espace, tant qu'un onglet la tient.
#[derive(Default)]
struct Registry(HashMap<String, WeakEntity<Notes>>);

impl gpui::Global for Registry {}

impl Notes {
    /// Les notes de `space` : l'entité déjà tenue par un autre onglet, sinon une neuve, lue.
    pub(crate) fn of(space: &str, cx: &mut App) -> Entity<Notes> {
        let held = cx
            .try_global::<Registry>()
            .and_then(|r| r.0.get(space))
            .and_then(WeakEntity::upgrade);
        if let Some(notes) = held {
            return notes;
        }
        let notes = cx.new(|cx| {
            let link = Link::global(cx).map(|link| cx.subscribe(&link, Self::link_event));
            let mut notes = Notes {
                space: space.to_owned(),
                list: Vec::new(),
                _link: link,
                _read: Task::ready(()),
            };
            notes.reload(cx);
            notes
        });
        let registry = &mut cx.default_global::<Registry>().0;
        registry.retain(|_, n| n.upgrade().is_some());
        registry.insert(space.to_owned(), notes.downgrade());
        notes
    }

    fn link_event(&mut self, _: Entity<Link>, e: &LinkEvent, cx: &mut Context<Self>) {
        match e {
            LinkEvent::Connected { .. } => self.reload(cx),
            LinkEvent::Event(v1::Event {
                kind: Some(v1::event::Kind::GitChanged(c)),
            }) if c.workspace_id == self.space && c.kinds.iter().any(|k| k == "notes") => {
                self.reload(cx)
            }
            _ => {}
        }
    }

    /// Relues ; une erreur se tait (un démon J5a n'a pas de notes, le diff le dit déjà).
    fn reload(&mut self, cx: &mut Context<Self>) {
        let conn = Link::global(cx).and_then(|l| l.read(cx).connection());
        let Some(conn) = conn.filter(|_| !self.space.is_empty()) else {
            return;
        };
        let space = self.space.clone();
        let task = crate::sidebar::call(cx, async move { conn.review_note_list(&space).await });
        self._read = cx.spawn(async move |this, cx| {
            if let Ok(list) = task.await {
                this.update(cx, |n, cx| n.take(list, cx)).ok();
            }
        });
    }

    fn take(&mut self, list: v1::ReviewNotes, cx: &mut Context<Self>) {
        self.list = list.notes;
        cx.notify();
    }

    /// `req` envoyée pour l'espace ; faite : la liste rendue ; refusée : son texte. `done(faite)`
    /// ensuite.
    pub(crate) fn set(
        &mut self,
        mut req: v1::ReviewNoteSet,
        cx: &mut Context<Self>,
        done: impl FnOnce(bool, &mut App) + 'static,
    ) {
        req.workspace_id = self.space.clone();
        let Some(conn) = Link::global(cx).and_then(|l| l.read(cx).connection()) else {
            crate::terminal::view::offline_hint(cx);
            return done(false, cx);
        };
        let task = crate::sidebar::call(cx, async move { conn.review_note_set(req).await });
        cx.spawn(async move |this, cx| {
            let got = task.await;
            this.update(cx, |n, cx| match got {
                Ok(list) => {
                    n.take(list, cx);
                    done(true, cx);
                }
                Err(e) => {
                    let text = error_text(&e);
                    toast(Notification::error(text.clone()), &text, cx);
                    done(false, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Notes ouvertes (ni envoyées ni résolues).
    pub(crate) fn open(&self) -> impl Iterator<Item = &v1::ReviewNote> {
        self.list.iter().filter(|n| n.state == "open")
    }

    /// Notes montrées dans le diff : ouvertes et envoyées.
    fn shown(&self) -> impl Iterator<Item = &v1::ReviewNote> {
        self.list.iter().filter(|n| n.state != "resolved")
    }
}

/// Saisie d'une note ouverte sous sa ligne : le chemin du dépôt, le côté et les lignes à envoyer ;
/// `at` : sa place dans le diff (chemin montré). `editing` : la note modifiée.
pub(crate) struct Composer {
    pub(crate) input: Entity<TextareaState>,
    path: String,
    side: DiffSide,
    lines: (u32, u32),
    at: Option<DiffLinePosition>,
    shown_path: SharedString,
    editing: Option<String>,
    /// Texte à l'ouverture : la saisie qui en diffère ne cède pas la place (`COMPOSING`).
    initial: String,
    /// Envoyée, réponse attendue : un second « Ajouter la note » est ignoré.
    saving: bool,
    _enter: Subscription,
}

/// Contenu d'une annotation.
enum Card {
    Note {
        id: String,
        label: String,
        body: String,
        sent: bool,
    },
    /// La saisie ; `pr` : dans la page d'une PR où commenter est permis (deux boutons).
    Composer(Entity<TextareaState>, bool),
    /// Un fil de la PR (page de PR, onglet « Fichiers »).
    Thread {
        id: String,
        label: String,
        comments: Vec<(String, String)>,
        outdated: bool,
        resolved: bool,
    },
}

/// La PR d'une page (onglet « Fichiers » de la vue `review`) : ses fils en annotations, et « Commenter
/// sur la PR » à côté de « Note locale ».
#[derive(Clone)]
pub(crate) struct PrLink {
    pub(crate) project: String,
    pub(crate) number: u32,
    /// Tête vue par l'utilisateur : `expected_head` du commentaire.
    pub(crate) head: String,
    pub(crate) threads: Vec<v1::ReviewThread>,
    /// Un espace du projet porte la PR : le démon accepte un commentaire (sinon, lecture seule).
    pub(crate) writable: bool,
    /// Commentaire publié : la page relit.
    pub(crate) posted: Rc<dyn Fn(&mut App)>,
}

/// Corps d'un commentaire tapé au plus (caractères), avant tout envoi.
pub(crate) const BODY_MAX: usize = 65_536;

/// Ligne `new_line` du côté nouveau du patch unifié `text` : son numéro du côté ancien si c'est une ligne
/// de contexte (dans un bloc ou entre deux), `None` si elle est ajoutée. GitLab exige les deux numéros
/// d'une ligne de contexte.
pub(crate) fn old_line_of(text: &str, new_line: u32) -> Option<u32> {
    // Décalage (nouveau − ancien) accumulé avant la ligne.
    let mut delta: i64 = 0;
    let mut lines = text.lines().peekable();
    while let Some(l) = lines.next() {
        let Some(head) = l.strip_prefix("@@ -") else {
            continue;
        };
        let nums = |s: &str| -> Option<(u32, u32)> {
            let (a, b) = s.split_once(',').unwrap_or((s, "1"));
            Some((a.parse().ok()?, b.parse().ok()?))
        };
        let (old, new) = head.split_once(" +")?;
        let (old_start, _) = nums(old)?;
        let (new_start, _) = nums(new.split(' ').next()?)?;
        if new_line < new_start {
            break;
        }
        let (mut o, mut n) = (old_start, new_start);
        while let Some(body) = lines.next_if(|b| !b.starts_with("@@ ")) {
            match body.chars().next() {
                Some('+') if n == new_line => return None,
                Some('+') => n += 1,
                Some('-') => o += 1,
                Some('\\') => {}
                _ if n == new_line => return Some(o),
                _ => (o, n) = (o + 1, n + 1),
            }
        }
        delta = i64::from(n) - i64::from(o);
    }
    u32::try_from(i64::from(new_line) - delta).ok()
}

const COMPOSER_ID: &str = "note-composer";

/// Corps d'une note sur sa carte : caractères cachés échappés, sauf les insécables d'un texte
/// français (U+00A0, U+202F), gardés comme le fait « Copier » (`review::escape`).
fn shown_body(body: &str) -> String {
    crate::sidebar::trust::escape_hidden_keeping_french_spaces(body).0
}

/// Une saisie changée ne cède pas la place à une autre.
pub(crate) const COMPOSING: &str =
    "Une note est en cours de saisie : ajoutez-la ou annulez-la d'abord";

fn side_name(side: DiffSide) -> &'static str {
    match side {
        DiffSide::Original => "old",
        DiffSide::Modified => "new",
    }
}

/// « Fichier », « Ligne 40 » ou « Lignes 40–52 ».
/// Nom d'une note pour le lecteur d'écran : « Note ligne 48 : <début du corps> », corps déjà
/// échappé (`shown_body`), sa première ligne, 80 caractères au plus.
fn note_name(label: &str, body: &str) -> String {
    const START: usize = 80;
    let first = body.lines().next().unwrap_or_default();
    let mut start: String = first.chars().take(START).collect();
    if first.chars().count() > START {
        start.push('…');
    }
    format!("Note {} : {start}", label.to_lowercase())
}

fn lines_label(start: u32, end: u32) -> String {
    match (start, end) {
        (_, 0) => "Fichier".into(),
        (a, b) if a != b => format!("Lignes {a}–{b}"),
        (_, b) => format!("Ligne {b}"),
    }
}

impl DiffTab {
    /// ⌘⇧A : la sélection de lignes, sinon la ligne courante (cliquée, sinon la première visible).
    pub(crate) fn add_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = &self.state else {
            return;
        };
        let state = state.read(cx);
        let range = state.selected_lines().or_else(|| {
            let p = self
                .last_line
                .clone()
                .filter(|p| state.has_line(p))
                .or_else(|| state.top_visible_line(DiffSide::Modified))?;
            Some(DiffLineRange::new(
                p.path().clone(),
                p.side(),
                p.line(),
                p.line(),
            ))
        });
        if let Some(range) = range {
            self.compose(&range, window, cx);
        }
    }

    /// Saisie d'une note sur `range` (⌘⇧A, « + » de la gouttière). Un intervalle à cheval sur les deux
    /// côtés (diff unifié) se réduit à sa dernière ligne : les numéros d'un côté ne bornent pas l'autre.
    pub(crate) fn compose(
        &mut self,
        range: &DiffLineRange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (side, a, b) = match range.side() == range.end_side() {
            true => (
                range.side(),
                range.start().min(range.end()),
                range.start().max(range.end()),
            ),
            false => (range.end_side(), range.end(), range.end()),
        };
        let Some(ix) = self.file_ix(range.path()) else {
            return;
        };
        let Some(path) = self.patch_of(ix).map(|p| p.path.clone()) else {
            return;
        };
        let at = DiffLinePosition::new(range.path().clone(), side, b);
        let lines = (a as u32, b as u32);
        self.open_composer(
            path,
            side,
            lines,
            Some(at),
            range.path().clone(),
            None,
            "",
            window,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn open_composer(
        &mut self,
        path: String,
        side: DiffSide,
        lines: (u32, u32),
        at: Option<DiffLinePosition>,
        shown_path: SharedString,
        editing: Option<String>,
        body: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Une saisie changée est du texte de l'utilisateur : jamais remplacée sans lui.
        if let Some(c) = &self.composer {
            let typed = c.input.read(cx).value();
            if !typed.trim().is_empty() && typed.as_ref() != c.initial {
                c.input.read(cx).focus_handle(cx).focus(window, cx);
                toast(Notification::warning(COMPOSING), COMPOSING, cx);
                return;
            }
        }
        let body = body.to_owned();
        let initial = body.clone();
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 12)
                .placeholder("Note…")
                .default_value(body)
        });
        let enter = cx.subscribe_in(&input, window, |t, _, e: &InputEvent, _, cx| {
            if let InputEvent::PressEnter {
                secondary: true, ..
            } = e
            {
                t.save_note(cx);
            }
        });
        input.read(cx).focus_handle(cx).focus(window, cx);
        self.composer = Some(Composer {
            input,
            path,
            side,
            lines,
            at,
            shown_path,
            editing,
            initial,
            saving: false,
            _enter: enter,
        });
        self.set_note_open(true, cx);
        cx.notify();
    }

    /// « Ajouter la note » / ⌘↩ : envoyée ; la saisie se ferme une fois la note gardée (refusée : elle
    /// reste, texte compris).
    pub(crate) fn save_note(&mut self, cx: &mut Context<Self>) {
        let Some(c) = &mut self.composer else {
            return;
        };
        let body = c.input.read(cx).value().to_string();
        if body.trim().is_empty() || c.saving {
            return;
        }
        c.saving = true;
        let note = v1::ReviewNote {
            id: c.editing.clone().unwrap_or_default(),
            path: c.path.clone(),
            side: side_name(c.side).into(),
            line_start: c.lines.0,
            line_end: c.lines.1,
            body,
            ..Default::default()
        };
        let req = v1::ReviewNoteSet {
            note: Some(note),
            ..Default::default()
        };
        let this = cx.entity().downgrade();
        self.notes.update(cx, |n, cx| {
            n.set(req, cx, move |ok, cx| {
                this.update(cx, |t, cx| match ok {
                    true => t.close_composer(cx),
                    false => {
                        if let Some(c) = &mut t.composer {
                            c.saving = false;
                        }
                    }
                })
                .ok();
            })
        });
    }

    /// « Annuler », ou la note gardée.
    pub(crate) fn close_composer(&mut self, cx: &mut Context<Self>) {
        self.composer = None;
        self.set_note_open(false, cx);
        cx.notify();
    }

    fn note_set(&mut self, req: v1::ReviewNoteSet, cx: &mut Context<Self>) {
        self.notes.update(cx, |n, cx| n.set(req, cx, |_, _| {}));
    }

    /// « Résoudre » ; « Tout résoudre » : chaque note montrée (ouverte ou envoyée).
    pub(crate) fn resolve_notes(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        let req = v1::ReviewNoteSet {
            ids,
            state: "resolved".into(),
            ..Default::default()
        };
        self.note_set(req, cx);
    }

    fn delete_note(&mut self, id: String, cx: &mut Context<Self>) {
        let req = v1::ReviewNoteSet {
            note: Some(v1::ReviewNote {
                id,
                ..Default::default()
            }),
            delete: true,
            ..Default::default()
        };
        self.note_set(req, cx);
    }

    /// « Modifier » : la saisie à la place de la note, son texte repris.
    fn edit_note(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = self
            .notes
            .read(cx)
            .list
            .iter()
            .find(|n| n.id == id)
            .cloned()
        else {
            return;
        };
        let Some((shown_path, at)) = self.note_place(&note) else {
            return;
        };
        let side = match note.side.as_str() {
            "old" => DiffSide::Original,
            _ => DiffSide::Modified,
        };
        self.open_composer(
            note.path,
            side,
            (note.line_start, note.line_end),
            at,
            shown_path,
            Some(note.id),
            &note.body,
            window,
            cx,
        );
    }

    /// « Copier » : les notes ouvertes au format d'Orca, état inchangé ; `format_notes` échappe déjà
    /// sens d'écriture, invisibles et contrôles.
    pub(crate) fn copy_notes(&self, cx: &mut App) {
        let notes = self.notes.read(cx);
        let refs: Vec<NoteRef> = notes
            .open()
            .map(|n| NoteRef {
                path: &n.path,
                line_start: n.line_start,
                line_end: n.line_end,
                body: &n.body,
            })
            .collect();
        cx.write_to_clipboard(ClipboardItem::new_string(format_notes(&refs)));
    }

    /// Place d'une note dans le diff : le chemin montré de son fichier, et sa ligne (`None` : tout le
    /// fichier) ; `None` : fichier pas montré.
    fn note_place(
        &self,
        note: &v1::ReviewNote,
    ) -> Option<(SharedString, Option<DiffLinePosition>)> {
        let ix = (0..self.files.len())
            .find(|&ix| self.patch_of(ix).is_some_and(|p| p.path == note.path))?;
        let shown = self.files[ix].path().clone();
        let side = match note.side.as_str() {
            "old" => DiffSide::Original,
            _ => DiffSide::Modified,
        };
        let at = (note.line_end > 0)
            .then(|| DiffLinePosition::new(shown.clone(), side, note.line_end as usize));
        Some((shown, at))
    }

    /// Annotations (notes montrées et saisie), marqueurs de gouttière des notes, et le contenu de
    /// chaque annotation.
    fn note_cards(
        &self,
        cx: &App,
    ) -> (
        Vec<DiffAnnotation>,
        Vec<DiffGutterMarker>,
        HashMap<String, Card>,
    ) {
        let mut annotations = Vec::new();
        let mut markers = Vec::new();
        let mut cards = HashMap::new();
        let editing = self.composer.as_ref().and_then(|c| c.editing.as_deref());
        for note in self.notes.read(cx).shown() {
            if editing == Some(note.id.as_str()) {
                continue;
            }
            let Some((shown, at)) = self.note_place(note) else {
                continue;
            };
            let id = format!("note-{}", note.id);
            let label = lines_label(note.line_start, note.line_end);
            match at {
                Some(at) => {
                    let marker = DiffGutterMarker::new(SharedString::from(id.clone()), at.clone())
                        .with_label(format!("Note : {}", label.to_lowercase()));
                    markers.push(marker);
                    annotations.push(DiffAnnotation::line(SharedString::from(id.clone()), at));
                }
                None => {
                    annotations.push(DiffAnnotation::file(SharedString::from(id.clone()), shown))
                }
            }
            let body = shown_body(&note.body);
            let sent = note.state == "sent";
            let card = Card::Note {
                id: note.id.clone(),
                label,
                body,
                sent,
            };
            cards.insert(id, card);
        }
        if let Some(c) = &self.composer {
            let id = SharedString::from(COMPOSER_ID);
            annotations.push(match &c.at {
                Some(at) => DiffAnnotation::line(id, at.clone()),
                None => DiffAnnotation::file(id, c.shown_path.clone()),
            });
            let pr = self.pr.as_ref().is_some_and(|p| p.writable);
            cards.insert(COMPOSER_ID.into(), Card::Composer(c.input.clone(), pr));
        }
        if let Some(pr) = &self.pr {
            self.thread_cards(pr, cx, &mut annotations, &mut cards);
        }
        (annotations, markers, cards)
    }

    /// Fils de la PR en annotations : sous leur ligne et de leur côté ; périmé, sans ligne ou hors du diff
    /// montré : en tête de son fichier (jamais perdu). Fichier pas encore chargé : à son arrivée.
    fn thread_cards(
        &self,
        pr: &PrLink,
        cx: &App,
        annotations: &mut Vec<DiffAnnotation>,
        cards: &mut HashMap<String, Card>,
    ) {
        let state = self.state.as_ref().map(|s| s.read(cx));
        for t in &pr.threads {
            let Some(ix) = (0..self.files.len())
                .find(|&ix| self.patch_of(ix).is_some_and(|p| p.path == t.path))
            else {
                continue;
            };
            let shown = self.files[ix].path().clone();
            let side = match t.side.as_str() {
                "LEFT" => DiffSide::Original,
                _ => DiffSide::Modified,
            };
            let at = (!t.outdated && t.line > 0)
                .then(|| DiffLinePosition::new(shown.clone(), side, t.line as usize))
                .filter(|p| state.is_some_and(|s| s.has_line(p)));
            let id = format!("thread-{}", t.id);
            annotations.push(match at {
                Some(at) => DiffAnnotation::line(SharedString::from(id.clone()), at),
                None => DiffAnnotation::file(SharedString::from(id.clone()), shown),
            });
            let label = match t.line {
                0 => "Fichier".to_owned(),
                l => format!("Ligne {l}"),
            };
            let comments = t
                .comments
                .iter()
                .map(|c| {
                    let body: String = shown_body(&c.body).chars().take(2_000).collect();
                    (crate::review::one_line(&c.author, 40), body)
                })
                .collect();
            let card = Card::Thread {
                id: t.id.clone(),
                label,
                comments,
                outdated: t.outdated,
                resolved: t.resolved,
            };
            cards.insert(id, card);
        }
    }

    /// Annotations des fils (tests) : (identifiant, ligne ; `None` en tête de fichier).
    #[cfg(test)]
    pub(crate) fn thread_places(&self, cx: &App) -> Vec<(String, Option<usize>)> {
        let mut annotations = Vec::new();
        let mut cards = HashMap::new();
        if let Some(pr) = &self.pr {
            self.thread_cards(pr, cx, &mut annotations, &mut cards);
        }
        annotations
            .iter()
            .map(|a| (a.id().to_string(), a.position().map(|p| p.line())))
            .collect()
    }

    /// « Commenter sur la PR » : la saisie en commentaire de ligne (`LINE_COMMENT`) sur la tête vue, son
    /// côté et sa dernière ligne ; ligne de contexte : ses deux numéros ; fichier renommé : son ancien nom.
    /// Publiée : la saisie se ferme et la page relit ; refusée : elle reste, texte compris.
    pub(crate) fn pr_comment(&mut self, cx: &mut Context<Self>) {
        let (Some(c), Some(pr)) = (&self.composer, &self.pr) else {
            return;
        };
        let body = c.input.read(cx).value().to_string();
        if body.trim().is_empty() || c.saving || !pr.writable {
            return;
        }
        if body.chars().count() > BODY_MAX {
            let text = "65 536 caractères au plus : rien envoyé";
            return toast(Notification::warning(text), text, cx);
        }
        let ix =
            (0..self.files.len()).find(|&ix| self.patch_of(ix).is_some_and(|p| p.path == c.path));
        let (line, right) = (c.lines.1, c.side == DiffSide::Modified);
        let old_line = match (right, ix.and_then(|ix| self.patch_of(ix))) {
            (
                true,
                Some(v1::DiffPatch {
                    body: Some(v1::diff_patch::Body::Text(text)),
                    ..
                }),
            ) => old_line_of(text, line).unwrap_or(0),
            _ => 0,
        };
        let old_path = match (&self.combined, ix) {
            (Some(comb), Some(ix)) => comb.summary.files.get(ix).map(|e| e.old_path.clone()),
            _ => self.spec.old_path.clone(),
        }
        .filter(|o| !o.is_empty() && *o != c.path)
        .unwrap_or_default();
        let req = v1::ReviewAction {
            project_id: pr.project.clone(),
            number: pr.number,
            kind: v1::ReviewActionKind::LineComment.into(),
            body,
            path: c.path.clone(),
            line,
            side: if right { "RIGHT" } else { "LEFT" }.into(),
            expected_head: pr.head.clone(),
            old_line,
            old_path,
            ..Default::default()
        };
        let Some(conn) = self.doc.read(cx).conn.clone() else {
            return crate::terminal::view::offline_hint(cx);
        };
        let posted = pr.posted.clone();
        if let Some(c) = &mut self.composer {
            c.saving = true;
        }
        let task = crate::sidebar::call(cx, async move { conn.review_action(req).await });
        cx.spawn(async move |this, cx| {
            let got = task.await;
            this.update(cx, |t, cx| match got {
                Ok(()) => {
                    t.close_composer(cx);
                    let text = "Commentaire publié sur la PR";
                    toast(Notification::success(text), text, cx);
                    posted(cx);
                }
                Err(e) => {
                    if let Some(c) = &mut t.composer {
                        c.saving = false;
                    }
                    let text = crate::review::error_text(&e);
                    toast(Notification::error(text.clone()), &text, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// `diff` avec les notes : annotations, marqueurs (après ceux des blocs : un seul par ligne) et
    /// le « + » de la gouttière.
    pub(crate) fn with_notes(
        &self,
        diff: gpui_kit::component::diff::Diff,
        mut markers: Vec<DiffGutterMarker>,
        cx: &mut Context<Self>,
    ) -> (gpui_kit::component::diff::Diff, Vec<DiffGutterMarker>) {
        let (annotations, notes, cards) = self.note_cards(cx);
        markers.extend(notes);
        let cards = Rc::new(cards);
        let (this, add) = (cx.entity().downgrade(), cx.entity().downgrade());
        let leaf = self.leaf.clone();
        let diff = diff
            .annotations(annotations)
            .render_annotation(move |a, _, cx| {
                let key = a.id().to_string();
                match cards.get(&key) {
                    Some(card) => card_element(card, &leaf, this.clone(), cx),
                    None => div().into_any_element(),
                }
            })
            .on_add_annotation(move |range, window, cx| {
                add.update(cx, |t, cx| t.compose(range, window, cx)).ok();
            });
        (diff, markers)
    }

    /// « 4 notes ouvertes », « 1 note ouverte » ; `None` sans note ouverte.
    pub(crate) fn shelf_text(&self, cx: &App) -> Option<String> {
        match self.notes.read(cx).open().count() {
            0 => None,
            1 => Some("1 note ouverte".to_owned()),
            n => Some(format!("{} notes ouvertes", model::grouped(n as u64))),
        }
    }

    /// Étagère en tête du diff : « 4 notes ouvertes », « Tout envoyer » (au terminal, `send`),
    /// « Copier », « Tout résoudre » ; rien sans note ouverte.
    pub(crate) fn shelf(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let text = self.shelf_text(cx)?;
        let shown: Vec<String> = self.notes.read(cx).shown().map(|n| n.id.clone()).collect();
        let button = |this: &Self, what: &str, label: &'static str| {
            let selector = this.selector(what);
            Button::new(SharedString::from(selector.clone()))
                .debug_selector(move || selector.clone())
                .label(label)
                .ghost()
                .xsmall()
        };
        Some(
            h_flex()
                .debug_selector({
                    let s = self.selector("shelf");
                    move || s
                })
                .h(scaled(BAR_HEIGHT, cx))
                .flex_shrink_0()
                .px_2()
                .gap_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .text_xs()
                .child(text)
                .child(
                    button(self, "notes-send", "Tout envoyer").on_click(cx.listener(
                        |t, _, window, cx| {
                            super::send::send_notes(t.spec.workspace.clone(), window, cx)
                        },
                    )),
                )
                .child(
                    button(self, "notes-copy", "Copier")
                        .on_click(cx.listener(|t, _, _, cx| t.copy_notes(cx))),
                )
                .child(
                    button(self, "notes-resolve", "Tout résoudre").on_click(
                        cx.listener(move |t, _, _, cx| t.resolve_notes(shown.clone(), cx)),
                    ),
                )
                .into_any_element(),
        )
    }
}

/// Une annotation : la note (lignes, « envoyée », texte, « Modifier », « Résoudre », « Supprimer »),
/// ou la saisie (« Ajouter la note », « Annuler »).
fn card_element(
    card: &Card,
    leaf: &str,
    this: WeakEntity<DiffTab>,
    cx: &mut App,
) -> gpui::AnyElement {
    let space = scaled(CARD_SPACE, cx);
    let theme = cx.theme();
    let shell = v_flex()
        .mx(space)
        .my(space)
        .p(space)
        .gap_1()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .text_sm();
    let button = |what: &str, id: &str, label: &'static str| {
        let selector = match id {
            "" => format!("diff-{what}-{leaf}"),
            id => format!("diff-{what}-{id}-{leaf}"),
        };
        Button::new(SharedString::from(selector.clone()))
            .debug_selector(move || selector.clone())
            .label(label)
            .ghost()
            .xsmall()
    };
    match card {
        Card::Composer(input, pr) => {
            let (save, cancel, post) = (this.clone(), this.clone(), this);
            let save_label = if *pr {
                "Note locale"
            } else {
                "Ajouter la note"
            };
            shell
                .debug_selector({
                    let s = format!("diff-note-composer-{leaf}");
                    move || s
                })
                .child(Textarea::new(input).aria_label("Note de revue"))
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            button("note-save", "", save_label).on_click(move |_, _, cx| {
                                save.update(cx, |t, cx| t.save_note(cx)).ok();
                            }),
                        )
                        .when(*pr, |row| {
                            row.child(button("note-pr", "", "Commenter sur la PR").on_click(
                                move |_, _, cx| {
                                    post.update(cx, |t, cx| t.pr_comment(cx)).ok();
                                },
                            ))
                        })
                        .child(
                            button("note-cancel", "", "Annuler").on_click(move |_, _, cx| {
                                cancel.update(cx, |t, cx| t.close_composer(cx)).ok();
                            }),
                        ),
                )
                .into_any_element()
        }
        Card::Thread {
            id,
            label,
            comments,
            outdated,
            resolved,
        } => {
            let muted = theme.muted_foreground;
            let first = comments.first().map_or(String::new(), |(_, b)| b.clone());
            let name = format!(
                "Fil {} : {}",
                label.to_lowercase(),
                first.lines().next().unwrap_or_default()
            );
            let head = h_flex()
                .gap_2()
                .text_xs()
                .text_color(muted)
                .child(label.clone())
                .when(*outdated, |h| h.child("Périmé"))
                .when(*resolved, |h| h.child("Résolu"));
            let mut card = shell
                .id(SharedString::from(format!("diff-thread-{id}-{leaf}")))
                .role(Role::Comment)
                .aria_label(name)
                .debug_selector({
                    let s = format!("diff-thread-{id}-{leaf}");
                    move || s
                })
                .child(head);
            for (author, body) in comments {
                card = card.child(
                    div()
                        .child(div().text_xs().text_color(muted).child(author.clone()))
                        .child(div().child(body.clone())),
                );
            }
            card.into_any_element()
        }
        Card::Note {
            id,
            label,
            body,
            sent,
        } => {
            let muted = theme.muted_foreground;
            let name = note_name(label, body);
            let (edit, resolve, delete) = (this.clone(), this.clone(), this);
            let (e, r, d) = (id.clone(), id.clone(), id.clone());
            let head = h_flex()
                .gap_2()
                .text_xs()
                .text_color(muted)
                .child(label.clone())
                .when(*sent, |h| h.child("envoyée"));
            shell
                .id(SharedString::from(format!("diff-note-{id}-{leaf}")))
                .role(Role::Comment)
                .aria_label(name)
                .debug_selector({
                    let s = format!("diff-note-{id}-{leaf}");
                    move || s
                })
                .child(head)
                .child(div().child(body.clone()))
                .child(
                    h_flex()
                        .gap_2()
                        .child(button("note-edit", id, "Modifier").on_click(
                            move |_, window, cx| {
                                edit.update(cx, |t, cx| t.edit_note(&e, window, cx)).ok();
                            },
                        ))
                        .child(
                            button("note-resolve", id, "Résoudre").on_click(move |_, _, cx| {
                                resolve
                                    .update(cx, |t, cx| t.resolve_notes(vec![r.clone()], cx))
                                    .ok();
                            }),
                        )
                        .child(
                            button("note-delete", id, "Supprimer").on_click(move |_, _, cx| {
                                delete.update(cx, |t, cx| t.delete_note(d.clone(), cx)).ok();
                            }),
                        ),
                )
                .into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, VisualTestContext, px};
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;

    use super::*;
    use crate::daemon_link::tests::{Fake, until};
    use crate::diff::tests::{
        D, LEAF, click, diff_fake_with, loaded, long_patch, painted, shown, tab, text_patch,
    };
    use crate::source_control::tests::toasts;

    fn note(id: &str, path: &str, side: &str, lines: (u32, u32), state: &str) -> v1::ReviewNote {
        v1::ReviewNote {
            id: id.into(),
            path: path.into(),
            side: side.into(),
            line_start: lines.0,
            line_end: lines.1,
            body: format!("corps {id}"),
            source: "diff".into(),
            state: state.into(),
            ..Default::default()
        }
    }

    fn listed(notes: Vec<v1::ReviewNote>) -> response::Result {
        response::Result::ReviewNotes(v1::ReviewNotes {
            workspace_id: "lab".into(),
            notes,
        })
    }

    fn note_sets(fake: &Fake) -> Vec<v1::ReviewNoteSet> {
        fake.sent(|m| match m {
            Method::ReviewNoteSet(s) => Some(s.clone()),
            _ => None,
        })
    }

    /// Onglet sur le patch de 100 lignes (`long_patch`), notes `notes` rendues à l'ouverture.
    fn opened(cx: &mut TestAppContext, notes: Vec<v1::ReviewNote>) -> (D, Entity<DiffTab>) {
        let replies = vec![
            ("GitDiffFile", long_patch("neuf")),
            ("ReviewNoteList", listed(notes)),
        ];
        let d = diff_fake_with(cx, LEAF, replies);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        until(cx, "notes lues", |_| d.fake.asked("ReviewNoteList") >= 1);
        painted(cx, &d);
        (d, t)
    }

    fn focus_diff(vcx: &mut VisualTestContext, t: &Entity<DiffTab>) {
        vcx.update(|w, cx| {
            let focus = t.read(cx).focus_target(cx);
            focus.focus(w, cx);
        });
        vcx.run_until_parked();
    }

    /// Ligne de contexte : son numéro ancien (dans un bloc, entre deux blocs, après le dernier) ; ligne
    /// ajoutée : aucun.
    #[test]
    fn old_line_of_context_lines() {
        let text = "--- a/x\n+++ b/x\n@@ -1,3 +1,4 @@\n a\n-b\n+c\n+d\n e\n@@ -10,2 +11,2 @@\n x\n-y\n+z\n";
        assert_eq!(old_line_of(text, 1), Some(1));
        assert_eq!(old_line_of(text, 2), None, "ajoutée");
        assert_eq!(old_line_of(text, 4), Some(3));
        assert_eq!(old_line_of(text, 7), Some(6), "entre deux blocs");
        assert_eq!(old_line_of(text, 11), Some(10));
        assert_eq!(old_line_of(text, 12), None);
        assert_eq!(old_line_of(text, 20), Some(19), "après le dernier");
    }

    /// ⌘⇧A (`DiffAddNote`) sur les lignes 52 à 40 sélectionnées : la saisie s'ouvre (lots tenus), le
    /// texte part en `ReviewNoteSet` `new`, 40, 52 ; gardée, la saisie se ferme.
    #[gpui::test]
    fn add_note_on_selection(cx: &mut TestAppContext) {
        let (d, t) = opened(cx, vec![]);
        d.fake.reply(
            "ReviewNoteSet",
            listed(vec![note("n1", "src/app.rs", "new", (40, 52), "open")]),
        );
        let mut vcx = painted(cx, &d);
        let state = t.read_with(&vcx, |t, _| t.state.clone().unwrap());
        state.update(&mut vcx, |s, cx| {
            let range = DiffLineRange::new("src/app.rs", DiffSide::Modified, 52, 40);
            s.set_selected_lines(Some(range), cx)
        });
        focus_diff(&mut vcx, &t);
        vcx.dispatch_action(DiffAddNote);
        vcx.run_until_parked();
        assert!(t.read_with(&vcx, |t, _| t.composer.is_some() && t.note_open));
        vcx.simulate_input("à revoir");
        click(cx, &d, "diff-note-save-v-1");
        until(cx, "note envoyée", |_| note_sets(&d.fake).len() == 1);
        let sent = note_sets(&d.fake).remove(0).note.unwrap();
        assert_eq!(
            (
                sent.path.as_str(),
                sent.side.as_str(),
                sent.line_start,
                sent.line_end
            ),
            ("src/app.rs", "new", 40, 52)
        );
        assert_eq!((sent.id.as_str(), sent.body.as_str()), ("", "à revoir"));
        until(cx, "saisie fermée", |cx| {
            t.read_with(cx, |t, _| t.composer.is_none() && !t.note_open)
        });
        assert_eq!(
            t.read_with(cx, |t, cx| t.shelf_text(cx)).as_deref(),
            Some("1 note ouverte")
        );
    }

    /// Un intervalle à cheval sur les deux côtés se réduit à sa dernière ligne ; « Annuler » ferme la
    /// saisie sans rien envoyer.
    #[gpui::test]
    fn cross_side_range_keeps_last_line(cx: &mut TestAppContext) {
        let (d, t) = opened(cx, vec![]);
        let mut vcx = painted(cx, &d);
        vcx.update(|w, cx| {
            t.update(cx, |t, cx| {
                let range = DiffLineRange::new("src/app.rs", DiffSide::Original, 47, 50)
                    .with_end_side(DiffSide::Modified);
                t.compose(&range, w, cx)
            })
        });
        let got = t.read_with(&vcx, |t, _| {
            let c = t.composer.as_ref().unwrap();
            (c.side, c.lines)
        });
        assert_eq!(got, (DiffSide::Modified, (50, 50)));
        // Même côté, bornes à l'envers : remises dans l'ordre.
        vcx.update(|w, cx| {
            t.update(cx, |t, cx| {
                let range = DiffLineRange::new("src/app.rs", DiffSide::Modified, 52, 40);
                t.compose(&range, w, cx)
            })
        });
        let lines = t.read_with(&vcx, |t, _| t.composer.as_ref().unwrap().lines);
        assert_eq!(lines, (40, 52));
        click(cx, &d, "diff-note-cancel-v-1");
        assert!(t.read_with(cx, |t, _| t.composer.is_none() && !t.note_open));
        assert!(note_sets(&d.fake).is_empty());
    }

    /// Le « + » de la gouttière rend la ligne survolée (`DiffLineRange` d'une ligne, ici 48) au
    /// gestionnaire `on_add_annotation`, qui appelle `compose` : la saisie s'ouvre sur cette ligne ;
    /// ⌘↩ l'envoie. (Le clic du « + » lui-même est couvert par les tests du kit : dans le harnais de
    /// l'app, la pression tombe sur la sélection de la ligne.)
    #[gpui::test]
    fn gutter_plus_opens_composer(cx: &mut TestAppContext) {
        let (d, t) = opened(cx, vec![]);
        d.fake.reply("ReviewNoteSet", listed(vec![]));
        let mut vcx = painted(cx, &d);
        vcx.update(|w, cx| {
            t.update(cx, |t, cx| {
                let range = DiffLineRange::new("src/app.rs", DiffSide::Modified, 48, 48);
                t.compose(&range, w, cx)
            })
        });
        vcx.run_until_parked();
        let lines = t.read_with(&vcx, |t, _| t.composer.as_ref().map(|c| c.lines));
        assert_eq!(lines, Some((48, 48)));
        vcx.simulate_input("x");
        vcx.simulate_keystrokes("secondary-enter");
        until(cx, "note envoyée", |_| note_sets(&d.fake).len() == 1);
        let sent = note_sets(&d.fake).remove(0).note.unwrap();
        assert_eq!(
            (sent.line_start, sent.line_end, sent.body.as_str()),
            (48, 48, "x")
        );
    }

    /// Notes ouvertes et envoyées du fichier en annotations (côté `old` → `Original`, lignes 0 → le
    /// fichier), avec marqueur ; ni les résolues ni celles d'un autre fichier.
    #[gpui::test]
    fn notes_shown_as_annotations(cx: &mut TestAppContext) {
        let (d, t) = opened(
            cx,
            vec![
                note("n1", "src/app.rs", "new", (48, 48), "open"),
                note("n2", "src/app.rs", "old", (47, 49), "sent"),
                note("n3", "src/app.rs", "new", (49, 49), "resolved"),
                note("n4", "src/app.rs", "new", (0, 0), "open"),
                note("n5", "src/autre.rs", "new", (48, 48), "open"),
            ],
        );
        let (annotations, markers, cards) = t.read_with(cx, |t, cx| t.note_cards(cx));
        let places: Vec<(String, Option<(DiffSide, usize)>)> = annotations
            .iter()
            .map(|a| {
                let at = a.position().map(|p| (p.side(), p.line()));
                (a.id().to_string(), at)
            })
            .collect();
        assert_eq!(
            places,
            [
                ("note-n1".into(), Some((DiffSide::Modified, 48))),
                ("note-n2".into(), Some((DiffSide::Original, 49))),
                ("note-n4".into(), None),
            ]
        );
        assert_eq!(markers.len(), 2);
        assert!(matches!(cards["note-n2"], Card::Note { sent: true, .. }));
        assert!(matches!(cards["note-n1"], Card::Note { sent: false, .. }));
        assert!(shown(cx, &d, "diff-note-n1-v-1"));
        assert!(!shown(cx, &d, "diff-note-n3-v-1"));
        assert_eq!(
            t.read_with(cx, |t, cx| t.shelf_text(cx)).as_deref(),
            Some("3 notes ouvertes")
        );
    }

    /// Chaque note est une annotation nommée « Note ligne 48 : <début du corps> » (corps échappé,
    /// première ligne, coupé à 80 caractères).
    #[gpui::test]
    fn notes_are_named_annotations(cx: &mut TestAppContext) {
        let mut n2 = note("n2", "src/app.rs", "old", (47, 49), "open");
        n2.body = format!("{}\nsuite\u{202e}", "x".repeat(100));
        let (d, _t) = opened(
            cx,
            vec![note("n1", "src/app.rs", "new", (48, 48), "open"), n2],
        );
        let nodes = crate::diff::tests::a11y_nodes(cx, &d);
        let named = crate::diff::tests::aria(&nodes, Some("Comment"), "label");
        assert!(
            named.iter().any(|n| n == "Note ligne 48 : corps n1"),
            "{named:?}"
        );
        let long = format!("Note lignes 47–49 : {}…", "x".repeat(80));
        assert!(named.contains(&long), "{named:?}");
    }

    /// Corps d'une note sur sa carte : les insécables d'un texte français restent tels quels
    /// (comme « Copier »), les autres caractères cachés sont échappés.
    #[gpui::test]
    fn card_keeps_french_spaces(cx: &mut TestAppContext) {
        let mut n1 = note("n1", "src/app.rs", "new", (48, 48), "open");
        n1.body = "Prix\u{a0}: 3\u{202f}€\u{202e}".into();
        let (_d, t) = opened(cx, vec![n1]);
        let (_, _, cards) = t.read_with(cx, |t, cx| t.note_cards(cx));
        let Card::Note { body, .. } = &cards["note-n1"] else {
            panic!("carte");
        };
        assert_eq!(body, "Prix\u{a0}: 3\u{202f}€\\u{202e}");
    }

    /// « Modifier » reprend le texte et renvoie la note par son identifiant ; « Résoudre » et
    /// « Supprimer » partent par `ids` et `delete`.
    #[gpui::test]
    fn note_actions(cx: &mut TestAppContext) {
        let n1 = note("n1", "src/app.rs", "new", (48, 48), "open");
        let (d, t) = opened(cx, vec![n1.clone()]);
        for _ in 0..3 {
            d.fake.reply("ReviewNoteSet", listed(vec![n1.clone()]));
        }
        click(cx, &d, "diff-note-edit-n1-v-1");
        let body = t.read_with(cx, |t, cx| {
            t.composer.as_ref().unwrap().input.read(cx).value()
        });
        assert_eq!(body.as_ref(), "corps n1");
        assert!(!shown(cx, &d, "diff-note-n1-v-1"));
        click(cx, &d, "diff-note-save-v-1");
        until(cx, "modifiée", |_| note_sets(&d.fake).len() == 1);
        let edited = note_sets(&d.fake)[0].note.clone().unwrap();
        assert_eq!((edited.id.as_str(), edited.line_end), ("n1", 48));
        until(cx, "saisie fermée", |cx| {
            t.read_with(cx, |t, _| t.composer.is_none())
        });
        click(cx, &d, "diff-note-resolve-n1-v-1");
        until(cx, "résolue", |_| note_sets(&d.fake).len() == 2);
        let resolve = &note_sets(&d.fake)[1];
        assert_eq!(
            (resolve.ids.clone(), resolve.state.as_str()),
            (vec!["n1".to_owned()], "resolved")
        );
        click(cx, &d, "diff-note-delete-n1-v-1");
        until(cx, "supprimée", |_| note_sets(&d.fake).len() == 3);
        let delete = &note_sets(&d.fake)[2];
        assert!(delete.delete && delete.note.as_ref().unwrap().id == "n1");
    }

    /// « Modifier » d'une autre note pendant une saisie changée : la saisie reste (même note, texte
    /// tapé gardé), un avis le dit ; inchangée, elle cède la place.
    #[gpui::test]
    fn edit_keeps_typed_text(cx: &mut TestAppContext) {
        let n1 = note("n1", "src/app.rs", "new", (48, 48), "open");
        let n2 = note("n2", "src/app.rs", "new", (50, 50), "open");
        let (d, t) = opened(cx, vec![n1, n2]);
        let editing = |cx: &mut TestAppContext| {
            t.read_with(cx, |t, cx| {
                let c = t.composer.as_ref().unwrap();
                (c.editing.clone(), c.input.read(cx).value().to_string())
            })
        };
        click(cx, &d, "diff-note-edit-n1-v-1");
        click(cx, &d, "diff-note-edit-n2-v-1");
        assert_eq!(
            editing(cx).0.as_deref(),
            Some("n2"),
            "inchangée : remplacée"
        );
        let mut vcx = painted(cx, &d);
        vcx.update(|w, cx| {
            let input = t.read(cx).composer.as_ref().unwrap().input.clone();
            input.update(cx, |s, cx| s.set_value("à garder", w, cx));
        });
        click(cx, &d, "diff-note-edit-n1-v-1");
        assert_eq!(editing(cx), (Some("n2".to_owned()), "à garder".to_owned()));
        assert!(toasts().contains(&COMPOSING.to_owned()));
    }

    /// Étagère : « 1 note ouverte », « 4 notes ouvertes », masquée à 0 ; « Tout résoudre » envoie les
    /// identifiants des notes montrées (ouvertes et envoyées) avec `resolved`.
    #[gpui::test]
    fn shelf_counts_and_resolve_all(cx: &mut TestAppContext) {
        let mut notes: Vec<_> = (1..=4)
            .map(|i| note(&format!("n{i}"), "src/app.rs", "new", (i, i), "open"))
            .collect();
        notes.push(note("s1", "src/app.rs", "new", (9, 9), "sent"));
        notes.push(note("r1", "src/app.rs", "new", (9, 9), "resolved"));
        let (d, t) = opened(cx, notes.clone());
        assert_eq!(
            t.read_with(cx, |t, cx| t.shelf_text(cx)).as_deref(),
            Some("4 notes ouvertes")
        );
        assert!(shown(cx, &d, "diff-shelf-v-1"));
        let resolved = notes
            .iter()
            .map(|n| v1::ReviewNote {
                state: "resolved".into(),
                ..n.clone()
            })
            .collect();
        d.fake.reply("ReviewNoteSet", listed(resolved));
        click(cx, &d, "diff-notes-resolve-v-1");
        until(cx, "tout résolu", |_| note_sets(&d.fake).len() == 1);
        let sent = note_sets(&d.fake).remove(0);
        assert_eq!(sent.ids, ["n1", "n2", "n3", "n4", "s1"]);
        assert_eq!((sent.state.as_str(), sent.note), ("resolved", None));
        until(cx, "étagère masquée", |cx| {
            t.read_with(cx, |t, cx| t.shelf_text(cx).is_none())
        });
        assert!(!shown(cx, &d, "diff-shelf-v-1"));
        let one = vec![note("n1", "src/app.rs", "new", (1, 1), "open")];
        t.update(cx, |t, cx| {
            t.notes.update(cx, |n, cx| n.take(listed_notes(one), cx))
        });
        assert_eq!(
            t.read_with(cx, |t, cx| t.shelf_text(cx)).as_deref(),
            Some("1 note ouverte")
        );
    }

    fn listed_notes(notes: Vec<v1::ReviewNote>) -> v1::ReviewNotes {
        v1::ReviewNotes {
            workspace_id: "lab".into(),
            notes,
        }
    }

    /// « Copier » : les notes ouvertes au format d'Orca dans le presse-papiers, rien envoyé au
    /// démon ; un caractère caché : refusé.
    #[gpui::test]
    fn copy_uses_orca_format(cx: &mut TestAppContext) {
        let (d, t) = opened(
            cx,
            vec![
                note("n1", "src/app.rs", "new", (40, 52), "open"),
                note("n2", "src/app.rs", "new", (0, 0), "open"),
                note("s1", "src/app.rs", "new", (3, 3), "sent"),
            ],
        );
        click(cx, &d, "diff-notes-copy-v-1");
        let copied = painted(cx, &d).read_from_clipboard().and_then(|c| c.text());
        assert_eq!(
            copied.as_deref(),
            Some(
                "File: src/app.rs\nLines: 40-52\nUser comment: \"corps n1\"\n\n\
                 File: src/app.rs\nScope: file\nUser comment: \"corps n2\""
            )
        );
        assert!(note_sets(&d.fake).is_empty());
        // Insécable d'un texte français gardé, sens d'écriture échappé : copié, jamais refusé.
        let hidden = vec![
            v1::ReviewNote {
                body: "prix\u{a0}: 3".into(),
                ..note("n1", "src/app.rs", "new", (1, 1), "open")
            },
            v1::ReviewNote {
                body: "a\u{202e}b".into(),
                ..note("n2", "src/app.rs", "new", (2, 2), "open")
            },
        ];
        t.update(cx, |t, cx| {
            t.notes.update(cx, |n, cx| n.take(listed_notes(hidden), cx))
        });
        click(cx, &d, "diff-notes-copy-v-1");
        let copied = painted(cx, &d).read_from_clipboard().and_then(|c| c.text());
        assert_eq!(
            copied.as_deref(),
            Some(
                "File: src/app.rs\nLine: 1\nUser comment: \"prix\u{a0}: 3\"\n\n\
                 File: src/app.rs\nLine: 2\nUser comment: \"a\\u{202e}b\""
            )
        );
    }

    /// « Ajouter la note » deux fois avant la réponse : une seule note envoyée.
    #[gpui::test]
    fn save_twice_sends_once(cx: &mut TestAppContext) {
        let (d, t) = opened(cx, vec![]);
        let mut vcx = painted(cx, &d);
        vcx.update(|w, cx| {
            t.update(cx, |t, cx| {
                let range = DiffLineRange::new("src/app.rs", DiffSide::Modified, 48, 48);
                t.compose(&range, w, cx)
            })
        });
        vcx.simulate_input("x");
        t.update(cx, |t, cx| {
            t.save_note(cx);
            t.save_note(cx);
        });
        until(cx, "note envoyée", |_| !note_sets(&d.fake).is_empty());
        cx.run_until_parked();
        assert_eq!(note_sets(&d.fake).len(), 1);
    }

    /// Note écrite par un autre client : `GitChanged{notes}` de l'espace la fait relire et montrer ;
    /// `GitChanged{status}` ne relit pas les notes.
    #[gpui::test]
    fn other_client_note_appears(cx: &mut TestAppContext) {
        let (d, t) = opened(cx, vec![]);
        let changed = |cx: &mut TestAppContext, kind: &str| {
            let event = v1::Event {
                kind: Some(v1::event::Kind::GitChanged(v1::GitChanged {
                    workspace_id: "lab".into(),
                    kinds: vec![kind.into()],
                    ..Default::default()
                })),
            };
            d.link.update(cx, |_, cx| cx.emit(LinkEvent::Event(event)));
            cx.run_until_parked();
        };
        changed(cx, "status");
        // Toute requête partie avant est arrivée au faux démon.
        crate::daemon_link::tests::barrier(cx, &d.fake.conn);
        assert_eq!(d.fake.asked("ReviewNoteList"), 1);
        d.fake.reply(
            "ReviewNoteList",
            listed(vec![note("n1", "src/app.rs", "new", (48, 48), "open")]),
        );
        changed(cx, "notes");
        until(cx, "relue", |cx| {
            t.read_with(cx, |t, cx| t.shelf_text(cx).is_some())
        });
        assert!(shown(cx, &d, "diff-note-n1-v-1"));
    }

    /// Chemin à caractère caché : la note du démon (chemin du dépôt) se montre sous le chemin échappé
    /// du diff, et une note saisie part avec le chemin du dépôt.
    #[gpui::test]
    fn notes_on_hidden_path(cx: &mut TestAppContext) {
        let raw = "src/a\u{202e}p.rs";
        let mut p = text_patch();
        if let Some(v1::diff_patch::Body::Text(t)) = &mut p.body {
            *t = t.replace("src/app.rs", raw);
        }
        p.path = raw.into();
        let replies = vec![
            ("GitDiffFile", response::Result::DiffPatch(p)),
            (
                "ReviewNoteList",
                listed(vec![note("n1", raw, "new", (2, 2), "open")]),
            ),
            ("ReviewNoteSet", listed(vec![])),
        ];
        let d = diff_fake_with(cx, LEAF, replies);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        until(cx, "notes lues", |cx| {
            t.read_with(cx, |t, cx| t.shelf_text(cx).is_some())
        });
        assert!(shown(cx, &d, "diff-note-n1-v-1"));
        let mut vcx = painted(cx, &d);
        let shown_path = t.read_with(&vcx, |t, _| t.files[0].path().clone());
        assert_ne!(shown_path.as_ref(), raw);
        vcx.update(|w, cx| {
            t.update(cx, |t, cx| {
                let range = DiffLineRange::new(shown_path.clone(), DiffSide::Modified, 2, 2);
                t.compose(&range, w, cx)
            })
        });
        vcx.simulate_input("x");
        click(cx, &d, "diff-note-save-v-1");
        until(cx, "note envoyée", |_| note_sets(&d.fake).len() == 1);
        assert_eq!(note_sets(&d.fake)[0].note.as_ref().unwrap().path, raw);
    }

    #[gpui::test]
    fn shelf_scales_with_zoom(cx: &mut TestAppContext) {
        let (d, _t) = opened(cx, vec![note("n1", "src/app.rs", "new", (48, 48), "open")]);
        let height = |cx: &mut TestAppContext| {
            painted(cx, &d)
                .debug_bounds("diff-shelf-v-1")
                .expect("étagère")
                .size
                .height
        };
        assert_eq!(height(cx), px(BAR_HEIGHT));
        cx.update(|cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        assert_eq!(height(cx), px(2. * BAR_HEIGHT));
    }
}
