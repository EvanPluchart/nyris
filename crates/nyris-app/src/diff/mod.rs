//! Vue `diff` (spec J5 §5.8) : une entité par feuille, tenue par `TabArea`. Un fichier (`GitDiffFile`)
//! ou, feuille sans `path`, le diff combiné : `GitDiffList`, puis chaque fichier chargé à la demande
//! (`load`). Réglages (côte à côte, retour à la ligne, espaces, fichier entier, replis) réécrits dans la
//! feuille ; budgets (trop volumineux, binaire, image) ; actions de bloc (indexer, retirer, abandonner)
//! sur le bloc courant, avec le `HunkRef` du patch lu ; F7 / Maj-F7 ; recherche.
//!
//! Fraîcheur : une source vivante (`unstaged`, `staged`, `head`, `branch`) se relit sur
//! `GitChanged{status}` de son espace, position gardée. Jamais dans un clone partiel, approuvé ou non (ni
//! quand la confiance n'est pas encore lue) : une lecture y récupère des objets sans geste ; la vue s'y dit
//! « périmée », avec « Actualiser ».

pub(crate) mod image;
pub(crate) mod load;
pub(crate) mod model;
pub(crate) mod notes;
pub(crate) mod send;
mod syntax;

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Action, App, AppContext as _, ClipboardItem, Context, Entity, Focusable as _, IntoElement,
    ParentElement, Render, Role, SharedString, Styled, Subscription, Task, Window, div, prelude::*,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::diff::{
    Diff, DiffChangeIndicator, DiffEvent, DiffFile, DiffGutterMarker, DiffInlineUnit,
    DiffLinePosition, DiffMode, DiffParseOptions, DiffSide, DiffSpanHighlight, DiffState,
};
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_protocol::v1::DiffSourceKind as K;
use nyris_runtime::client::{ClientError, Connection};
use nyris_runtime::layout::{self, Node};
use nyris_runtime::tabs::{Tab, tab_id_for};
use nyris_ui::zoom::scaled;
use serde_json::{Map, Value};

use crate::daemon_link::{Link, LinkEvent};
use crate::source_control::model::{TreeRow, tree_rows};
use crate::source_control::{confirm, error_text, size_text, toast, undo_toast};
use crate::space_doc::SpaceDoc;
use crate::terminal::hyperlink::display;
use load::{Load, Loader};
use model::{DiffSpec, merge_spec, spec_from_extra};
pub(crate) use notes::DiffAddNote;
use notes::Notes;

gpui::actions!(
    diff,
    [
        DiffNextHunk,
        DiffPrevHunk,
        DiffFind,
        DiffToggleWrap,
        DiffToggleSplit,
        DiffIgnoreWhitespace,
        OpenWorkspaceChanges,
        OpenBranchChanges,
        OpenStagedChanges,
        OpenChangesInTabs
    ]
);

/// Attente après un `GitChanged` avant de relire : une rafale d'écritures, une seule relecture.
const DEBOUNCE: Duration = Duration::from_millis(250);
/// Hauteur d'une ligne de la liste des fichiers du diff combiné.
const FILE_ROW_HEIGHT: f32 = 26.;
/// Largeur de la liste des fichiers.
const FILE_LIST_WIDTH: f32 = 240.;
/// Correspondances gardées au plus par la recherche (⌘F) : la balayer et les surligner restent
/// bornés quel que soit le diff ; au-delà, « Résultats tronqués ».
const FIND_CAP: usize = 10_000;
/// Au-delà, « Ouvrir les modifications en onglets » demande confirmation.
const TABS_CONFIRM: usize = 20;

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

/// Diff combiné : la liste, et chaque fichier chargé à la demande.
pub(crate) struct Combined {
    pub(crate) summary: v1::DiffSummary,
    pub(crate) loader: Loader,
    pub(crate) patches: Vec<Option<v1::DiffPatch>>,
    /// Caractères cachés de chaque fichier chargé.
    hidden: Vec<usize>,
    /// Patch de chaque fichier lu en `-w` ou en entier : ses blocs ne s'indexent pas (`read_ws`).
    wide: Vec<bool>,
    /// Fichier refusé « en conflit » : son en-tête ouvre la vue de conflit.
    conflicted: Vec<bool>,
    /// Lecture de la liste : une réponse d'une lecture plus ancienne est ignorée.
    generation: u64,
    /// Liste des fichiers ouverte ; dossiers repliés (chemin complet).
    list_open: bool,
    folders: HashSet<String>,
    /// Lignes de la liste (et rang de chaque fichier), refaites quand la liste ou les dossiers
    /// changent, jamais à chaque image.
    rows: Rc<Vec<(TreeRow, usize)>>,
}

impl Combined {
    fn rebuild_rows(&mut self) {
        let index: HashMap<&str, usize> = self
            .summary
            .files
            .iter()
            .enumerate()
            .map(|(i, e)| (e.path.as_str(), i))
            .collect();
        let rows = tree_rows(&model::file_rows(&self.summary.files), &self.folders)
            .into_iter()
            .map(|row| {
                let ix = match &row {
                    TreeRow::File { row, .. } => index.get(row.entry.path.as_str()).copied(),
                    TreeRow::Folder { .. } => None,
                };
                (row, ix.unwrap_or(0))
            })
            .collect();
        self.rows = Rc::new(rows);
    }
}

/// Recherche dans le diff (⌘F) : correspondances des fichiers chargés, `FIND_CAP` au plus
/// (`truncated` au-delà), et leurs surlignages, faits à chaque recherche ou pas, jamais à chaque image.
struct Find {
    input: Entity<InputState>,
    matches: Vec<(DiffLinePosition, Range<usize>)>,
    truncated: bool,
    highlights: Vec<DiffSpanHighlight>,
    active: Option<usize>,
    _input: Subscription,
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
    /// Le refus est « fichier en conflit » : la note s'accompagne de « Ouvrir la vue de conflit ».
    conflicted: bool,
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
    pub(crate) combined: Option<Combined>,
    /// Fichiers à montrer, dans l'ordre (combiné : un vide replié par fichier non chargé).
    files: Vec<DiffFile>,
    /// Fichiers chargés depuis le dernier lot, à déplier.
    fresh: Vec<SharedString>,
    /// Lot à poser (`set_files`), et son tour déjà demandé.
    dirty: bool,
    flush_due: bool,
    /// Fichier du bloc courant (combiné ; 0 sinon) et fichier en haut de la vue.
    pub(crate) current_file: usize,
    pub(crate) top_file: usize,
    /// F7 vers un fichier pas encore chargé : refait à son arrivée.
    pending_step: Option<bool>,
    /// Région vivante : le bloc atteint par F7.
    pub(crate) announce: Option<String>,
    find: Option<Find>,
    /// Geste de sélection en cours ; saisie d'une note ouverte : lots et relectures attendent leur
    /// fin (décision 12).
    selecting: bool,
    note_open: bool,
    /// Notes de l'espace (partagées par ses onglets) ; saisie ouverte ; dernière ligne cliquée (⌘⇧A
    /// sans sélection).
    notes: Entity<Notes>,
    composer: Option<notes::Composer>,
    last_line: Option<DiffLinePosition>,
    /// Diff de la page d'une PR (onglet « Fichiers ») : ses fils, « Commenter sur la PR ».
    pub(crate) pr: Option<notes::PrLink>,
    _notes: Subscription,
    /// Coloration syntaxique mise en cache par bloc ; reposée à chaque changement de thème.
    pub(crate) syntax: Arc<syntax::SyntaxCache>,
    _theme: Subscription,
    /// Lecture (fichier ou liste) en vol ; une relecture vivante de plus est due ; une attend la fin
    /// d'un geste.
    reading: bool,
    live_again: bool,
    held_reload: bool,
    /// Dépôt changé sans relecture permise (clone partiel) : « Diff périmé ».
    pub(crate) stale: bool,
    /// Ligne à rendre en haut de la vue après un lot, et la ligne demandée pour elle ; `shift` :
    /// lignes que `scroll_to_line` laisse sous l'en-tête épinglé (apprises au premier lot).
    restore: Option<(DiffLinePosition, usize)>,
    shift: usize,
    /// Plus petit fichier dont l'en-tête a été peint à cette image (la copie épinglée comprise : le
    /// fichier du haut de la vue). `top_visible_line` ne voit pas un fichier vide.
    painted: Rc<std::cell::Cell<Option<usize>>>,
    _debounce: Task<()>,
    _state: Vec<Subscription>,
    _link: Option<Subscription>,
    /// Focus de la vue tant que la liste n'existe pas (lecture en cours) ; passé à la liste dès qu'elle
    /// est là (`focus_target`).
    focus: gpui::FocusHandle,
    _load: Task<()>,
    _doc: Subscription,
}

/// Issue de `open_tab`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Opened {
    New,
    Reused,
    /// Plus de place dans la barre d'onglets.
    Full,
    /// Aucun document pour l'espace.
    Missing,
}

/// Un onglet de diff pour `spec` dans le document de son espace, activé ; un onglet de même espace,
/// source et fichier existe déjà : il est activé à la place.
pub(crate) fn open_diff(spec: DiffSpec, cx: &mut App) {
    if open_tab(spec, cx) == Opened::Full {
        let text = "200 onglets au plus";
        toast(Notification::warning(text), text, cx);
    }
}

/// `open_diff` sans toast : son issue.
pub(crate) fn open_tab(spec: DiffSpec, cx: &mut App) -> Opened {
    let workspace = spec.workspace.clone();
    let same = |e: &Map<String, Value>| spec_from_extra(e).is_some_and(|s| s.same_target(&spec));
    open_view(&workspace, "diff", model::spec_to_extra(&spec), same, cx)
}

