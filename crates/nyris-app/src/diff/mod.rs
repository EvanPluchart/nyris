//! Vue `diff` d'un fichier (spec J5 §5.8) : une entité par feuille, tenue par `TabArea`. Le patch vient
//! de `GitDiffFile` ; réglages (côte à côte, retour à la ligne, espaces, fichier entier, replis) réécrits
//! dans la feuille ; budgets (trop volumineux, binaire, image) ; actions de bloc (indexer, retirer,
//! abandonner) sur le bloc courant, avec le `HunkRef` du patch lu.
//!
//! Rien n'est relu sans geste : ouverture, réglage qui change la lecture, action de bloc, `stale_diff`.
//! Un clone partiel approuvé irait sinon chercher des objets sans que l'utilisateur l'ait demandé.

pub(crate) mod image;
pub(crate) mod model;

use std::sync::Arc;

use gpui::{
    App, AppContext as _, ClipboardItem, Context, Entity, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Task, Window, div, prelude::*,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::diff::{
    Diff, DiffChangeIndicator, DiffFile, DiffGutterMarker, DiffInlineUnit, DiffLinePosition,
    DiffMode, DiffParseOptions, DiffSide, DiffState,
};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_protocol::v1::DiffSourceKind as K;
use nyris_runtime::client::{ClientError, Connection};
use nyris_runtime::layout::{self, Node};
use nyris_runtime::tabs::{Tab, tab_id_for};
use nyris_ui::zoom::scaled;
use serde_json::{Map, Value};

use crate::daemon_link::Link;
use crate::source_control::{confirm, error_text, size_text, toast, undo_toast};
use crate::space_doc::SpaceDoc;
use crate::terminal::hyperlink::display;
use model::{DiffSpec, merge_spec, spec_from_extra};

/// Longueur de ligne (caractères) au-delà de laquelle le diff n'est ni coloré ni découpé en mots.
const LINE_BUDGET: usize = 1000;

/// Hauteur de la barre d'outils, de la barre du bloc courant et des bandeaux.
const BAR_HEIGHT: f32 = 28.;

/// Bloc courant : ses actions selon la source.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Actions {
    /// `unstaged` : indexer, abandonner.
    Worktree,
    /// `staged` : retirer de l'index.
    Index,
}

pub(crate) struct DiffTab {
    leaf: String,
    doc: Entity<SpaceDoc>,
    pub(crate) spec: DiffSpec,
    /// « Afficher tout le fichier » : relu sans contexte borné ; propre à la vue, jamais écrit.
    whole_file: bool,
    pub(crate) patch: Option<v1::DiffPatch>,
    /// Diff montré ; jamais construit pour un patch trop volumineux ou binaire.
    pub(crate) state: Option<Entity<DiffState>>,
    pub(crate) images: Option<Entity<image::ImageDiff>>,
    /// Texte montré à la place du diff (chargement, refus, cas sans diff) ; jamais un écran vide.
    note: Option<String>,
    /// Bloc choisi (marqueur « ± », clic sur une ligne) ; `None` : celui de la première ligne visible.
    current: Option<usize>,
    /// Caractères cachés du patch montré (Trojan Source), échappés dans le texte rendu.
    hidden: usize,
    /// Réglages de la lecture du patch montré (`-w`, fichier entier) : ses blocs ne s'indexent pas,
    /// même si le réglage vient d'être coupé et que la relecture n'a pas encore répondu.
    read_ws: bool,
    read_whole: bool,
    /// Lectures lancées (tests : aucune relecture sans geste).
    pub(crate) reads: usize,
    _load: Task<()>,
    _doc: Subscription,
}

/// Un onglet de diff pour `spec` dans le document de son espace, activé ; un onglet de même espace,
/// source et fichier existe déjà : il est activé à la place.
pub(crate) fn open_diff(spec: DiffSpec, cx: &mut App) {
    let Some(link) = Link::global(cx) else {
        return;
    };
    let name = layout::workspace_layout(&spec.workspace);
    let Some(doc) = link
        .read(cx)
        .docs()
        .find(|(n, _)| n.as_ref() == name)
        .map(|(_, d)| d.clone())
    else {
        return;
    };
    doc.update(cx, |sd, cx| {
        let Some(d) = &sd.doc else {
            return;
        };
        let same = d.tabs.iter().find_map(|t| {
            t.tree.leaf_ids().into_iter().find(|l| {
                t.tree.view_kind(l) == Some("diff")
                    && t.tree
                        .view_extra(l)
                        .and_then(spec_from_extra)
                        .is_some_and(|s| s.same_target(&spec))
            })
        });
        if let Some(leaf) = same.map(str::to_owned) {
            return sd.activate_pane(&leaf, cx);
        }
        if !d.can_add_tab() {
            let text = "200 onglets au plus";
            return toast(Notification::warning(text), text, cx);
        }
        // Fin aléatoire d'un UUIDv7 : ses 12 premiers chiffres sont l'horodatage.
        let uuid = uuid::Uuid::now_v7().simple().to_string();
        let leaf = format!("v-{}", &uuid[20..]);
        let node = Node::View {
            view: "diff".into(),
            id: leaf.clone(),
            active: true,
            extra: model::spec_to_extra(&spec),
        };
        sd.update(cx, |d| {
            d.insert_tab(Tab::new(tab_id_for(&leaf), node), true);
            true
        });
    });
}

impl DiffTab {
    pub(crate) fn new(
        leaf: String,
        extra: &Map<String, Value>,
        doc: Entity<SpaceDoc>,
        cx: &mut Context<Self>,
    ) -> Self {
        // Hors ligne à l'ouverture : relu à la connexion.
        let observe = cx.observe(&doc, |t, doc, cx| {
            if t.patch.is_none() && t.reads > 0 && t.offline() && doc.read(cx).conn.is_some() {
                t.reload(cx);
            }
        });
        let spec = spec_from_extra(extra);
        let mut tab = Self {
            leaf,
            doc,
            note: spec
                .is_none()
                .then(|| "Diff illisible : feuille incomplète".into()),
            spec: spec.unwrap_or_else(|| DiffSpec::file("", K::DiffSourceUnstaged, "")),
            whole_file: false,
            patch: None,
            state: None,
            images: None,
            current: None,
            hidden: 0,
            read_ws: false,
            read_whole: false,
            reads: 0,
            _load: Task::ready(()),
            _doc: observe,
        };
        if tab.note.is_none() {
            tab.reload(cx);
        }
        tab
    }

    fn offline(&self) -> bool {
        self.note.as_deref() == Some(OFFLINE)
    }

