//! Vue de conflit à trois volets (spec J5 §5.9), feuille `{"view":"conflict","workspace","path"}` :
//! « Actuel » et « Entrant » en haut, en lecture seule, le « Résultat » éditable en bas, marqueurs
//! surlignés, avec les boutons de bloc [Actuel] [Entrant] [Les deux] [Base] et F7 / Maj-F7 d'un bloc
//! à l'autre (volets du haut alignés sur le bloc). ⌘S enregistre (`GitConflictResolve`, sans geste
//! git ni annulation), « Marquer résolu » enregistre puis indexe. Un côté supprimé, un binaire (lien
//! symbolique compris) ou un fichier trop gros ont leur propre écran.
//!
//! Texte du dépôt, non fiable : montré par `escape_hidden` (caractères cachés en `\u{…}`), enregistré
//! tel quel. Les insécables d'un texte français (U+00A0, U+202F) restent des espaces ; un résultat qui
//! porte un autre caractère caché est montré échappé et en lecture seule : les boutons de bloc
//! travaillent sur le texte brut, l'édition à la main passe par « Ouvrir dans l'éditeur du système ».

pub(crate) mod model;

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled, Subscription, Task, Window, div,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{
    Editor, EditorState, InputEvent, LineDecoration, LineDecorationCollection,
    LineDecorationProvider, Position,
};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::ClientError;
use nyris_ui::zoom::scaled;
use serde_json::{Map, Value};

use crate::daemon_link::{Link, LinkEvent};
use crate::diff::{DiffNextHunk, DiffPrevHunk, Opened};
use crate::sidebar::trust::{escape_hidden_keeping_french_spaces as escape_hidden, hidden_text};
use crate::source_control::{confirm, error_text, toast, undo_toast};
use crate::space_doc::SpaceDoc;
use crate::terminal::hyperlink::display;
use model::Take;

gpui::actions!(conflict, [ConflictSave]);

/// En-têtes de volet et barres.
pub(crate) const BAR_HEIGHT: f32 = 28.;
/// Hauteur des volets du haut ; le résultat prend le reste.
const TOP_HEIGHT: f32 = 240.;
/// Attente après un `GitChanged` avant de relire.
const DEBOUNCE: Duration = Duration::from_millis(250);
const BOM: &str = "\u{feff}";
/// Fin du message du démon quand l'écriture a eu lieu avant l'échec (`conflict::resolve`).
const WRITTEN: &str = "the file was written: reload it";
const OFFLINE: &str = "Hors ligne : le conflit reviendra à la reconnexion";
const STALE: &str = "Le fichier a changé sur le disque";

/// Ce que la vue montre d'un conflit lu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Supprimé d'un côté (`UD`, `DU`) ou des deux (`DD`) : garder ou supprimer.
    Deleted,
    /// Binaire ou lien symbolique : garder un côté.
    Binary,
    /// Un seul volet, le résultat ; `editable` : texte UTF-8.
    Single {
        editable: bool,
    },
    Three,
}

fn mode(c: &v1::Conflict) -> Mode {
    match c.kind.as_str() {
        "UD" | "DU" | "DD" => Mode::Deleted,
        _ if c.binary => Mode::Binary,
        _ if c.single_pane => Mode::Single { editable: c.utf8 },
        _ => Mode::Three,
    }
}

/// « Actuel (HEAD · main) » ; sans libellé propre (conflit d'un stash), le rôle seul.
fn role(word: &str, label: &str) -> String {
    match label {
        "" => word.to_owned(),
        l if l == word => word.to_owned(),
        l => format!("{word} ({})", display(l)),
    }
}

/// Texte d'un étage, marque UTF-8 retirée.
fn text_of(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.strip_prefix(BOM).unwrap_or(&text).to_owned()
}

/// Partie que marque une ligne de marqueur : `<<<<<<<` l'actuel, `>>>>>>>` l'entrant, `|||||||` et
/// `=======` la base (ou la séparation).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Marker {
    Current,
    Incoming,
    Base,
}

/// Lignes (0-based) qui portent un marqueur de conflit, et leur partie.
fn marker_rows(text: &str) -> Vec<(usize, Marker)> {
    let markers = [
        ("<<<<<<<", Marker::Current),
        ("|||||||", Marker::Base),
        ("=======", Marker::Base),
        (">>>>>>>", Marker::Incoming),
    ];
    text.lines()
        .enumerate()
        .filter_map(|(at, l)| {
            let (_, kind) = markers.iter().find(|(m, _)| l.starts_with(m))?;
            Some((at, *kind))
        })
        .collect()
}