/// Un onglet de la vue `kind` (clés `extra`) dans le document de l'espace `workspace`, activé ; une
/// feuille de même sorte dont les clés vérifient `same` existe déjà : elle est activée à la place.
pub(crate) fn open_view(
    workspace: &str,
    kind: &str,
    extra: Map<String, Value>,
    same: impl Fn(&Map<String, Value>) -> bool,
    cx: &mut App,
) -> Opened {
    let Some(link) = Link::global(cx) else {
        return Opened::Missing;
    };
    let name = layout::workspace_layout(workspace);
    let Some(doc) = link
        .read(cx)
        .docs()
        .find(|(n, _)| n.as_ref() == name)
        .map(|(_, d)| d.clone())
    else {
        return Opened::Missing;
    };
    doc.update(cx, |sd, cx| {
        let Some(d) = &sd.doc else {
            return Opened::Missing;
        };
        let same = d.tabs.iter().find_map(|t| {
            t.tree.leaf_ids().into_iter().find(|l| {
                t.tree.view_kind(l) == Some(kind) && t.tree.view_extra(l).is_some_and(&same)
            })
        });
        if let Some(leaf) = same.map(str::to_owned) {
            sd.activate_pane(&leaf, cx);
            return Opened::Reused;
        }
        if !d.can_add_tab() {
            return Opened::Full;
        }
        // Fin aléatoire d'un UUIDv7 : ses 12 premiers chiffres sont l'horodatage.
        let uuid = uuid::Uuid::now_v7().simple().to_string();
        let leaf = format!("v-{}", &uuid[20..]);
        let node = Node::View {
            view: kind.into(),
            id: leaf.clone(),
            active: true,
            extra,
        };
        sd.update(cx, |d| {
            d.insert_tab(Tab::new(tab_id_for(&leaf), node), true);
            true
        });
        Opened::New
    })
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
        let link = Link::global(cx).map(|link| cx.subscribe(&link, Self::link_event));
        let notes = Notes::of(spec.as_ref().map_or("", |s| s.workspace.as_str()), cx);
        let notes_changed = cx.observe(&notes, |_, _, cx| cx.notify());
        let theme = cx.observe_global::<gpui_kit::component::Theme>(|t, cx| {
            if let Some(state) = &t.state {
                let highlighter = t.highlighter(cx);
                state.update(cx, |s, cx| s.set_syntax_highlighter(highlighter, cx));
            }
        });
        let mut tab = Self {
            leaf,
            doc,
            note: spec
                .is_none()
                .then(|| "Diff illisible : feuille incomplète".into()),
            conflicted: false,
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
            combined: None,
            files: Vec::new(),
            fresh: Vec::new(),
            dirty: false,
            flush_due: false,
            current_file: 0,
            top_file: 0,
            pending_step: None,
            announce: None,
            find: None,
            selecting: false,
            note_open: false,
            notes,
            composer: None,
            last_line: None,
            pr: None,
            _notes: notes_changed,
            syntax: Arc::default(),
            _theme: theme,
            reading: false,
            live_again: false,
            held_reload: false,
            stale: false,
            restore: None,
            shift: 0,
            painted: Rc::default(),
            _debounce: Task::ready(()),
            _state: Vec::new(),
            _link: link,
            focus: cx.focus_handle(),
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
        let Some(conn) = self.doc.read(cx).conn.clone() else {
            self.note = Some(OFFLINE.into());
            self.reads += 1;
            return cx.notify();
        };
        self.stale = false;
        self.reading = true;
        let Some(path) = self.spec.path.clone() else {
            return self.reload_list(conn, cx);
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
        self.reading = false;
        self.conflicted = matches!(&got, Err(ClientError::Daemon(d))
            if d.code == "conflicts" && d.message == CONFLICT_REFUSAL);
        self.current = None;
        self.images = None;
        self.hidden = 0;
        let text = matches!(
            &got,
            Ok(v1::DiffPatch {
                body: Some(v1::diff_patch::Body::Text(_)),
                ..
            })
        );
        if !text {
            self.state = None;
            self._state.clear();
        }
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
                    Ok(files) => self.set_shown(files, cx),
                    Err(_) => {
                        self.state = None;
                        self.note = Some("Diff illisible".into());
                    }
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
        self.again(cx);
        cx.notify();
    }

    fn highlighter(
        &self,
        cx: &App,
    ) -> impl Fn(&str, &str) -> Vec<(Range<usize>, gpui::HighlightStyle)> + Send + Sync + 'static
    {
        syntax::highlighter(self.syntax.clone(), cx.theme().highlight_theme.clone())
    }

    fn build_state(&self, files: Vec<DiffFile>, cx: &mut Context<Self>) -> Entity<DiffState> {
        let highlighter = self.highlighter(cx);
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
                .with_syntax_highlighter(highlighter)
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

    fn toggle_wrap(&mut self, cx: &mut Context<Self>) {
        self.set(false, cx, |s| s.wrap = !s.wrap);
    }

    fn toggle_split(&mut self, cx: &mut Context<Self>) {
        self.set_split(!self.spec.split, cx);
    }

    /// « Ignorer les espaces » : relu en `-w` (`set` avec relecture).
    fn toggle_ignore_ws(&mut self, cx: &mut Context<Self>) {
        self.set(true, cx, |s| s.ignore_ws = !s.ignore_ws);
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
    /// relit en `-U3`, l'en-tête d'un bloc élargi ne correspondrait jamais), ni sur un patch lu ainsi
    /// (relecture pas encore rendue), dans la vue d'un fichier comme dans le diff combiné ; ni tant
    /// qu'un lot attend (`dirty` : le patch lu n'est pas celui que montre le kit).
    fn actions(&self) -> Option<Actions> {
        if self.dirty {
            return None;
        }
        let read_wide = match &self.combined {
            Some(c) => c.wide.get(self.current_file).copied().unwrap_or(true),
            None => self.read_ws || self.read_whole,
        };
        if self.spec.ignore_ws || self.whole_file || read_wide || self.state.is_none() {
            return None;
        }
        let patch = self.patch_shown()?;
        match self.spec.source.kind() {
            K::DiffSourceUnstaged if !patch.old_blob.is_empty() => Some(Actions::Worktree),
            K::DiffSourceStaged => Some(Actions::Index),
            _ => None,
        }
    }

    /// Bloc courant : le choisi, sinon celui de la première ligne visible, sinon le suivant, sinon le
    /// premier.
    fn current(&self, cx: &App) -> usize {
        let Some(patch) = self.patch_shown() else {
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
            .filter(|p| self.file_ix(p.path()) == Some(self.current_file))
            .map(|p| p.line() as u32);
        top.and_then(|line| {
            model::hunk_at(&patch.hunks, line)
                .or_else(|| patch.hunks.iter().position(|h| h.new_start > line))
        })
        .unwrap_or(0)
    }

    fn choose_line(&mut self, position: &DiffLinePosition, cx: &mut Context<Self>) {
        let Some(file) = self.file_ix(position.path()) else {
            return;
        };
        let current_file = std::mem::replace(&mut self.current_file, file);
        let Some(patch) = self.patch_shown() else {
            self.current_file = current_file;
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
        } else {
            self.current_file = current_file;
        }
    }

    /// `HunkRef` du bloc courant, tiré du patch lu (`GitDiffFile`), avec l'ancien chemin lu : le
    /// démon relit un renommage comme la vue.
    fn hunk_ref(&self, cx: &App) -> Option<(String, v1::HunkRef)> {
        let patch = self.patch_shown()?;
        let h = patch.hunks.get(self.current(cx))?;
        let old_path = match &self.combined {
            Some(c) => c
                .summary
                .files
                .get(self.current_file)
                .map(|e| e.old_path.clone()),
            None => self.spec.old_path.clone(),
        };
        let hunk = v1::HunkRef {
            old_path: old_path.unwrap_or_default(),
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
                    .on_click(cx.listener(|t, _, _, cx| t.toggle_wrap(cx))),
            )
            .child(
                toggle(self, "ws", "Ignorer les espaces", s.ignore_ws)
                    .on_click(cx.listener(|t, _, _, cx| t.toggle_ignore_ws(cx))),
            )
            .child(
                toggle(self, "whole", "Afficher tout le fichier", self.whole_file)
                    .on_click(cx.listener(|t, _, _, cx| t.toggle_whole_file(cx))),
            )
            .child(
                toggle(self, "expand", "Déplier tout", !s.collapse)
                    .on_click(cx.listener(|t, _, _, cx| t.toggle_collapse(cx))),
            )
            .children(self.combined.as_ref().map(|c| {
                let label = format!("Fichiers ({})", c.summary.files.len());
                let selector = self.selector("files");
                Button::new(SharedString::from(selector.clone()))
                    .debug_selector(move || selector.clone())
                    .label(label)
                    .ghost()
                    .xsmall()
                    .selected(c.list_open)
                    .on_click(cx.listener(|t, _, _, cx| {
                        if let Some(c) = &mut t.combined {
                            c.list_open = !c.list_open;
                            cx.notify();
                        }
                    }))
            }))
            .child(div().flex_1())
            .child(self.more_menu(cx))
            .into_any_element()
    }

    /// Le bouton ⋯ : ses entrées sont relues à l'ouverture (`more_entries`), le raccourci vient du
    /// keymap par l'action, donc suit un raccourci réassigné et manque s'il n'y en a pas.
    fn more_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (this, focus) = (cx.entity().downgrade(), self.focus.clone());
        let selector = self.selector("more");
        Button::new(SharedString::from(selector.clone()))
            .icon(IconName::Ellipsis)
            .accessibility_label("Plus d'actions du diff")
            .xsmall()
            .ghost()
            .debug_selector(move || selector.clone())
            .dropdown_menu(move |menu, _, cx| {
                let Some(tab) = this.upgrade() else {
                    return menu;
                };
                let entries = tab.read(cx).more_entries();
                entries
                    .into_iter()
                    .fold(menu.action_context(focus.clone()), |menu, e| {
                        let item = PopupMenuItem::new(e.label)
                            .checked(e.checked)
                            .disabled(e.disabled);
                        let tab = this.clone();
                        menu.item(match e.what.action() {
                            Some(action) => item.action(action),
                            None => item.on_click(move |_, _, cx| {
                                let what = e.what.clone();
                                tab.update(cx, |t, cx| t.run_more(&what, cx)).ok();
                            }),
                        })
                    })
            })
    }

    /// `git diff` du fichier montré, construit par l'app (`model::git_command`) : source, chemin, `-w`
    /// de la lecture. `None` sans patch lu (diff combiné, refus) ou sans citation sûre.
    fn git_command(&self) -> Option<model::CopyCommand> {
        let patch = self.patch.as_ref()?;
        let blobless = patch.old_blob.is_empty() && patch.new_blob.is_empty();
        // Non suivi : patch écrit par le démon, sans ligne `index` (`added_file_patch`) ; trop
        // volumineux, sa commande le dit.
        let untracked = match patch.body.as_ref()? {
            v1::diff_patch::Body::TooLarge(t) => t.command.starts_with("git diff --no-index"),
            v1::diff_patch::Body::Text(t) => blobless && t.contains("\nnew file mode "),
            v1::diff_patch::Body::Binary(_) => blobless,
        };
        let (rev, ws) = (&patch.old_rev, self.read_ws);
        model::git_command(&self.spec, rev, untracked, ws, cfg!(windows))
    }

    /// Les entrées du menu ⋯ : retour à la ligne, côte à côte, ignorer les espaces (leur action porte
    /// le raccourci), afficher tout le fichier, copier la commande git diff (grisée sans patch lu ou
    /// sans citation sûre du chemin).
    pub(crate) fn more_entries(&self) -> Vec<MoreEntry> {
        let command = self.git_command();
        let entry = |label, what, checked, disabled| MoreEntry {
            label,
            what,
            checked,
            disabled,
        };
        vec![
            entry("Retour à la ligne", More::Wrap, self.spec.wrap, false),
            entry("Côte à côte", More::Split, self.spec.split, false),
            entry(
                "Ignorer les espaces",
                More::Whitespace,
                self.spec.ignore_ws,
                false,
            ),
            entry(
                "Afficher tout le fichier",
                More::WholeFile,
                self.whole_file,
                false,
            ),
            entry(
                "Copier la commande git diff",
                More::Copy(command.clone()),
                false,
                command.is_none(),
            ),
        ]
    }

    /// Une entrée du menu ⋯ qui n'est pas une action.
    fn run_more(&mut self, what: &More, cx: &mut Context<Self>) {
        match what {
            More::WholeFile => self.toggle_whole_file(cx),
            More::Copy(Some(command)) => copy_command(command, cx),
            _ => {}
        }
    }

    /// « Bloc 3 sur 12 » et ses actions.
    fn hunk_bar(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let patch = self.patch_shown()?;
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
        let truncated = self
            .combined
            .as_ref()
            .filter(|c| c.summary.truncated)
            .map(|c| {
                let total = u64::from(c.summary.total).max(c.summary.files.len() as u64);
                format!(
                    "{} premiers fichiers sur {}",
                    model::grouped(c.summary.files.len() as u64),
                    model::grouped(total)
                )
            });
        let encoding = self
            .patch
            .as_ref()
            .filter(|p| p.encoding == "windows-1252")
            .map(|_| "Encodage supposé : windows-1252".to_owned());
        crate::sidebar::trust::hidden_text(self.hidden)
            .into_iter()
            .chain(truncated)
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
        let combined = self.combined.is_some();
        // Chemins des fichiers parsés (texte échappé) : ceux sous lesquels le kit range les lignes.
        let mut markers: Vec<DiffGutterMarker> = Vec::new();
        for (file, f) in self.files.iter().enumerate() {
            let Some(patch) = self.patch_of(file) else {
                continue;
            };
            for (ix, h) in patch.hunks.iter().enumerate() {
                let (side, line) = match h.new_lines {
                    0 => (DiffSide::Original, h.old_start),
                    _ => (DiffSide::Modified, h.new_start),
                };
                let position = DiffLinePosition::new(f.path().clone(), side, line as usize);
                let id = SharedString::from(format!("hunk-{file}-{ix}"));
                markers.push(
                    DiffGutterMarker::new(id, position).with_label(format!("Bloc {}", ix + 1)),
                );
            }
        }
        let (pick, click) = (cx.entity().downgrade(), cx.entity().downgrade());
        let leaf = self.leaf.clone();
        let highlights = self
            .find
            .as_ref()
            .map(|f| f.highlights.clone())
            .unwrap_or_default();
        let suffixes: Rc<HashMap<SharedString, Header>> = Rc::new(
            self.files
                .iter()
                .enumerate()
                .map(|(ix, f)| {
                    let label = self.file_label(ix, f).into();
                    (f.path().clone(), (ix, self.suffix(ix), label))
                })
                .collect(),
        );
        let (load, suffix_leaf) = (cx.entity().downgrade(), self.leaf.clone());
        let painted = self.painted.clone();
        let diff = Diff::new(state)
            .syntax_highlight(true)
            .sticky_header(true)
            .change_indicator(DiffChangeIndicator::Signs)
            .soft_wrap(self.spec.wrap)
            .span_highlights(highlights);
        let (diff, markers) = self.with_notes(diff, markers, cx);
        let diff = diff
            .gutter_markers(markers)
            .render_gutter_marker(move |marker, _, _| {
                let id = marker.id().to_string();
                if id.starts_with("note-") {
                    return Button::new(marker.id().clone())
                        .label("✎")
                        .accessibility_label(marker.label().clone())
                        .ghost()
                        .xsmall();
                }
                let mut parts = id.rsplit('-').filter_map(|n| n.parse::<usize>().ok());
                let ix = parts.next().unwrap_or(0);
                let file = parts.next().unwrap_or(0);
                let pick = pick.clone();
                let selector = match combined {
                    true => format!("diff-hunk-{file}-{ix}-{leaf}"),
                    false => format!("diff-hunk-{ix}-{leaf}"),
                };
                Button::new(marker.id().clone())
                    .debug_selector(move || selector.clone())
                    .label("±")
                    .accessibility_label(marker.label().clone())
                    .ghost()
                    .xsmall()
                    .on_click(move |_, _, cx| {
                        pick.update(cx, |t, cx| {
                            t.current_file = file;
                            t.current = Some(ix);
                            cx.notify();
                        })
                        .ok();
                    })
            })
            .on_line_click(move |position, _, _, cx| {
                click
                    .update(cx, |t, cx| {
                        t.last_line = Some(position.clone());
                        t.choose_line(position, cx)
                    })
                    .ok();
            });
        // Chaque fichier : une région nommée « chemin, N ajouts, M suppressions » (lecteur d'écran),
        // posée dans l'en-tête, seul point d'accroche du kit par fichier.
        diff.render_header_suffix(move |file, _, cx| {
            let Some((ix, suffix, label)) = suffixes.get(file.path()).cloned() else {
                return div().into_any_element();
            };
            painted.set(Some(painted.get().map_or(ix, |m| m.min(ix))));
            let region = div()
                .id(SharedString::from(format!("diff-region-{ix}")))
                .role(Role::Region)
                .aria_label(label);
            let Some(suffix) = suffix else {
                return region.into_any_element();
            };
            let muted = cx.theme().muted_foreground;
            let button = |what: &str, label: String| {
                let selector = format!("diff-{what}-{ix}-{suffix_leaf}");
                let (load, conflict) = (load.clone(), what == "conflict");
                Button::new(SharedString::from(selector.clone()))
                    .debug_selector(move || selector.clone())
                    .label(label)
                    .ghost()
                    .xsmall()
                    .on_click(move |_, _, cx| {
                        load.update(cx, |t, cx| match conflict {
                            true => t.open_file_conflict(ix, cx),
                            false => t.request_file(ix, cx),
                        })
                        .ok();
                    })
                    .into_any_element()
            };
            region
                .child(match suffix {
                    Suffix::Manual(text) => button("load", text),
                    Suffix::Failed(text) => button("retry", text),
                    Suffix::Conflict(text) => button("conflict", text),
                    Suffix::Text(text) => div()
                        .text_xs()
                        .text_color(muted)
                        .child(text)
                        .into_any_element(),
                })
                .into_any_element()
        })
    }

    /// Trop volumineux : son texte, « Ouvrir dans l'éditeur du système », « Copier la commande git diff ».
    fn centered(&self, text: String, cx: &mut Context<Self>) -> impl IntoElement {
        let too_large = match self.patch.as_ref().and_then(|p| p.body.as_ref()) {
            Some(v1::diff_patch::Body::TooLarge(_)) if self.note.is_none() => {
                Some(self.git_command())
            }
            _ => None,
        };
        let open = self.selector("open-system");
        let copy = self.selector("copy-command");
        let conflict = self.conflicted.then(|| self.selector("open-conflict"));
        let (workspace, path) = (self.spec.workspace.clone(), self.spec.path.clone());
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
            .children(conflict.zip(path).map(|(selector, path)| {
                Button::new(SharedString::from(selector.clone()))
                    .debug_selector(move || selector.clone())
                    .label("Ouvrir la vue de conflit")
                    .small()
                    .on_click(move |_, _, cx| crate::conflict::open_conflict(&workspace, &path, cx))
            }))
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
                    .children(command.map(|command| {
                        Button::new(SharedString::from(copy.clone()))
                            .debug_selector(move || copy.clone())
                            .label("Copier la commande git diff")
                            .small()
                            .on_click(move |_, _, cx| copy_command(&command, cx))
                    }))
            }))
    }
}

/// En-tête d'un fichier : son rang, son bouton éventuel et le nom de sa région.
type Header = (usize, Option<Suffix>, SharedString);

/// Texte de l'en-tête d'un fichier du diff combiné, après ses statistiques.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Suffix {
    /// « Charger (12 400 lignes) » : bouton.
    Manual(String),
    /// « Chargement impossible — Réessayer » : bouton.
    Failed(String),
    /// Fichier en conflit : « Ouvrir la vue de conflit », bouton.
    Conflict(String),
    /// « Chargement… », ou ce qu'un fichier sans texte montre (binaire, trop volumineux).
    Text(String),
}

const STALE: &str = "Diff périmé : le dépôt a changé";
/// Message du démon quand `GitDiffFile` vise un fichier en conflit (`source_control::error_text` le
/// traduit).
const CONFLICT_REFUSAL: &str = "open the conflict view";
/// Une commande du diff (palette, menu) sans diff, dans l'onglet actif.
pub(crate) const NO_DIFF: &str = "Aucun diff ouvert dans cet onglet";

/// Commande du diff venue de la palette ou d'un menu, focus hors de la vue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum DiffCommand {
    Next,
    Prev,
    AddNote,
    Wrap,
    Split,
    IgnoreWhitespace,
}

/// `command` sur `view`, si c'est un diff ; un conflit ne prend que F7 / Maj-F7. Faux : rien fait.
pub(crate) fn run_command(
    view: Option<&gpui::AnyView>,
    command: DiffCommand,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let Some(view) = view else {
        return false;
    };
    if let Ok(tab) = view.clone().downcast::<DiffTab>() {
        tab.update(cx, |t, cx| match command {
            DiffCommand::Next => t.step_hunk(true, cx),
            DiffCommand::Prev => t.step_hunk(false, cx),
            DiffCommand::AddNote => t.add_note(window, cx),
            DiffCommand::Wrap => t.toggle_wrap(cx),
            DiffCommand::Split => t.toggle_split(cx),
            DiffCommand::IgnoreWhitespace => t.toggle_ignore_ws(cx),
        });
        return true;
    }
    let Ok(tab) = view.clone().downcast::<crate::conflict::ConflictTab>() else {
        return false;
    };
    match command {
        DiffCommand::Next | DiffCommand::Prev => {
            let forward = command == DiffCommand::Next;
            tab.update(cx, |t, cx| t.step(forward, window, cx));
            true
        }
        _ => false,
    }
}

/// Ce que fait une entrée du menu ⋯ du diff.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum More {
    Wrap,
    Split,
    Whitespace,
    WholeFile,
    /// La commande à copier (`None` : pas de commande, entrée grisée).
    Copy(Option<model::CopyCommand>),
}

impl More {
    /// Action de l'entrée, dont le raccourci s'affiche ; `None` : un geste sans commande.
    pub(crate) fn action(&self) -> Option<Box<dyn Action>> {
        match self {
            More::Wrap => Some(Box::new(DiffToggleWrap)),
            More::Split => Some(Box::new(DiffToggleSplit)),
            More::Whitespace => Some(Box::new(DiffIgnoreWhitespace)),
            More::WholeFile | More::Copy(_) => None,
        }
    }
}

/// Entrée du menu ⋯ du diff.
pub(crate) struct MoreEntry {
    pub(crate) label: &'static str,
    pub(crate) what: More,
    pub(crate) checked: bool,
    pub(crate) disabled: bool,
}

/// Un diff de `space` peut se relire sans geste : confiance lue, et pas un clone partiel, approuvé
/// ou non (une lecture y récupérerait des objets). Non lue : non (fail closed).
pub(crate) fn live_allowed(space: &str, cx: &App) -> bool {
    crate::source_control::location(space, cx)
        .and_then(|(_, trust)| trust)
        .is_some_and(|t| !t.partial)
}

/// Texte d'un patch sans diff à montrer dans le diff combiné.
fn patch_note(patch: &v1::DiffPatch) -> Option<String> {
    match patch.body.as_ref()? {
        v1::diff_patch::Body::TooLarge(t) => Some(format!(
            "Trop volumineux pour l'affichage ({})",
            size_text(t.bytes)
        )),
        v1::diff_patch::Body::Binary(b) => Some(match wide(&b.encoding) {
            Some(enc) => format!("Fichier {enc} : affichage du texte en J9"),
            None => format!(
                "Fichier binaire — {} → {}",
                size_text(b.old_size),
                size_text(b.new_size)
            ),
        }),
        v1::diff_patch::Body::Text(_) => None,
    }
}

