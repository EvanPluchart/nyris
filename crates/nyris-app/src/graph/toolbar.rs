//! Barre d'outils du graphe (spec J5 §5.10) : recherche (⌘F, Entrée, Maj-Entrée, `-S`), filtres
//! (branches, auteurs, distants, tags, premier parent, ordre par date), compte des commits, et les
//! bandeaux de fraîcheur (graphe lent, commit-graph absent, flux en échec, filtre d'auteur).

use std::time::Duration;

use gpui::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement,
    ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled, Subscription, Task,
    Window, actions, div, prelude::FluentBuilder as _,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};

use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex};
use nyris_protocol::v1;
use nyris_runtime::client::ClientError;
use nyris_ui::zoom::scaled;
use serde_json::Value;

use super::{GraphView, NOT_GIT, hex};
use crate::source_control::{error_text, ref_kind, ref_op, toast};
use crate::terminal::hyperlink::display;

actions!(
    graph,
    [
        /// Rechercher dans le graphe : le champ de la barre prend le focus.
        GraphFind
    ]
);

/// Hauteur de la barre à 100 %.
pub(crate) const TOOLBAR_H: f32 = 32.;
/// Largeur du champ de recherche à 100 %.
const SEARCH_W: f32 = 200.;
/// Pause sans frappe avant de proposer des auteurs.
pub(crate) const AUTHORS_DEBOUNCE: Duration = Duration::from_millis(200);
/// Branches listées au plus dans « Branches ▾ ».
// ponytail: liste bornée, sans filtre de saisie ; un sélecteur filtrable si 200 ne suffisent pas.
const BRANCHES_MAX: usize = 200;

/// Recherches `SHA` qui retrouvent, après un échange de génération (ou de filtre), la ligne du haut
/// (`top`) puis la ligne choisie (`selected`) ; `graph_id` à poser par l'appelant.
pub(crate) fn anchor_after_swap(
    top: Option<&[u8]>,
    selected: Option<&[u8]>,
) -> Vec<v1::GitGraphSearch> {
    [top, selected]
        .into_iter()
        .flatten()
        .map(|sha| v1::GitGraphSearch {
            graph_id: String::new(),
            query: hex(sha),
            kind: v1::GraphSearchKind::Sha as i32,
        })
        .collect()
}