    /// Relit le patch (geste, ouverture) ; le diff montré reste jusqu'à la réponse.
    pub(crate) fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.spec.path.clone() else {
            self.note = Some(
                "Diff de plusieurs fichiers — disponible dans une version plus récente de Nyris"
                    .into(),
            );
            return cx.notify();
        };
        let Some(conn) = self.doc.read(cx).conn.clone() else {
            self.note = Some(OFFLINE.into());
            self.reads += 1;
            return cx.notify();
        };
        self.reads += 1;
        if self.patch.is_none() {
            self.note = Some("Chargement du diff…".into());
        }
        let req = v1::GitDiffFile {
            source: Some(self.spec.source.clone()),
            path,
            old_path: self.spec.old_path.clone().unwrap_or_default(),
            context: 0,
            whole_file: self.whole_file,
            ignore_whitespace: self.spec.ignore_ws,
        };
        let read = (req.ignore_whitespace, req.whole_file);
        let task = crate::sidebar::call(cx, async move { conn.git_diff_file(req).await });
        self._load = cx.spawn(async move |this, cx| {
            let got = task.await;
            this.update(cx, |t, cx| {
                (t.read_ws, t.read_whole) = read;
                t.loaded(got, cx)
            })
            .ok();
        });
        cx.notify();
    }

    fn loaded(&mut self, got: Result<v1::DiffPatch, ClientError>, cx: &mut Context<Self>) {
        self.current = None;
        self.state = None;
        self.images = None;
        self.hidden = 0;
        let patch = match got {
            Ok(patch) => patch,
            Err(e) => {
                self.patch = None;
                let text = error_text(&e);
                if matches!(code(&e), "unknown_method" | "unsupported") {
                    crate::daemon_link::old_daemon_toast(&text, cx);
                }
                self.note = Some(text);
                return cx.notify();
            }
        };
        self.note = None;
        match &patch.body {
            Some(v1::diff_patch::Body::Text(text)) => {
                let (text, hidden) = crate::sidebar::trust::escape_hidden(text);
                self.hidden = hidden;
                match DiffFile::parse_with(&text, DiffParseOptions::new()) {
                    Ok(files) => self.state = Some(self.build_state(files, cx)),
                    Err(_) => self.note = Some("Diff illisible".into()),
                }
            }
            Some(v1::diff_patch::Body::Binary(b)) if shows_image(b, &patch.path) => {
                if let Some(conn) = self.doc.read(cx).conn.clone() {
                    let (leaf, ws) = (self.leaf.clone(), self.spec.workspace.clone());
                    let (old, split) = (self.spec.old_path.clone(), self.spec.split);
                    self.images = Some(cx.new(|cx| {
                        image::ImageDiff::new(leaf, conn, &ws, old.as_deref(), &patch, split, cx)
                    }));
                }
            }
            Some(_) => {}
            None => self.note = Some("Aucune modification".into()),
        }
        self.patch = Some(patch);
        cx.notify();
    }

    fn build_state(&self, files: Vec<DiffFile>, cx: &mut Context<Self>) -> Entity<DiffState> {
        let mode = if self.spec.split {
            DiffMode::Split
        } else {
            DiffMode::Unified
        };
        let expand = !self.spec.collapse || self.whole_file;
        let state = cx.new(|cx| {
            DiffState::new(files, cx)
                .with_mode(mode)
                .with_context_lines(Some(3))
                .with_inline_unit(Some(DiffInlineUnit::Word))
                // Budget §5.8 : ni coloration ni mots changés sur une ligne de plus de 1 000 caractères.
                .with_syntax_max_line_length(LINE_BUDGET)
                .with_inline_max_line_length(LINE_BUDGET)
        });
        if expand {
            state.update(cx, |s, cx| s.expand_unchanged(cx));
        }
        state
    }

    /// Réglage changé : écrit dans la feuille (la vue se rouvre ainsi) ; `reread` : relu.
    fn set(&mut self, reread: bool, cx: &mut Context<Self>, f: impl FnOnce(&mut DiffSpec)) {
        f(&mut self.spec);
        let (leaf, spec) = (self.leaf.clone(), self.spec.clone());
        self.doc.update(cx, |sd, cx| {
            sd.update(cx, |d| {
                let Some(tab) = d.tab_of(&leaf).map(str::to_owned) else {
                    return false;
                };
                let Some(t) = d.tab_mut(&tab) else {
                    return false;
                };
                let Some(extra) = t.tree.view_extra(&leaf) else {
                    return false;
                };
                let next = merge_spec(extra, &spec);
                t.tree.set_view_extra(&leaf, next)
            });
        });
        if reread {
            self.reload(cx);
        }
        cx.notify();
    }

    fn set_split(&mut self, split: bool, cx: &mut Context<Self>) {
        self.set(false, cx, |s| s.split = split);
        let mode = if split {
            DiffMode::Split
        } else {
            DiffMode::Unified
        };
        if let Some(state) = &self.state {
            state.update(cx, |s, cx| s.set_mode(mode, cx));
        }
        if let Some(images) = &self.images {
            images.update(cx, |i, cx| i.set_split(split, cx));
        }
    }

    fn toggle_collapse(&mut self, cx: &mut Context<Self>) {
        self.set(false, cx, |s| s.collapse = !s.collapse);
        let collapse = self.spec.collapse;
        if let Some(state) = &self.state {
            state.update(cx, |s, cx| match collapse {
                true => s.collapse_unchanged(cx),
                false => s.expand_unchanged(cx),
            });
        }
    }

    fn toggle_whole_file(&mut self, cx: &mut Context<Self>) {
        self.whole_file = !self.whole_file;
        self.reload(cx);
    }

    /// Actions de bloc permises : source `unstaged` d'un fichier suivi (le non suivi n'a pas d'ancien
    /// blob) ou `staged` ; jamais avec « Ignorer les espaces » ni « Afficher tout le fichier » (le démon
    /// relit en `-U3`, l'en-tête d'un bloc élargi ne correspondrait jamais).
    fn actions(&self) -> Option<Actions> {
        let read_wide = self.read_ws || self.read_whole;
        if self.spec.ignore_ws || self.whole_file || read_wide || self.state.is_none() {
            return None;
        }
        let patch = self.patch.as_ref()?;
        match self.spec.source.kind() {
            K::DiffSourceUnstaged if !patch.old_blob.is_empty() => Some(Actions::Worktree),
            K::DiffSourceStaged => Some(Actions::Index),
            _ => None,
        }
    }

    /// Bloc courant : le choisi, sinon celui de la première ligne visible, sinon le suivant, sinon le
    /// premier.
    fn current(&self, cx: &App) -> usize {
        let Some(patch) = &self.patch else {
            return 0;
        };
        let last = patch.hunks.len().saturating_sub(1);
        if let Some(c) = self.current {
            return c.min(last);
        }
        let top = self
            .state
            .as_ref()
            .and_then(|s| s.read(cx).top_visible_line(DiffSide::Modified))
            .map(|p| p.line() as u32);
        top.and_then(|line| {
            model::hunk_at(&patch.hunks, line)
                .or_else(|| patch.hunks.iter().position(|h| h.new_start > line))
        })
        .unwrap_or(0)
    }

    fn choose_line(&mut self, position: &DiffLinePosition, cx: &mut Context<Self>) {
        let Some(patch) = &self.patch else {
            return;
        };
        let line = position.line() as u32;
        let hit = match position.side() {
            DiffSide::Modified => model::hunk_at(&patch.hunks, line),
            DiffSide::Original => model::hunk_at_old(&patch.hunks, line),
        };
        if hit.is_some() {
            self.current = hit;
            cx.notify();
        }
    }

    /// `HunkRef` du bloc courant, tiré du patch lu (`GitDiffFile`).
    fn hunk_ref(&self, cx: &App) -> Option<(String, v1::HunkRef)> {
        let patch = self.patch.as_ref()?;
        let h = patch.hunks.get(self.current(cx))?;
        let hunk = v1::HunkRef {
            old_blob: patch.old_blob.clone(),
            new_blob: patch.new_blob.clone(),
            old_start: h.old_start,
            old_lines: h.old_lines,
            new_start: h.new_start,
            new_lines: h.new_lines,
        };
        Some((patch.path.clone(), hunk))
    }

    /// « Indexer le bloc » / « Retirer de l'index ».
    fn stage_hunk(&mut self, unstage: bool, cx: &mut Context<Self>) {
        let Some((path, hunk)) = self.hunk_ref(cx) else {
            return;
        };
        let req = v1::GitStage {
            workspace_id: self.spec.workspace.clone(),
            paths: vec![path],
            hunk: Some(hunk),
            unstage,
            ..Default::default()
        };
        self.act(
            false,
            cx,
            move |conn| async move { conn.git_stage(req).await },
        );
    }

    /// « Abandonner le bloc » : confirmé, fait, puis le toast « Annuler : … ».
    fn discard_hunk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((path, hunk)) = self.hunk_ref(cx) else {
            return;
        };
        let req = v1::GitDiscard {
            workspace_id: self.spec.workspace.clone(),
            paths: vec![path.clone()],
            hunk: Some(hunk),
            allow_permanent: false,
        };
        let this = cx.entity().downgrade();
        let title = format!("Abandonner ce bloc de {} ?", display(&path));
        confirm(
            window,
            cx,
            title,
            "On peut annuler.".into(),
            "Abandonner",
            move |_, cx| {
                let req = req.clone();
                this.update(cx, |t, cx| {
                    t.act(
                        true,
                        cx,
                        move |conn| async move { conn.git_discard(req).await },
                    )
                })
                .ok();
            },
        );
    }

    /// Action de bloc envoyée ; faite : relue (et « Annuler » après un abandon) ; refusée : son texte.
    fn act<F>(
        &mut self,
        undo: bool,
        cx: &mut Context<Self>,
        request: impl FnOnce(Arc<Connection>) -> F,
    ) where
        F: Future<Output = Result<(), ClientError>> + Send + 'static,
    {
        let Some(conn) = self.doc.read(cx).conn.clone() else {
            return crate::terminal::view::offline_hint(cx);
        };
        let task = crate::sidebar::call(cx, request(conn));
        let space = self.spec.workspace.clone();
        cx.spawn(async move |this, cx| {
            let got = task.await;
            this.update(cx, |t, cx| match got {
                Ok(()) => {
                    if undo {
                        undo_toast(&space, cx);
                    }
                    t.reload(cx);
                }
                Err(e) => t.refused(&e, cx),
            })
            .ok();
        })
        .detach();
    }

    fn refused(&mut self, e: &ClientError, cx: &mut Context<Self>) {
        match code(e) {
            "stale_diff" => {
                let text = "Le fichier a changé : diff rechargé";
                toast(Notification::warning(text), text, cx);
                self.reload(cx);
            }
            "unknown_method" | "unsupported" => {
                crate::daemon_link::old_daemon_toast(&error_text(e), cx)
            }
            // Dépôt à approuver : la boîte d'approbation du panneau ; le geste se refait ensuite.
            "git_trust_required" => {
                crate::source_control::trust_dialog::ask(&self.spec.workspace, None, cx)
            }
            _ => {
                let text = error_text(e);
                toast(Notification::error(text.clone()), &text, cx);
            }
        }
    }

    fn open_in_system(&self, cx: &mut App) {
        if let Some(path) = &self.spec.path {
            crate::source_control::list::open_safely(&self.spec.workspace, path, false, cx);
        }
    }

    fn selector(&self, what: &str) -> String {
        format!("diff-{what}-{}", self.leaf)
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let s = &self.spec;
        let toggle = |this: &Self, what: &str, label: &'static str, on: bool| {
            let selector = this.selector(what);
            Button::new(SharedString::from(selector.clone()))
                .debug_selector(move || selector.clone())
                .label(label)
                .ghost()
                .xsmall()
                .selected(on)
        };
        h_flex()
            .debug_selector({
                let s = self.selector("toolbar");
                move || s
            })
            .h(scaled(BAR_HEIGHT, cx))
            .flex_shrink_0()
            .px_2()
            .gap_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                toggle(self, "unified", "Unifié", !s.split)
                    .on_click(cx.listener(|t, _, _, cx| t.set_split(false, cx))),
            )
            .child(
                toggle(self, "split", "Côte à côte", s.split)
                    .on_click(cx.listener(|t, _, _, cx| t.set_split(true, cx))),
            )
            .child(
                toggle(self, "wrap", "Retour à la ligne", s.wrap)
                    .on_click(cx.listener(|t, _, _, cx| t.set(false, cx, |s| s.wrap = !s.wrap))),
            )
            .child(
                toggle(self, "ws", "Ignorer les espaces", s.ignore_ws).on_click(
                    cx.listener(|t, _, _, cx| t.set(true, cx, |s| s.ignore_ws = !s.ignore_ws)),
                ),
            )
            .child(
                toggle(self, "whole", "Afficher tout le fichier", self.whole_file)
                    .on_click(cx.listener(|t, _, _, cx| t.toggle_whole_file(cx))),
            )
            .child(
                toggle(self, "expand", "Déplier tout", !s.collapse)
                    .on_click(cx.listener(|t, _, _, cx| t.toggle_collapse(cx))),
            )
            .into_any_element()
    }

    /// « Bloc 3 sur 12 » et ses actions.
    fn hunk_bar(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let patch = self.patch.as_ref()?;
        if self.state.is_none() || patch.hunks.is_empty() {
            return None;
        }
        let current = self.current(cx);
        let button = |this: &Self, what: &str, label: &'static str| {
            let selector = this.selector(what);
            Button::new(SharedString::from(selector.clone()))
                .debug_selector(move || selector.clone())
                .label(label)
                .ghost()
                .xsmall()
        };
        let mut bar = h_flex()
            .debug_selector({
                let s = self.selector("hunk-bar");
                move || s
            })
            .h(scaled(BAR_HEIGHT, cx))
            .flex_shrink_0()
            .px_2()
            .gap_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(format!("Bloc {} sur {}", current + 1, patch.hunks.len()));
        match self.actions() {
            Some(Actions::Worktree) => {
                bar = bar
                    .child(
                        button(self, "stage", "Indexer le bloc")
                            .on_click(cx.listener(|t, _, _, cx| t.stage_hunk(false, cx))),
                    )
                    .child(
                        button(self, "discard", "Abandonner le bloc")
                            .on_click(cx.listener(|t, _, w, cx| t.discard_hunk(w, cx))),
                    );
            }
            Some(Actions::Index) => {
                bar = bar.child(
                    button(self, "unstage", "Retirer de l'index")
                        .on_click(cx.listener(|t, _, _, cx| t.stage_hunk(true, cx))),
                );
            }
            None => {}
        }
        Some(bar.into_any_element())
    }

    /// Bandeaux : caractères cachés échappés, encodage supposé.
    pub(crate) fn banners(&self) -> Vec<String> {
        let Some(patch) = &self.patch else {
            return Vec::new();
        };
        let encoding =
            (patch.encoding == "windows-1252").then(|| "Encodage supposé : windows-1252".into());
        crate::sidebar::trust::hidden_text(self.hidden)
            .into_iter()
            .chain(encoding)
            .collect()
    }

    /// Texte du corps quand il n'y a pas de diff à montrer (trop volumineux, binaire).
    pub(crate) fn body_text(&self) -> Option<String> {
        if let Some(note) = &self.note {
            return Some(note.clone());
        }
        match self.patch.as_ref()?.body.as_ref()? {
            v1::diff_patch::Body::TooLarge(t) => Some(format!(
                "Trop volumineux pour l'affichage ({})",
                size_text(t.bytes)
            )),
            v1::diff_patch::Body::Binary(b) => match wide(&b.encoding) {
                Some(enc) => Some(format!("Fichier {enc} : affichage du texte en J9")),
                None if shows_image(b, &self.patch.as_ref()?.path) => None,
                None => Some(format!(
                    "Fichier binaire — {} → {}",
                    size_text(b.old_size),
                    size_text(b.new_size)
                )),
            },
            v1::diff_patch::Body::Text(_) => None,
        }
    }

    fn diff_element(&self, state: &Entity<DiffState>, cx: &mut Context<Self>) -> impl IntoElement {
        let patch = self.patch.as_ref();
        // Chemin du fichier parsé (texte échappé) : celui sous lequel le kit range les lignes.
        let path: SharedString = state
            .read(cx)
            .files()
            .first()
            .map(|f| f.path().clone())
            .unwrap_or_default();
        let markers: Vec<DiffGutterMarker> = patch
            .map(|p| p.hunks.as_slice())
            .unwrap_or_default()
            .iter()
            .enumerate()
            .map(|(ix, h)| {
                let (side, line) = match h.new_lines {
                    0 => (DiffSide::Original, h.old_start),
                    _ => (DiffSide::Modified, h.new_start),
                };
                let position = DiffLinePosition::new(path.clone(), side, line as usize);
                DiffGutterMarker::new(SharedString::from(format!("hunk-{ix}")), position)
                    .with_label(format!("Bloc {}", ix + 1))
            })
            .collect();
        let (pick, click) = (cx.entity().downgrade(), cx.entity().downgrade());
        let leaf = self.leaf.clone();
        Diff::new(state)
            .syntax_highlight(true)
            .sticky_header(true)
            .change_indicator(DiffChangeIndicator::Signs)
            .soft_wrap(self.spec.wrap)
            .gutter_markers(markers)
            .render_gutter_marker(move |marker, _, _| {
                let ix: usize = marker
                    .id()
                    .to_string()
                    .rsplit('-')
                    .next()
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(0);
                let pick = pick.clone();
                let selector = format!("diff-hunk-{ix}-{leaf}");
                Button::new(marker.id().clone())
                    .debug_selector(move || selector.clone())
                    .label("±")
                    .accessibility_label(marker.label().clone())
                    .ghost()
                    .xsmall()
                    .on_click(move |_, _, cx| {
                        pick.update(cx, |t, cx| {
                            t.current = Some(ix);
                            cx.notify();
                        })
                        .ok();
                    })
            })
            .on_line_click(move |position, _, _, cx| {
                click.update(cx, |t, cx| t.choose_line(position, cx)).ok();
            })
    }

    /// Trop volumineux : son texte, « Ouvrir dans l'éditeur du système », « Copier la commande git diff ».
    fn centered(&self, text: String, cx: &mut Context<Self>) -> impl IntoElement {
        let too_large = match self.patch.as_ref().and_then(|p| p.body.as_ref()) {
            Some(v1::diff_patch::Body::TooLarge(t)) if self.note.is_none() => {
                Some(t.command.clone())
            }
            _ => None,
        };
        let open = self.selector("open-system");
        let copy = self.selector("copy-command");
        v_flex()
            .debug_selector({
                let s = self.selector("note");
                move || s
            })
            .size_full()
            .items_center()
            .justify_center()
            .gap_3()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(div().child(text))
            .children(too_large.map(|command| {
                h_flex()
                    .gap_2()
                    .child(
                        Button::new(SharedString::from(open.clone()))
                            .debug_selector(move || open.clone())
                            .label("Ouvrir dans l'éditeur du système")
                            .small()
                            .on_click(cx.listener(|t, _, _, cx| t.open_in_system(cx))),
                    )
                    .child(
                        Button::new(SharedString::from(copy.clone()))
                            .debug_selector(move || copy.clone())
                            .label("Copier la commande git diff")
                            .small()
                            .on_click(move |_, _, cx| copy_command(&command, cx)),
                    )
            }))
    }
}