impl DiffTab {
    /// Patch du fichier du bloc courant.
    fn patch_shown(&self) -> Option<&v1::DiffPatch> {
        self.patch_of(self.current_file)
    }

    /// Patch montré en texte du fichier `file` (le seul, hors combiné).
    fn patch_of(&self, file: usize) -> Option<&v1::DiffPatch> {
        match &self.combined {
            Some(c) => c
                .patches
                .get(file)?
                .as_ref()
                .filter(|_| self.files.get(file).is_some_and(has_lines)),
            None => self.patch.as_ref().filter(|_| file == 0),
        }
    }

    fn file_ix(&self, path: &str) -> Option<usize> {
        self.files.iter().position(|f| f.path().as_str() == path)
    }

    /// Texte d'en-tête du fichier `ix` du diff combiné.
    pub(crate) fn suffix(&self, ix: usize) -> Option<Suffix> {
        let c = self.combined.as_ref()?;
        match c.loader.state(ix)? {
            Load::Manual => {
                let lines = load::changed_lines(&c.summary.files[ix]);
                Some(Suffix::Manual(format!(
                    "Charger ({} lignes)",
                    model::grouped(lines)
                )))
            }
            Load::Loading(_) => Some(Suffix::Text("Chargement…".into())),
            Load::Failed if c.conflicted[ix] => {
                Some(Suffix::Conflict("Ouvrir la vue de conflit".into()))
            }
            Load::Failed => Some(Suffix::Failed("Chargement impossible — Réessayer".into())),
            Load::Loaded => c.patches[ix]
                .as_ref()
                .and_then(patch_note)
                .map(Suffix::Text),
            Load::Pending => None,
        }
    }

    /// Nom de la région du fichier `ix` : son chemin montré, ses ajouts et suppressions (ceux de la
    /// liste dans le diff combiné, comptés même avant le chargement ; sinon ceux du patch lu).
    fn file_label(&self, ix: usize, f: &DiffFile) -> String {
        let (adds, dels) = match self.combined.as_ref().and_then(|c| c.summary.files.get(ix)) {
            Some(e) => (e.additions as usize, e.deletions as usize),
            None => (f.additions(), f.deletions()),
        };
        model::file_label(f.path(), adds, dels)
    }

    /// « Ouvrir la vue de conflit » sur le fichier `ix` du diff combiné.
    fn open_file_conflict(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(e) = self.combined.as_ref().and_then(|c| c.summary.files.get(ix)) {
            crate::conflict::open_conflict(&self.spec.workspace, &e.path, cx);
        }
    }

    fn holding(&self) -> bool {
        self.selecting || self.note_open
    }

    /// Fichiers à montrer : posés tout de suite s'il n'y a pas encore de diff, sinon en un seul
    /// `set_files` à la fin du tour ; jamais pendant un geste de sélection ni une note ouverte.
    fn set_shown(&mut self, files: Vec<DiffFile>, cx: &mut Context<Self>) {
        self.files = files;
        self.dirty = true;
        if self.state.is_none() {
            return self.flush(cx);
        }
        if !self.flush_due {
            self.flush_due = true;
            let this = cx.entity().downgrade();
            cx.defer(move |cx| {
                this.update(cx, |t, cx| t.flush(cx)).ok();
            });
        }
    }

    /// Le lot posé : `set_files` remet la vue à zéro ; la ligne du haut et la sélection sont relevées
    /// avant, rendues après.
    fn flush(&mut self, cx: &mut Context<Self>) {
        self.flush_due = false;
        if !self.dirty || self.holding() {
            return;
        }
        self.dirty = false;
        let files = self.files.clone();
        let empty: Vec<SharedString> = match self.combined {
            Some(_) => files
                .iter()
                .filter(|f| !has_lines(f))
                .map(|f| f.path().clone())
                .collect(),
            None => Vec::new(),
        };
        let fresh = std::mem::take(&mut self.fresh);
        let expand = !self.spec.collapse || self.whole_file;
        let top_path = files.get(self.top_file).map(|f| f.path().clone());
        let top_file_ix = self.combined.as_ref().map(|_| self.top_file);
        let paths: HashMap<SharedString, usize> = files
            .iter()
            .enumerate()
            .map(|(i, f)| (f.path().clone(), i))
            .collect();
        let file_of = |path: &str| paths.get(path).copied();
        let shift = self.shift;
        let mut restore = None;
        match self.state.clone() {
            None => {
                let state = self.build_state(files, cx);
                state.update(cx, |s, cx| s.set_files_collapsed(empty, true, cx));
                // La barre de défilement et le clavier ne font que notifier : une image, qui relève le
                // fichier du haut (`track_top`).
                self._state = vec![
                    cx.subscribe(&state, Self::state_event),
                    cx.observe(&state, |_, _, cx| cx.notify()),
                ];
                self.state = Some(state);
            }
            Some(state) => state.update(cx, |s, cx| {
                let top = s
                    .top_visible_line(DiffSide::Modified)
                    .or_else(|| s.top_visible_line(DiffSide::Original));
                let selected = s.selected_lines();
                // Fichier du haut encore vide à l'image d'avant : `top_visible_line` ne l'a pas vu.
                let top_was_empty = top_file_ix
                    .and_then(|ix| s.files().get(ix))
                    .is_some_and(|f| !has_lines(f));
                s.set_files(files, cx);
                if expand {
                    s.expand_unchanged(cx);
                }
                s.set_files_collapsed(empty, true, cx);
                s.set_files_collapsed(fresh, false, cx);
                // Fichier du haut vide, ou ligne relevée dans un fichier au-dessus de lui (la vue
                // montrait des fichiers vides) : c'est ce fichier qui revient en haut.
                let top = top.filter(|t| {
                    !top_was_empty
                        && top_file_ix.is_none_or(|ix| file_of(t.path()).is_none_or(|f| f >= ix))
                });
                match top {
                    Some(top) if s.has_line(&top) => {
                        // `scroll_to_line` laisse la ligne sous l'en-tête épinglé : demandée plus bas
                        // d'autant, puis corrigée à l'image suivante (`correct`).
                        let below = DiffLinePosition::new(
                            top.path().clone(),
                            top.side(),
                            top.line() + shift,
                        );
                        let asked = match s.has_line(&below) {
                            true => below,
                            false => top.clone(),
                        };
                        restore = Some((top, asked.line()));
                        s.scroll_to_line(asked, cx);
                    }
                    _ => {
                        if let Some(path) = top_path {
                            s.scroll_to_file(&path, cx);
                        }
                    }
                }
                s.set_selected_lines(selected, cx);
            }),
        }
        self.restore = restore;
        self.refind(cx);
        cx.notify();
    }

    /// Après la peinture d'un lot : la ligne du haut relevée revient exactement en haut (l'écart laissé
    /// par l'en-tête épinglé, appris ici, est demandé d'avance aux lots suivants).
    fn correct(&mut self, want: DiffLinePosition, asked: usize, cx: &mut Context<Self>) {
        let Some(state) = self.state.clone() else {
            return;
        };
        let got = state.read(cx).top_visible_line(want.side());
        let Some(got) = got.filter(|g| g.path() == want.path()) else {
            return;
        };
        if got.line() == want.line() {
            return;
        }
        let target = (asked + want.line()).saturating_sub(got.line());
        let next = DiffLinePosition::new(want.path().clone(), want.side(), target);
        state.update(cx, |s, cx| {
            if s.has_line(&next) {
                s.scroll_to_line(next, cx);
            }
        });
        self.shift = target.saturating_sub(want.line());
    }

    fn state_event(&mut self, _: Entity<DiffState>, e: &DiffEvent, cx: &mut Context<Self>) {
        match e {
            DiffEvent::SelectionStarted(_) => self.selecting = true,
            DiffEvent::SelectionEnded(_) => {
                self.selecting = false;
                self.release(cx);
            }
            DiffEvent::Scrolled => self.scrolled(cx),
            _ => {}
        }
    }

    /// Vue défilée (molette) : une image, dont les en-têtes peints disent le fichier du haut.
    fn scrolled(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }

    /// Après une image du diff combiné : le fichier du haut (le plus petit en-tête peint, copie
    /// épinglée comprise) guide le chargement.
    fn track_top(&mut self, cx: &mut Context<Self>) {
        if let Some(ix) = self.painted.get()
            && ix != self.top_file
            && self.combined.is_some()
        {
            self.top_file = ix;
            self.pump(cx);
            cx.notify();
        }
    }

    /// Saisie d'une note ouverte ou fermée (tâche 8) ; fermée (« Annuler », envoi) : le lot et la
    /// relecture qui attendaient passent.
    /// Ce qui prend le focus quand l'onglet s'ouvre ou redevient actif : la liste du diff, sinon la
    /// vue (qui le lui passe dès qu'elle existe).
    pub(crate) fn focus_target(&self, cx: &App) -> gpui::FocusHandle {
        match &self.state {
            Some(state) => state.read(cx).focus_handle(cx),
            None => self.focus.clone(),
        }
    }