/// « 153 293 » : milliers séparés par une espace.
pub(crate) fn grouped(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// « 153 293 commits », suivi de « … » tant que le flux n'est pas fini.
pub(crate) fn commit_count(info: &v1::GraphInfo) -> String {
    let unit = if info.ready == 1 { "commit" } else { "commits" };
    let more = if info.complete { "" } else { "…" };
    format!("{} {unit}{more}", grouped(info.ready))
}

/// Compte d'une barre étroite : le nombre seul (« 12 345… »), le texte entier en infobulle.
pub(crate) fn short_count(info: &v1::GraphInfo) -> String {
    let more = if info.complete { "" } else { "…" };
    format!("{}{more}", grouped(info.ready))
}

/// Bascule d'un filtre : identifiant (et sélecteur), libellé, état, réglage.
type Toggle = (
    &'static str,
    String,
    String,
    bool,
    fn(&mut v1::GraphFilter, bool),
);

/// Largeur de vue (px à 100 %) sous laquelle le compte se raccourcit, puis celle sous laquelle les
/// bascules passent dans « ⋯ » : la barre entière en demande environ 960, sans compte 900.
// ponytail: seuils fixes, marge pour les libellés qui varient (nombres, recherche) ; mesurer la
// largeur des commandes si une langue ou une police les dépasse.
const FULL_W: f32 = 1080.;
const FOLD_W: f32 = 1000.;

/// « Graphe lent : 28 228 références » : les pointes cochées, comme le démon les compte.
pub(crate) fn slow_text(info: &v1::GraphInfo, filter: &v1::GraphFilter) -> String {
    let checked = |on: bool, n: u32| if on { n } else { 0 };
    let tips = checked(filter.remotes, info.remote_refs) + checked(filter.tags, info.tags);
    format!("Graphe lent : {} références", grouped(tips))
}

/// Ce que le graphe ne montre pas en entier : « Historique tronqué », « N commits illisibles ignorés ».
pub(crate) fn partial_note(info: &v1::GraphInfo) -> Option<String> {
    let skipped = match info.skipped {
        0 => None,
        1 => Some("1 commit illisible ignoré".to_owned()),
        n => Some(format!("{} commits illisibles ignorés", grouped(n))),
    };
    let parts: Vec<String> = info
        .truncated
        .then(|| "Historique tronqué".to_owned())
        .into_iter()
        .chain(skipped)
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

pub(crate) const FLAT_NOTICE: &str = "Filtré par auteur : liste sans couloirs";
pub(crate) const READING: &str = "Lecture de l'historique…";

/// « Accélérer le graphe » de l'espace `space` : `git commit-graph write` (opération du démon).
pub(crate) fn accelerate(space: &str, cx: &mut App) {
    if space.is_empty() {
        return toast(
            gpui_kit::component::notification::Notification::info(NOT_GIT),
            NOT_GIT,
            cx,
        );
    }
    ref_op(space, ref_kind(v1::GitRefKind::CommitGraphWrite), cx);
}

/// Requête, graphe et génération des correspondances gardées.
type SearchKey = (String, String, u64);

/// État de la barre, tenu par la vue.
pub(crate) struct Bar {
    pub(crate) input: Entity<InputState>,
    key: Option<SearchKey>,
    pub(crate) matches: Vec<u32>,
    truncated: bool,
    pub(crate) at: Option<usize>,
    /// Recherche dans le code en vol (son numéro).
    code: Option<u64>,
    code_seq: u64,
    pub(crate) authors_open: bool,
    pub(crate) author_input: Entity<InputState>,
    /// Auteurs proposés (bruts : la valeur du filtre ; échappés à l'affichage).
    pub(crate) proposals: Vec<String>,
    author_debounce: Task<()>,
    _subs: Vec<Subscription>,
}

impl Bar {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<GraphView>) -> Self {
        let hint = if cfg!(target_os = "macos") {
            "Rechercher ⌘F"
        } else {
            "Rechercher Ctrl+F"
        };
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let author_input = cx.new(|cx| InputState::new(window, cx).placeholder("Auteur…"));
        let subs = vec![
            cx.subscribe_in(&input, window, |v, input, e, _, cx| match e {
                InputEvent::PressEnter { shift, .. } => v.find(!shift, cx),
                InputEvent::Change => {
                    let q = input.read(cx).value();
                    if v.bar.key.as_ref().is_some_and(|k| k.0 != q.as_ref()) {
                        v.bar.forget();
                        cx.notify();
                    }
                }
                _ => {}
            }),
            cx.subscribe_in(&author_input, window, |v, _, e, window, cx| match e {
                InputEvent::Change => {
                    v.bar.author_debounce = cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(AUTHORS_DEBOUNCE).await;
                        this.update(cx, |v, cx| v.suggest_authors(cx)).ok();
                    });
                }
                InputEvent::PressEnter { .. } => {
                    if let Some(a) = v.bar.proposals.first().cloned() {
                        v.add_author(a, window, cx);
                    }
                }
                _ => {}
            }),
        ];
        Bar {
            input,
            key: None,
            matches: Vec::new(),
            truncated: false,
            at: None,
            code: None,
            code_seq: 0,
            authors_open: false,
            author_input,
            proposals: Vec::new(),
            author_debounce: Task::ready(()),
            _subs: subs,
        }
    }

    /// Correspondances oubliées (requête changée, autre génération ou autre filtre).
    pub(crate) fn forget(&mut self) {
        self.key = None;
        self.matches.clear();
        self.truncated = false;
        self.at = None;
    }

    /// « 3 / 12 », « Aucun résultat », ou rien.
    pub(crate) fn count(&self) -> Option<String> {
        let more = if self.truncated { "+" } else { "" };
        match self.at {
            Some(at) => Some(format!("{} / {}{more}", at + 1, self.matches.len())),
            None if self.key.is_some() => Some("Aucun résultat".into()),
            None => None,
        }
    }
}