/// Commande copiée telle quelle si elle ne porte aucun caractère caché (contrôle, bidi, blanc
/// exotique : règle de `trust::escape_hidden`) ; sinon refusée : le presse-papiers ne reçoit
/// jamais d'octet de contrôle.
fn copy_command(command: &str, cx: &mut App) {
    if command.chars().any(crate::terminal::hyperlink::hidden)
        || crate::sidebar::trust::escape_hidden(command).1 > 0
    {
        let text = "Commande non copiée : le chemin porte des caractères cachés";
        return toast(Notification::warning(text), text, cx);
    }
    cx.write_to_clipboard(ClipboardItem::new_string(command.to_owned()));
}

const OFFLINE: &str = "Hors ligne : le diff reviendra à la reconnexion";

/// Binaire montré en images « Avant » / « Après » : une image d'un format décodable, hors svg
/// (`image::format_of`) et hors encodage large.
fn shows_image(b: &v1::DiffBinary, path: &str) -> bool {
    b.image && wide(&b.encoding).is_none() && image::format_of(path).is_some()
}

/// « UTF-16 » / « UTF-32 » d'un encodage large signalé par le démon ; `None` sinon.
fn wide(encoding: &str) -> Option<&'static str> {
    match encoding {
        e if e.starts_with("utf-16") => Some("UTF-16"),
        e if e.starts_with("utf-32") => Some("UTF-32"),
        _ => None,
    }
}