    pub(crate) fn set_note_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.note_open = open;
        self.release(cx);
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        if self.holding() {
            return;
        }
        self.flush(cx);
        if std::mem::take(&mut self.held_reload) {
            self.live_reload(cx);
        }
    }

    /// Lecture finie : la relecture vivante arrivée pendant part.
    fn again(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.live_again) {
            self.live_reload(cx);
        }
    }

    fn link_event(&mut self, _: Entity<Link>, e: &LinkEvent, cx: &mut Context<Self>) {
        let LinkEvent::Event(v1::Event {
            kind: Some(v1::event::Kind::GitChanged(c)),
        }) = e
        else {
            return;
        };
        let live = matches!(
            self.spec.source.kind(),
            K::DiffSourceUnstaged | K::DiffSourceStaged | K::DiffSourceHead | K::DiffSourceBranch
        );
        if !live || c.workspace_id != self.spec.workspace || !c.kinds.iter().any(|k| k == "status")
        {
            return;
        }
        if !live_allowed(&self.spec.workspace, cx) {
            self.stale = true;
            return cx.notify();
        }
        let timer = cx.background_executor().timer(DEBOUNCE);
        self._debounce = cx.spawn(async move |this, cx| {
            timer.await;
            this.update(cx, |t, cx| t.live_reload(cx)).ok();
        });
    }

    /// Relecture vivante : une en vol au plus, une de plus si un changement arrive pendant ; attend la
    /// fin d'un geste de sélection ou d'une note.
    fn live_reload(&mut self, cx: &mut Context<Self>) {
        // Revu ici : la confiance a pu changer pendant l'attente (ou le geste tenu).
        if !live_allowed(&self.spec.workspace, cx) {
            self.stale = true;
            self.held_reload = false;
            self.live_again = false;
            return cx.notify();
        }
        if self.holding() {
            self.held_reload = true;
        } else if self.reading {
            self.live_again = true;
        } else {
            self.reload(cx);
        }
    }

    fn reload_list(&mut self, conn: Arc<Connection>, cx: &mut Context<Self>) {
        self.reads += 1;
        if self.combined.is_none() {
            self.note = Some("Chargement du diff…".into());
        }
        let source = self.spec.source.clone();
        let task = crate::sidebar::call(cx, async move { conn.git_diff_list(source).await });
        self._load = cx.spawn(async move |this, cx| {
            let got = task.await;
            this.update(cx, |t, cx| t.list_loaded(got, cx)).ok();
        });
        cx.notify();
    }

    /// Liste lue : un fichier vide replié par entrée ; ceux chargés de la lecture précédente gardent
    /// leur diff et sont relus.
    fn list_loaded(&mut self, got: Result<v1::DiffSummary, ClientError>, cx: &mut Context<Self>) {
        self.reading = false;
        let summary = match got {
            Ok(summary) => summary,
            Err(e) => {
                let text = error_text(&e);
                if matches!(code(&e), "unknown_method" | "unsupported") {
                    crate::daemon_link::old_daemon_toast(&text, cx);
                }
                if self.combined.is_none() {
                    self.note = Some(text);
                } else {
                    toast(Notification::error(text.clone()), &text, cx);
                }
                self.again(cx);
                return cx.notify();
            }
        };
        let old = self.combined.take();
        // Fichiers courant et du haut gardés par chemin, pas par rang.
        let path_at = |ix: usize| Some(old.as_ref()?.summary.files.get(ix)?.path.clone());
        let (current_path, top_path) = (path_at(self.current_file), path_at(self.top_file));
        let n = summary.files.len();
        let mut loader = Loader::new(&summary.files);
        let mut patches = vec![None; n];
        let mut hidden = vec![0; n];
        let mut wide = vec![false; n];
        let mut files: Vec<DiffFile> = summary.files.iter().map(empty_file).collect();
        if let Some(old) = &old {
            for (i, e) in summary.files.iter().enumerate() {
                let Some(j) = old.summary.files.iter().position(|o| o.path == e.path) else {
                    continue;
                };
                if old.loader.state(j) == Some(Load::Loaded) && j < self.files.len() {
                    patches[i] = old.patches[j].clone();
                    hidden[i] = old.hidden[j];
                    wide[i] = old.wide[j];
                    files[i] = self.files[j].clone();
                    loader.request(i);
                }
            }
        }
        self.note = (n == 0).then(|| "Aucune modification".into());
        let new_ix = |path: Option<String>| {
            let path = path?;
            summary.files.iter().position(|e| e.path == path)
        };
        if let Some(ix) = new_ix(top_path) {
            self.top_file = ix;
        }
        self.top_file = self.top_file.min(n.saturating_sub(1));
        match new_ix(current_path) {
            Some(ix) => self.current_file = ix,
            None if old.is_some() => {
                // Fichier courant disparu : aucun bloc courant plutôt qu'un bloc d'un autre fichier.
                self.current = None;
                self.current_file = self.current_file.min(n.saturating_sub(1));
            }
            None => self.current_file = self.current_file.min(n.saturating_sub(1)),
        }
        let mut combined = Combined {
            summary,
            loader,
            patches,
            hidden,
            wide,
            conflicted: vec![false; n],
            generation: old.as_ref().map_or(1, |c| c.generation + 1),
            list_open: old.as_ref().is_some_and(|c| c.list_open),
            folders: old.map(|c| c.folders).unwrap_or_default(),
            rows: Rc::default(),
        };
        combined.rebuild_rows();
        self.combined = Some(combined);
        self.sum_hidden();
        let total = self
            .combined
            .as_ref()
            .map(|c| (c.summary.total as usize).max(c.summary.files.len()));
        if self.spec.files != total {
            self.set(false, cx, |s| s.files = total);
        }
        self.set_shown(files, cx);
        self.pump(cx);
        self.again(cx);
        cx.notify();
    }

    fn sum_hidden(&mut self) {
        if let Some(c) = &self.combined {
            self.hidden = c.hidden.iter().sum();
        }
    }

    /// Requêtes des fichiers voulus (`Loader::wanted`), chacune bornée à 30 s.
    fn pump(&mut self, cx: &mut Context<Self>) {
        let Some(conn) = self.doc.read(cx).conn.clone() else {
            return;
        };
        let now = cx.background_executor().now();
        let (source, whole_file, ws) = (
            self.spec.source.clone(),
            self.whole_file,
            self.spec.ignore_ws,
        );
        let Some(c) = &mut self.combined else {
            return;
        };
        for ix in c.loader.wanted(self.top_file) {
            c.loader.start(ix, now);
            let e = &c.summary.files[ix];
            let req = v1::GitDiffFile {
                source: Some(source.clone()),
                path: e.path.clone(),
                old_path: e.old_path.clone(),
                context: 0,
                whole_file,
                ignore_whitespace: ws,
            };
            let (conn, generation) = (conn.clone(), c.generation);
            let wide = ws || whole_file;
            let task = crate::sidebar::call(cx, async move { conn.git_diff_file(req).await });
            cx.spawn(async move |this, cx| {
                let got = task.await;
                this.update(cx, |t, cx| t.file_loaded(generation, ix, wide, got, cx))
                    .ok();
            })
            .detach();
            let timer = cx.background_executor().timer(load::TIMEOUT);
            cx.spawn(async move |this, cx| {
                timer.await;
                this.update(cx, |t, cx| t.check_timeouts(generation, cx))
                    .ok();
            })
            .detach();
        }
    }

    fn file_loaded(
        &mut self,
        generation: u64,
        ix: usize,
        wide: bool,
        got: Result<v1::DiffPatch, ClientError>,
        cx: &mut Context<Self>,
    ) {
        let Some(c) = &mut self.combined else {
            return;
        };
        if c.generation != generation || !c.loader.done(ix, got.is_ok()) {
            return;
        }
        c.conflicted[ix] = matches!(&got, Err(ClientError::Daemon(d))
            if d.code == "conflicts" && d.message == CONFLICT_REFUSAL);
        if let Ok(patch) = got {
            let mut file = empty_file(&c.summary.files[ix]);
            let mut hidden = 0;
            if let Some(v1::diff_patch::Body::Text(text)) = &patch.body {
                let (text, n) = crate::sidebar::trust::escape_hidden(text);
                if let Some(parsed) = DiffFile::parse_with(&text, DiffParseOptions::new())
                    .ok()
                    .and_then(|f| f.into_iter().next())
                {
                    file = parsed;
                    hidden = n;
                }
            }
            c.hidden[ix] = hidden;
            c.wide[ix] = wide;
            // Bloc courant de ce fichier relu : retrouvé par son en-tête, jamais par son rang (un bloc
            // indexé au-dessus décale les rangs) ; disparu : plus de bloc courant.
            if ix == self.current_file
                && let Some(k) = self.current
            {
                let header =
                    |h: &v1::HunkInfo| (h.old_start, h.old_lines, h.new_start, h.new_lines);
                let old = c.patches[ix]
                    .as_ref()
                    .and_then(|p| p.hunks.get(k))
                    .map(header);
                self.current = old.and_then(|o| patch.hunks.iter().position(|h| header(h) == o));
            }
            c.patches[ix] = Some(patch);
            if has_lines(&file) {
                self.fresh.push(file.path().clone());
            }
            let mut files = std::mem::take(&mut self.files);
            if let Some(slot) = files.get_mut(ix) {
                *slot = file;
            }
            self.sum_hidden();
            self.set_shown(files, cx);
        }
        if let Some(forward) = self.pending_step.take() {
            self.step_hunk(forward, cx);
        }
        self.pump(cx);
        cx.notify();
    }

    fn check_timeouts(&mut self, generation: u64, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let Some(c) = &mut self.combined else {
            return;
        };
        if c.generation == generation && !c.loader.timed_out(now).is_empty() {
            if let Some(forward) = self.pending_step.take() {
                self.step_hunk(forward, cx);
            }
            self.pump(cx);
            cx.notify();
        }
    }

    /// « Charger » ou « Réessayer » : le fichier `ix` demandé.
    pub(crate) fn request_file(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(c) = &mut self.combined {
            c.loader.request(ix);
            self.pump(cx);
            cx.notify();
        }
    }

    /// Le fichier `ix` en haut de la vue (liste des fichiers).
    pub(crate) fn scroll_to_file(&mut self, ix: usize, cx: &mut Context<Self>) {
        let (Some(state), Some(f)) = (&self.state, self.files.get(ix)) else {
            return;
        };
        let path = f.path().clone();
        state.update(cx, |s, cx| s.scroll_to_file(&path, cx));
        self.top_file = ix;
        self.pump(cx);
        cx.notify();
    }

    /// Liste des fichiers (diff combiné), repliable : l'arbre de J5a ; un clic va au fichier. Dans
    /// une `uniform_list` : seules les lignes visibles sont construites.
    fn file_list(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let c = self.combined.as_ref().filter(|c| c.list_open)?;
        let rows = c.rows.clone();
        let leaf = self.leaf.clone();
        let list = gpui::uniform_list(
            "diff-file-rows",
            rows.len(),
            cx.processor(move |_, range: Range<usize>, _, cx| {
                let row_h = scaled(FILE_ROW_HEIGHT, cx);
                let indent = |depth: usize| scaled(12. * depth as f32 + 8., cx);
                range
                    .map(|i| match rows[i].clone() {
                        (
                            TreeRow::Folder {
                                path,
                                label,
                                depth,
                                collapsed,
                            },
                            _,
                        ) => {
                            let selector = format!("diff-folder-{path}-{leaf}");
                            let mark = if collapsed { "▸" } else { "▾" };
                            div()
                                .id(SharedString::from(selector.clone()))
                                .debug_selector(move || selector.clone())
                                .h(row_h)
                                .flex()
                                .items_center()
                                .pl(indent(depth))
                                .text_xs()
                                .cursor_pointer()
                                .child(format!("{mark} {label}"))
                                .on_click(cx.listener(move |t, _, _, cx| {
                                    if let Some(c) = &mut t.combined {
                                        if !c.folders.remove(&path) {
                                            c.folders.insert(path.clone());
                                        }
                                        c.rebuild_rows();
                                    }
                                    cx.notify();
                                }))
                        }
                        (TreeRow::File { label, depth, .. }, ix) => {
                            let selector = format!("diff-file-{ix}-{leaf}");
                            div()
                                .id(SharedString::from(selector.clone()))
                                .debug_selector(move || selector.clone())
                                .h(row_h)
                                .flex()
                                .items_center()
                                .pl(indent(depth))
                                .text_xs()
                                .cursor_pointer()
                                .child(label)
                                .on_click(cx.listener(move |t, _, _, cx| t.scroll_to_file(ix, cx)))
                        }
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .h_full();
        Some(
            div()
                .id(SharedString::from(self.selector("file-list")))
                .w(scaled(FILE_LIST_WIDTH, cx))
                .flex_shrink_0()
                .h_full()
                .border_r_1()
                .border_color(cx.theme().border)
                .child(list)
                .into_any_element(),
        )
    }

    /// Blocs des fichiers montrés en texte, dans l'ordre : `(fichier, bloc)`.
    fn hunk_table(&self) -> Vec<(usize, usize)> {
        (0..self.files.len())
            .flat_map(|f| {
                let n = self.patch_of(f).map_or(0, |p| p.hunks.len());
                (0..n).map(move |h| (f, h))
            })
            .collect()
    }

    /// F7 / Maj-F7 : bloc suivant ou précédent, en passant au fichier suivant (chargé d'abord s'il ne
    /// l'est pas ; un fichier de plus de 10 000 lignes reste sauté jusqu'à son clic).
    pub(crate) fn step_hunk(&mut self, forward: bool, cx: &mut Context<Self>) {
        let table = self.hunk_table();
        let at = self.current.map(|h| (self.current_file, h));
        let here = self.current_file;
        let target = match at.and_then(|a| table.iter().position(|t| *t == a)) {
            Some(i) if forward => table.get(i + 1).copied(),
            Some(i) => i.checked_sub(1).and_then(|i| table.get(i).copied()),
            None if forward => table.iter().copied().find(|(f, _)| *f >= here),
            None => table.iter().rev().copied().find(|(f, _)| *f <= here),
        };
        // Fichiers entre ici et la cible (ou la fin) : un pas encore chargé passe d'abord.
        if let Some(c) = &mut self.combined {
            let from = match at {
                Some(_) if forward => here + 1,
                Some(_) => here,
                None if forward => here,
                None => here + 1,
            };
            let gap: Vec<usize> = match (forward, target) {
                (true, Some((f, _))) => (from..f).collect(),
                (true, None) => (from..self.files.len()).collect(),
                (false, Some((f, _))) => (f + 1..from).rev().collect(),
                (false, None) => (0..from).rev().collect(),
            };
            let waiting = gap.into_iter().find(|&ix| {
                // Un fichier en échec reste sauté : « Réessayer » est un clic, jamais une boucle.
                matches!(c.loader.state(ix), Some(Load::Pending | Load::Loading(_)))
            });
            if let Some(ix) = waiting {
                self.pending_step = Some(forward);
                return self.request_file(ix, cx);
            }
        }
        let Some((file, hunk)) = target else {
            return;
        };
        self.go_to_hunk(file, hunk, cx);
    }

    fn go_to_hunk(&mut self, file: usize, hunk: usize, cx: &mut Context<Self>) {
        let Some(patch) = self.patch_of(file) else {
            return;
        };
        let Some(h) = patch.hunks.get(hunk) else {
            return;
        };
        let (side, start, lines) = match h.new_lines {
            0 => (DiffSide::Original, h.old_start, h.old_lines),
            n => (DiffSide::Modified, h.new_start, n),
        };
        let end = start + lines.max(1) - 1;
        self.announce = Some(format!(
            "{} : bloc {} sur {}, lignes {start} à {end}",
            display(&patch.path),
            hunk + 1,
            patch.hunks.len()
        ));
        self.current_file = file;
        self.current = Some(hunk);
        self.top_file = file;
        if let (Some(state), Some(f)) = (&self.state, self.files.get(file)) {
            let position = DiffLinePosition::new(f.path().clone(), side, start as usize);
            state.update(cx, |s, cx| s.scroll_to_line(position, cx));
        }
        self.pump(cx);
        cx.notify();
    }

    /// ⌘F : la barre de recherche, champ focalisé.
    pub(crate) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.is_none() {
            let input =
                cx.new(|cx| InputState::new(window, cx).placeholder("Rechercher dans le diff"));
            let sub = cx.subscribe_in(&input, window, |t, _, e: &InputEvent, _, cx| match e {
                InputEvent::Change => {
                    t.refind(cx);
                    t.find_show(cx);
                }
                InputEvent::PressEnter { shift, .. } => t.find_step(!shift, cx),
                _ => {}
            });
            self.find = Some(Find {
                input,
                matches: Vec::new(),
                truncated: false,
                highlights: Vec::new(),
                active: None,
                _input: sub,
            });
        }
        if let Some(f) = &self.find {
            f.input.update(cx, |i, cx| i.focus(window, cx));
        }
        cx.notify();
    }

    fn close_find(&mut self, cx: &mut Context<Self>) {
        self.find = None;
        cx.notify();
    }

    /// Correspondances, sans casse, dans les lignes des fichiers chargés ; le balayage s'arrête à
    /// `FIND_CAP`.
    fn refind(&mut self, cx: &mut Context<Self>) {
        let (Some(f), Some(state)) = (&self.find, &self.state) else {
            return;
        };
        let query = model::fold(&f.input.read(cx).value());
        let mut matches: Vec<(DiffLinePosition, Range<usize>)> = Vec::new();
        'scan: for file in state.read(cx).files() {
            for (pos, line) in file.source_lines() {
                for span in model::find_folded(line, &query) {
                    if matches.len() == FIND_CAP + 1 {
                        break 'scan;
                    }
                    matches.push((pos.clone(), span));
                }
            }
        }
        let truncated = matches.len() > FIND_CAP;
        matches.truncate(FIND_CAP);
        let Some(f) = &mut self.find else {
            return;
        };
        f.active = match matches.len() {
            0 => None,
            n => Some(f.active.unwrap_or(0).min(n - 1)),
        };
        f.matches = matches;
        f.truncated = truncated;
        self.find_highlights(cx);
    }

    /// Surlignages des correspondances, la courante soulignée. Fond gris neutre : la sélection
    /// d'Atelier est ambre, réservé au focus, au non-lu, au setup en cours et à la ligne de dépôt.
    fn find_highlights(&mut self, cx: &mut Context<Self>) {
        let hit = cx.theme().muted_foreground.opacity(0.3);
        let Some(f) = &mut self.find else {
            return;
        };
        f.highlights = f
            .matches
            .iter()
            .enumerate()
            .map(|(i, (pos, span))| {
                let h = DiffSpanHighlight::new(pos.clone(), span.clone()).with_background(hit);
                match f.active == Some(i) {
                    true => h.with_underline(),
                    false => h,
                }
            })
            .collect();
        cx.notify();
    }

    /// Entrée / Maj-Entrée : correspondance suivante ou précédente.
    pub(crate) fn find_step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(f) = &mut self.find else {
            return;
        };
        let n = f.matches.len();
        if n == 0 {
            return;
        }
        f.active = Some(match (f.active, forward) {
            (None, _) => 0,
            (Some(a), true) => (a + 1) % n,
            (Some(a), false) => (a + n - 1) % n,
        });
        self.find_highlights(cx);
        self.find_show(cx);
    }

    fn find_show(&mut self, cx: &mut Context<Self>) {
        let Some(position) = self
            .find
            .as_ref()
            .and_then(|f| f.matches.get(f.active?))
            .map(|(p, _)| p.clone())
        else {
            return;
        };
        if let Some(state) = &self.state {
            state.update(cx, |s, cx| s.scroll_to_line(position, cx));
        }
        cx.notify();
    }

    /// « 3 sur 17 » / « Aucun résultat », et les fichiers non chargés, exclus.
    pub(crate) fn find_status(&self, cx: &App) -> Vec<String> {
        let Some(f) = &self.find else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let total = match f.truncated {
            true => format!("{}+", model::grouped(FIND_CAP as u64)),
            false => model::grouped(f.matches.len() as u64),
        };
        match f.active {
            Some(a) => out.push(format!("{} sur {total}", model::grouped(a as u64 + 1))),
            None if !f.input.read(cx).value().is_empty() => out.push("Aucun résultat".into()),
            None => {}
        }
        if f.truncated {
            out.push(format!(
                "Résultats tronqués à {}",
                model::grouped(FIND_CAP as u64)
            ));
        }
        let unloaded = self.combined.as_ref().map_or(0, |c| {
            c.loader
                .states
                .iter()
                .filter(|s| **s != Load::Loaded)
                .count()
        });
        match unloaded {
            0 => {}
            1 => out.push("1 fichier non chargé exclu".into()),
            n => out.push(format!("{n} fichiers non chargés exclus")),
        }
        out
    }

    fn find_bar(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let f = self.find.as_ref()?;
        let muted = cx.theme().muted_foreground;
        let status = self.find_status(cx);
        Some(
            h_flex()
                .debug_selector({
                    let s = self.selector("find");
                    move || s
                })
                .key_context("DiffFind")
                .h(scaled(BAR_HEIGHT + 8., cx))
                .flex_shrink_0()
                .px_2()
                .gap_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .on_action(cx.listener(|t, _: &Escape, _, cx| t.close_find(cx)))
                .child(
                    div().flex_1().min_w_0().child(
                        Input::new(&f.input)
                            .small()
                            .aria_label("Rechercher dans le diff"),
                    ),
                )
                .children(
                    status
                        .into_iter()
                        .map(|t| div().text_xs().text_color(muted).child(t)),
                )
                .into_any_element(),
        )
    }
}

/// Fichier qui porte des lignes (chargé, en texte).
fn has_lines(f: &DiffFile) -> bool {
    f.source_lines().next().is_some()
}

/// Fichier vide d'une entrée pas encore chargée (en-tête seul).
fn empty_file(e: &v1::DiffFileEntry) -> DiffFile {
    DiffFile::parse(&model::placeholder(e))
        .ok()
        .and_then(|f| f.into_iter().next())
        .unwrap_or_else(|| {
            DiffFile::parse("diff --git a/? b/?\n--- a/?\n+++ b/?\n")
                .expect("en-tête fixe")
                .remove(0)
        })
}

/// L'espace a un dépôt git (pas un dossier simple).
fn git_space(space: &str, cx: &App) -> bool {
    !space.is_empty()
        && crate::source_control::location(space, cx).is_some_and(|(ws, _)| ws.kind != "folder")
}

const NO_GIT: &str = "Aucun dépôt git dans cet espace";

/// « Modifications de l'espace » (`head`), « de la branche » (`branch`), « indexées » (`staged`) :
/// le diff combiné de `space`, en onglet.
pub(crate) fn open_changes(space: &str, kind: K, cx: &mut App) {
    if !git_space(space, cx) {
        return toast(Notification::info(NO_GIT), NO_GIT, cx);
    }
    let spec = DiffSpec {
        path: None,
        ..DiffSpec::file(space, kind, "")
    };
    open_diff(spec, cx);
}

/// Un onglet `diff` par fichier de `head` ; au-delà de 20, confirmé ; à la limite d'onglets, arrêt.
pub(crate) fn open_changes_in_tabs(space: &str, window: &mut Window, cx: &mut App) {
    if !git_space(space, cx) {
        return toast(Notification::info(NO_GIT), NO_GIT, cx);
    }
    let Some(conn) = Link::global(cx).and_then(|l| l.read(cx).connection()) else {
        return crate::terminal::view::offline_hint(cx);
    };
    let source = v1::DiffSource {
        workspace_id: space.to_owned(),
        kind: K::DiffSourceHead as i32,
        ..Default::default()
    };
    let task = crate::sidebar::call(cx, async move { conn.git_diff_list(source).await });
    let space = space.to_owned();
    window
        .spawn(cx, async move |cx| {
            let got = task.await;
            cx.update(|window, cx| {
                let summary = match got {
                    Ok(summary) => summary,
                    Err(e) => {
                        let text = error_text(&e);
                        return toast(Notification::error(text.clone()), &text, cx);
                    }
                };
                let files: Vec<(String, String)> = summary
                    .files
                    .into_iter()
                    .map(|e| (e.path, e.old_path))
                    .collect();
                if files.len() <= TABS_CONFIRM {
                    return open_tabs(&space, &files, cx);
                }
                let title = format!("Ouvrir {} onglets de diff ?", files.len());
                confirm(
                    window,
                    cx,
                    title,
                    "Un onglet par fichier modifié.".into(),
                    "Ouvrir",
                    move |_, cx| open_tabs(&space, &files, cx),
                );
            })
            .ok();
        })
        .detach();
}

fn open_tabs(space: &str, files: &[(String, String)], cx: &mut App) {
    let mut opened = 0;
    for (path, old) in files {
        let mut spec = DiffSpec::file(space, K::DiffSourceHead, path);
        spec.old_path = Some(old.clone()).filter(|o| !o.is_empty());
        match open_tab(spec, cx) {
            Opened::New => opened += 1,
            Opened::Full => {
                let text = format!("Limite d'onglets atteinte : {opened} ouverts");
                return toast(Notification::warning(text.clone()), &text, cx);
            }
            _ => {}
        }
    }
}

/// Commande copiée telle quelle si elle ne porte aucun caractère caché (contrôle, bidi, blanc
/// exotique : règle de `trust::escape_hidden`) ; sinon refusée : le presse-papiers ne reçoit
/// jamais d'octet de contrôle.
fn copy_command(command: &model::CopyCommand, cx: &mut App) {
    let command = match command {
        model::CopyCommand::Text(text) => text.as_str(),
        model::CopyCommand::Hidden => "",
    };
    if command.is_empty()
        || command.chars().any(crate::terminal::hyperlink::hidden)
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.combined.is_some() {
            self.painted.set(None);
            let this = cx.entity().downgrade();
            window.on_next_frame(move |_, cx| {
                this.update(cx, |t, cx| t.track_top(cx)).ok();
            });
        }
        if let Some((want, asked)) = self.restore.take() {
            let this = cx.entity().downgrade();
            window.on_next_frame(move |_, cx| {
                this.update(cx, |t, cx| t.correct(want, asked, cx)).ok();
            });
        }
        let bar = scaled(BAR_HEIGHT, cx);
        let shows_diff = self.note.is_none() && self.state.is_some();
        let body = match (&self.state, self.body_text(), &self.images) {
            (Some(state), None, _) if self.note.is_none() => {
                let state = state.clone();
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .children(self.file_list(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(self.diff_element(&state, cx)),
                    )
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
        let stale = self.stale.then(|| {
            let selector = self.selector("refresh");
            h_flex()
                .h(bar)
                .flex_shrink_0()
                .px_2()
                .gap_2()
                .text_xs()
                .text_color(muted)
                .border_b_1()
                .border_color(border)
                .child(STALE)
                .child(
                    Button::new(SharedString::from(selector.clone()))
                        .debug_selector(move || selector.clone())
                        .label("Actualiser")
                        .ghost()
                        .xsmall()
                        .on_click(cx.listener(|t, _, _, cx| t.reload(cx))),
                )
        });
        let toolbar = match shows_diff || self.images.is_some() {
            true => Some(self.toolbar(cx)),
            false => None,
        };
        let hunk_bar = self.hunk_bar(cx);
        let shelf = self.shelf(cx);
        let find = self.find_bar(cx);
        let announce = self.announce.clone().map(|text| {
            LiveRegion::new(SharedString::from(self.selector("announce")), text)
                .px_2()
                .text_xs()
                .text_color(muted)
        });
        // Focus donné à la vue avant que la liste n'existe : il passe à la liste (↓, Pg.suiv).
        if let Some(state) = &self.state
            && self.focus.is_focused(window)
        {
            state.read(cx).focus_handle(cx).focus(window, cx);
        }
        v_flex()
            .key_context("Diff")
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().background)
            .on_action(cx.listener(|t, _: &DiffNextHunk, _, cx| t.step_hunk(true, cx)))
            .on_action(cx.listener(|t, _: &DiffPrevHunk, _, cx| t.step_hunk(false, cx)))
            .on_action(cx.listener(|t, _: &DiffFind, w, cx| t.open_find(w, cx)))
            .on_action(cx.listener(|t, _: &DiffAddNote, w, cx| t.add_note(w, cx)))
            .on_action(cx.listener(|t, _: &DiffToggleWrap, _, cx| t.toggle_wrap(cx)))
            .on_action(cx.listener(|t, _: &DiffToggleSplit, _, cx| t.toggle_split(cx)))
            .on_action(cx.listener(|t, _: &DiffIgnoreWhitespace, _, cx| t.toggle_ignore_ws(cx)))
            .children(toolbar)
            .children(shelf)
            .children(stale)
            .children(banners)
            .children(find)
            .children(hunk_bar)
            .children(announce)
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
        diff_fake_setup(cx, leaf, |fake| {
            for (method, r) in replies {
                fake.reply(method, r);
            }
        })
    }

    /// `lab` approuvé ; `partial` : clone partiel.
    pub(crate) fn trusted_lab(fake: &Fake, partial: bool) {
        crate::source_control::tests::set_snapshot(fake, |snap| {
            let checkout = snap
                .projects
                .iter_mut()
                .flat_map(|p| p.checkouts.iter_mut())
                .find(|c| c.id == "c-lab")
                .unwrap();
            checkout.git_trust = Some(v1::GitTrust {
                approved: true,
                partial,
                hash: "h1".into(),
                ..Default::default()
            });
        });
    }

    /// `diff_fake`, `setup` sur le faux démon avant le lancement ; `lab` approuvé, pas partiel.
    pub(crate) fn diff_fake_setup(
        cx: &mut TestAppContext,
        leaf: &str,
        setup: impl FnOnce(&Fake),
    ) -> D {
        let lab = format!(
            r#"{{"v":2,"tabs":[{{"id":"t-l1","tree":{{"terminal":"l1","active":true}}}},
            {{"id":"t-v-1","tree":{leaf}}}],"active":"t-v-1"}}"#
        );
        diff_fake_doc(cx, &lab, &["l1"], setup)
    }

    /// `diff_fake_setup` sur le document `lab` (terminaux `terminals` de `lab`).
    pub(crate) fn diff_fake_doc(
        cx: &mut TestAppContext,
        lab: &str,
        terminals: &[&str],
        setup: impl FnOnce(&Fake),
    ) -> D {
        crate::source_control::TOASTS.with(|t| t.borrow_mut().clear());
        crate::source_control::CONFIRMS.with(|c| c.borrow_mut().clear());
        crate::daemon_link::OLD_DAEMON_TOASTS.with(|t| t.borrow_mut().clear());
        let lab: &'static str = Box::leak(lab.to_owned().into_boxed_str());
        let api: &'static str = Box::leak(tabs_json(&["a1"]).into_boxed_str());
        let mut alive: Vec<_> = terminals.iter().map(|t| in_space(t, "lab")).collect();
        alive.push(in_space("a1", "api"));
        let fake = Fake::with(cx, &CAPS, &[("ws:lab", lab), ("ws:api", api)], alive);
        trusted_lab(&fake, false);
        setup(&fake);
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

    pub(crate) fn painted(cx: &mut TestAppContext, d: &D) -> VisualTestContext {
        let mut vcx = frame(cx, d.win.1);
        vcx.update(|window, _| window.activate_window());
        vcx.run_until_parked();
        frame(cx, d.win.1)
    }

    pub(crate) fn click(cx: &mut TestAppContext, d: &D, selector: &str) {
        let mut vcx = painted(cx, d);
        let b = vcx
            .debug_bounds(Box::leak(selector.to_owned().into_boxed_str()))
            .unwrap_or_else(|| panic!("{selector}"));
        vcx.simulate_click(b.center(), Modifiers::none());
        vcx.run_until_parked();
    }

    pub(crate) fn shown(cx: &mut TestAppContext, d: &D, selector: &str) -> bool {
        let mut vcx = painted(cx, d);
        vcx.debug_bounds(Box::leak(selector.to_owned().into_boxed_str()))
            .is_some()
    }

    pub(crate) fn loaded(cx: &mut TestAppContext, t: &Entity<DiffTab>, n: usize) {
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
            let text = model::CopyCommand::Text(format!("git diff -- 'a{c}b.rs'"));
            cx.update(|cx| copy_command(&text, cx));
            let copied = cx.read_from_clipboard().and_then(|c| c.text());
            assert_eq!(copied.as_deref(), Some("avant"), "{c:?}");
        }
        let text = model::CopyCommand::Text("git diff -- 'a b.rs'".into());
        cx.update(|cx| copy_command(&text, cx));
        let copied = cx.read_from_clipboard().and_then(|c| c.text());
        assert_eq!(copied.as_deref(), Some("git diff -- 'a b.rs'"));
    }

    /// Commande à copier avec un caractère caché (chemin à bidi) : refusée, toast, presse-papiers
    /// intact ; la commande du démon n'est plus lue.
    #[gpui::test]
    fn copy_refuses_hidden_command(cx: &mut TestAppContext) {
        let body = v1::diff_patch::Body::TooLarge(v1::DiffTooLarge {
            bytes: 9 << 20,
            lines: 1,
            command: "git diff -- src/app.rs".into(),
        });
        let leaf = LEAF.replace("src/app.rs", "a\\u202eb.rs");
        let d = diff_fake(cx, &leaf, vec![patch(body)]);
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

    /// Focus dans la liste du diff (sous le contexte `Diff`).
    fn focus_list(vcx: &mut VisualTestContext, t: &Entity<DiffTab>) {
        vcx.update(|w, cx| {
            let focus = t.read(cx).focus_target(cx);
            focus.focus(w, cx);
        });
        vcx.run_until_parked();
    }

    /// Retour à la ligne, côte à côte, ignorer les espaces : les actions de la palette et `alt-z` font
    /// ce que font les boutons (`ws` relit en `-w`).
    #[gpui::test]
    fn toggle_actions_flip_the_view(cx: &mut TestAppContext) {
        let p = || response::Result::DiffPatch(text_patch());
        let d = diff_fake(cx, LEAF, vec![p(), p()]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        let mut vcx = painted(cx, &d);
        focus_list(&mut vcx, &t);
        let spec = |vcx: &VisualTestContext| t.read_with(vcx, |t, _| (t.spec.wrap, t.spec.split));
        vcx.dispatch_action(DiffToggleWrap);
        assert_eq!(spec(&vcx), (true, false));
        vcx.simulate_keystrokes("alt-z");
        assert_eq!(spec(&vcx), (false, false), "alt-z, frappe réelle");
        vcx.dispatch_action(DiffToggleSplit);
        assert_eq!(spec(&vcx), (false, true));
        let state = t.read_with(&vcx, |t, _| t.state.clone().unwrap());
        assert_eq!(state.read_with(&vcx, |s, _| s.mode()), DiffMode::Split);
        vcx.dispatch_action(DiffToggleSplit);
        assert_eq!(spec(&vcx), (false, false));
        vcx.dispatch_action(DiffIgnoreWhitespace);
        loaded(cx, &t, 2);
        assert!(reads(&d.fake)[1].ignore_whitespace);
    }

    /// ⌘F (Ctrl-F ailleurs) dans le diff : la barre de recherche s'ouvre.
    #[gpui::test]
    fn find_key_opens_search(cx: &mut TestAppContext) {
        let d = diff_fake(cx, LEAF, vec![response::Result::DiffPatch(text_patch())]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        let mut vcx = painted(cx, &d);
        focus_list(&mut vcx, &t);
        assert!(t.read_with(&vcx, |t, _| t.find.is_none()));
        vcx.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-f"
        } else {
            "ctrl-f"
        });
        assert!(t.read_with(&vcx, |t, _| t.find.is_some()), "⌘F");
    }

    /// Palette et menus : le focus hors du diff, l'action atteint la vue active de l'onglet ; sans
    /// diff ni conflit actif, un avis.
    #[gpui::test]
    fn palette_commands_reach_the_active_view(cx: &mut TestAppContext) {
        let d = diff_fake(cx, LEAF, vec![response::Result::DiffPatch(text_patch())]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        let mut vcx = painted(cx, &d);
        let shell = d.win.2.clone();
        vcx.update(|w, cx| {
            let root = shell.read(cx).focus_handle.clone();
            w.focus(&root, cx);
        });
        vcx.dispatch_action(DiffNextHunk);
        assert_eq!(t.read_with(&vcx, |t, _| t.current), Some(0));
        vcx.dispatch_action(DiffToggleWrap);
        assert!(t.read_with(&vcx, |t, _| t.spec.wrap));
    }

    /// Même commande, l'onglet actif est un terminal : rien ne bouge, l'avis dit pourquoi.
    #[gpui::test]
    fn diff_command_without_diff_says_so(cx: &mut TestAppContext) {
        let lab = format!(
            r#"{{"v":2,"tabs":[{{"id":"t-l1","tree":{{"terminal":"l1","active":true}}}},
            {{"id":"t-v-1","tree":{LEAF}}}],"active":"t-l1"}}"#
        );
        let d = diff_fake_doc(cx, &lab, &["l1"], |_| {});
        let mut vcx = painted(cx, &d);
        vcx.dispatch_action(DiffNextHunk);
        vcx.run_until_parked();
        assert_eq!(toasts(), [NO_DIFF]);
    }

    /// Le menu ⋯ : retour à la ligne (avec son action, donc son raccourci), côte à côte, ignorer les
    /// espaces, afficher tout le fichier, copier la commande git diff (construite par l'app).
    #[gpui::test]
    fn more_menu_entries(cx: &mut TestAppContext) {
        let d = diff_fake(cx, LEAF, vec![response::Result::DiffPatch(text_patch())]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        assert!(shown(cx, &d, "diff-more-v-1"));
        let entries = |t: &DiffTab| {
            t.more_entries()
                .into_iter()
                .map(|e| {
                    (
                        e.label,
                        e.what.action().map(|a| a.name()),
                        e.checked,
                        e.disabled,
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            t.read_with(cx, |t, _| entries(t)),
            [
                (
                    "Retour à la ligne",
                    Some("diff::DiffToggleWrap"),
                    false,
                    false
                ),
                ("Côte à côte", Some("diff::DiffToggleSplit"), false, false),
                (
                    "Ignorer les espaces",
                    Some("diff::DiffIgnoreWhitespace"),
                    false,
                    false
                ),
                ("Afficher tout le fichier", None, false, false),
                ("Copier la commande git diff", None, false, false),
            ]
        );
        // Construite par l'app depuis la source, le chemin et `-w` : jamais grisée sur un diff lu.
        assert_eq!(
            t.read_with(cx, |t, _| t.more_entries()[4].what.clone()),
            More::Copy(Some(model::CopyCommand::Text(
                "git diff -- src/app.rs".into()
            )))
        );
        t.update(cx, |t, cx| {
            t.spec.wrap = true;
            t.patch = Some(v1::DiffPatch {
                body: Some(v1::diff_patch::Body::TooLarge(v1::DiffTooLarge {
                    command: "git diff -- src/app.rs".into(),
                    ..Default::default()
                })),
                ..Default::default()
            });
            cx.notify();
        });
        let rows = t.read_with(cx, |t, _| entries(t));
        assert!(rows[0].2, "retour à la ligne coché");
        assert!(!rows[4].3, "commande disponible");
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
                ..Default::default()
            })
        );
        loaded(cx, &t, 2);
    }

    /// Source `staged` : « Retirer de l'index » seul, `GitStage{unstage}` avec le bloc et l'ancien
    /// chemin d'un renommage. Un non suivi (`unstaged` sans ancien blob, test suivant) n'a aucune
    /// action de bloc.
    #[gpui::test]
    fn staged_hunk_unstages(cx: &mut TestAppContext) {
        let leaf = LEAF
            .replace("unstaged", "staged")
            .replace(r#""path":"#, r#""old_path":"src/old.rs","path":"#);
        let d = diff_fake(cx, &leaf, vec![response::Result::DiffPatch(text_patch())]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        assert!(!shown(cx, &d, "diff-stage-v-1") && !shown(cx, &d, "diff-discard-v-1"));
        click(cx, &d, "diff-unstage-v-1");
        until(cx, "retiré", |_| stages(&d.fake).len() == 1);
        let s = &stages(&d.fake)[0];
        assert!(s.unstage);
        assert_eq!(
            s.hunk
                .as_ref()
                .map(|h| (h.old_start, h.new_start, h.old_path.as_str())),
            Some((1, 1, "src/old.rs"))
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

    /// Non suivi (patch écrit par le démon, sans ligne `index`) : la commande copiée est
    /// `git diff --no-index -- /dev/null <chemin>` ; `git diff -- <chemin>` n'en montrerait rien.
    #[gpui::test]
    fn untracked_copy_uses_no_index(cx: &mut TestAppContext) {
        let text = "diff --git a/src/app.rs b/src/app.rs\nnew file mode 100644\n\
            --- /dev/null\n+++ b/src/app.rs\n@@ -0,0 +1,1 @@\n+a\n";
        let untracked = v1::DiffPatch {
            path: "src/app.rs".into(),
            body: Some(v1::diff_patch::Body::Text(text.into())),
            old_rev: ":0".into(),
            ..Default::default()
        };
        let u = diff_fake(cx, LEAF, vec![response::Result::DiffPatch(untracked)]);
        let t = tab(cx, &u);
        loaded(cx, &t, 1);
        assert_eq!(
            t.read_with(cx, |t, _| t.more_entries()[4].what.clone()),
            More::Copy(Some(model::CopyCommand::Text(
                "git diff --no-index -- /dev/null src/app.rs".into()
            )))
        );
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

    /// Démon J5a : `unknown_method` à `GitDiffFile` → le toast `OldDaemon` dit git (après celui des
    /// agents, montré à la connexion sous le même identifiant), le texte de J5a dans le corps aussi.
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
        assert_eq!(
            toasts,
            [
                crate::daemon_link::NO_AGENT,
                "Démon trop ancien : git indisponible"
            ]
        );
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
        // Le bouton fait ce que le texte dit : la vue de conflit du fichier s'ouvre.
        d.fake.reply(
            "GitConflictGet",
            response::Result::Conflict(v1::Conflict::default()),
        );
        click(cx, &d, "diff-open-conflict-v-1");
        let area = d.win.2.read_with(cx, |s, _| s.workspace.clone().unwrap());
        until(cx, "vue de conflit", |cx| {
            area.read_with(cx, |a, _| {
                a.leaf_views
                    .values()
                    .any(|v| v.clone().downcast::<crate::conflict::ConflictTab>().is_ok())
            })
        });
    }

    /// Un refus autre que le conflit n'offre pas le bouton.
    #[gpui::test]
    fn other_refusals_have_no_conflict_button(cx: &mut TestAppContext) {
        let d = diff_fake(cx, LEAF, vec![refused("not_found", "gone")]);
        let t = tab(cx, &d);
        until(cx, "refus", |cx| {
            t.read_with(cx, |t, _| t.body_text().is_some())
        });
        assert!(shown(cx, &d, "diff-note-v-1"));
        assert!(!shown(cx, &d, "diff-open-conflict-v-1"));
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

    /// Feuille du diff combiné de `lab`, source `head`.
    const COMBINED: &str =
        r#"{"view":"diff","id":"v-1","active":true,"workspace":"lab","source":{"kind":"head"}}"#;

    fn name(i: usize) -> String {
        format!("f{i:03}.rs")
    }

    /// Chemin à caractère de format ou blanc (U+202E, U+200B, U+202F, courant dans une capture
    /// macOS) : le fichier vide porte le même chemin que le patch chargé (écrit brut par git,
    /// `core.quotePath=false`, échappé en entier) ; deux binaires de ce genre restent distincts,
    /// jamais `?`.
    #[test]
    fn hidden_paths_stay_distinct() {
        let raw = ["a\u{202e}b.rs", "z\u{200b}w.rs", "Capture 1\u{202f}PM.rs"];
        for path in raw {
            let e = v1::DiffFileEntry {
                path: path.into(),
                status: "M".into(),
                ..Default::default()
            };
            let Some(v1::diff_patch::Body::Text(text)) = file_patch(path).body else {
                unreachable!()
            };
            let text = crate::sidebar::trust::escape_hidden(&text).0;
            let loaded = DiffFile::parse(&text).unwrap().remove(0);
            assert_eq!(empty_file(&e).path(), loaded.path(), "{path:?}");
        }
        let png = |path: &str| {
            empty_file(&v1::DiffFileEntry {
                path: path.into(),
                status: "M".into(),
                binary: true,
                ..Default::default()
            })
            .path()
            .clone()
        };
        let (a, b) = (png("c\u{202f}d.png"), png("e\u{202e}f.png"));
        assert!(a != b && a != "?" && b != "?", "{a} {b}");
    }

    /// Patch de `path` : deux blocs, `@@ -1,2 +1,2 @@` et `@@ -10,1 +10,2 @@`.
    fn file_patch(path: &str) -> v1::DiffPatch {
        let text = text_patch();
        let Some(v1::diff_patch::Body::Text(t)) = &text.body else {
            unreachable!()
        };
        v1::DiffPatch {
            path: path.into(),
            body: Some(v1::diff_patch::Body::Text(t.replace("src/app.rs", path))),
            ..text
        }
    }

    /// Diff combiné de `n` fichiers (`f000.rs`…) ; `file(chemin, fois)` : la réponse à un
    /// `GitDiffFile` (`None` : le patch par défaut) ; `edit` sur la liste.
    fn combined_fake(
        cx: &mut TestAppContext,
        n: usize,
        edit: impl FnOnce(&mut v1::DiffSummary),
        file: impl Fn(&str, usize) -> Option<response::Result> + Send + 'static,
    ) -> D {
        combined_fake_leaf(cx, COMBINED, n, edit, file)
    }

    /// `combined_fake` sur la feuille `leaf`.
    fn combined_fake_leaf(
        cx: &mut TestAppContext,
        leaf: &str,
        n: usize,
        edit: impl FnOnce(&mut v1::DiffSummary),
        file: impl Fn(&str, usize) -> Option<response::Result> + Send + 'static,
    ) -> D {
        let mut summary = v1::DiffSummary {
            files: (0..n)
                .map(|i| v1::DiffFileEntry {
                    path: name(i),
                    status: "M".into(),
                    additions: 1,
                    deletions: 1,
                    ..Default::default()
                })
                .collect(),
            total: n as u32,
            ..Default::default()
        };
        edit(&mut summary);
        diff_fake_setup(cx, leaf, move |fake| {
            let asked = std::sync::Mutex::new(HashMap::<String, usize>::new());
            *fake.answer.lock().unwrap() = Some(Box::new(move |m| match m {
                Method::GitDiffList(_) => Some(response::Result::DiffSummary(summary.clone())),
                Method::GitDiffFile(f) => {
                    let mut asked = asked.lock().unwrap();
                    let times = asked.entry(f.path.clone()).or_default();
                    *times += 1;
                    file(&f.path, *times)
                        .or_else(|| Some(response::Result::DiffPatch(file_patch(&f.path))))
                }
                _ => None,
            }));
        })
    }

    fn asked_paths(fake: &Fake) -> Vec<String> {
        reads(fake).into_iter().map(|r| r.path).collect()
    }

    fn no_reply() -> response::Result {
        refused(crate::test_support::NO_REPLY, "")
    }

    fn settled(cx: &mut TestAppContext, t: &Entity<DiffTab>, n: usize) {
        until(cx, "chargés", |cx| {
            t.read_with(cx, |t, _| {
                t.combined.as_ref().is_some_and(|c| {
                    c.loader.in_flight() == 0
                        && c.loader
                            .states
                            .iter()
                            .filter(|s| **s == Load::Loaded)
                            .count()
                            == n
                })
            })
        });
    }

    /// Onglet de diff ouvert, puis redevenu actif : ↓ atteint la liste (le focus est sur elle, pas
    /// seulement sur sa place).
    #[gpui::test]
    fn arrow_keys_reach_list(cx: &mut TestAppContext) {
        // 100 lignes ajoutées : rien à replier, la liste défile.
        let mut text = String::from(
            "diff --git a/src/app.rs b/src/app.rs\n--- a/src/app.rs\n+++ b/src/app.rs\n@@ -0,0 +1,100 @@\n",
        );
        (1..=100).for_each(|i| text.push_str(&format!("+line {i}\n")));
        let patch = response::Result::DiffPatch(v1::DiffPatch {
            path: "src/app.rs".into(),
            body: Some(v1::diff_patch::Body::Text(text)),
            ..Default::default()
        });
        let d = diff_fake(cx, LEAF, vec![patch]);
        let t = tab(cx, &d);
        until(cx, "lu", |cx| t.read_with(cx, |t, _| t.state.is_some()));
        let area = d.win.2.read_with(cx, |s, _| s.workspace.clone().unwrap());
        let down = |cx: &mut TestAppContext| {
            let before = top(cx, &d, &t).map(|p| p.line());
            let mut vcx = painted(cx, &d);
            vcx.simulate_keystrokes("down down down down");
            painted(cx, &d);
            let after = top(cx, &d, &t).map(|p| p.line());
            assert!(after > before, "{before:?} → {after:?}");
        };
        down(cx);
        let mut vcx = painted(cx, &d);
        vcx.update(|window, cx| area.update(cx, |a, cx| a.activate("t-l1".into(), window, cx)));
        vcx.update(|window, cx| area.update(cx, |a, cx| a.activate("t-v-1".into(), window, cx)));
        down(cx);
    }

    /// Diff combiné `unstaged` : « Ignorer les espaces » coupé, relecture du fichier pas encore
    /// rendue : son patch `-w` montré n'a aucune action de bloc, comme dans la vue d'un fichier.
    #[gpui::test]
    fn combined_stale_ws_patch_has_no_actions(cx: &mut TestAppContext) {
        let leaf = r#"{"view":"diff","id":"v-1","active":true,"workspace":"lab","source":{"kind":"unstaged"}}"#;
        let d = combined_fake_leaf(
            cx,
            leaf,
            1,
            |_| {},
            |path, times| {
                let p = v1::DiffPatch {
                    old_blob: "1".repeat(40),
                    ..file_patch(path)
                };
                Some(match times {
                    3 => no_reply(),
                    _ => response::Result::DiffPatch(p),
                })
            },
        );
        let t = tab(cx, &d);
        settled(cx, &t, 1);
        assert!(shown(cx, &d, "diff-stage-v-1"));
        click(cx, &d, "diff-ws-v-1");
        until(cx, "relu en -w", |_| reads(&d.fake).len() == 2);
        settled(cx, &t, 1);
        assert!(reads(&d.fake)[1].ignore_whitespace);
        click(cx, &d, "diff-ws-v-1");
        until(cx, "relecture partie", |_| reads(&d.fake).len() == 3);
        assert!(!reads(&d.fake)[2].ignore_whitespace);
        assert!(t.read_with(cx, |t, _| t.patch_of(0).is_some()));
        assert!(!shown(cx, &d, "diff-stage-v-1"));
        assert!(!shown(cx, &d, "diff-discard-v-1"));
    }

    /// 30 fichiers : 6 lus à l'ouverture ; la liste mène au fichier 10, ceux jusqu'au 15 sont lus.
    #[gpui::test]
    fn combined_loads_on_demand(cx: &mut TestAppContext) {
        let d = combined_fake(cx, 30, |_| {}, |_, _| None);
        let t = tab(cx, &d);
        settled(cx, &t, 6);
        let mut asked = asked_paths(&d.fake);
        asked.sort();
        assert_eq!(asked, (0..6).map(name).collect::<Vec<_>>());
        assert!(d.fake.asked("GitDiffList") == 1);
        click(cx, &d, "diff-files-v-1");
        click(cx, &d, "diff-file-10-v-1");
        settled(cx, &t, 12);
        let mut asked = asked_paths(&d.fake);
        asked.sort();
        let want: Vec<String> = (0..6).chain(10..16).map(name).collect();
        assert_eq!(asked, want);
        assert_eq!(t.read_with(cx, |t, _| t.top_file), 10);
        // Le lot arrivé n'a pas ramené la vue au dernier fichier chargé au-dessus.
        until(cx, "posé", |cx| t.read_with(cx, |t, _| !t.dirty));
        painted(cx, &d);
        let state = t.read_with(cx, |t, _| t.state.clone().unwrap());
        let top = state.read_with(cx, |s, _| s.top_visible_line(DiffSide::Modified));
        assert_eq!(top.map(|p| p.path().to_string()), Some(name(10)));
    }

    /// 300 fichiers dont aucun ne répond : jamais plus de 3 `GitDiffFile` en vol.
    #[gpui::test]
    fn combined_never_more_than_three_in_flight(cx: &mut TestAppContext) {
        let d = combined_fake(cx, 300, |_| {}, |_, _| Some(no_reply()));
        let t = tab(cx, &d);
        until(cx, "trois partis", |_| reads(&d.fake).len() == 3);
        click(cx, &d, "diff-files-v-1");
        click(cx, &d, "diff-file-10-v-1");
        assert_eq!(reads(&d.fake).len(), 3);
        assert_eq!(
            t.read_with(cx, |t, _| t.combined.as_ref().unwrap().loader.in_flight()),
            3
        );
    }

    /// Plus de 10 000 lignes changées : « Charger (12 400 lignes) », aucune requête avant le clic.
    #[gpui::test]
    fn huge_file_waits_for_click(cx: &mut TestAppContext) {
        let d = combined_fake(
            cx,
            3,
            |s| {
                s.files[0].additions = 9_000;
                s.files[0].deletions = 3_400;
            },
            |_, _| None,
        );
        let t = tab(cx, &d);
        settled(cx, &t, 2);
        assert_eq!(
            t.read_with(cx, |t, _| t.suffix(0)),
            Some(Suffix::Manual("Charger (12 400 lignes)".into()))
        );
        assert!(!asked_paths(&d.fake).contains(&name(0)));
        click(cx, &d, "diff-load-0-v-1");
        settled(cx, &t, 3);
        assert!(asked_paths(&d.fake).contains(&name(0)));
        assert_eq!(t.read_with(cx, |t, _| t.suffix(0)), None);
    }

    /// Aucune réponse en 30 s : « Chargement impossible — Réessayer » ; le clic relance la requête.
    #[gpui::test]
    fn file_timeout_retry(cx: &mut TestAppContext) {
        let d = combined_fake(
            cx,
            2,
            |_| {},
            |path, times| (path == "f000.rs" && times == 1).then(no_reply),
        );
        let t = tab(cx, &d);
        settled_but_first(cx, &t);
        assert_eq!(
            t.read_with(cx, |t, _| t.suffix(0)),
            Some(Suffix::Text("Chargement…".into()))
        );
        cx.executor().advance_clock(load::TIMEOUT);
        until(cx, "échec", |cx| {
            t.read_with(cx, |t, _| t.suffix(0))
                == Some(Suffix::Failed("Chargement impossible — Réessayer".into()))
        });
        click(cx, &d, "diff-retry-0-v-1");
        settled(cx, &t, 2);
        let first = asked_paths(&d.fake)
            .iter()
            .filter(|p| **p == name(0))
            .count();
        assert_eq!(first, 2);
    }

    /// Diff combiné, un fichier en conflit : son en-tête offre « Ouvrir la vue de conflit » (pas
    /// « Réessayer », le refus reviendrait), et le bouton ouvre la vue de conflit du fichier.
    #[gpui::test]
    fn combined_conflict_opens_view(cx: &mut TestAppContext) {
        let d = combined_fake(
            cx,
            3,
            |_| {},
            |path, _| (path == "f001.rs").then(|| refused("conflicts", "open the conflict view")),
        );
        let t = tab(cx, &d);
        until(cx, "conflit dit", |cx| {
            t.read_with(cx, |t, _| t.suffix(1))
                == Some(Suffix::Conflict("Ouvrir la vue de conflit".into()))
        });
        d.fake.reply(
            "GitConflictGet",
            response::Result::Conflict(v1::Conflict::default()),
        );
        click(cx, &d, "diff-conflict-1-v-1");
        let area = d.win.2.read_with(cx, |s, _| s.workspace.clone().unwrap());
        until(cx, "vue de conflit", |cx| {
            area.read_with(cx, |a, _| {
                a.leaf_views
                    .values()
                    .any(|v| v.clone().downcast::<crate::conflict::ConflictTab>().is_ok())
            })
        });
    }

    /// Arbre d'accessibilité de la fenêtre de `d`, lecteur d'écran branché.
    pub(crate) fn a11y_nodes(cx: &mut TestAppContext, d: &D) -> serde_json::Map<String, Value> {
        let mut vcx = painted(cx, d);
        vcx.simulate_accessibility_activation();
        vcx.run_until_parked();
        painted(cx, d);
        let mut vcx = painted(cx, d);
        crate::test_support::a11y_tree(&mut vcx).0
    }

    /// `aria.<key>` de chaque nœud de rôle `role` (tous les rôles : `None`).
    pub(crate) fn aria(
        nodes: &serde_json::Map<String, Value>,
        role: Option<&str>,
        key: &str,
    ) -> Vec<String> {
        nodes
            .values()
            .map(|n| &n["aria"])
            .filter(|a| role.is_none_or(|r| a["role"] == r))
            .filter_map(|a| a[key].as_str().map(str::to_owned))
            .collect()
    }

    /// Chaque fichier du diff combiné est une région « chemin, N ajouts, M suppressions » (singulier
    /// à 0 et 1) ; les lignes ajoutées et supprimées se lisent « ajoutée » / « supprimée ».
    #[gpui::test]
    fn file_regions_named(cx: &mut TestAppContext) {
        let d = combined_fake(
            cx,
            2,
            |s| {
                s.files[1].additions = 12;
                s.files[1].deletions = 3;
            },
            |_, _| None,
        );
        let t = tab(cx, &d);
        settled(cx, &t, 2);
        let nodes = a11y_nodes(cx, &d);
        let regions = aria(&nodes, Some("Region"), "label");
        for want in [
            "f000.rs, 1 ajout, 1 suppression",
            "f001.rs, 12 ajouts, 3 suppressions",
        ] {
            assert!(regions.iter().any(|r| r == want), "{want} : {regions:?}");
        }
        let lines = aria(&nodes, Some("Label"), "description");
        assert!(lines.iter().any(|l| l.ends_with(", ajoutée")), "{lines:?}");
        assert!(
            lines.iter().any(|l| l.ends_with(", supprimée")),
            "{lines:?}"
        );
    }

    /// Un seul fichier : sa région aussi, comptée sur le patch lu.
    #[gpui::test]
    fn single_file_region_named(cx: &mut TestAppContext) {
        let d = diff_fake(cx, LEAF, vec![response::Result::DiffPatch(text_patch())]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        let regions = aria(&a11y_nodes(cx, &d), Some("Region"), "label");
        assert!(
            regions
                .iter()
                .any(|r| r == "src/app.rs, 2 ajouts, 1 suppression"),
            "{regions:?}"
        );
    }

    /// F7 : la région vivante dit « <fichier> : bloc 1 sur 2, lignes 1 à 2 » au lecteur d'écran.
    #[gpui::test]
    fn f7_announces(cx: &mut TestAppContext) {
        let d = diff_fake(cx, LEAF, vec![response::Result::DiffPatch(text_patch())]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        t.update(cx, |t, cx| t.step_hunk(true, cx));
        let nodes = a11y_nodes(cx, &d);
        let said: Vec<String> = ["label", "value"]
            .iter()
            .flat_map(|k| aria(&nodes, None, k))
            .collect();
        assert!(
            said.iter()
                .any(|s| s == "src/app.rs : bloc 1 sur 2, lignes 1 à 2"),
            "{said:?}"
        );
    }

    /// Temps d'une image de la fenêtre de `d`, redessinée en entier.
    fn draw_time(cx: &mut TestAppContext, d: &D) -> Duration {
        let mut vcx = frame(cx, d.win.1);
        vcx.update(|window, cx| {
            window.refresh();
            let start = std::time::Instant::now();
            window.draw(cx).clear(cx);
            start.elapsed()
        })
    }

    /// Nouveau fichier `path` de `n` lignes de code, un bloc.
    fn big_patch(path: &str, n: usize) -> v1::DiffPatch {
        use std::fmt::Write as _;
        let mut text = format!(
            "diff --git a/{path} b/{path}\nnew file mode 100644\nindex 0000000..2222222\n\
             --- /dev/null\n+++ b/{path}\n@@ -0,0 +1,{n} @@\n"
        );
        for i in 0..n {
            let _ = writeln!(
                text,
                "+    let v{i} = f(v{}, \"{i}\"); // ligne {i}",
                i.max(1) - 1
            );
        }
        v1::DiffPatch {
            path: path.into(),
            body: Some(v1::diff_patch::Body::Text(text)),
            hunks: vec![v1::HunkInfo {
                new_start: 1,
                new_lines: n as u32,
                line: 5,
                ..Default::default()
            }],
            new_blob: "2".repeat(40),
            old_rev: ":0".into(),
            ..Default::default()
        }
    }

    /// Première image d'un diff de 120 000 lignes ouvert sur un onglet vide : analyse et
    /// `DiffState` (`loaded`), puis le premier rendu ; la lecture (IPC) n'est pas comptée. `.txt` :
    /// sans coloration ; `.rs` : avec. L'onglet est vidé (refus) avant chaque mesure.
    fn diff_120k(cx: &mut TestAppContext) {
        let d = diff_fake(cx, LEAF, vec![refused("not_found", "gone")]);
        let t = tab(cx, &d);
        until(cx, "refus", |cx| {
            t.read_with(cx, |t, _| t.note.is_some() && !t.reading)
        });
        for (what, path) in [
            ("sans coloration", "big.txt"),
            ("avec coloration", "big.rs"),
        ] {
            let gone = Err(ClientError::Daemon(v1::Error {
                code: "not_found".into(),
                ..Default::default()
            }));
            t.update(cx, |t, cx| t.loaded(gone, cx));
            draw_time(cx, &d);
            let patch = big_patch(path, 120_000);
            let start = std::time::Instant::now();
            t.update(cx, |t, cx| t.loaded(Ok(patch), cx));
            let parsed = start.elapsed();
            assert!(t.read_with(cx, |t, _| t.state.is_some()), "diff montré");
            let drawn = draw_time(cx, &d);
            eprintln!(
                "BANC diff 120 000 lignes {what} : analyse + DiffState {parsed:?}, premier rendu \
                 {drawn:?}, première image {:?} (cible ≤ 300 ms)",
                parsed + drawn
            );
        }
    }

    /// Banc (spec §5.21) : diff de 120 000 lignes, première image sans puis avec coloration ; cible
    /// ≤ 300 ms. Chiffres au rapport, sans échec. `NoopTextSystem` ici, CoreText dans `_coretext`.
    #[gpui::test]
    #[ignore = "banc : chiffres au rapport, jamais en CI"]
    fn bench_diff_120k_lines(cx: &mut TestAppContext) {
        diff_120k(cx);
    }

    /// `bench_diff_120k_lines`, texte mis en forme par CoreText (macOS).
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "banc : chiffres au rapport, jamais en CI"]
    fn bench_diff_120k_lines_coretext() {
        crate::test_support::with_platform_text(diff_120k);
    }

    /// Diff combiné de 300 fichiers : liste posée (`list_loaded`), les 6 premiers fichiers chargés
    /// (`file_loaded`), puis le premier rendu ; lectures (IPC) non comptées.
    fn combined_300(cx: &mut TestAppContext) {
        let d = diff_fake_setup(cx, COMBINED, |fake| {
            *fake.answer.lock().unwrap() = Some(Box::new(|m| match m {
                Method::GitDiffList(_) => Some(refused("not_found", "gone")),
                Method::GitDiffFile(_) => Some(no_reply()),
                _ => None,
            }));
        });
        let t = tab(cx, &d);
        until(cx, "refus", |cx| {
            t.read_with(cx, |t, _| t.note.is_some() && !t.reading)
        });
        let summary = v1::DiffSummary {
            files: (0..300)
                .map(|i| v1::DiffFileEntry {
                    path: name(i),
                    status: "M".into(),
                    additions: 2,
                    deletions: 1,
                    ..Default::default()
                })
                .collect(),
            total: 300,
            ..Default::default()
        };
        let start = std::time::Instant::now();
        t.update(cx, |t, cx| t.list_loaded(Ok(summary), cx));
        let generation = t.read_with(cx, |t, _| t.combined.as_ref().unwrap().generation);
        for ix in 0..6 {
            let patch = file_patch(&name(ix));
            t.update(cx, |t, cx| {
                t.file_loaded(generation, ix, false, Ok(patch), cx)
            });
        }
        let loaded = start.elapsed();
        let drawn = draw_time(cx, &d);
        let shown = t.read_with(cx, |t, _| {
            let c = t.combined.as_ref().unwrap();
            c.loader
                .states
                .iter()
                .filter(|s| **s == Load::Loaded)
                .count()
        });
        assert_eq!(shown, 6);
        eprintln!(
            "BANC diff combiné 300 fichiers : liste + 6 fichiers {loaded:?}, premier rendu \
             {drawn:?}, première image {:?} (cible ≤ 200 ms)",
            loaded + drawn
        );
    }

    /// Banc (spec §5.21) : diff combiné de 300 fichiers, première image (6 chargés) ; cible ≤ 200 ms.
    #[gpui::test]
    #[ignore = "banc : chiffres au rapport, jamais en CI"]
    fn bench_combined_300_files(cx: &mut TestAppContext) {
        combined_300(cx);
    }

    /// `bench_combined_300_files`, texte mis en forme par CoreText (macOS).
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "banc : chiffres au rapport, jamais en CI"]
    fn bench_combined_300_files_coretext() {
        crate::test_support::with_platform_text(combined_300);
    }

    fn settled_but_first(cx: &mut TestAppContext, t: &Entity<DiffTab>) {
        until(cx, "f001 lu", |cx| {
            t.read_with(cx, |t, _| {
                t.combined
                    .as_ref()
                    .is_some_and(|c| c.loader.state(1) == Some(Load::Loaded))
            })
        });
    }

    /// F7 / Maj-F7 : bloc à bloc, d'un fichier au suivant ; un fichier pas chargé l'est d'abord ;
    /// la région vivante dit le bloc.
    #[gpui::test]
    fn f7_walks_hunks_across_files(cx: &mut TestAppContext) {
        let d = combined_fake(cx, 8, |_| {}, |_, _| None);
        let t = tab(cx, &d);
        settled(cx, &t, 6);
        let step = |cx: &mut TestAppContext, forward: bool| {
            t.update(cx, |t, cx| t.step_hunk(forward, cx));
            cx.run_until_parked();
            t.read_with(cx, |t, _| {
                (
                    t.current_file,
                    t.current,
                    t.announce.clone().unwrap_or_default(),
                )
            })
        };
        assert_eq!(
            step(cx, true),
            (0, Some(0), "f000.rs : bloc 1 sur 2, lignes 1 à 2".into())
        );
        assert_eq!(
            step(cx, true),
            (0, Some(1), "f000.rs : bloc 2 sur 2, lignes 10 à 11".into())
        );
        assert_eq!(step(cx, true).0, 1);
        assert_eq!(
            step(cx, false),
            (0, Some(1), "f000.rs : bloc 2 sur 2, lignes 10 à 11".into())
        );
        for _ in 0..10 {
            step(cx, true);
        }
        // (5, 1) atteint, puis le fichier 6, chargé d'abord.
        until(cx, "f006 atteint", |cx| {
            if t.read_with(cx, |t, _| t.current_file) < 6 {
                t.update(cx, |t, cx| t.step_hunk(true, cx));
            }
            t.read_with(cx, |t, _| (t.current_file, t.current)) == (6, Some(0))
        });
        assert!(asked_paths(&d.fake).contains(&name(6)));
        assert_eq!(
            t.read_with(cx, |t, _| t.announce.clone()).as_deref(),
            Some("f006.rs : bloc 1 sur 2, lignes 1 à 2")
        );
    }

    /// F7 vers un fichier dont la lecture échoue : demandé une fois, jamais en boucle ; « Réessayer »
    /// reste un clic.
    #[gpui::test]
    fn f7_never_loops_on_failing_file(cx: &mut TestAppContext) {
        let d = combined_fake(
            cx,
            8,
            |_| {},
            |path, _| (path == "f007.rs").then(|| refused("not_found", "gone")),
        );
        let t = tab(cx, &d);
        settled(cx, &t, 6);
        until(cx, "f006 atteint", |cx| {
            if t.read_with(cx, |t, _| t.current_file) < 6
                || t.read_with(cx, |t, _| t.current) == Some(0)
            {
                t.update(cx, |t, cx| t.step_hunk(true, cx));
            }
            t.read_with(cx, |t, _| (t.current_file, t.current)) == (6, Some(1))
        });
        t.update(cx, |t, cx| t.step_hunk(true, cx));
        until(cx, "f007 en échec", |cx| {
            t.read_with(cx, |t, _| t.suffix(7))
                == Some(Suffix::Failed("Chargement impossible — Réessayer".into()))
        });
        for _ in 0..20 {
            cx.run_until_parked();
        }
        let f7 = asked_paths(&d.fake)
            .iter()
            .filter(|p| **p == name(7))
            .count();
        assert_eq!(f7, 1);
        assert_eq!(
            t.read_with(cx, |t, _| (t.current_file, t.current)),
            (6, Some(1))
        );
    }

    /// ⌘F : correspondances sans casse des fichiers chargés, compteur, Entrée / Maj-Entrée,
    /// fichiers non chargés dits ; Échap ferme.
    #[gpui::test]
    fn find_highlights_and_steps(cx: &mut TestAppContext) {
        let d = combined_fake(cx, 8, |_| {}, |_, _| None);
        let t = tab(cx, &d);
        settled(cx, &t, 6);
        let mut vcx = painted(cx, &d);
        vcx.update(|w, cx| t.update(cx, |t, cx| t.open_find(w, cx)));
        vcx.run_until_parked();
        vcx.simulate_input("C");
        vcx.run_until_parked();
        let status = |vcx: &mut VisualTestContext| t.read_with(vcx, |t, cx| t.find_status(cx));
        assert_eq!(
            status(&mut vcx),
            ["1 sur 6", "2 fichiers non chargés exclus"]
        );
        let n = t.read_with(&vcx, |t, _| t.find.as_ref().unwrap().matches.len());
        assert_eq!(n, 6);
        // Surlignage neutre : l'ambre (la sélection d'Atelier) est réservé au focus, au non-lu, au
        // setup en cours et à la ligne de dépôt.
        let bgs = t.read_with(&vcx, |t, _| {
            let f = t.find.as_ref().unwrap();
            f.highlights
                .iter()
                .map(|h| h.background())
                .collect::<Vec<_>>()
        });
        assert_eq!(bgs.len(), 6);
        for bg in bgs {
            let bg = bg.expect("fond de correspondance");
            assert!(bg.s < 0.2, "fond coloré : {bg:?}");
        }
        vcx.simulate_keystrokes("enter");
        assert_eq!(status(&mut vcx)[0], "2 sur 6");
        vcx.simulate_keystrokes("shift-enter");
        vcx.simulate_keystrokes("shift-enter");
        assert_eq!(status(&mut vcx)[0], "6 sur 6");
        vcx.simulate_input("zzz");
        assert_eq!(status(&mut vcx)[0], "Aucun résultat");
        vcx.simulate_keystrokes("escape");
        assert!(t.read_with(&vcx, |t, _| t.find.is_none()));
    }

    /// Plus de `FIND_CAP` correspondances : la recherche s'arrête au plafond et le dit.
    #[gpui::test]
    fn find_caps_matches(cx: &mut TestAppContext) {
        let mut text = String::from(
            "diff --git a/src/app.rs b/src/app.rs\n--- a/src/app.rs\n+++ b/src/app.rs\n@@ -0,0 +1,2000 @@\n",
        );
        (0..2000).for_each(|_| text.push_str("+eeeeee\n"));
        let d = diff_fake(cx, LEAF, vec![patch(v1::diff_patch::Body::Text(text))]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        let mut vcx = painted(cx, &d);
        vcx.update(|w, cx| t.update(cx, |t, cx| t.open_find(w, cx)));
        vcx.run_until_parked();
        vcx.simulate_input("e");
        vcx.run_until_parked();
        let n = t.read_with(&vcx, |t, _| t.find.as_ref().unwrap().matches.len());
        assert_eq!(n, FIND_CAP);
        let status = t.read_with(&vcx, |t, cx| t.find_status(cx));
        assert_eq!(status, ["1 sur 10 000+", "Résultats tronqués à 10 000"]);
    }

    /// 300 fichiers (7 800 px de liste), liste ouverte : seules les lignes visibles sont construites.
    #[gpui::test]
    fn file_list_builds_visible_rows_only(cx: &mut TestAppContext) {
        let d = combined_fake(cx, 300, |_| {}, |_, _| None);
        let t = tab(cx, &d);
        settled(cx, &t, 6);
        click(cx, &d, "diff-files-v-1");
        let mut vcx = painted(cx, &d);
        let built = (0..300)
            .filter(|i| {
                let key = format!("diff-file-{i}-v-1");
                vcx.debug_bounds(Box::leak(key.into_boxed_str())).is_some()
            })
            .count();
        assert!(built > 0 && built <= 60, "{built} lignes construites");
    }

    fn diff_tabs(cx: &mut TestAppContext, d: &D) -> Vec<DiffSpec> {
        let doc = d.link.read_with(cx, |l, _| {
            l.docs()
                .find(|(n, _)| n.as_ref() == "ws:lab")
                .map(|(_, d)| d.clone())
                .unwrap()
        });
        doc.read_with(cx, |sd, _| {
            sd.doc
                .as_ref()
                .unwrap()
                .tabs
                .iter()
                .flat_map(|t| {
                    t.tree
                        .leaf_ids()
                        .into_iter()
                        .filter_map(|l| t.tree.view_extra(l).and_then(spec_from_extra))
                        .collect::<Vec<_>>()
                })
                .collect()
        })
    }

    /// « Ouvrir les modifications en onglets », 34 fichiers : confirmé, puis 34 onglets `head`. Sans
    /// dépôt : le toast.
    #[gpui::test]
    fn open_in_tabs_confirms_over_20(cx: &mut TestAppContext) {
        let d = combined_fake(cx, 34, |_| {}, |_, _| None);
        let t = tab(cx, &d);
        settled(cx, &t, 6);
        let mut vcx = painted(cx, &d);
        vcx.dispatch_action(OpenChangesInTabs);
        until(cx, "confirmation", |_| !confirms().is_empty());
        assert_eq!(confirms()[0].0, "Ouvrir 34 onglets de diff ?");
        click(cx, &d, "scm-confirm-ok");
        until(cx, "34 onglets", |cx| diff_tabs(cx, &d).len() == 35);
        let opened: Vec<DiffSpec> = diff_tabs(cx, &d).into_iter().skip(1).collect();
        assert!(opened.iter().all(|s| s.source.kind() == K::DiffSourceHead));
        assert_eq!(opened[33].path.as_deref(), Some("f033.rs"));
        cx.update(|cx| open_changes("", K::DiffSourceHead, cx));
        assert!(toasts().contains(&"Aucun dépôt git dans cet espace".to_owned()));
    }

    /// Patch d'un bloc de 100 lignes de contexte dont la ligne 50 dit `mark`.
    pub(crate) fn long_patch(mark: &str) -> response::Result {
        let mut text = String::from(
            "diff --git a/src/app.rs b/src/app.rs\n--- a/src/app.rs\n+++ b/src/app.rs\n@@ -1,100 +1,100 @@\n",
        );
        for i in 1..=100 {
            match i {
                50 => text.push_str(&format!("-old\n+{mark}\n")),
                i => text.push_str(&format!(" line {i}\n")),
            }
        }
        response::Result::DiffPatch(v1::DiffPatch {
            path: "src/app.rs".into(),
            body: Some(v1::diff_patch::Body::Text(text)),
            hunks: vec![v1::HunkInfo {
                old_start: 1,
                old_lines: 100,
                new_start: 1,
                new_lines: 100,
                line: 3,
            }],
            old_blob: "1".repeat(40),
            new_blob: "2".repeat(40),
            ..Default::default()
        })
    }

    fn git_changed(cx: &mut TestAppContext, d: &D, space: &str) {
        let event = v1::Event {
            kind: Some(v1::event::Kind::GitChanged(v1::GitChanged {
                workspace_id: space.into(),
                kinds: vec!["status".into()],
                ..Default::default()
            })),
        };
        d.link.update(cx, |_, cx| cx.emit(LinkEvent::Event(event)));
        cx.executor().advance_clock(DEBOUNCE);
        cx.run_until_parked();
    }

    fn top(cx: &mut TestAppContext, d: &D, t: &Entity<DiffTab>) -> Option<DiffLinePosition> {
        painted(cx, d);
        let state = t.read_with(cx, |t, _| t.state.clone().unwrap());
        state.read_with(cx, |s, _| s.top_visible_line(DiffSide::Modified))
    }

    /// `GitChanged{status}` : relu, la même ligne en haut de la vue.
    #[gpui::test]
    fn live_reload_keeps_line(cx: &mut TestAppContext) {
        let d = diff_fake(cx, LEAF, ["a", "b", "c"].map(long_patch).into());
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        let state = t.read_with(cx, |t, _| t.state.clone().unwrap());
        painted(cx, &d);
        state.update(cx, |s, cx| {
            s.scroll_to_line(
                DiffLinePosition::new("src/app.rs", DiffSide::Modified, 40),
                cx,
            )
        });
        let before = top(cx, &d, &t);
        assert!(
            before.as_ref().is_some_and(|p| p.line() > 1),
            "défilé : {before:?}"
        );
        git_changed(cx, &d, "api");
        assert_eq!(reads(&d.fake).len(), 1, "autre espace");
        git_changed(cx, &d, "lab");
        loaded(cx, &t, 2);
        until(cx, "posé", |cx| t.read_with(cx, |t, _| !t.dirty));
        let lines: Vec<String> = state.read_with(cx, |s, _| {
            s.files()[0]
                .source_lines()
                .map(|(_, l)| l.to_string())
                .collect()
        });
        assert!(lines.contains(&"b".to_owned()), "relu");
        assert_eq!(top(cx, &d, &t), before);
        // Seconde relecture : l'écart de l'en-tête, appris, ne fait pas dériver la vue.
        git_changed(cx, &d, "lab");
        loaded(cx, &t, 3);
        until(cx, "posé", |cx| t.read_with(cx, |t, _| !t.dirty));
        assert_eq!(top(cx, &d, &t), before);
    }

    /// Sélection des lignes 40 à 52 gardée par la relecture ; saisie de note ouverte : la relecture
    /// attend sa fermeture (« Annuler »).
    #[gpui::test]
    fn reload_keeps_selection(cx: &mut TestAppContext) {
        use gpui_kit::component::diff::DiffLineRange;
        let d = diff_fake(cx, LEAF, ["a", "b", "c"].map(long_patch).into());
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        let state = t.read_with(cx, |t, _| t.state.clone().unwrap());
        let range = DiffLineRange::new("src/app.rs", DiffSide::Modified, 40, 52);
        state.update(cx, |s, cx| s.set_selected_lines(Some(range.clone()), cx));
        git_changed(cx, &d, "lab");
        loaded(cx, &t, 2);
        until(cx, "posé", |cx| t.read_with(cx, |t, _| !t.dirty));
        assert_eq!(
            state.read_with(cx, |s, _| s.selected_lines()),
            Some(range.clone())
        );
        t.update(cx, |t, cx| t.set_note_open(true, cx));
        git_changed(cx, &d, "lab");
        assert_eq!(reads(&d.fake).len(), 2, "attend la note");
        t.update(cx, |t, cx| t.set_note_open(false, cx));
        loaded(cx, &t, 3);
        until(cx, "posé", |cx| t.read_with(cx, |t, _| !t.dirty));
        assert_eq!(state.read_with(cx, |s, _| s.selected_lines()), Some(range));
    }

    /// Lecture arrivée pendant une note ouverte : le lot attend, le kit montre encore l'ancienne ;
    /// aucune action de bloc sur un patch que la vue ne montre pas, rendues une fois le lot posé.
    #[gpui::test]
    fn no_actions_while_batch_held(cx: &mut TestAppContext) {
        let d = diff_fake(cx, LEAF, vec![long_patch("a")]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        assert!(shown(cx, &d, "diff-stage-v-1"));
        t.update(cx, |t, cx| {
            t.set_note_open(true, cx);
            let response::Result::DiffPatch(p) = long_patch("b") else {
                unreachable!()
            };
            t.loaded(Ok(p), cx);
        });
        assert!(t.read_with(cx, |t, _| t.dirty));
        assert!(!shown(cx, &d, "diff-stage-v-1") && !shown(cx, &d, "diff-discard-v-1"));
        t.update(cx, |t, cx| t.set_note_open(false, cx));
        until(cx, "posé", |cx| t.read_with(cx, |t, _| !t.dirty));
        assert!(shown(cx, &d, "diff-stage-v-1"));
    }

    /// Source `commit` : jamais relue sur `GitChanged`.
    #[gpui::test]
    fn commit_source_not_live(cx: &mut TestAppContext) {
        let leaf = LEAF.replace(r#"{"kind":"unstaged"}"#, r#"{"kind":"commit","a":"abc"}"#);
        let d = diff_fake(cx, &leaf, vec![response::Result::DiffPatch(text_patch())]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        git_changed(cx, &d, "lab");
        assert_eq!(reads(&d.fake).len(), 1);
        assert!(!t.read_with(cx, |t, _| t.stale));
    }

    /// Clone partiel approuvé : rien relu sans geste ; « Diff périmé », puis « Actualiser » relit.
    #[gpui::test]
    fn partial_clone_goes_stale(cx: &mut TestAppContext) {
        let d = diff_fake_setup(cx, LEAF, |fake| {
            trusted_lab(fake, true);
            fake.reply("GitDiffFile", response::Result::DiffPatch(text_patch()));
            fake.reply("GitDiffFile", response::Result::DiffPatch(text_patch()));
        });
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        git_changed(cx, &d, "lab");
        assert_eq!(reads(&d.fake).len(), 1);
        assert!(t.read_with(cx, |t, _| t.stale));
        click(cx, &d, "diff-refresh-v-1");
        loaded(cx, &t, 2);
        assert!(!t.read_with(cx, |t, _| t.stale));
    }

    /// Confiance de `lab` changée côté app (instantané relu).
    fn app_trust(cx: &mut TestAppContext, d: &D, approved: bool, partial: bool) {
        let projects = d.link.read_with(cx, |l, _| l.projects.clone());
        projects.update(cx, |p, cx| {
            let mut snap = p.snapshot().unwrap().clone();
            let checkout = snap
                .projects
                .iter_mut()
                .flat_map(|p| p.checkouts.iter_mut())
                .find(|c| c.id == "c-lab")
                .unwrap();
            checkout.git_trust = Some(v1::GitTrust {
                approved,
                partial,
                hash: "h1".into(),
                ..Default::default()
            });
            p.set_snapshot(snap, cx);
        });
    }

    /// Clone partiel pas encore approuvé : jamais relu sans geste non plus.
    #[gpui::test]
    fn unapproved_partial_goes_stale(cx: &mut TestAppContext) {
        let d = diff_fake(cx, LEAF, vec![response::Result::DiffPatch(text_patch())]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        app_trust(cx, &d, false, true);
        git_changed(cx, &d, "lab");
        assert_eq!(reads(&d.fake).len(), 1);
        assert!(t.read_with(cx, |t, _| t.stale));
    }

    /// Le dépôt devient un clone partiel pendant l'attente : la relecture ne part pas, « périmé ».
    #[gpui::test]
    fn trust_rechecked_before_live_read(cx: &mut TestAppContext) {
        let d = diff_fake(cx, LEAF, vec![response::Result::DiffPatch(text_patch())]);
        let t = tab(cx, &d);
        loaded(cx, &t, 1);
        let event = v1::Event {
            kind: Some(v1::event::Kind::GitChanged(v1::GitChanged {
                workspace_id: "lab".into(),
                kinds: vec!["status".into()],
                ..Default::default()
            })),
        };
        d.link.update(cx, |_, cx| cx.emit(LinkEvent::Event(event)));
        app_trust(cx, &d, true, true);
        cx.executor().advance_clock(DEBOUNCE);
        cx.run_until_parked();
        assert_eq!(reads(&d.fake).len(), 1);
        assert!(t.read_with(cx, |t, _| t.stale));
        assert!(t.read_with(cx, |t, _| !t.held_reload && !t.live_again));
    }

    /// Relue, la liste perd son premier fichier : le fichier courant et celui du haut restent les
    /// mêmes chemins ; le fichier courant disparu, plus de bloc courant.
    #[gpui::test]
    fn reread_keeps_files_by_path(cx: &mut TestAppContext) {
        let lists = std::sync::Arc::new(std::sync::Mutex::new(vec![
            vec![name(1), name(2)],
            vec![name(0), name(1), name(2)],
        ]));
        let next = lists.clone();
        let d = diff_fake_setup(cx, COMBINED, move |fake| {
            *fake.answer.lock().unwrap() = Some(Box::new(move |m| match m {
                Method::GitDiffList(_) => {
                    let mut lists = next.lock().unwrap();
                    let paths = match lists.len() {
                        1 => lists[0].clone(),
                        _ => lists.pop().unwrap(),
                    };
                    let files = paths
                        .into_iter()
                        .map(|path| v1::DiffFileEntry {
                            path,
                            status: "M".into(),
                            additions: 1,
                            deletions: 1,
                            ..Default::default()
                        })
                        .collect::<Vec<_>>();
                    let total = files.len() as u32;
                    Some(response::Result::DiffSummary(v1::DiffSummary {
                        files,
                        total,
                        ..Default::default()
                    }))
                }
                Method::GitDiffFile(f) => Some(response::Result::DiffPatch(file_patch(&f.path))),
                _ => None,
            }));
        });
        let t = tab(cx, &d);
        settled(cx, &t, 3);
        t.update(cx, |t, _| {
            t.current_file = 2;
            t.top_file = 2;
            t.current = Some(0);
        });
        git_changed(cx, &d, "lab");
        settled(cx, &t, 2);
        assert_eq!(
            t.read_with(cx, |t, _| (t.current_file, t.top_file, t.current)),
            (1, 1, Some(0))
        );
        // Fichier courant f001 (rang 0) ; relu sans lui : plus de bloc courant.
        lists.lock().unwrap()[0] = vec![name(2)];
        t.update(cx, |t, _| {
            t.current_file = 0;
            t.top_file = 1;
            t.current = Some(0);
        });
        git_changed(cx, &d, "lab");
        settled(cx, &t, 1);
        assert_eq!(t.read_with(cx, |t, _| (t.top_file, t.current)), (0, None));
    }

    /// Relecture : le bloc courant est retrouvé par son en-tête dans le patch relu (un bloc
    /// au-dessus indexé : il passe du rang 1 au rang 0), sinon plus de bloc courant ; jamais le bloc
    /// de même rang d'un autre en-tête.
    #[gpui::test]
    fn reload_remaps_current_hunk(cx: &mut TestAppContext) {
        let one = |header: &str, h: v1::HunkInfo| {
            let path = name(0);
            let text = format!(
                "diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n{header}\n x\n+y\n"
            );
            response::Result::DiffPatch(v1::DiffPatch {
                path,
                body: Some(v1::diff_patch::Body::Text(text)),
                hunks: vec![h],
                ..file_patch(&name(0))
            })
        };
        let h = |old_start, new_start| v1::HunkInfo {
            old_start,
            old_lines: 1,
            new_start,
            new_lines: 2,
            line: 4,
        };
        let d = combined_fake(
            cx,
            1,
            |_| {},
            move |_, times| match times {
                1 => None,
                2 => Some(one("@@ -10,1 +10,2 @@", h(10, 10))),
                _ => Some(one("@@ -12,1 +12,2 @@", h(12, 12))),
            },
        );
        let t = tab(cx, &d);
        settled(cx, &t, 1);
        t.update(cx, |t, _| {
            t.current_file = 0;
            t.current = Some(1);
        });
        git_changed(cx, &d, "lab");
        until(cx, "relu", |_| reads(&d.fake).len() == 2);
        settled(cx, &t, 1);
        assert_eq!(t.read_with(cx, |t, _| t.current), Some(0));
        git_changed(cx, &d, "lab");
        until(cx, "relu", |_| reads(&d.fake).len() == 3);
        settled(cx, &t, 1);
        assert_eq!(t.read_with(cx, |t, _| t.current), None);
    }

    /// Un fichier de plus chargé dans le combiné : seul son bloc neuf passe par tree-sitter, pas
    /// ceux des fichiers déjà colorés (que `set_files` du kit a pourtant jetés).
    #[gpui::test]
    fn new_batch_highlights_only_new_file(cx: &mut TestAppContext) {
        use std::sync::atomic::Ordering;
        let d = combined_fake(
            cx,
            7,
            |_| {},
            |path, _| {
                let mut p = file_patch(path);
                if let Some(v1::diff_patch::Body::Text(t)) = &mut p.body {
                    *t = t.replace("+y", &format!("+{path}"));
                }
                Some(response::Result::DiffPatch(p))
            },
        );
        let t = tab(cx, &d);
        settled(cx, &t, 6);
        painted(cx, &d);
        let misses = |cx: &mut TestAppContext| {
            cx.run_until_parked();
            t.read_with(cx, |t, _| t.syntax.misses.load(Ordering::Relaxed))
        };
        let before = misses(cx);
        assert!(before > 0);
        t.update(cx, |t, cx| t.request_file(6, cx));
        settled(cx, &t, 7);
        painted(cx, &d);
        assert_eq!(misses(cx), before + 1);
    }

    /// Liste des fichiers : lignes de 26 px, 52 px au zoom 2.
    #[gpui::test]
    fn file_list_scales_with_zoom(cx: &mut TestAppContext) {
        let d = combined_fake(cx, 3, |_| {}, |_, _| None);
        let t = tab(cx, &d);
        settled(cx, &t, 3);
        click(cx, &d, "diff-files-v-1");
        let height = |cx: &mut TestAppContext| {
            painted(cx, &d)
                .debug_bounds("diff-file-0-v-1")
                .expect("ligne de la liste")
                .size
                .height
        };
        assert_eq!(height(cx), px(FILE_ROW_HEIGHT));
        cx.update(|cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        assert_eq!(height(cx), px(2. * FILE_ROW_HEIGHT));
    }

    /// `truncated` : bandeau « 5 000 premiers fichiers sur 6 210 ».
    #[gpui::test]
    fn truncated_list_banner(cx: &mut TestAppContext) {
        let d = combined_fake(
            cx,
            3,
            |s| {
                s.truncated = true;
                s.total = 6_210;
            },
            |_, _| None,
        );
        let t = tab(cx, &d);
        settled(cx, &t, 3);
        let banners = t.read_with(cx, |t, _| t.banners());
        assert_eq!(banners, ["3 premiers fichiers sur 6 210"]);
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