impl GraphView {
    /// Entrée (`forward`) ou Maj-Entrée dans le champ : correspondance suivante ou précédente ; la
    /// recherche est (re)lancée si la requête, le graphe ou la génération ont changé.
    pub(crate) fn find(&mut self, forward: bool, cx: &mut Context<Self>) {
        let query = self.bar.input.read(cx).value().to_string();
        let Some(info) = &self.info else {
            return;
        };
        if query.is_empty() {
            self.bar.forget();
            return cx.notify();
        }
        let key = (query.clone(), info.graph_id.clone(), info.generation);
        if self.bar.key.as_ref() == Some(&key) {
            return self.step_match(forward, cx);
        }
        self.search(v1::GraphSearchKind::Text, query, forward, cx);
    }

    /// « Chercher dans le code (-S) » : `log -S` sur la requête du champ ; « Annuler » l'arrête.
    pub(crate) fn code_search(&mut self, cx: &mut Context<Self>) {
        let query = self.bar.input.read(cx).value().to_string();
        if !query.is_empty() {
            self.search(v1::GraphSearchKind::Code, query, true, cx);
        }
    }

    /// « Annuler » : une recherche `CODE` à requête vide arrête celle en vol.
    pub(crate) fn cancel_code_search(&mut self, cx: &mut Context<Self>) {
        self.bar.code = None;
        self.search(v1::GraphSearchKind::Code, String::new(), true, cx);
    }

    fn search(
        &mut self,
        kind: v1::GraphSearchKind,
        query: String,
        forward: bool,
        cx: &mut Context<Self>,
    ) {
        let (Some(info), Some(conn)) = (&self.info, self.doc.read(cx).conn.clone()) else {
            return;
        };
        let req = v1::GitGraphSearch {
            graph_id: info.graph_id.clone(),
            query: query.clone(),
            kind: kind as i32,
        };
        let code = (kind == v1::GraphSearchKind::Code && !query.is_empty()).then(|| {
            self.bar.code_seq += 1;
            self.bar.code = Some(self.bar.code_seq);
            self.bar.code_seq
        });
        let task = crate::sidebar::call(cx, async move { conn.git_graph_search(req).await });
        cx.spawn(async move |this, cx| {
            let got = task.await;
            this.update(cx, |v, cx| v.found(query, code, forward, got, cx))
                .ok();
        })
        .detach();
        cx.notify();
    }

    fn found(
        &mut self,
        query: String,
        code: Option<u64>,
        forward: bool,
        got: Result<v1::GraphMatches, ClientError>,
        cx: &mut Context<Self>,
    ) {
        if let Some(seq) = code {
            if self.bar.code != Some(seq) {
                // Annulée ou remplacée : sa réponse ne compte plus.
                return;
            }
            self.bar.code = None;
        }
        if query.is_empty() {
            return cx.notify();
        }
        let m = match got {
            Ok(m) => m,
            Err(ClientError::Daemon(e)) if e.code == "cancelled" => return cx.notify(),
            // Graphe expiré chez le démon (bail, démon relancé) : rouvert sans bruit, comme une page.
            Err(ClientError::Daemon(e)) if e.code == "not_found" => return self.open(cx),
            Err(e) => {
                let text = error_text(&e);
                toast(
                    gpui_kit::component::notification::Notification::warning(text.clone()),
                    &text,
                    cx,
                );
                return cx.notify();
            }
        };
        let Some(info) = &self.info else {
            return;
        };
        if m.graph_id != info.graph_id || m.generation != info.generation {
            return cx.notify();
        }
        self.bar.key = Some((query, m.graph_id, m.generation));
        self.bar.matches = m.rows;
        self.bar.truncated = m.truncated;
        self.bar.at = None;
        self.step_match(forward, cx);
    }