fn code(e: &ClientError) -> &str {
    match e {
        ClientError::Daemon(d) => &d.code,
        _ => "",
    }
}

impl Render for DiffTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bar = scaled(BAR_HEIGHT, cx);
        let shows_diff = self.note.is_none() && self.state.is_some();
        let body = match (&self.state, self.body_text(), &self.images) {
            (Some(state), None, _) if self.note.is_none() => {
                let state = state.clone();
                div()
                    .flex_1()
                    .min_h_0()
                    .child(self.diff_element(&state, cx))
                    .into_any_element()
            }
            (_, None, Some(images)) if self.note.is_none() => div()
                .flex_1()
                .min_h_0()
                .child(images.clone())
                .into_any_element(),
            (_, text, _) => self
                .centered(text.unwrap_or_else(|| "Aucune modification".into()), cx)
                .into_any_element(),
        };
        let (muted, border) = (cx.theme().muted_foreground, cx.theme().border);
        let banners = self.banners().into_iter().map(|text| {
            h_flex()
                .h(bar)
                .flex_shrink_0()
                .px_2()
                .text_xs()
                .text_color(muted)
                .border_b_1()
                .border_color(border)
                .child(text)
        });
        let toolbar = match shows_diff || self.images.is_some() {
            true => Some(self.toolbar(cx)),
            false => None,
        };
        let hunk_bar = self.hunk_bar(cx);
        v_flex()
            .key_context("Diff")
            .size_full()
            .bg(cx.theme().background)
            .children(toolbar)
            .children(banners)
            .children(hunk_bar)
            .child(body)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use gpui::{Modifiers, TestAppContext, VisualTestContext, px};
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;

    use super::*;
    use crate::daemon_link::tests::{Fake, in_space, until};
    use crate::source_control::tests::{CAPS, confirms, refused, toasts};
    use crate::windows::tests::{Win, first, frame, launched, show, tabs_json};

    /// Feuille de diff restaurée : `src/app.rs` de `lab`, `unstaged`.
    pub(crate) const LEAF: &str = r#"{"view":"diff","id":"v-1","active":true,"workspace":"lab","source":{"kind":"unstaged"},"path":"src/app.rs"}"#;

    pub(crate) struct D {
        pub(crate) fake: Fake,
        pub(crate) link: Entity<Link>,
        pub(crate) win: Win,
    }

    /// Fenêtre sur `lab`, dont le document a l'onglet du terminal `l1` et celui de la feuille `leaf`
    /// (actif) ; `GitDiffFile` répond `replies`, dans l'ordre.
    pub(crate) fn diff_fake(
        cx: &mut TestAppContext,
        leaf: &str,
        replies: Vec<response::Result>,
    ) -> D {
        let replies = replies.into_iter().map(|r| ("GitDiffFile", r)).collect();
        diff_fake_with(cx, leaf, replies)
    }

    /// `diff_fake`, réponses `(méthode, réponse)` posées avant le lancement.
    pub(crate) fn diff_fake_with(
        cx: &mut TestAppContext,
        leaf: &str,
        replies: Vec<(&str, response::Result)>,
    ) -> D {
        crate::source_control::TOASTS.with(|t| t.borrow_mut().clear());
        crate::source_control::CONFIRMS.with(|c| c.borrow_mut().clear());
        crate::daemon_link::OLD_DAEMON_TOASTS.with(|t| t.borrow_mut().clear());
        let lab: &'static str = Box::leak(
            format!(
                r#"{{"v":2,"tabs":[{{"id":"t-l1","tree":{{"terminal":"l1","active":true}}}},
                {{"id":"t-v-1","tree":{leaf}}}],"active":"t-v-1"}}"#
            )
            .into_boxed_str(),
        );
        let api: &'static str = Box::leak(tabs_json(&["a1"]).into_boxed_str());
        let fake = Fake::with(
            cx,
            &CAPS,
            &[("ws:lab", lab), ("ws:api", api)],
            vec![in_space("l1", "lab"), in_space("a1", "api")],
        );
        for (method, r) in replies {
            fake.reply(method, r);
        }
        let link = launched(cx, &fake);
        let win = first(cx, &link);
        show(cx, &win, "lab");
        D { fake, link, win }
    }

    /// Vue de la feuille `v-1`, attendue.
    pub(crate) fn tab(cx: &mut TestAppContext, d: &D) -> Entity<DiffTab> {
        let area = d.win.2.read_with(cx, |s, _| s.workspace.clone().unwrap());
        until(cx, "vue de diff", |cx| {
            area.read_with(cx, |a, _| a.leaf_views.contains_key("v-1"))
        });
        area.read_with(cx, |a, _| a.leaf_views["v-1"].clone())
            .downcast::<DiffTab>()
            .unwrap()
    }

    pub(crate) fn reads(fake: &Fake) -> Vec<v1::GitDiffFile> {
        fake.sent(|m| match m {
            Method::GitDiffFile(f) => Some(f.clone()),
            _ => None,
        })
    }

    /// Deux blocs : `@@ -1,2 +1,2 @@` et `@@ -10,1 +10,2 @@`.
    pub(crate) fn text_patch() -> v1::DiffPatch {
        let text = "diff --git a/src/app.rs b/src/app.rs\nindex 1111111..2222222 100644\n\
            --- a/src/app.rs\n+++ b/src/app.rs\n@@ -1,2 +1,2 @@\n a\n-b\n+c\n\
            @@ -10,1 +10,2 @@\n x\n+y\n";
        let h = |old_start, old_lines, new_start, new_lines, line| v1::HunkInfo {
            old_start,
            old_lines,
            new_start,
            new_lines,
            line,
        };
        v1::DiffPatch {
            path: "src/app.rs".into(),
            body: Some(v1::diff_patch::Body::Text(text.into())),
            hunks: vec![h(1, 2, 1, 2, 4), h(10, 1, 10, 2, 8)],
            old_blob: "1".repeat(40),
            new_blob: "2".repeat(40),
            old_rev: ":0".into(),
            ..Default::default()
        }
    }

    fn patch(body: v1::diff_patch::Body) -> response::Result {
        response::Result::DiffPatch(v1::DiffPatch {
            path: "src/app.rs".into(),
            body: Some(body),
            ..Default::default()
        })
    }

    fn painted(cx: &mut TestAppContext, d: &D) -> VisualTestContext {
        let mut vcx = frame(cx, d.win.1);
        vcx.update(|window, _| window.activate_window());
        vcx.run_until_parked();
        frame(cx, d.win.1)
    }

    fn click(cx: &mut TestAppContext, d: &D, selector: &str) {
        let mut vcx = painted(cx, d);
        let b = vcx
            .debug_bounds(Box::leak(selector.to_owned().into_boxed_str()))
            .unwrap_or_else(|| panic!("{selector}"));
        vcx.simulate_click(b.center(), Modifiers::none());
        vcx.run_until_parked();
    }

    fn shown(cx: &mut TestAppContext, d: &D, selector: &str) -> bool {
        let mut vcx = painted(cx, d);
        vcx.debug_bounds(Box::leak(selector.to_owned().into_boxed_str()))
            .is_some()
    }

    fn loaded(cx: &mut TestAppContext, t: &Entity<DiffTab>, n: usize) {
        until(cx, "patch lu", |cx| {
            t.read_with(cx, |t, _| t.patch.is_some() && t.reads == n)
        });
    }

    /// Document restauré avec une feuille `diff` : `GitDiffFile` avec sa source et son chemin.
    #[gpui::test]
    fn diff_view_restored(cx: &mut TestAppContext) {
        let d = diff_fake(cx, LEAF, vec![response::Result::DiffPatch(text_patch())]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        let r = reads(&d.fake);
        assert_eq!(r.len(), 1);
        let src = r[0].source.as_ref().unwrap();
        assert_eq!(
            (src.workspace_id.as_str(), src.kind(), r[0].path.as_str()),
            ("lab", K::DiffSourceUnstaged, "src/app.rs")
        );
        assert!(!r[0].whole_file && !r[0].ignore_whitespace && r[0].context == 0);
        assert!(t.read_with(cx, |t, _| t.state.is_some()));
        assert!(shown(cx, &d, "diff-toolbar-v-1"));
    }

    /// Trop volumineux : le texte et ses deux boutons ; aucun `DiffState`.
    #[gpui::test]
    fn too_large_never_rendered(cx: &mut TestAppContext) {
        let body = v1::diff_patch::Body::TooLarge(v1::DiffTooLarge {
            bytes: 24_117_248,
            lines: 1,
            command: "git diff -- src/app.rs".into(),
        });
        let d = diff_fake(cx, LEAF, vec![patch(body)]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        assert_eq!(
            t.read_with(cx, |t, _| t.body_text()).as_deref(),
            Some("Trop volumineux pour l'affichage (23 Mo)")
        );
        assert!(t.read_with(cx, |t, _| t.state.is_none()));
        assert!(shown(cx, &d, "diff-open-system-v-1"));
        click(cx, &d, "diff-copy-command-v-1");
        let copied = cx.read_from_clipboard().and_then(|c| c.text());
        assert_eq!(copied.as_deref(), Some("git diff -- src/app.rs"));
    }

    /// Les 13 langues du §3 (12 features gpui-kit, JSON dans la feature de base) : la langue vient de
    /// `DiffFile::language()` (détectée sur le chemin), le surligneur du kit rend au moins deux styles
    /// distincts sur un extrait typique. Aucun surligneur Nyris.
    #[test]
    fn thirteen_languages_highlight() {
        use gpui_kit::component::Rope;
        use gpui_kit::component::highlighter::{HighlightTheme, SyntaxHighlighter};
        let samples = [
            ("a.rs", "fn main() {\n    let x = \"hi\"; // c\n}\n"),
            (
                "a.ts",
                "const x: number = 1; // c\nfunction f(a: string) { return \"s\"; }\n",
            ),
            ("a.tsx", "const A = () => <div className=\"x\">{1}</div>;\n"),
            (
                "a.js",
                "const x = 1; // c\nfunction f() { return \"s\"; }\n",
            ),
            ("a.toml", "[package]\nname = \"x\"\nversion = 1 # c\n"),
            ("a.yaml", "key: value\nlist:\n  - 1\n  - \"two\" # c\n"),
            ("a.md", "# Titre\n\n`code` et **gras**\n\n- item\n"),
            ("a.sh", "if [ -f x ]; then echo \"hi\"; fi # c\n"),
            ("a.css", "a { color: #fff; margin: 0 } /* c */\n"),
            ("a.html", "<div class=\"a\">texte</div>\n"),
            ("a.py", "def f(x):\n    return \"s\"  # c\n"),
            ("a.go", "package main\n\nfunc main() { x := 1 }\n"),
            ("a.json", "{\"a\": 1, \"b\": \"x\", \"c\": true}\n"),
        ];
        let theme = HighlightTheme::default_dark();
        for (path, code) in samples {
            let patch = format!(
                "diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -0,0 +1 @@\n+x\n"
            );
            let file = DiffFile::parse(&patch).unwrap().remove(0);
            let language = file.language();
            let mut highlighter = SyntaxHighlighter::new(&language);
            highlighter.update(None, &Rope::from_str(code), None);
            let styles = highlighter.styles(&(0..code.len()), &*theme);
            let mut distinct = Vec::new();
            for (_, style) in &styles {
                if !distinct.contains(style) {
                    distinct.push(*style);
                }
            }
            assert!(distinct.len() >= 2, "{path} ({language}) : {styles:?}");
        }
    }

    /// Une autre extension (ou aucune) : langue `text`, aucun style, jamais d'erreur.
    #[test]
    fn unknown_extension_is_plain() {
        use gpui_kit::component::Rope;
        use gpui_kit::component::highlighter::{HighlightTheme, SyntaxHighlighter};
        let theme = HighlightTheme::default_dark();
        for path in ["a.xyz", "LICENSE", "a.rs.bak", "a."] {
            let patch = format!(
                "diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -0,0 +1 @@\n+x\n"
            );
            let file = DiffFile::parse(&patch).unwrap().remove(0);
            let language = file.language();
            assert_eq!(language.as_str(), "text", "{path}");
            let code = "fn main() { let x = \"hi\"; }\n";
            let mut highlighter = SyntaxHighlighter::new(&language);
            highlighter.update(None, &Rope::from_str(code), None);
            let styles = highlighter.styles(&(0..code.len()), &*theme);
            assert_eq!(styles.len(), 1, "{path} : {styles:?}");
            assert_eq!(styles[0].1, Default::default(), "{path}");
        }
    }

    /// Coloration bornée : jamais sur un patch trop volumineux (aucun `DiffState`, voir
    /// `too_large_never_rendered`), jamais sur une ligne de plus de 1 000 caractères (§5.8) ; le
    /// plafond est posé par l'app, pas laissé au défaut du kit.
    #[gpui::test]
    fn highlight_line_budget_is_pinned(cx: &mut TestAppContext) {
        let d = diff_fake(cx, LEAF, vec![response::Result::DiffPatch(text_patch())]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        let state = t.read_with(cx, |t, _| t.state.clone().unwrap());
        state.read_with(cx, |s, _| {
            assert_eq!(s.syntax_max_line_length(), 1000);
            assert_eq!(s.inline_max_line_length(), 1000);
        });
    }

    #[gpui::test]
    fn binary_shows_sizes(cx: &mut TestAppContext) {
        let body = v1::diff_patch::Body::Binary(v1::DiffBinary {
            old_size: 12 * 1024,
            new_size: 14 * 1024,
            ..Default::default()
        });
        let utf16 = v1::diff_patch::Body::Binary(v1::DiffBinary {
            encoding: "utf-16le".into(),
            ..Default::default()
        });
        let d = diff_fake(cx, LEAF, vec![patch(body), patch(utf16)]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        assert_eq!(
            t.read_with(cx, |t, _| t.body_text()).as_deref(),
            Some("Fichier binaire — 12 Ko → 14 Ko")
        );
        assert!(shown(cx, &d, "diff-note-v-1"));
        t.update(cx, |t, cx| t.reload(cx));
        loaded(cx, &t, 2);
        assert_eq!(
            t.read_with(cx, |t, _| t.body_text()).as_deref(),
            Some("Fichier UTF-16 : affichage du texte en J9")
        );
    }

    #[gpui::test]
    fn windows1252_note(cx: &mut TestAppContext) {
        let mut p = text_patch();
        p.encoding = "windows-1252".into();
        let d = diff_fake(cx, LEAF, vec![response::Result::DiffPatch(p)]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        assert_eq!(
            t.read_with(cx, |t, _| t.banners()),
            ["Encodage supposé : windows-1252"]
        );
    }

    /// Trojan Source : un bidi dans le patch, bandeau qui le compte ; montré échappé ; le bloc indexé
    /// garde l'en-tête du patch.
    #[gpui::test]
    fn hidden_chars_banner(cx: &mut TestAppContext) {
        let mut p = text_patch();
        if let Some(v1::diff_patch::Body::Text(t)) = &mut p.body {
            *t = t.replace("+c\n", "+c\u{202e}d\n");
        }
        let d = diff_fake(cx, LEAF, vec![response::Result::DiffPatch(p)]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        assert_eq!(
            t.read_with(cx, |t, _| t.banners()),
            ["1 caractère caché, montré en \\u{…}"]
        );
        let state = t.read_with(cx, |t, _| t.state.clone().unwrap());
        let shown: Vec<String> = state.read_with(cx, |s, _| {
            s.files()[0]
                .source_lines()
                .map(|(_, l)| l.to_string())
                .collect()
        });
        assert!(shown.iter().any(|l| l.contains("c\\u{202e}d")), "{shown:?}");
        assert!(shown.iter().all(|l| !l.contains('\u{202e}')));
        click(cx, &d, "diff-stage-v-1");
        until(cx, "indexé", |_| stages(&d.fake).len() == 1);
        assert_eq!(
            stages(&d.fake)[0].hunk.as_ref().map(|h| h.new_lines),
            Some(2)
        );
    }

    /// Même règle que l'approbation (`trust::escape_hidden`) : CR seul, séparateur de ligne, blanc
    /// idéographique, blanc braille échappés et comptés ; CRLF, tabulation, saut de ligne gardés.
    #[test]
    fn hidden_chars_shared_rule() {
        use crate::sidebar::trust::escape_hidden;
        for c in ['\r', '\u{2028}', '\u{3000}', '\u{2800}'] {
            let (text, n) = escape_hidden(&format!("+a{c}b\n"));
            assert_eq!((text.contains(c), n), (false, 1), "{c:?}");
        }
        assert_eq!(escape_hidden("+a\tb\r\n"), ("+a\tb\r\n".into(), 0));
        // Le diff échappe le texte d'origine : un CR seul devant un CRLF reste caché.
        assert_eq!(escape_hidden("+a\r\r\nb"), ("+a\\u{d}\r\nb".into(), 1));
    }

    /// Un chemin avec séparateur de ligne, blanc idéographique ou blanc braille : commande refusée.
    #[gpui::test]
    fn copy_refuses_blank_characters(cx: &mut TestAppContext) {
        for c in ['\u{2028}', '\u{3000}', '\u{2800}'] {
            cx.write_to_clipboard(ClipboardItem::new_string("avant".into()));
            cx.update(|cx| copy_command(&format!("git diff -- 'a{c}b.rs'"), cx));
            let copied = cx.read_from_clipboard().and_then(|c| c.text());
            assert_eq!(copied.as_deref(), Some("avant"), "{c:?}");
        }
        cx.update(|cx| copy_command("git diff -- 'a b.rs'", cx));
        let copied = cx.read_from_clipboard().and_then(|c| c.text());
        assert_eq!(copied.as_deref(), Some("git diff -- 'a b.rs'"));
    }

    /// Commande à copier avec un caractère caché : refusée, toast, presse-papiers intact.
    #[gpui::test]
    fn copy_refuses_hidden_command(cx: &mut TestAppContext) {
        let body = v1::diff_patch::Body::TooLarge(v1::DiffTooLarge {
            bytes: 9 << 20,
            lines: 1,
            command: "git diff -- 'a\u{202e}b\u{1b}.rs'".into(),
        });
        let d = diff_fake(cx, LEAF, vec![patch(body)]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        cx.write_to_clipboard(ClipboardItem::new_string("avant".into()));
        click(cx, &d, "diff-copy-command-v-1");
        let copied = cx.read_from_clipboard().and_then(|c| c.text());
        assert_eq!(copied.as_deref(), Some("avant"));
        assert!(
            toasts().contains(
                &"Commande non copiée : le chemin porte des caractères cachés".to_owned()
            )
        );
    }

    /// « Côte à côte » : la feuille réécrite (`"mode":"split"`), clés inconnues gardées ; rien relu.
    #[gpui::test]
    fn toggles_persist_in_leaf(cx: &mut TestAppContext) {
        let leaf = LEAF.replace(r#""active":true"#, r#""active":true,"futur":1"#);
        let d = diff_fake(cx, &leaf, vec![response::Result::DiffPatch(text_patch())]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        click(cx, &d, "diff-split-v-1");
        let stored = |d: &D| d.fake.docs.lock().unwrap()["ws:lab"].0.clone();
        until(cx, "feuille réécrite", |_| {
            stored(&d).contains(r#""mode":"split""#)
        });
        assert!(stored(&d).contains(r#""futur":1"#));
        assert_eq!(reads(&d.fake).len(), 1, "aucune relecture");
        let state = t.read_with(cx, |t, _| t.state.clone().unwrap());
        assert_eq!(state.read_with(cx, |s, _| s.mode()), DiffMode::Split);
    }

    /// « Ignorer les espaces » : relu en `-w`, actions de bloc masquées.
    #[gpui::test]
    fn ws_hides_hunk_actions(cx: &mut TestAppContext) {
        let p = || response::Result::DiffPatch(text_patch());
        let d = diff_fake(cx, LEAF, vec![p(), p()]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        assert!(shown(cx, &d, "diff-stage-v-1"));
        click(cx, &d, "diff-ws-v-1");
        loaded(cx, &t, 2);
        assert!(reads(&d.fake)[1].ignore_whitespace);
        assert!(!shown(cx, &d, "diff-stage-v-1"));
        assert!(!shown(cx, &d, "diff-discard-v-1"));
    }

    /// « Afficher tout le fichier » : relu entier, actions de bloc masquées.
    #[gpui::test]
    fn whole_file_hides_hunk_actions(cx: &mut TestAppContext) {
        let p = || response::Result::DiffPatch(text_patch());
        let d = diff_fake(cx, LEAF, vec![p(), p()]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        click(cx, &d, "diff-whole-v-1");
        loaded(cx, &t, 2);
        assert!(reads(&d.fake)[1].whole_file);
        assert!(!shown(cx, &d, "diff-stage-v-1"));
    }

    fn stages(fake: &Fake) -> Vec<v1::GitStage> {
        fake.sent(|m| match m {
            Method::GitStage(s) => Some(s.clone()),
            _ => None,
        })
    }

    /// « Indexer le bloc » : `GitStage` avec les blobs du patch et l'en-tête du bloc courant (le
    /// second, choisi par son marqueur) ; fait : relu.
    #[gpui::test]
    fn hunk_buttons_send_hunk_ref(cx: &mut TestAppContext) {
        let p = || response::Result::DiffPatch(text_patch());
        let d = diff_fake(cx, LEAF, vec![p(), p()]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        click(cx, &d, "diff-hunk-1-v-1");
        assert_eq!(t.read_with(cx, |t, _| t.current), Some(1));
        click(cx, &d, "diff-stage-v-1");
        until(cx, "indexé", |_| stages(&d.fake).len() == 1);
        let s = &stages(&d.fake)[0];
        assert_eq!(
            (s.paths.as_slice(), s.unstage),
            (&["src/app.rs".to_owned()][..], false)
        );
        assert_eq!(
            s.hunk,
            Some(v1::HunkRef {
                old_blob: "1".repeat(40),
                new_blob: "2".repeat(40),
                old_start: 10,
                old_lines: 1,
                new_start: 10,
                new_lines: 2,
            })
        );
        loaded(cx, &t, 2);
    }

    /// Source `staged` : « Retirer de l'index » seul, `GitStage{unstage}` avec le bloc. Un non suivi
    /// (`unstaged` sans ancien blob, test suivant) n'a aucune action de bloc.
    #[gpui::test]
    fn staged_hunk_unstages(cx: &mut TestAppContext) {
        let leaf = LEAF.replace("unstaged", "staged");
        let d = diff_fake(cx, &leaf, vec![response::Result::DiffPatch(text_patch())]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        assert!(!shown(cx, &d, "diff-stage-v-1") && !shown(cx, &d, "diff-discard-v-1"));
        click(cx, &d, "diff-unstage-v-1");
        until(cx, "retiré", |_| stages(&d.fake).len() == 1);
        let s = &stages(&d.fake)[0];
        assert!(s.unstage);
        assert_eq!(
            s.hunk.as_ref().map(|h| (h.old_start, h.new_start)),
            Some((1, 1))
        );
    }

    #[gpui::test]
    fn untracked_has_no_hunk_actions(cx: &mut TestAppContext) {
        let mut untracked = text_patch();
        untracked.old_blob.clear();
        let u = diff_fake(cx, LEAF, vec![response::Result::DiffPatch(untracked)]);
        let t = tab(cx, &u);
        loaded(cx, &t, 1);
        assert!(shown(cx, &u, "diff-hunk-bar-v-1"));
        assert!(!shown(cx, &u, "diff-stage-v-1") && !shown(cx, &u, "diff-discard-v-1"));
    }

    /// « Abandonner le bloc » : confirmé, `GitDiscard` avec le bloc, puis le toast « Annuler : … ».
    #[gpui::test]
    fn discard_hunk_confirms_then_toast(cx: &mut TestAppContext) {
        let p = || response::Result::DiffPatch(text_patch());
        let d = diff_fake(cx, LEAF, vec![p(), p()]);
        d.fake.reply(
            "GitUndo",
            response::Result::UndoPlan(v1::UndoPlan {
                label: "Abandon d'un bloc de app.rs".into(),
                ..Default::default()
            }),
        );
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        click(cx, &d, "diff-discard-v-1");
        until(cx, "confirmation", |_| !confirms().is_empty());
        assert_eq!(
            confirms()[0],
            (
                "Abandonner ce bloc de src/app.rs ?".to_owned(),
                "On peut annuler.".to_owned()
            )
        );
        click(cx, &d, "scm-confirm-ok");
        let discards = |f: &Fake| {
            f.sent(|m| match m {
                Method::GitDiscard(x) => Some(x.clone()),
                _ => None,
            })
        };
        until(cx, "abandonné", |_| discards(&d.fake).len() == 1);
        let x = &discards(&d.fake)[0];
        assert_eq!(
            x.hunk.as_ref().map(|h| (h.old_start, h.new_start)),
            Some((1, 1))
        );
        assert!(!x.allow_permanent);
        until(cx, "toast", |_| {
            toasts().contains(&"Annuler : Abandon d'un bloc de app.rs".to_owned())
        });
    }

    /// `stale_diff` d'une action : toast, puis relu.
    #[gpui::test]
    fn stale_diff_reloads(cx: &mut TestAppContext) {
        let p = || response::Result::DiffPatch(text_patch());
        let d = diff_fake(cx, LEAF, vec![p(), p()]);
        d.fake
            .reply("GitStage", refused("stale_diff", "the diff is not of …"));
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        click(cx, &d, "diff-stage-v-1");
        loaded(cx, &t, 2);
        assert!(toasts().contains(&"Le fichier a changé : diff rechargé".to_owned()));
    }

    /// Démon J5a : `unknown_method` à `GitDiffFile` → un seul toast `OldDaemon`, le texte de J5a dans
    /// le corps aussi.
    #[gpui::test]
    fn old_daemon_unknown_method_toast(cx: &mut TestAppContext) {
        let d = diff_fake(cx, LEAF, vec![refused("unknown_method", "unknown method")]);
        let t = tab(cx, &d);
        until(cx, "refus", |cx| {
            t.read_with(cx, |t, _| {
                t.body_text().is_some_and(|n| n.starts_with("Démon"))
            })
        });
        let toasts = crate::daemon_link::OLD_DAEMON_TOASTS.with(|t| t.borrow().clone());
        assert_eq!(toasts, ["Démon trop ancien : git indisponible"]);
        assert!(shown(cx, &d, "diff-note-v-1"));
        let _ = &d.link;
    }

    /// Conflit (toute lettre) : le texte renvoie à la vue de conflit.
    #[gpui::test]
    fn conflicts_point_to_conflict_view(cx: &mut TestAppContext) {
        let d = diff_fake(
            cx,
            LEAF,
            vec![refused("conflicts", "open the conflict view")],
        );
        let t = tab(cx, &d);
        until(cx, "refus", |cx| {
            t.read_with(cx, |t, _| {
                t.body_text()
                    .is_some_and(|n| n.contains("Ouvrir la vue de conflit"))
            })
        });
    }

    /// svg à `<use>` en éventail (5 niveaux de 10, 1,4 Ko) : un diff de texte, jamais d'image ni de
    /// `GitBlobGet` ; un svg binaire (svgz) marqué image : « Fichier binaire », aucune image.
    #[gpui::test]
    fn svg_is_text_never_rendered(cx: &mut TestAppContext) {
        let mut svg = String::from(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:x="http://www.w3.org/1999/xlink"><defs><rect id="l0" width="1" height="1"/>"#,
        );
        for level in 1..=5 {
            svg.push_str(&format!(r#"<g id="l{level}">"#));
            for _ in 0..10 {
                svg.push_str(&format!(r##"<use x:href="#l{}"/>"##, level - 1));
            }
            svg.push_str("</g>");
        }
        svg.push_str(r##"</defs><use x:href="#l5"/></svg>"##);
        assert!(svg.len() < 1500, "{}", svg.len());
        let text = format!(
            "diff --git a/logo.svg b/logo.svg\n--- a/logo.svg\n+++ b/logo.svg\n@@ -1 +1 @@\n-<svg/>\n+{svg}\n"
        );
        let fan_out = v1::DiffPatch {
            path: "logo.svg".into(),
            body: Some(v1::diff_patch::Body::Text(text)),
            hunks: vec![v1::HunkInfo {
                old_start: 1,
                old_lines: 1,
                new_start: 1,
                new_lines: 1,
                line: 3,
            }],
            ..Default::default()
        };
        let svgz = v1::DiffPatch {
            path: "logo.svg".into(),
            old_blob: "a".repeat(40),
            new_blob: "b".repeat(40),
            body: Some(v1::diff_patch::Body::Binary(v1::DiffBinary {
                old_size: 1024,
                new_size: 2048,
                image: true,
                ..Default::default()
            })),
            ..Default::default()
        };
        let leaf = LEAF.replace("src/app.rs", "logo.svg");
        let d = diff_fake(
            cx,
            &leaf,
            vec![
                response::Result::DiffPatch(fan_out),
                response::Result::DiffPatch(svgz),
            ],
        );
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        assert!(t.read_with(cx, |t, _| t.state.is_some() && t.images.is_none()));
        t.update(cx, |t, cx| t.reload(cx));
        loaded(cx, &t, 2);
        assert!(t.read_with(cx, |t, _| t.images.is_none()));
        assert_eq!(
            t.read_with(cx, |t, _| t.body_text()).as_deref(),
            Some("Fichier binaire — 1,0 Ko → 2,0 Ko")
        );
        let blobs = d.fake.sent(|m| match m {
            Method::GitBlobGet(_) => Some(()),
            _ => None,
        });
        assert!(blobs.is_empty());
    }

    /// Chemin à caractère caché : les marqueurs « ± » sont rangés sous le chemin du fichier parsé
    /// (échappé), donc montrés.
    #[gpui::test]
    fn hunk_markers_on_hidden_path(cx: &mut TestAppContext) {
        let mut p = text_patch();
        if let Some(v1::diff_patch::Body::Text(t)) = &mut p.body {
            *t = t.replace("src/app.rs", "src/a\u{202e}p.rs");
        }
        p.path = "src/a\u{202e}p.rs".into();
        let d = diff_fake(cx, LEAF, vec![response::Result::DiffPatch(p)]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        assert!(shown(cx, &d, "diff-hunk-0-v-1"));
    }

    /// « Ignorer les espaces » coupé, relecture pas encore rendue : le patch `-w` montré n'a aucune
    /// action de bloc.
    #[gpui::test]
    fn stale_ws_patch_has_no_actions(cx: &mut TestAppContext) {
        let p = || response::Result::DiffPatch(text_patch());
        let d = diff_fake(
            cx,
            LEAF,
            vec![p(), p(), refused(crate::test_support::NO_REPLY, "")],
        );
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        click(cx, &d, "diff-ws-v-1");
        loaded(cx, &t, 2);
        click(cx, &d, "diff-ws-v-1");
        until(cx, "relecture partie", |_| reads(&d.fake).len() == 3);
        assert!(!reads(&d.fake)[2].ignore_whitespace);
        assert!(t.read_with(cx, |t, _| t.patch.is_some()));
        assert!(!shown(cx, &d, "diff-stage-v-1"));
        assert!(!shown(cx, &d, "diff-discard-v-1"));
    }

    #[gpui::test]
    fn diff_toolbar_scales_with_zoom(cx: &mut TestAppContext) {
        let d = diff_fake(cx, LEAF, vec![response::Result::DiffPatch(text_patch())]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        let height = |cx: &mut TestAppContext| {
            painted(cx, &d)
                .debug_bounds("diff-toolbar-v-1")
                .expect("barre d'outils")
                .size
                .height
        };
        assert_eq!(height(cx), px(BAR_HEIGHT));
        cx.update(|cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        assert_eq!(height(cx), px(2. * BAR_HEIGHT));
    }
}