/// Fond des lignes de marqueur du résultat : jetons `conflict.*` (jamais l'ambre : réservé au focus).
struct Markers(Rc<RefCell<Vec<(usize, Marker)>>>);

impl LineDecorationProvider for Markers {
    fn line_decorations(&self, rows: Range<usize>, cx: &App) -> Vec<LineDecoration> {
        let t = nyris_ui::tokens(cx);
        self.0
            .borrow()
            .iter()
            .filter(|(r, _)| rows.contains(r))
            .map(|&(r, kind)| {
                let tint = match kind {
                    Marker::Current => t.conflict_current,
                    Marker::Incoming => t.conflict_incoming,
                    Marker::Base => t.conflict_base,
                };
                LineDecoration::new(r).with_background(tint.opacity(nyris_ui::MARKER_ALPHA))
            })
            .collect()
    }
}

pub(crate) struct ConflictTab {
    leaf: String,
    doc: Entity<SpaceDoc>,
    pub(crate) workspace: String,
    pub(crate) path: String,
    /// Dernier conflit lu (sorte, libellés, étages).
    pub(crate) conflict: Option<v1::Conflict>,
    /// Chargement, refus ou feuille illisible : dit à la place des volets.
    pub(crate) note: Option<String>,
    pub(crate) current: Entity<EditorState>,
    pub(crate) incoming: Entity<EditorState>,
    pub(crate) result: Entity<EditorState>,
    /// Résultat brut, ce qu'enregistre ⌘S quand le volet montre un texte échappé (`hidden` > 0).
    raw: String,
    /// Caractères cachés du résultat : montré échappé, en lecture seule.
    pub(crate) hidden: usize,
    bom: bool,
    /// Texte lu ou enregistré : la vue est modifiée quand le résultat en diffère.
    saved: String,
    pub(crate) read_hash: String,
    /// Bloc courant (F7), et le nombre de blocs du résultat.
    pub(crate) ix: usize,
    pub(crate) count: usize,
    markers: Rc<RefCell<Vec<(usize, Marker)>>>,
    pub(crate) saving: bool,
    pub(crate) reading: bool,
    /// Le démon a refusé de lire le conflit (`too_large`) : la note offre l'éditeur du système.
    too_large: bool,
    /// Changé sur le disque pendant une modification : bandeau « Recharger ».
    pub(crate) stale: bool,
    _markers: LineDecorationCollection,
    _change: Subscription,
    _link: Option<Subscription>,
    _doc: Subscription,
    _load: Task<()>,
    _debounce: Task<()>,
}

/// La vue de conflit de `path` dans l'espace `workspace`, activée ; déjà ouverte : activée à sa place.
pub(crate) fn open_conflict(workspace: &str, path: &str, cx: &mut App) {
    let mut extra = Map::new();
    extra.insert("workspace".into(), workspace.into());
    extra.insert("path".into(), path.into());
    let same = |e: &Map<String, Value>| {
        e.get("workspace").and_then(Value::as_str) == Some(workspace)
            && e.get("path").and_then(Value::as_str) == Some(path)
    };
    if crate::diff::open_view(workspace, "conflict", extra, same, cx) == Opened::Full {
        let text = "200 onglets au plus";
        toast(Notification::warning(text), text, cx);
    }
}