    /// Correspondance suivante (ou précédente), choisie et centrée.
    fn step_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        let len = self.bar.matches.len();
        if len == 0 {
            return cx.notify();
        }
        let at = match (self.bar.at, forward) {
            (None, true) => 0,
            (None, false) => len - 1,
            (Some(i), true) => (i + 1) % len,
            (Some(i), false) => (i + len - 1) % len,
        };
        self.bar.at = Some(at);
        let ix = self.bar.matches[at] as usize;
        self.choose(ix, cx);
        self.scroll
            .scroll_to_item_strict(ix, ScrollStrategy::Center);
    }

    /// Après un échange de génération ou de graphe : la ligne du haut et la ligne choisie retrouvées
    /// par leur sha ; un sha disparu ramène en haut (et ne choisit rien).
    pub(crate) fn anchor(&mut self, cx: &mut Context<Self>) {
        let (Some(info), Some(conn)) = (&self.info, self.doc.read(cx).conn.clone()) else {
            return;
        };
        let (top, selected) = (self.top.clone(), self.selected.clone());
        for mut req in anchor_after_swap(top.as_deref(), selected.as_deref()) {
            req.graph_id = info.graph_id.clone();
            let is_top = top.as_deref().map(hex).as_ref() == Some(&req.query);
            let is_sel = selected.as_deref().map(hex).as_ref() == Some(&req.query);
            let conn = conn.clone();
            let task = crate::sidebar::call(cx, async move { conn.git_graph_search(req).await });
            cx.spawn(async move |this, cx| {
                let got = task.await;
                this.update(cx, |v, cx| v.anchored(got, is_top, is_sel, cx))
                    .ok();
            })
            .detach();
        }
    }

    fn anchored(
        &mut self,
        got: Result<v1::GraphMatches, ClientError>,
        is_top: bool,
        is_sel: bool,
        cx: &mut Context<Self>,
    ) {
        let (Ok(m), Some(info)) = (got, &self.info) else {
            return;
        };
        if m.graph_id != info.graph_id || m.generation != info.generation {
            return;
        }
        let ix = m.rows.first().map(|&i| i as usize);
        if is_top {
            (self.scroll).scroll_to_item_strict(ix.unwrap_or(0), ScrollStrategy::Top);
        }
        if is_sel {
            match ix {
                Some(ix) => {
                    self.choose(ix, cx);
                    if !is_top && self.top.is_none() {
                        self.scroll
                            .scroll_to_item_strict(ix, ScrollStrategy::Center);
                    }
                }
                None => {
                    self.cursor = None;
                    self.selected = None;
                    self.write_selected(cx);
                    self.follow_detail(cx);
                }
            }
        }
        cx.notify();
    }

    /// Filtre changé par `edit` : écrit dans la feuille, graphe rouvert (l'ancien expire par son
    /// bail), lignes retrouvées par sha à l'arrivée du nouveau.
    pub(crate) fn set_filter(
        &mut self,
        edit: impl FnOnce(&mut v1::GraphFilter),
        cx: &mut Context<Self>,
    ) {
        edit(&mut self.filter);
        self.bar.forget();
        let (leaf, json) = (self.leaf.clone(), filter_json(&self.filter));
        self.doc.update(cx, |sd, cx| {
            sd.update(cx, |d| {
                let Some(tab) = d.tab_of(&leaf).map(str::to_owned) else {
                    return false;
                };
                let Some(t) = d.tab_mut(&tab) else {
                    return false;
                };
                let Some(mut extra) = t.tree.view_extra(&leaf).cloned() else {
                    return false;
                };
                extra.insert("filter".into(), json);
                t.tree.set_view_extra(&leaf, extra)
            });
        });
        self.open(cx);
        cx.notify();
    }

    pub(super) fn suggest_authors(&mut self, cx: &mut Context<Self>) {
        let query = self.bar.author_input.read(cx).value().to_string();
        let (Some(info), Some(conn)) = (&self.info, self.doc.read(cx).conn.clone()) else {
            return;
        };
        if query.is_empty() {
            self.bar.proposals.clear();
            return cx.notify();
        }
        let mut req = v1::GitGraphSearch {
            graph_id: info.graph_id.clone(),
            query,
            kind: v1::GraphSearchKind::Authors as i32,
        };
        // Un auteur choisi : ce graphe-ci n'a que ses commits. Cherché dans le graphe du même filtre sans
        // auteur (ouverture idempotente, flux partagé ; d'ordinaire encore vivant).
        let unfiltered = (!self.filter.authors.is_empty()).then(|| v1::GitGraphOpen {
            workspace_id: self.space.clone(),
            filter: Some(v1::GraphFilter {
                authors: Vec::new(),
                ..self.filter.clone()
            }),
        });
        let task = crate::sidebar::call(cx, async move {
            if let Some(open) = unfiltered {
                req.graph_id = conn.git_graph_open(open).await?.graph_id;
            }
            conn.git_graph_search(req).await
        });
        cx.spawn(async move |this, cx| {
            let got = task.await;
            this.update(cx, |v, cx| {
                if let Ok(m) = got {
                    let chosen = &v.filter.authors;
                    v.bar.proposals = m
                        .authors
                        .into_iter()
                        .filter(|a| !chosen.contains(a))
                        .collect();
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn add_author(&mut self, author: String, window: &mut Window, cx: &mut Context<Self>) {
        self.bar.proposals.retain(|a| *a != author);
        (self.bar.author_input).update(cx, |s, cx| s.set_value("", window, cx));
        self.set_filter(|f| f.authors.push(author), cx);
    }

    /// La barre : champ, compte des correspondances, `-S`, filtres, compte des commits.
    pub(crate) fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let f = self.filter.clone();
        let info = self.info.as_ref();
        let branches = self.branches_button(cx);
        // Bascules plutôt que `Checkbox` : une case cochée se peint en `primary`, l'ambre réservé
        // (focus, non-lu, setup, ligne de dépôt) ; une bascule choisie reste neutre.
        let width = self.detail.area.width;
        // Avant la première mesure : la barre entière.
        let measured = width > gpui::px(0.);
        let short = measured && width < scaled(FULL_W, cx);
        let fold = measured && width < scaled(FOLD_W, cx);
        let check = |(id, label, spoken, on, set): Toggle| {
            Button::new(id)
                .label(label)
                .accessibility_label(spoken)
                .xsmall()
                .ghost()
                .selected(on)
                .toggled(on)
                .debug_selector(move || id.into())
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.set_filter(|f| set(f, !on), cx);
                }))
        };
        let remotes = info.map_or(0, |i| i.remote_refs);
        let tags = info.map_or(0, |i| i.tags);
        let code_button = match self.bar.code {
            Some(_) => Button::new("graph-code-cancel")
                .label("Annuler")
                .accessibility_label("Annuler la recherche dans le code")
                .debug_selector(|| "graph-code-cancel".into())
                .on_click(cx.listener(|v, _, _, cx| v.cancel_code_search(cx))),
            None => Button::new("graph-code-search")
                .label("Chercher dans le code (-S)")
                .accessibility_label("Chercher dans le code")
                .debug_selector(|| "graph-code-search".into())
                .on_click(cx.listener(|v, _, _, cx| v.code_search(cx))),
        };
        let toggles: [Toggle; 4] = [
            (
                "graph-remotes",
                format!("Distants ({})", grouped(remotes)),
                format!("Montrer les branches distantes ({})", grouped(remotes)),
                f.remotes,
                |f, on| f.remotes = on,
            ),
            (
                "graph-tags",
                format!("Tags ({})", grouped(tags)),
                format!("Montrer les tags ({})", grouped(tags)),
                f.tags,
                |f, on| f.tags = on,
            ),
            (
                "graph-first-parent",
                "Premier parent".into(),
                "Premier parent seulement".into(),
                f.first_parent,
                |f, on| f.first_parent = on,
            ),
            (
                "graph-date-order",
                "Date".into(),
                "Trier par date".into(),
                f.date_order,
                |f, on| f.date_order = on,
            ),
        ];
        let more = fold.then(|| {
            let weak = cx.entity().downgrade();
            let items = toggles.clone();
            Button::new("graph-more")
                .label("⋯")
                .accessibility_label("Autres filtres")
                .xsmall()
                .ghost()
                .debug_selector(|| "graph-more".into())
                .dropdown_menu(move |mut menu, _, _| {
                    // Dans le menu, la place ne manque plus : le libellé entier.
                    for (_, _, spoken, on, set) in &items {
                        let (weak, on, set) = (weak.clone(), *on, *set);
                        menu = menu.item(PopupMenuItem::new(spoken.clone()).checked(on).on_click(
                            move |_, _, cx| {
                                weak.update(cx, |v, cx| v.set_filter(|f| set(f, !on), cx))
                                    .ok();
                            },
                        ));
                    }
                    menu
                })
        });
        let inline = (!fold).then(|| toggles.into_iter().map(check));
        // Commandes à gauche, coupées s'il le faut ; « ⋯ » et le compte à droite, jamais.
        let controls = h_flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .gap(scaled(8., cx))
            .child(
                div().flex_none().w(scaled(SEARCH_W, cx)).child(
                    Input::new(&self.bar.input)
                        .xsmall()
                        .aria_label("Rechercher"),
                ),
            )
            .children(self.bar.count().map(|c| {
                div()
                    .flex_none()
                    .debug_selector(|| "graph-search-count".into())
                    .text_color(muted)
                    .child(c)
            }))
            .child(code_button.xsmall().ghost())
            .child(branches)
            .child(
                Button::new("graph-authors")
                    .label(match f.authors.len() {
                        0 => "Auteurs ▾".to_owned(),
                        n => format!("Auteurs ({n}) ▾"),
                    })
                    .accessibility_label(match f.authors.len() {
                        0 => "Filtrer par auteur".to_owned(),
                        n => format!("Filtrer par auteur ({n} choisis)"),
                    })
                    .xsmall()
                    .ghost()
                    .debug_selector(|| "graph-authors".into())
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.bar.authors_open = !v.bar.authors_open;
                        cx.notify();
                    })),
            )
            .children(inline.into_iter().flatten());
        h_flex()
            .id("graph-toolbar")
            .debug_selector(|| "graph-toolbar".into())
            .flex_none()
            .h(scaled(TOOLBAR_H, cx))
            .w_full()
            .overflow_hidden()
            .px(scaled(8., cx))
            .gap(scaled(8., cx))
            .border_b_1()
            .border_color(border)
            .text_xs()
            .on_action(cx.listener(|v, _: &Escape, window, cx| window.focus(&v.focus, cx)))
            .child(controls)
            .children(more.map(|m| div().flex_none().child(m)))
            .children(info.map(|i| {
                let full: SharedString = commit_count(i).into();
                div()
                    .id("graph-count")
                    .flex_none()
                    .debug_selector(|| "graph-count".into())
                    .text_color(muted)
                    .child(if short {
                        short_count(i)
                    } else {
                        full.to_string()
                    })
                    .when(short, |c| {
                        c.tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
                    })
            }))
    }

    /// « Branches ▾ » : références locales et distantes du graphe, à cocher (plusieurs).
    fn branches_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let chosen = self.filter.branches.clone();
        let mut names: Vec<(String, String)> = Vec::new();
        for r in self.info.iter().flat_map(|i| &i.refs) {
            let kind = r.kind();
            if matches!(kind, v1::GraphRefKind::Local | v1::GraphRefKind::Remote)
                && !names.iter().any(|(n, _)| *n == r.name)
            {
                let label = if r.label.is_empty() {
                    &r.name
                } else {
                    &r.label
                };
                names.push((r.name.clone(), display(label)));
            }
        }
        for name in &chosen {
            if !names.iter().any(|(n, _)| n == name) {
                names.push((name.clone(), display(name)));
            }
        }
        names.truncate(BRANCHES_MAX);
        let weak = cx.entity().downgrade();
        let label = match chosen.len() {
            0 => "Branches ▾".to_owned(),
            n => format!("Branches ({n}) ▾"),
        };
        let spoken = match chosen.len() {
            0 => "Filtrer par branche".to_owned(),
            n => format!("Filtrer par branche ({n} choisies)"),
        };
        Button::new("graph-branches")
            .label(label)
            .accessibility_label(spoken)
            .xsmall()
            .ghost()
            .debug_selector(|| "graph-branches".into())
            .dropdown_menu(move |menu, _, cx| {
                let all = weak.clone();
                let mut menu = menu.scrollable(true).max_h(scaled(400., cx)).item(
                    PopupMenuItem::new("Toutes les branches")
                        .checked(chosen.is_empty())
                        .on_click(move |_, _, cx| {
                            all.update(cx, |v, cx| v.set_filter(|f| f.branches.clear(), cx))
                                .ok();
                        }),
                );
                for (name, label) in &names {
                    let (weak, name) = (weak.clone(), name.clone());
                    let on = chosen.contains(&name);
                    menu = menu.item(PopupMenuItem::new(label.clone()).checked(on).on_click(
                        move |_, _, cx| {
                            let name = name.clone();
                            weak.update(cx, |v, cx| {
                                v.set_filter(
                                    |f| match f.branches.iter().position(|b| *b == name) {
                                        Some(i) => {
                                            f.branches.remove(i);
                                        }
                                        None => f.branches.push(name),
                                    },
                                    cx,
                                )
                            })
                            .ok();
                        },
                    ));
                }
                menu
            })
    }

    /// Ligne des auteurs (ouverte par « Auteurs ▾ ») : saisie, propositions, auteurs du filtre.
    pub(crate) fn render_authors(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !self.bar.authors_open {
            return None;
        }
        let chip =
            |id: (&'static str, usize), text: String| Button::new(id).label(text).xsmall().ghost();
        Some(
            h_flex()
                .flex_none()
                .h(scaled(TOOLBAR_H, cx))
                .w_full()
                .overflow_hidden()
                .px(scaled(8., cx))
                .gap(scaled(8., cx))
                .border_b_1()
                .border_color(cx.theme().border)
                .text_xs()
                .child(
                    div().flex_none().w(scaled(SEARCH_W, cx)).child(
                        Input::new(&self.bar.author_input)
                            .xsmall()
                            .aria_label("Auteur"),
                    ),
                )
                .children(self.bar.proposals.iter().enumerate().map(|(i, a)| {
                    let a = a.clone();
                    chip(("graph-author-proposal", i), format!("+ {}", display(&a))).on_click(
                        cx.listener(move |v, _, window, cx| v.add_author(a.clone(), window, cx)),
                    )
                }))
                .children(self.filter.authors.iter().enumerate().map(|(i, a)| {
                    let a = a.clone();
                    chip(("graph-author-chosen", i), format!("× {}", display(&a))).on_click(
                        cx.listener(move |v, _, _, cx| {
                            let a = a.clone();
                            v.set_filter(|f| f.authors.retain(|x| *x != a), cx);
                        }),
                    )
                })),
        )
    }

    /// Bandeaux sous la barre : filtre d'auteur, graphe lent, commit-graph absent, historique partiel,
    /// flux en échec.
    pub(crate) fn render_banners(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let Some(info) = &self.info else {
            return Vec::new();
        };
        let theme = cx.theme();
        let (fg, muted, bg) = (theme.foreground, theme.muted_foreground, theme.secondary);
        let line = |id: &'static str, cx: &mut Context<Self>| {
            h_flex()
                .debug_selector(move || id.into())
                .flex_none()
                .w_full()
                .min_h(scaled(TOOLBAR_H, cx))
                .px(scaled(8., cx))
                .gap(scaled(8., cx))
                .bg(bg)
                .text_xs()
                .text_color(fg)
        };
        let mut out = Vec::new();
        if !self.filter.authors.is_empty() {
            out.push(
                line("graph-flat-notice", cx)
                    .child(FLAT_NOTICE)
                    .into_any_element(),
            );
        }
        if info.slow {
            let text = slow_text(info, &self.filter);
            out.push(line("graph-slow", cx).child(text).into_any_element());
        }
        if !info.commit_graph && !info.complete {
            let space = self.space.clone();
            out.push(
                line("graph-reading", cx)
                    .child(
                        div().flex_none().w(scaled(120., cx)).child(
                            Progress::new("graph-progress")
                                .loading(true)
                                .color(muted)
                                .accessibility_label(READING),
                        ),
                    )
                    .child(READING)
                    .child(
                        Button::new("graph-accelerate")
                            .label("Accélérer le graphe")
                            .xsmall()
                            .debug_selector(|| "graph-accelerate".into())
                            .on_click(move |_, _, cx| accelerate(&space, cx)),
                    )
                    .into_any_element(),
            );
        }
        // Une ligne à part, discrète : la barre est trop pleine pour qu'elle y tienne.
        if let Some(note) = partial_note(info) {
            out.push(
                line("graph-partial", cx)
                    .text_color(muted)
                    .child(note)
                    .into_any_element(),
            );
        }
        if let Some(text) = &self.reopen_error {
            out.push(
                line("graph-reopen-error", cx)
                    .child(text.clone())
                    .child(
                        Button::new("graph-reopen-retry")
                            .label("Réessayer")
                            .xsmall()
                            .debug_selector(|| "graph-reopen-retry".into())
                            .on_click(cx.listener(|v, _, _, cx| v.reopen_now(cx))),
                    )
                    .into_any_element(),
            );
        }
        if let (Some(e), true) = (&info.error, info.ready > 0) {
            let text = error_text(&ClientError::Daemon(e.clone()));
            out.push(
                line("graph-error", cx)
                    .child(text)
                    .child(
                        Button::new("graph-error-retry")
                            .label("Réessayer")
                            .xsmall()
                            .debug_selector(|| "graph-error-retry".into())
                            .on_click(cx.listener(|v, _, _, cx| v.open(cx))),
                    )
                    .into_any_element(),
            );
        }
        out
    }
}

/// Le filtre tel qu'écrit dans la feuille (`filter`).
fn filter_json(f: &v1::GraphFilter) -> Value {
    serde_json::json!({
        "remotes": f.remotes,
        "tags": f.tags,
        "first_parent": f.first_parent,
        "date_order": f.date_order,
        "branches": f.branches,
        "authors": f.authors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Haut et sélection : deux recherches `SHA` (haut d'abord) ; aucun : aucune.
    #[test]
    fn anchor_requests() {
        let reqs = anchor_after_swap(Some(&[0xab, 0x01]), Some(&[0xcd]));
        let got: Vec<(String, i32)> = reqs.into_iter().map(|r| (r.query, r.kind)).collect();
        let sha = v1::GraphSearchKind::Sha as i32;
        assert_eq!(got, [("ab01".to_owned(), sha), ("cd".to_owned(), sha)]);
        assert!(anchor_after_swap(None, None).is_empty());
        assert_eq!(anchor_after_swap(None, Some(&[1])).len(), 1);
    }

    #[test]
    fn partial_note_in_french() {
        let mut info = v1::GraphInfo::default();
        assert_eq!(partial_note(&info), None);
        info.truncated = true;
        assert_eq!(partial_note(&info).as_deref(), Some("Historique tronqué"));
        info.skipped = 1;
        assert_eq!(
            partial_note(&info).as_deref(),
            Some("Historique tronqué · 1 commit illisible ignoré")
        );
        info.truncated = false;
        info.skipped = 1_234;
        assert_eq!(
            partial_note(&info).as_deref(),
            Some("1 234 commits illisibles ignorés")
        );
    }

    #[test]
    fn counts_in_french() {
        assert_eq!(grouped(153_293), "153 293");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1_000_000), "1 000 000");
        let mut info = v1::GraphInfo {
            ready: 153_293,
            ..Default::default()
        };
        assert_eq!(commit_count(&info), "153 293 commits…");
        info.complete = true;
        assert_eq!(commit_count(&info), "153 293 commits");
        info.ready = 1;
        assert_eq!(commit_count(&info), "1 commit");
    }
}