impl ConflictTab {
    pub(crate) fn new(
        leaf: String,
        extra: &Map<String, Value>,
        doc: Entity<SpaceDoc>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = |k: &str| extra.get(k).and_then(Value::as_str).map(str::to_owned);
        let (workspace, path) = (field("workspace"), field("path"));
        let mut editor = || cx.new(|cx| EditorState::new(window, cx));
        let (current, incoming, result) = (editor(), editor(), editor());
        let markers: Rc<RefCell<Vec<(usize, Marker)>>> = Rc::default();
        let provider = Rc::new(Markers(markers.clone()));
        let decorations = result.update(cx, |s, cx| {
            s.create_line_decorations_collection(provider, cx)
        });
        let change = cx.subscribe_in(&result, window, |t, _, e: &InputEvent, _, cx| {
            if matches!(e, InputEvent::Change) {
                t.changed(cx);
            }
        });
        let link = Link::global(cx).map(|link| cx.subscribe_in(&link, window, Self::link_event));
        // Hors ligne à l'ouverture : relu à la connexion.
        let observe = cx.observe_in(&doc, window, |t, doc, window, cx| {
            if t.offline() && doc.read(cx).conn.is_some() {
                t.reload(window, cx);
            }
        });
        let mut tab = Self {
            leaf,
            doc,
            note: None,
            workspace: workspace.clone().unwrap_or_default(),
            path: path.clone().unwrap_or_default(),
            conflict: None,
            current,
            incoming,
            result,
            raw: String::new(),
            hidden: 0,
            bom: false,
            saved: String::new(),
            read_hash: String::new(),
            ix: 0,
            count: 0,
            markers,
            saving: false,
            reading: false,
            too_large: false,
            stale: false,
            _markers: decorations,
            _change: change,
            _link: link,
            _doc: observe,
            _load: Task::ready(()),
            _debounce: Task::ready(()),
        };
        match workspace.is_some() && path.is_some() {
            true => tab.reload(window, cx),
            false => tab.note = Some("Conflit illisible : feuille incomplète".into()),
        }
        tab
    }

    fn offline(&self) -> bool {
        self.note.as_deref() == Some(OFFLINE)
    }

    /// Focus de l'onglet : le résultat (contexte `Conflict`, ⌘S et F7 y vivent).
    pub(crate) fn focus_target(&self, cx: &App) -> FocusHandle {
        self.result.read(cx).focus_handle(cx)
    }

    fn editable(&self) -> bool {
        matches!(
            self.conflict.as_ref().map(mode),
            Some(Mode::Three | Mode::Single { editable: true })
        )
    }

    /// Le résultat, brut (jamais le texte échappé montré).
    pub(crate) fn text(&self, cx: &App) -> String {
        match self.hidden {
            0 => self.result.read(cx).value().to_string(),
            _ => self.raw.clone(),
        }
    }

    /// Modifiée et pas enregistrée : la fermer demande confirmation.
    pub(crate) fn unsaved(&self, cx: &App) -> bool {
        self.editable() && self.text(cx) != self.saved
    }

    /// Titres des trois volets : « Actuel (HEAD · main) », « Entrant (feature/x) », « Résultat
    /// (src/app.rs) — conflit 2/5 ».
    pub(crate) fn titles(&self) -> [String; 3] {
        let c = self.conflict.clone().unwrap_or_default();
        let blocks = match self.count {
            0 => String::new(),
            n => format!(" — conflit {}/{n}", self.ix + 1),
        };
        [
            role("Actuel", &c.current_label),
            role("Entrant", &c.incoming_label),
            format!("Résultat ({}){blocks}", display(&self.path)),
        ]
    }

    /// Noms des trois volets pour le lecteur d'écran : « Actuel : HEAD · main », « Entrant :
    /// feature/x », « Résultat : src/app.rs ».
    fn regions(&self) -> [String; 3] {
        let c = self.conflict.clone().unwrap_or_default();
        let named = |word: &str, label: &str| match label {
            "" => word.to_owned(),
            l => format!("{word} : {}", display(l)),
        };
        [
            named("Actuel", &c.current_label),
            named("Entrant", &c.incoming_label),
            named("Résultat", &self.path),
        ]
    }

    fn selector(&self, what: &str) -> String {
        format!("conflict-{what}-{}", self.leaf)
    }

    /// Relit le conflit ; les modifications locales sont perdues (l'appelant l'a fait confirmer).
    pub(crate) fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(conn) = self.doc.read(cx).conn.clone() else {
            self.note = Some(OFFLINE.into());
            return cx.notify();
        };
        if self.conflict.is_none() {
            self.note = Some("Chargement du conflit…".into());
        }
        self.reading = true;
        let (ws, path) = (self.workspace.clone(), self.path.clone());
        let task = crate::sidebar::call(cx, async move { conn.git_conflict_get(&ws, &path).await });
        self._load = cx.spawn_in(window, async move |this, cx| {
            let got = task.await;
            this.update_in(cx, |t, window, cx| t.loaded(got, window, cx))
                .ok();
        });
        cx.notify();
    }

    fn loaded(
        &mut self,
        got: Result<v1::Conflict, ClientError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.reading = false;
        self.stale = false;
        let c = match got {
            Ok(c) => c,
            Err(e) => {
                let text = error_text(&e);
                if matches!(code(&e), "unknown_method" | "unsupported") {
                    crate::daemon_link::old_daemon_toast(&text, cx);
                }
                self.too_large = code(&e) == "too_large";
                self.conflict = None;
                self.note = Some(text);
                return cx.notify();
            }
        };
        self.note = None;
        self.too_large = false;
        self.read_hash = c.read_hash.clone();
        self.bom = c.result.starts_with(BOM.as_bytes());
        let shown = |bytes: &[u8]| escape_hidden(&text_of(bytes)).0;
        let (current, incoming) = (shown(&c.current), shown(&c.incoming));
        self.current
            .update(cx, |s, cx| s.set_value(current, window, cx));
        self.incoming
            .update(cx, |s, cx| s.set_value(incoming, window, cx));
        let result = match c.utf8 {
            true => text_of(&c.result),
            false => String::new(),
        };
        self.saved = result.clone();
        self.conflict = Some(c);
        self.ix = 0;
        self.set_text(result, false, window, cx);
    }

    /// Le résultat devient `text` (lecture, bloc gardé) ; échappé et en lecture seule s'il porte un
    /// caractère caché. `undoable` : une modification que ⌘Z défait ; sinon l'historique repart de
    /// zéro (lecture).
    fn set_text(
        &mut self,
        text: String,
        undoable: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (shown, hidden) = escape_hidden(&text);
        self.hidden = hidden;
        self.raw = text;
        self.result.update(cx, |s, cx| match undoable {
            true => s.replace_all(shown, window, cx),
            false => s.set_value(shown, window, cx),
        });
        self.changed(cx);
    }

    /// Le texte du résultat a changé : blocs et marqueurs recomptés.
    // ponytail: relu en entier à chaque frappe (2 Mio au plus, `STAGE_MAX`) ; par tranche si ça rame.
    fn changed(&mut self, cx: &mut Context<Self>) {
        let text = self.text(cx);
        self.count = model::count(&text);
        self.ix = self.ix.min(self.count.saturating_sub(1));
        *self.markers.borrow_mut() = marker_rows(&text);
        cx.notify();
    }

    /// [Actuel] [Entrant] [Les deux] [Base] sur le bloc courant.
    pub(crate) fn take_part(&mut self, take: Take, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = model::apply_take(&self.text(cx), self.ix, take) {
            self.set_text(text, true, window, cx);
            self.align(window, cx);
        }
    }

    /// Bloc courant sans section de base : « Base » désactivé.
    fn has_base(&self, cx: &App) -> bool {
        model::conflicts(&self.text(cx))
            .get(self.ix)
            .is_some_and(|c| c.base_lines().is_some())
    }

    /// F7 / Maj-F7 : bloc suivant ou précédent, en boucle ; volets alignés.
    pub(crate) fn step(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.count == 0 {
            return;
        }
        self.ix = match forward {
            true => (self.ix + 1) % self.count,
            false => (self.ix + self.count - 1) % self.count,
        };
        self.align(window, cx);
        cx.notify();
    }

    /// Volets du haut sur la partie du bloc courant (`anchor_line`), le résultat sur le bloc ; le
    /// focus finit au résultat.
    fn align(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text(cx);
        let Some(block) = model::conflicts(&text).into_iter().nth(self.ix) else {
            return;
        };
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let part = |r: Range<usize>| lines[r.start - 1..r.end - 1].to_vec();
        let c = self.conflict.clone().unwrap_or_default();
        let panes = [
            (
                self.current.clone(),
                text_of(&c.current),
                part(block.current_lines()),
            ),
            (
                self.incoming.clone(),
                text_of(&c.incoming),
                part(block.incoming_lines()),
            ),
        ];
        for (pane, stage, part) in panes {
            if let Some(line) = model::anchor_line(&stage, &part, 0) {
                let at = Position::new(line as u32, 0);
                pane.update(cx, |s, cx| s.set_cursor_position(at, window, cx));
            }
        }
        let at = Position::new(block.lines().start as u32 - 1, 0);
        self.result
            .update(cx, |s, cx| s.set_cursor_position(at, window, cx));
    }

    fn request(&self, f: impl FnOnce(&mut v1::GitConflictResolve)) -> v1::GitConflictResolve {
        let mut req = v1::GitConflictResolve {
            workspace_id: self.workspace.clone(),
            path: self.path.clone(),
            read_hash: self.read_hash.clone(),
            ..Default::default()
        };
        f(&mut req);
        req
    }

    /// Contenu à écrire : le résultat brut, marque UTF-8 rendue.
    fn content(&self, text: &str) -> Vec<u8> {
        let bom = if self.bom { BOM } else { "" };
        format!("{bom}{text}").into_bytes()
    }

    /// ⌘S : le résultat écrit, aucun git ; la nouvelle empreinte remplace l'ancienne. Pas
    /// d'annulation (les marqueurs reviennent par `checkout --conflict`).
    pub(crate) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editable() || self.saving {
            return;
        }
        let text = self.text(cx);
        let content = self.content(&text);
        let req = self.request(|r| r.content = Some(content));
        self.send(req, window, cx, move |t, c, _, cx| {
            t.read_hash = c.read_hash;
            t.saved = text;
            cx.notify();
        });
    }

    /// « Marquer résolu » : le résultat écrit puis indexé ; sans volet éditable, le fichier tel qu'il
    /// est sur le disque. Marqueurs restants : dialogue, « Marquer quand même ».
    pub(crate) fn mark(
        &mut self,
        allow_markers: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.saving {
            return;
        }
        let content = self.editable().then(|| self.content(&self.text(cx)));
        let req = self.request(|r| {
            r.content = content;
            r.mark_resolved = true;
            r.allow_markers = allow_markers;
        });
        self.send(req, window, cx, |t, _, _, cx| t.resolved(false, cx));
    }

    /// Binaire : garder un côté. Côté supprimé : garder le fichier (`side` None).
    fn keep(
        &mut self,
        side: Option<v1::ConflictSide>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let req = self.request(|r| match side {
            Some(side) => r.set_take(side),
            None => r.mark_resolved = true,
        });
        let journaled = side.is_some();
        self.send(req, window, cx, move |t, _, _, cx| {
            t.resolved(journaled, cx)
        });
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let req = self.request(|r| r.delete = true);
        self.send(req, window, cx, |t, _, _, cx| t.resolved(true, cx));
    }

    /// Résolu : onglet fermé, avis « src/app.rs résolu » ; garder un côté et supprimer sont au
    /// journal (« Annuler »), un enregistrement non.
    fn resolved(&mut self, journaled: bool, cx: &mut Context<Self>) {
        let text = format!("{} résolu", display(&self.path));
        toast(Notification::success(text.clone()), &text, cx);
        if journaled {
            undo_toast(&self.workspace, cx);
        }
        let leaf = self.leaf.clone();
        self.doc.update(cx, |d, cx| d.close_view(&leaf, cx));
    }

    fn send(
        &mut self,
        req: v1::GitConflictResolve,
        window: &mut Window,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, v1::Conflict, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(conn) = self.doc.read(cx).conn.clone() else {
            return crate::terminal::view::offline_hint(cx);
        };
        self.saving = true;
        let sent = req.clone();
        let task = crate::sidebar::call(cx, async move { conn.git_conflict_resolve(req).await });
        cx.spawn_in(window, async move |this, cx| {
            let got = task.await;
            this.update_in(cx, |t, window, cx| {
                t.saving = false;
                match got {
                    Ok(c) => done(t, c, window, cx),
                    Err(e) => t.refused(e, sent, window, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Refus d'un enregistrement ou d'une résolution. Écrit avant l'échec : l'empreinte est relue avec
    /// le texte du disque (`rehash`) ; refusé avant toute écriture : rien ne change, les modifications
    /// restent.
    fn refused(
        &mut self,
        e: ClientError,
        sent: v1::GitConflictResolve,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let message = match &e {
            ClientError::Daemon(d) => d.message.clone(),
            _ => String::new(),
        };
        let shown = display(&self.path);
        match code(&e) {
            "conflicts" if message.starts_with("conflict markers") => {
                let this = cx.entity().downgrade();
                let title = format!("Des marqueurs de conflit restent dans {shown}.");
                confirm(
                    window,
                    cx,
                    title,
                    "Le fichier sera indexé avec ses marqueurs.".into(),
                    "Marquer quand même",
                    move |window, cx| {
                        this.update(cx, |t, cx| t.mark(true, window, cx)).ok();
                    },
                );
                return;
            }
            "conflict_stale" => return self.ask_reload(window, cx),
            "unknown_method" | "unsupported" => {
                crate::daemon_link::old_daemon_toast(&error_text(&e), cx);
                return;
            }
            _ => {}
        }
        if message.ends_with(WRITTEN)
            && let Some(content) = sent.content
        {
            self.saved = text_of(&content);
            self.rehash(window, cx);
        }
        let text = error_text(&e);
        toast(Notification::error(text.clone()), &text, cx);
    }

    /// « Le fichier a changé sur le disque » : « Recharger » perd les modifications, confirmé.
    fn ask_reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        confirm(
            window,
            cx,
            "Le fichier a changé sur le disque depuis son ouverture.".into(),
            "Recharger perd les modifications faites ici.".into(),
            "Recharger",
            move |window, cx| {
                this.update(cx, |t, cx| t.reload(window, cx)).ok();
            },
        );
    }

    /// Empreinte relue après une écriture faite, avec le texte du disque : adoptée si c'est celui qu'on
    /// vient d'écrire. Sinon un tiers (un agent) a écrit entre-temps : l'empreinte reste l'ancienne, donc
    /// le prochain enregistrement est refusé (`conflict_stale`), et le bandeau « Recharger » le dit.
    fn rehash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(conn) = self.doc.read(cx).conn.clone() else {
            return;
        };
        let (ws, path) = (self.workspace.clone(), self.path.clone());
        let wrote = self.saved.clone();
        let task = crate::sidebar::call(cx, async move { conn.git_conflict_get(&ws, &path).await });
        self._load = cx.spawn_in(window, async move |this, cx| {
            if let Ok(c) = task.await {
                this.update(cx, |t, cx| {
                    match c.utf8 && text_of(&c.result) == wrote {
                        true => t.read_hash = c.read_hash,
                        false => t.stale = true,
                    }
                    cx.notify();
                })
                .ok();
            }
        });
    }

    /// `GitChanged{status}` de l'espace : relu (sauf clone partiel) ; même empreinte, rien ; changée,
    /// adoptée si rien n'est modifié ici, sinon le bandeau « Recharger ».
    fn link_event(
        &mut self,
        _: &Entity<Link>,
        e: &LinkEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let LinkEvent::Event(v1::Event {
            kind: Some(v1::event::Kind::GitChanged(c)),
        }) = e
        else {
            return;
        };
        if c.workspace_id != self.workspace || !c.kinds.iter().any(|k| k == "status") {
            return;
        }
        let timer = cx.background_executor().timer(DEBOUNCE);
        self._debounce = cx.spawn_in(window, async move |this, cx| {
            timer.await;
            this.update_in(cx, |t, window, cx| t.recheck(window, cx))
                .ok();
        });
    }

    fn recheck(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving || self.reading || self.conflict.is_none() {
            return;
        }
        if !crate::diff::live_allowed(&self.workspace, cx) {
            return;
        }
        let Some(conn) = self.doc.read(cx).conn.clone() else {
            return;
        };
        let (ws, path) = (self.workspace.clone(), self.path.clone());
        let task = crate::sidebar::call(cx, async move { conn.git_conflict_get(&ws, &path).await });
        self._load = cx.spawn_in(window, async move |this, cx| {
            let got = task.await;
            this.update_in(cx, |t, window, cx| {
                if t.saving || got.as_ref().is_ok_and(|c| c.read_hash == t.read_hash) {
                    return;
                }
                match t.unsaved(cx) {
                    true => {
                        t.stale = true;
                        cx.notify();
                    }
                    false => t.loaded(got, window, cx),
                }
            })
            .ok();
        });
    }

    /// « Envoyer au terminal » : les blocs du résultat (`format_conflict`) au terminal de l'espace.
    fn send_to_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text(cx);
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let blocks: Vec<(u32, u32, String)> = model::conflicts(&text)
            .iter()
            .map(|c| {
                let r = c.lines();
                let block = lines[r.start - 1..r.end - 1].concat();
                (r.start as u32, r.end as u32 - 1, block)
            })
            .collect();
        if blocks.is_empty() {
            let text = "Aucun bloc de conflit";
            return toast(Notification::warning(text), text, cx);
        }
        let refs: Vec<(u32, u32, &str)> = blocks
            .iter()
            .map(|(a, b, t)| (*a, *b, t.as_str()))
            .collect();
        let text = nyris_runtime::review::format_conflict(&self.path, &refs);
        crate::diff::send::send_text(&self.workspace, text, |_, _| {}, window, cx);
    }
}

fn code(e: &ClientError) -> &str {
    match e {
        ClientError::Daemon(d) => &d.code,
        _ => "",
    }
}

/// Bouton d'action de la vue, `conflict-<quoi>-<feuille>`.
fn button(selector: String, label: impl Into<SharedString>) -> Button {
    Button::new(SharedString::from(selector.clone()))
        .debug_selector(move || selector.clone())
        .label(label)
        .xsmall()
}

impl ConflictTab {
    fn bar(&self, cx: &App) -> gpui::Div {
        h_flex()
            .h(scaled(BAR_HEIGHT, cx))
            .flex_shrink_0()
            .px_2()
            .gap_2()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .border_b_1()
            .border_color(cx.theme().border)
    }

    /// Un volet, région nommée `region` (« Actuel : HEAD · main ») : son en-tête
    /// (`conflict-head-<quoi>`) puis l'éditeur.
    fn pane(
        &self,
        what: &str,
        (title, region): (String, String),
        state: &Entity<EditorState>,
        readonly: bool,
        cx: &App,
    ) -> impl IntoElement {
        let (pane, head) = (self.selector(what), self.selector(&format!("head-{what}")));
        v_flex()
            .id(SharedString::from(pane.clone()))
            .role(Role::Region)
            .aria_label(region)
            .debug_selector(move || pane)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(
                self.bar(cx)
                    .id(SharedString::from(head.clone()))
                    .debug_selector(move || head)
                    .child(title.clone()),
            )
            .child(
                div().flex_1().min_h_0().child(
                    Editor::new(state)
                        .h_full()
                        .bordered(false)
                        .readonly(readonly)
                        .aria_label(title),
                ),
            )
    }

    /// Boutons de bloc, « Envoyer au terminal », « Marquer résolu ».
    fn block_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut bar = self.bar(cx);
        if self.count > 0 {
            // Libellé complet pour le lecteur d'écran : le geste et la position du bloc.
            let full = |what: &str| format!("Garder {what} pour le conflit {}", self.ix + 1);
            for (what, label, take, said) in [
                ("take-current", "Actuel", Take::Current, "l'actuel"),
                ("take-incoming", "Entrant", Take::Incoming, "l'entrant"),
                ("take-both", "Les deux", Take::Both, "les deux"),
            ] {
                bar = bar.child(
                    button(self.selector(what), label)
                        .ghost()
                        .accessibility_label(full(said))
                        .on_click(cx.listener(move |t, _, w, cx| t.take_part(take, w, cx))),
                );
            }
            let base = button(self.selector("take-base"), "Base")
                .ghost()
                .accessibility_label(full("la base"));
            bar = bar.child(match self.has_base(cx) {
                true => base.on_click(cx.listener(|t, _, w, cx| t.take_part(Take::Base, w, cx))),
                false => base
                    .disabled(true)
                    .tooltip("Pas de base : conflit sans diff3"),
            });
        }
        bar.child(div().flex_1())
            .child(
                button(self.selector("send"), "Envoyer au terminal")
                    .ghost()
                    .on_click(cx.listener(|t, _, w, cx| t.send_to_terminal(w, cx))),
            )
            .child(self.mark_button(cx))
    }

    /// « Ouvrir dans l'éditeur du système » : le fichier du conflit, par `safe_target`.
    fn open_system(&self, _: &App) -> Button {
        let (ws, path) = (self.workspace.clone(), self.path.clone());
        button(
            self.selector("open-system"),
            "Ouvrir dans l'éditeur du système",
        )
        .on_click(move |_, _, cx| crate::source_control::list::open_safely(&ws, &path, true, cx))
    }

    fn mark_button(&self, cx: &mut Context<Self>) -> Button {
        // Jamais `primary` : l'ambre est réservé au focus.
        button(self.selector("mark"), "Marquer résolu")
            .disabled(self.saving)
            .on_click(cx.listener(|t, _, w, cx| t.mark(false, w, cx)))
    }

    /// Le résultat seul, ou les trois volets.
    fn panes(&self, three: bool, cx: &mut Context<Self>) -> gpui::AnyElement {
        let [current, incoming, result] = self.titles();
        let [r_current, r_incoming, r_result] = self.regions();
        let hidden = hidden_text(self.hidden)
            .map(|text| self.bar(cx).child(text).child(self.open_system(cx).ghost()));
        let top = three.then(|| {
            h_flex()
                .h(scaled(TOP_HEIGHT, cx))
                .flex_shrink_0()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(self.pane("current", (current, r_current), &self.current, true, cx))
                .child(self.pane("incoming", (incoming, r_incoming), &self.incoming, true, cx))
        });
        let bar = self.block_bar(cx);
        v_flex()
            .flex_1()
            .min_h_0()
            .children(top)
            .child(bar)
            .children(hidden)
            .child(self.pane(
                "result",
                (result, r_result),
                &self.result,
                self.hidden > 0,
                cx,
            ))
            .into_any_element()
    }

    /// Écran sans volet : un texte et ses boutons.
    fn screen(&self, text: String, buttons: Vec<Button>, cx: &App) -> gpui::AnyElement {
        let selector = self.selector("screen");
        v_flex()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .flex_1()
            .items_center()
            .justify_center()
            .gap_3()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(div().child(text))
            .child(h_flex().gap_2().children(buttons))
            .into_any_element()
    }

    fn body(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        if let Some(note) = &self.note {
            let close = (!self.reading).then(|| {
                let leaf = self.leaf.clone();
                button(self.selector("close"), "Fermer").on_click(cx.listener(
                    move |t, _, _, cx| {
                        t.doc.update(cx, |d, cx| d.close_view(&leaf, cx));
                    },
                ))
            });
            // Trop gros pour la vue : le fichier reste ouvrable dans l'éditeur du système.
            let open = (self.too_large && !self.reading).then(|| self.open_system(cx));
            let buttons = open.into_iter().chain(close).collect();
            return self.screen(note.clone(), buttons, cx);
        }
        let Some(c) = self.conflict.clone() else {
            return self.screen("Chargement du conflit…".into(), Vec::new(), cx);
        };
        match mode(&c) {
            Mode::Three => self.panes(true, cx),
            Mode::Single { editable: true } => self.panes(false, cx),
            Mode::Single { editable: false } => {
                let open = self.open_system(cx);
                let text = "Trop gros ou pas en UTF-8 pour être montré ici";
                let mark = self.mark_button(cx);
                self.screen(text.into(), vec![open, mark], cx)
            }
            Mode::Binary => {
                let sides = [
                    (
                        "keep-current",
                        "l'actuel",
                        c.current_label,
                        v1::ConflictSide::Current,
                    ),
                    (
                        "keep-incoming",
                        "l'entrant",
                        c.incoming_label,
                        v1::ConflictSide::Incoming,
                    ),
                ];
                let buttons = sides
                    .into_iter()
                    .map(|(what, word, label, side)| {
                        let label = match label.as_str() {
                            "" => format!("Garder {word}"),
                            l => format!("Garder {word} ({})", display(l)),
                        };
                        button(self.selector(what), label)
                            .on_click(cx.listener(move |t, _, w, cx| t.keep(Some(side), w, cx)))
                    })
                    .collect();
                self.screen("Fichier binaire ou lien symbolique".into(), buttons, cx)
            }
            Mode::Deleted => {
                let text = match c.kind.as_str() {
                    "UD" => format!("Supprimé côté {}", display(&c.incoming_label)),
                    "DU" => format!("Supprimé côté {}", display(&c.current_label)),
                    _ => "Supprimé des deux côtés".to_owned(),
                };
                let keep = button(self.selector("keep-file"), "Garder le fichier")
                    .on_click(cx.listener(|t, _, w, cx| t.keep(None, w, cx)));
                let delete = button(self.selector("delete"), "Le supprimer")
                    .danger()
                    .on_click(cx.listener(|t, _, w, cx| t.delete(w, cx)));
                self.screen(text, vec![keep, delete], cx)
            }
        }
    }
}

impl Render for ConflictTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let stale = self.stale.then(|| {
            self.bar(cx).child(STALE).child(
                button(self.selector("reload"), "Recharger")
                    .ghost()
                    .on_click(cx.listener(|t, _, w, cx| t.ask_reload(w, cx))),
            )
        });
        let body = self.body(cx);
        v_flex()
            .key_context("Conflict")
            .size_full()
            .bg(cx.theme().background)
            .on_action(cx.listener(|t, _: &ConflictSave, w, cx| t.save(w, cx)))
            .on_action(cx.listener(|t, _: &DiffNextHunk, w, cx| t.step(true, w, cx)))
            .on_action(cx.listener(|t, _: &DiffPrevHunk, w, cx| t.step(false, w, cx)))
            .children(stale)
            .child(body)
    }
}

#[cfg(test)]
pub(crate) mod tests;
