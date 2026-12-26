//! Liste des fichiers du panneau : sections, arbre ou liste, une ligne de `scaled(26)` par entrée
//! dans un `uniform_list` (seules les lignes visibles sont construites), au clavier dans le contexte
//! `SourceControlList`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use gpui::{
    Action, App, Context, ElementId, Entity, Hsla, MouseButton, Role, ScrollStrategy, WeakEntity,
    Window, actions, div, prelude::*, uniform_list,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem, ShowContextMenu};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex};
use nyris_protocol::v1;
use nyris_ui::zoom::scaled;

use crate::terminal::hyperlink::display;

use super::model::{Row, Section, Sections, TreeRow, View, a11y_label, sections, status_letter};
use super::{ScPanel, discard, stage, take};

/// Hauteur d'une ligne, à 100 %.
pub(crate) const ROW: f32 = 26.;
/// Retrait par niveau de l'arbre, à 100 %.
const INDENT: f32 = 12.;
/// Lignes sautées par page.
const PAGE: usize = 10;

actions!(
    source_control,
    [
        ToggleStage,
        OpenEntry,
        OpenInSystemEditor,
        DiscardEntry,
        SelectNext,
        SelectPrev,
        SelectPageDown,
        SelectPageUp,
        SelectFirst,
        SelectLast,
        OpenEntryMenu
    ]
);

/// Une ligne de la liste.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Line {
    /// En-tête de section, avec son compte.
    Header { section: Section, count: usize },
    Folder {
        section: Section,
        path: String,
        label: String,
        depth: usize,
        collapsed: bool,
    },
    File {
        row: Row,
        label: String,
        depth: usize,
    },
}

impl Line {
    pub(crate) fn key(&self) -> String {
        match self {
            Line::Header { section, .. } => section.id().to_owned(),
            Line::Folder { section, path, .. } => format!("{}:{path}/", section.id()),
            Line::File { row, .. } => row.key(),
        }
    }

    fn section(&self) -> Section {
        match self {
            Line::Header { section, .. } | Line::Folder { section, .. } => *section,
            Line::File { row, .. } => row.section,
        }
    }

    /// Chemins visés par un geste sur la ligne : la section, le dossier ou le fichier.
    fn paths(&self, all: &Sections) -> Vec<String> {
        let rows = all.get(self.section());
        match self {
            Line::Header { .. } => rows.iter().map(|r| r.entry.path.clone()).collect(),
            Line::Folder { path, .. } => {
                let prefix = format!("{path}/");
                rows.iter()
                    .filter(|r| r.entry.path.starts_with(&prefix))
                    .map(|r| r.entry.path.clone())
                    .collect()
            }
            Line::File { row, .. } => vec![row.entry.path.clone()],
        }
    }
}

/// Clé d'un dossier replié.
fn folder_key(section: Section, path: &str) -> String {
    format!("{}:{path}", section.id())
}

/// Lignes du panneau : chaque section non vide, son en-tête puis ses fichiers (arbre ou liste).
pub(crate) fn lines(all: &Sections, view: View, collapsed: &HashSet<String>) -> Vec<Line> {
    let mut out = Vec::new();
    for section in Section::ALL {
        let rows = all.get(section);
        if rows.is_empty() {
            continue;
        }
        out.push(Line::Header {
            section,
            count: rows.len(),
        });
        match view {
            View::List => out.extend(rows.iter().map(|row| Line::File {
                label: match row.entry.old_path.as_str() {
                    "" => display(&row.entry.path),
                    old => format!("{} → {}", display(old), display(&row.entry.path)),
                },
                row: row.clone(),
                depth: 0,
            })),
            View::Tree => {
                let prefix = format!("{}:", section.id());
                let shut: HashSet<String> = collapsed
                    .iter()
                    .filter_map(|k| k.strip_prefix(&prefix).map(str::to_owned))
                    .collect();
                out.extend(
                    super::model::tree_rows(rows, &shut)
                        .into_iter()
                        .map(|t| match t {
                            TreeRow::Folder {
                                path,
                                label,
                                depth,
                                collapsed,
                            } => Line::Folder {
                                section,
                                path,
                                label,
                                depth,
                                collapsed,
                            },
                            TreeRow::File { row, label, depth } => Line::File { row, label, depth },
                        }),
                );
            }
        }
    }
    out
}

/// Le geste d'Espace selon la section : indexer, retirer de l'index, marquer résolu.
fn toggle_label(section: Section) -> &'static str {
    match section {
        Section::Staged => "Retirer de l'index",
        Section::Conflicts => "Marquer résolu",
        Section::Changed | Section::Untracked => "Indexer",
    }
}

fn letter_color(letter: char, cx: &App) -> Hsla {
    let theme = cx.theme();
    match letter {
        'A' | '?' => theme.success,
        'D' | 'U' => theme.danger,
        _ => theme.info,
    }
}

impl ScPanel {
    fn shown_lines(&self, cx: &App) -> (Vec<Line>, Sections) {
        let status = self
            .model(cx)
            .and_then(|m| m.read(cx).status.clone())
            .unwrap_or_default();
        let all = sections(&status);
        (lines(&all, View::read(cx), &self.collapsed), all)
    }

    fn selected_line(&self, cx: &App) -> Option<(Line, Sections)> {
        let (lines, all) = self.shown_lines(cx);
        let key = self.selected.as_deref()?;
        let line = lines.into_iter().find(|l| l.key() == key)?;
        Some((line, all))
    }

    fn select_at(&mut self, ix: usize, lines: &[Line], cx: &mut Context<Self>) {
        if let Some(line) = lines.get(ix) {
            self.selected = Some(line.key());
            self.scroll.scroll_to_item(ix, ScrollStrategy::Center);
            cx.notify();
        }
    }

    /// Déplace la sélection : `to` reçoit l'index courant (`None` : aucune) et le nombre de lignes.
    fn move_selection(
        &mut self,
        cx: &mut Context<Self>,
        to: impl Fn(Option<usize>, usize) -> usize,
    ) {
        let (lines, _) = self.shown_lines(cx);
        if lines.is_empty() {
            return;
        }
        let current = self
            .selected
            .as_deref()
            .and_then(|k| lines.iter().position(|l| l.key() == k));
        let ix = to(current, lines.len()).min(lines.len() - 1);
        self.select_at(ix, &lines, cx);
    }

    /// Espace : indexer, retirer ou marquer résolu la ligne sélectionnée (section, dossier, fichier).
    pub(crate) fn toggle_stage(&mut self, cx: &mut Context<Self>) {
        let (Some(space), Some((line, all))) = (self.space(cx), self.selected_line(cx)) else {
            return;
        };
        let paths = line.paths(&all);
        stage(&space, paths, line.section() == Section::Staged, cx);
    }

    /// Entrée (double-clic) : un fichier ouvre son diff (Modifiés et non suivis : `unstaged`, Indexés :
    /// `staged`) ; un fichier en conflit, la vue de conflit ; un dossier
    /// se replie ou se déplie.
    pub(crate) fn open_entry(&mut self, cx: &mut Context<Self>) {
        match self.selected_line(cx) {
            Some((Line::Folder { section, path, .. }, _)) => {
                let key = folder_key(section, &path);
                if !self.collapsed.remove(&key) {
                    self.collapsed.insert(key);
                }
                cx.notify();
            }
            Some((Line::File { row, .. }, _)) => {
                let kind = match row.section {
                    Section::Conflicts => return self.open_conflict(&row, cx),
                    Section::Staged => v1::DiffSourceKind::DiffSourceStaged,
                    Section::Changed | Section::Untracked => v1::DiffSourceKind::DiffSourceUnstaged,
                };
                let Some(space) = self.space(cx) else {
                    return;
                };
                let mut spec = crate::diff::model::DiffSpec::file(&space, kind, &row.entry.path);
                // L'ancien nom d'un renommage indexé : seul l'index le connaît ; en « Modifiés »,
                // le côté « Avant » est l'index, sous le nouveau nom.
                spec.old_path = Some(row.entry.old_path.clone())
                    .filter(|p| !p.is_empty() && row.section == Section::Staged);
                crate::diff::open_diff(spec, cx);
            }
            _ => {}
        }
    }

    /// La vue de conflit du fichier (« Ouvrir », Entrée).
    fn open_conflict(&self, row: &Row, cx: &mut Context<Self>) {
        if let Some(space) = self.space(cx) {
            crate::conflict::open_conflict(&space, &row.entry.path, cx);
        }
    }

    /// Le fichier dans l'éditeur du système, s'il est sûr et inerte (`safe_target`) ; un autre type, montré
    /// dans le gestionnaire de fichiers ; sinon refusé (toast). Un fichier en conflit (des marqueurs :
    /// du texte), sûr, va à l'éditeur de texte du système (`text_editor`), quel que soit son type.
    fn open_in_system(&self, row: &Row, cx: &mut Context<Self>) {
        if let Some(space) = self.space(cx) {
            open_safely(
                &space,
                &row.entry.path,
                row.section == Section::Conflicts,
                cx,
            );
        }
    }

    /// Suppr : abandonner la ligne (modifiés et non suivis seulement), confirmé.
    pub(crate) fn discard_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(space), Some((line, all))) = (self.space(cx), self.selected_line(cx)) else {
            return;
        };
        if matches!(line.section(), Section::Changed | Section::Untracked) {
            discard(&space, line.paths(&all), window, cx);
        }
    }

    pub(crate) fn render_list(
        &mut self,
        status: &v1::GitStatus,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let all = sections(status);
        let lines = lines(&all, View::read(cx), &self.collapsed);
        let empty = lines.is_empty();
        let count = lines.len();
        let space = self.space(cx).unwrap_or_default();
        let sides = status
            .operation
            .as_ref()
            .map(|o| (o.current_label.clone(), o.incoming_label.clone()))
            .unwrap_or_default();
        let fetched = super::banners::fetched_text(status.fetched_at, super::banners::now_ms());
        let list = uniform_list(
            "scm-list",
            count,
            cx.processor(move |panel, range: std::ops::Range<usize>, window, cx| {
                let focused = panel.list_focus.is_focused(window);
                range
                    .map(|ix| {
                        let line = &lines[ix];
                        panel.render_line(line, ix, &all, &space, &sides, focused, cx)
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h_0();
        div()
            .id("scm-files")
            .debug_selector(|| "scm-files".into())
            .key_context("SourceControlList")
            .track_focus(&self.list_focus)
            .role(Role::Tree)
            .aria_label("Fichiers modifiés")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            // Espace et Entrée sur un bouton d'une ligne (atteint par Tab) : son clic, pas la ligne.
            .on_action(cx.listener(|p, _: &ToggleStage, window, cx| {
                if p.list_focus.is_focused(window) {
                    p.toggle_stage(cx)
                } else {
                    cx.propagate()
                }
            }))
            .on_action(cx.listener(|p, _: &OpenEntry, window, cx| {
                if p.list_focus.is_focused(window) {
                    p.open_entry(cx)
                } else {
                    cx.propagate()
                }
            }))
            .on_action(cx.listener(|p, _: &OpenInSystemEditor, _, cx| {
                if let Some((Line::File { row, .. }, _)) = p.selected_line(cx) {
                    p.open_in_system(&row, cx);
                }
            }))
            .on_action(cx.listener(|p, _: &DiscardEntry, w, cx| p.discard_entry(w, cx)))
            .on_action(cx.listener(|p, _: &SelectNext, _, cx| {
                p.move_selection(cx, |at, _| at.map_or(0, |i| i + 1))
            }))
            .on_action(cx.listener(|p, _: &SelectPrev, _, cx| {
                p.move_selection(cx, |at, _| at.map_or(0, |i| i.saturating_sub(1)))
            }))
            .on_action(cx.listener(|p, _: &SelectPageDown, _, cx| {
                p.move_selection(cx, |at, _| at.map_or(0, |i| i + PAGE))
            }))
            .on_action(cx.listener(|p, _: &SelectPageUp, _, cx| {
                p.move_selection(cx, |at, _| at.map_or(0, |i| i.saturating_sub(PAGE)))
            }))
            .on_action(cx.listener(|p, _: &SelectFirst, _, cx| p.move_selection(cx, |_, _| 0)))
            .on_action(cx.listener(|p, _: &SelectLast, _, cx| {
                p.move_selection(cx, |_, n| n.saturating_sub(1))
            }))
            // Maj-F10, touche menu : le menu de la ligne choisie, celui du clic droit.
            // Sous la ligne si elle est peinte (son propre déclencheur), sinon au bas de la liste.
            .on_action(cx.listener(|p, _: &OpenEntryMenu, window, cx| {
                if p.selected_line(cx).is_none() {
                } else if p.row_focus.is_rendered(window) {
                    p.row_focus.dispatch_action(&ShowContextMenu, window, cx);
                } else {
                    window.dispatch_action(ShowContextMenu.boxed_clone(), cx);
                }
            }))
            .map(|el| {
                if empty {
                    el.child(super::note("scm-clean", super::banners::CLEAN, cx))
                        .child(super::note("scm-fetched", fetched, cx))
                } else {
                    el.child(list)
                }
            })
            .context_menu(entry_menu_of(cx.entity().downgrade()))
    }

    #[allow(clippy::too_many_arguments)]
    fn render_line(
        &self,
        line: &Line,
        ix: usize,
        all: &Sections,
        space: &str,
        sides: &(String, String),
        focused: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        // Ambre seulement au focus (Atelier) : liste sans focus, la ligne choisie reste graphite.
        let selected_bg = match focused {
            true => cx.theme().list_active,
            false => cx.theme().secondary,
        };
        let hover_bg = cx.theme().secondary_hover;
        let key = line.key();
        let is_selected = self.selected.as_deref() == Some(key.as_str());
        let group: gpui::SharedString = format!("scm-line-{ix}").into();
        let (depth, role, label, aria) = match line {
            Line::Header { section, count } => (
                0,
                Role::Group,
                format!("{}  {count}", section.label()),
                format!("{}, {}", section.label(), super::files(*count)),
            ),
            Line::Folder { label, depth, .. } => {
                (*depth + 1, Role::TreeItem, label.clone(), label.clone())
            }
            Line::File { row, label, depth } => {
                (*depth + 1, Role::TreeItem, label.clone(), a11y_label(row))
            }
        };
        let select_key = key.clone();
        let mut el = h_flex()
            .id(ElementId::Name(format!("scm-line:{key}").into()))
            .debug_selector(move || format!("scm-line:{key}"))
            .group(group.clone())
            .role(role)
            .aria_label(aria)
            .aria_selected(is_selected)
            .h(scaled(ROW, cx))
            .w_full()
            .pl(scaled(8. + INDENT * depth as f32, cx))
            .pr(scaled(4., cx))
            .gap(scaled(6., cx))
            .text_sm()
            .when(is_selected, |el| el.bg(selected_bg))
            .hover(move |el| el.bg(hover_bg))
            .on_click({
                let key = select_key.clone();
                cx.listener(move |p, e: &gpui::ClickEvent, window, cx| {
                    p.selected = Some(key.clone());
                    window.focus(&p.list_focus, cx);
                    if e.click_count() == 2 {
                        p.open_entry(cx);
                    }
                    cx.notify();
                })
            })
            // Clic droit : la ligne choisie d'abord, le menu de la liste la lit.
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |p, _, window, cx| {
                    p.selected = Some(select_key.clone());
                    window.focus(&p.list_focus, cx);
                    cx.notify();
                }),
            );
        match line {
            Line::Header { .. } => {
                el = el.font_weight(gpui::FontWeight::SEMIBOLD);
            }
            Line::Folder { collapsed, .. } => {
                let icon = if *collapsed {
                    IconName::ChevronRight
                } else {
                    IconName::ChevronDown
                };
                el = el.child(Icon::new(icon).xsmall());
            }
            Line::File { row, .. } => {
                let letter = status_letter(&row.entry, row.section);
                el = el.child(
                    div()
                        .w(scaled(12., cx))
                        .flex_none()
                        .text_color(letter_color(letter, cx))
                        .child(letter.to_string()),
                );
            }
        }
        el = el.child(div().flex_1().min_w_0().truncate().child(label));
        let el = el.child(self.line_buttons(line, all, space, sides, group, cx));
        if is_selected {
            // Nœud de répartition de la ligne choisie : Maj-F10 y ouvre le menu, sous elle.
            el.track_focus(&self.row_focus)
                .context_menu(entry_menu_of(cx.entity().downgrade()))
                .into_any_element()
        } else {
            el.into_any_element()
        }
    }

    /// [+] [−] [↶] [✓] d'une ligne, libellés complets, montrés au survol (au clavier : les touches
    /// de la liste). Un fichier en conflit : Ouvrir (la vue de conflit), Marquer
    /// résolu, Garder l'actuel, Garder l'entrant, toujours montrés, arrêts de tabulation ; côtés
    /// nommés par `sides` (`current_label`, `incoming_label`) dans l'infobulle et AccessKit.
    fn line_buttons(
        &self,
        line: &Line,
        all: &Sections,
        space: &str,
        sides: &(String, String),
        group: gpui::SharedString,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let section = line.section();
        let paths = line.paths(all);
        let what = match line {
            Line::Header { .. } => None,
            Line::Folder { path, .. } => Some(display(path)),
            Line::File { row, .. } => Some(display(&row.entry.path)),
        };
        let key = line.key();
        let button = |id: &str, icon: IconName, label: String| {
            let selector = format!("{id}:{key}");
            Button::new(ElementId::Name(selector.clone().into()))
                .debug_selector(move || selector.clone())
                .icon(icon)
                .accessibility_label(label)
                .xsmall()
                .ghost()
        };
        let conflict = match line {
            Line::File { row, .. } if section == Section::Conflicts => Some(row.clone()),
            _ => None,
        };
        let mut row = h_flex().flex_none().gap(scaled(2., cx));
        if conflict.is_none() {
            row = row.opacity(0.).group_hover(group, |s| s.opacity(1.));
        }
        if let Some(file) = &conflict {
            let open = format!("Ouvrir {}", display(&file.entry.path));
            let shown = file.clone();
            row = row.child(
                button("scm-open", IconName::ExternalLink, open.clone())
                    .tooltip(open)
                    .on_click(cx.listener(move |p, _, _, cx| p.open_conflict(&shown, cx))),
            );
        }
        let (s1, p1) = (space.to_owned(), paths.clone());
        let toggle = toggle_label(section);
        let toggle_text = match (&what, section) {
            (None, Section::Staged) => "Tout retirer de l'index".to_owned(),
            (None, Section::Conflicts) => "Tout marquer résolu".to_owned(),
            (None, _) => "Tout indexer".to_owned(),
            (Some(p), Section::Staged) => format!("Retirer {p} de l'index"),
            (Some(p), Section::Conflicts) => format!("Marquer {p} résolu"),
            (Some(p), _) => format!("{toggle} {p}"),
        };
        let icon = match section {
            Section::Staged => IconName::Minus,
            Section::Conflicts => IconName::Check,
            _ => IconName::Plus,
        };
        if matches!(section, Section::Changed | Section::Untracked) {
            let (s2, p2) = (space.to_owned(), paths.clone());
            let text = match &what {
                None => "Abandonner les modifications".to_owned(),
                Some(p) => format!("Abandonner {p}"),
            };
            row = row.child(
                button("scm-discard", IconName::Undo2, text)
                    .on_click(move |_, window, cx| discard(&s2, p2.clone(), window, cx)),
            );
        }
        row = row.child(
            button("scm-toggle", icon, toggle_text.clone())
                .tooltip(toggle_text)
                .on_click(move |_, _, cx| stage(&s1, p1.clone(), section == Section::Staged, cx)),
        );
        if let Some(file) = conflict {
            let path = display(&file.entry.path);
            let keep = |id: &str, icon, word: &str, side: &str, which: v1::ConflictSide| {
                let label = match side {
                    "" => format!("Garder {word} pour {path}"),
                    side => format!("Garder {word} ({}) pour {path}", display(side)),
                };
                let (space, target) = (space.to_owned(), file.entry.path.clone());
                button(id, icon, label.clone())
                    .tooltip(label)
                    .on_click(move |_, _, cx| take(&space, target.clone(), which, cx))
            };
            row = row
                .child(keep(
                    "scm-take-current",
                    IconName::ArrowLeft,
                    "l'actuel",
                    &sides.0,
                    v1::ConflictSide::Current,
                ))
                .child(keep(
                    "scm-take-incoming",
                    IconName::ArrowRight,
                    "l'entrant",
                    &sides.1,
                    v1::ConflictSide::Incoming,
                ));
        }
        row
    }
}

fn entry_menu_of(
    panel: WeakEntity<ScPanel>,
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
    move |menu, _, cx| match panel.upgrade() {
        Some(panel) => entry_menu(menu, &panel, cx),
        None => menu,
    }
}

/// Menu de la ligne choisie (clic droit, Maj-F10, touche menu) : les gestes de ses boutons, au
/// clavier ; le kit rend le focus à la liste à la fermeture.
fn entry_menu(menu: PopupMenu, panel: &Entity<ScPanel>, cx: &App) -> PopupMenu {
    let p = panel.read(cx);
    let (Some(space), Some((line, all))) = (p.space(cx), p.selected_line(cx)) else {
        return menu;
    };
    let section = line.section();
    let paths = line.paths(&all);
    let (s, ps) = (space.clone(), paths.clone());
    let mut menu = menu.item(
        PopupMenuItem::new(toggle_label(section))
            .on_click(move |_, _, cx| stage(&s, ps.clone(), section == Section::Staged, cx)),
    );
    if let Line::File { row, .. } = &line {
        let (shown, target) = (panel.downgrade(), row.clone());
        let conflict = section == Section::Conflicts;
        menu = menu.item(PopupMenuItem::new("Ouvrir").on_click(move |_, _, cx| {
            shown
                .update(cx, |p, cx| match conflict {
                    true => p.open_conflict(&target, cx),
                    false => p.open_in_system(&target, cx),
                })
                .ok();
        }));
        if conflict {
            let (shown, target) = (panel.downgrade(), row.clone());
            menu = menu.item(
                PopupMenuItem::new("Ouvrir dans l'éditeur du système").on_click(move |_, _, cx| {
                    shown.update(cx, |p, cx| p.open_in_system(&target, cx)).ok();
                }),
            );
            let op = p
                .model(cx)
                .and_then(|m| m.read(cx).status.as_ref()?.operation.clone())
                .unwrap_or_default();
            for (word, side, which) in [
                ("l'actuel", op.current_label, v1::ConflictSide::Current),
                ("l'entrant", op.incoming_label, v1::ConflictSide::Incoming),
            ] {
                let label = match side.as_str() {
                    "" => format!("Garder {word}"),
                    side => format!("Garder {word} ({})", display(side)),
                };
                let (s, path) = (space.clone(), row.entry.path.clone());
                menu = menu.item(
                    PopupMenuItem::new(label)
                        .on_click(move |_, _, cx| take(&s, path.clone(), which, cx)),
                );
            }
        }
    }
    if matches!(section, Section::Changed | Section::Untracked) {
        menu = menu.item(
            PopupMenuItem::new("Abandonner…")
                .on_click(move |_, window, cx| discard(&space, paths.clone(), window, cx)),
        );
    }
    menu
}

#[cfg(test)]
thread_local! {
    /// Commandes lancées par « Ouvrir » d'un conflit : programme puis arguments.
    pub(crate) static LAUNCHED: std::cell::RefCell<Vec<Vec<String>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Commande qui ouvre `path` dans l'éditeur de texte par défaut sans jamais l'exécuter : `open -t`
/// sur macOS (LaunchServices, rôle « texte »). Ailleurs, pas d'ouvreur portable limité au texte :
/// `None`, le fichier est montré. `path` vient de `safe_target` : absolu, il ne peut pas passer pour
/// une option.
/// Reste après la vue de conflit (J5b T10) : Alt-Entrée, l'entrée de menu « Ouvrir dans l'éditeur du
/// système » et l'écran d'un conflit trop gros ou pas en UTF-8 y passent.
pub(crate) fn text_editor(path: &Path) -> Option<std::process::Command> {
    #[cfg(target_os = "macos")]
    {
        let mut command = std::process::Command::new("/usr/bin/open");
        command.arg("-t").arg(path);
        Some(command)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        None
    }
}

/// Le fichier `rel` de l'espace `space` dans l'éditeur du système, s'il est sûr et inerte
/// (`safe_target`) ; un autre type, montré dans le gestionnaire de fichiers ; sinon refusé (toast). Un
/// fichier en conflit (`conflict` : des marqueurs, du texte), sûr, va à l'éditeur de texte du système
/// (`text_editor`), quel que soit son type. Panneau, diff (J5b T5) et conflit (T10).
pub(crate) fn open_safely(space: &str, rel: &str, conflict: bool, cx: &mut App) {
    let Some((ws, _)) = super::location(space, cx) else {
        return;
    };
    let target = safe_target(Path::new(&ws.path), rel);
    if conflict
        && let Some(Opened::File(path) | Opened::Reveal(path)) = &target
        && let Some(command) = text_editor(path)
    {
        return launch(command, cx);
    }
    match target {
        Some(Opened::File(path)) => cx.open_with_system(&path),
        Some(Opened::Reveal(path)) => crate::terminal::hyperlink::reveal(path, cx),
        None => {
            let text = "Ouverture refusée : hors de l'espace, ou pas un fichier ordinaire";
            super::toast(
                gpui_kit::component::notification::Notification::warning(text),
                text,
                cx,
            );
        }
    }
}

/// `command` lancé, attendu à part (pas de zombie) ; un échec : toast.
#[cfg_attr(test, allow(unused_mut))]
fn launch(mut command: std::process::Command, cx: &mut App) {
    #[cfg(test)]
    {
        let _ = &cx;
        let line = std::iter::once(command.get_program())
            .chain(command.get_args())
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        LAUNCHED.with(|l| l.borrow_mut().push(line));
    }
    #[cfg(not(test))]
    match command.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => {
            let text = format!("Ouverture impossible : {e}");
            super::toast(
                gpui_kit::component::notification::Notification::warning(text.clone()),
                &text,
                cx,
            );
        }
    }
}

/// Ce que l'éditeur du système reçoit d'une ligne.
#[derive(Debug, PartialEq)]
pub(crate) enum Opened {
    /// Fichier ordinaire : ouvert.
    File(PathBuf),
    /// Exécutable ou script : montré, jamais lancé.
    Reveal(PathBuf),
}

/// Seuls types que l'éditeur du système reçoit : des données inertes (texte, images, PDF). Tout le
/// reste (scripts, svg, html, inconnu, sans extension) est montré dans le gestionnaire de fichiers.
const INERT: [&str; 14] = [
    "txt", "md", "json", "yaml", "yml", "toml", "csv", "log", "png", "jpg", "jpeg", "gif", "webp",
    "pdf",
];

/// `rel` (chemin donné par le dépôt) dans l'espace `root` : chemin canonique resté dans `root`,
/// fichier ordinaire, sans caractère caché, sinon `None`. Ouvert s'il est d'un type inerte
/// (`INERT`) et sans bit x ; montré, jamais lancé, sinon.
pub(crate) fn safe_target(root: &Path, rel: &str) -> Option<Opened> {
    if rel.chars().any(crate::terminal::hyperlink::hidden) {
        return None;
    }
    let root = root.canonicalize().ok()?;
    let path = root.join(rel).canonicalize().ok()?;
    if !path.starts_with(&root) {
        return None;
    }
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() {
        return None;
    }
    #[cfg(unix)]
    let exec = std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o111 != 0;
    #[cfg(not(unix))]
    let exec = false;
    let inert = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| INERT.contains(&e.to_ascii_lowercase().as_str()));
    Some(if inert && !exec {
        Opened::File(path)
    } else {
        Opened::Reveal(path)
    })
}

/// Liaisons de la liste (contexte `SourceControlList`), pour `keymap::defaults`.
pub(crate) fn bindings(mac: bool) -> Vec<(&'static str, Box<dyn Action>, Option<&'static str>)> {
    let ctx = Some("SourceControlList");
    let mut out: Vec<(&'static str, Box<dyn Action>, Option<&'static str>)> = vec![
        ("space", Box::new(ToggleStage), ctx),
        ("enter", Box::new(OpenEntry), ctx),
        ("alt-enter", Box::new(OpenInSystemEditor), ctx),
        ("delete", Box::new(DiscardEntry), ctx),
        ("down", Box::new(SelectNext), ctx),
        ("up", Box::new(SelectPrev), ctx),
        ("pagedown", Box::new(SelectPageDown), ctx),
        ("pageup", Box::new(SelectPageUp), ctx),
        ("home", Box::new(SelectFirst), ctx),
        ("end", Box::new(SelectLast), ctx),
        // Menu de la ligne (J3) ; la touche menu de Windows (`VK_APPS`) aussi.
        ("shift-f10", Box::new(OpenEntryMenu), ctx),
        ("menu", Box::new(OpenEntryMenu), ctx),
    ];
    if mac {
        // La touche Suppr d'un clavier Mac ; fn-⌫ est `delete`.
        out.push(("backspace", Box::new(DiscardEntry), ctx));
    }
    out
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, px};
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;

    use super::super::tests::{
        click, click_toast, confirms, entry, git_fake, opened, painted, refused, select,
        set_status, toasts,
    };
    use crate::daemon_link::tests::until;
    use crate::windows::tests::frame;

    fn stages(fake: &crate::daemon_link::tests::Fake) -> Vec<(Vec<String>, bool)> {
        fake.sent(|m| match m {
            Method::GitStage(s) => Some((s.paths.clone(), s.unstage)),
            _ => None,
        })
    }

    fn discards(fake: &crate::daemon_link::tests::Fake) -> Vec<(Vec<String>, bool)> {
        fake.sent(|m| match m {
            Method::GitDiscard(d) => Some((d.paths.clone(), d.allow_permanent)),
            _ => None,
        })
    }

    /// Espace sur un fichier modifié : indexé ; sur un indexé : retiré de l'index.
    #[gpui::test]
    fn space_toggles_stage(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        set_status(
            &fake,
            vec![entry("src/app.rs", ".", "M"), entry("b.rs", "A", ".")],
        );
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        select(&mut vcx, &o, "changed:src/app.rs");
        vcx.simulate_keystrokes("space");
        until(cx, "indexé", |_| stages(&fake).len() == 1);
        assert_eq!(stages(&fake)[0], (vec!["src/app.rs".to_owned()], false));
        let mut vcx = frame(cx, o.win.1);
        select(&mut vcx, &o, "staged:b.rs");
        vcx.simulate_keystrokes("space");
        until(cx, "retiré", |_| stages(&fake).len() == 2);
        assert_eq!(stages(&fake)[1], (vec!["b.rs".to_owned()], true));
    }

    /// Menu de la ligne au clavier (Maj-F10, touche menu) : ses entrées font les gestes de la ligne
    /// (indexer ; abandonner, confirmé) ; le focus revient à la liste.
    #[gpui::test]
    fn entry_menu_from_keyboard(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        set_status(&fake, vec![entry("a.rs", ".", "M")]);
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        select(&mut vcx, &o, "changed:a.rs");
        vcx.simulate_keystrokes("shift-f10");
        let mut vcx = frame(cx, o.win.1);
        // Première entrée : « Indexer ».
        vcx.simulate_keystrokes("down enter");
        until(cx, "indexé", |_| stages(&fake).len() == 1);
        assert_eq!(stages(&fake)[0], (vec!["a.rs".to_owned()], false));
        let mut vcx = frame(cx, o.win.1);
        let list = o.panel.read_with(&vcx, |p, _| p.list_focus.clone());
        assert!(
            vcx.update(|window, _| list.is_focused(window)),
            "retour à la liste"
        );
        vcx.simulate_keystrokes("menu");
        let mut vcx = frame(cx, o.win.1);
        // Dernière entrée : « Abandonner… », confirmé.
        vcx.simulate_keystrokes("up enter");
        until(cx, "confirmation", |_| !confirms().is_empty());
        assert_eq!(confirms()[0].0, "Abandonner les modifications ?");
    }

    /// Maj-F10 ouvre le menu sous la ligne choisie, pas au bas de la liste : un clic juste sous
    /// elle tombe sur sa première entrée (« Indexer »).
    #[gpui::test]
    fn keyboard_menu_opens_at_the_row(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        let files: Vec<_> = (0..8)
            .map(|n| entry(&format!("f{n}.rs"), ".", "M"))
            .collect();
        set_status(&fake, files);
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        select(&mut vcx, &o, "changed:f1.rs");
        let row = vcx.debug_bounds("scm-line:changed:f1.rs").expect("ligne");
        vcx.simulate_keystrokes("shift-f10");
        let mut vcx = frame(cx, o.win.1);
        let at = gpui::point(row.left() + px(12.), row.bottom() + px(12.));
        vcx.simulate_click(at, gpui::Modifiers::none());
        until(cx, "indexé", |_| stages(&fake).len() == 1);
        assert_eq!(stages(&fake)[0], (vec!["f1.rs".to_owned()], false));
    }

    /// Feuilles de diff du document de `lab` : (onglet, spec), et l'onglet actif.
    fn diff_tabs(
        cx: &mut TestAppContext,
        o: &super::super::tests::Opened,
    ) -> (Vec<(String, crate::diff::model::DiffSpec)>, Option<String>) {
        o.link.read_with(cx, |l, cx| {
            let doc = l
                .docs()
                .find(|(n, _)| n.as_ref() == "ws:lab")
                .map(|(_, d)| d.read(cx).doc.clone().unwrap())
                .unwrap();
            let tabs = doc
                .tabs
                .iter()
                .filter_map(|t| {
                    let leaf = t.tree.leaf_ids()[0];
                    (t.tree.view_kind(leaf) == Some("diff")).then(|| {
                        let extra = t.tree.view_extra(leaf).unwrap();
                        (
                            t.id.clone(),
                            crate::diff::model::spec_from_extra(extra).unwrap(),
                        )
                    })
                })
                .collect();
            (tabs, doc.active.clone())
        })
    }

    /// Entrée sur un modifié : un onglet de diff `unstaged`, actif, qui lit le fichier ; sur un
    /// indexé : `staged` ; sur un non suivi : `unstaged`.
    #[gpui::test]
    fn enter_opens_diff_tab(cx: &mut TestAppContext) {
        use nyris_protocol::v1::DiffSourceKind as K;
        let fake = git_fake(cx);
        set_status(
            &fake,
            vec![
                entry("src/app.rs", ".", "M"),
                entry("b.rs", "A", "."),
                entry("new.rs", "?", "?"),
            ],
        );
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        select(&mut vcx, &o, "changed:src/app.rs");
        vcx.simulate_keystrokes("enter");
        until(cx, "onglet de diff", |cx| diff_tabs(cx, &o).0.len() == 1);
        let (tabs, active) = diff_tabs(cx, &o);
        assert_eq!(active.as_ref(), Some(&tabs[0].0));
        let spec = &tabs[0].1;
        assert_eq!(
            (
                spec.workspace.as_str(),
                spec.path.as_deref(),
                spec.source.kind()
            ),
            ("lab", Some("src/app.rs"), K::DiffSourceUnstaged)
        );
        until(cx, "diff lu", |_| {
            fake.sent(|m| match m {
                Method::GitDiffFile(f) => Some(f.path.clone()),
                _ => None,
            })
            .contains(&"src/app.rs".to_owned())
        });
        assert!(vcx.opened_path().is_none(), "pas l'éditeur du système");
        for (key, kind) in [
            ("staged:b.rs", K::DiffSourceStaged),
            ("untracked:new.rs", K::DiffSourceUnstaged),
        ] {
            let mut vcx = frame(cx, o.win.1);
            select(&mut vcx, &o, key);
            let n = diff_tabs(cx, &o).0.len();
            vcx.simulate_keystrokes("enter");
            until(cx, key, |cx| diff_tabs(cx, &o).0.len() == n + 1);
            let tabs = diff_tabs(cx, &o).0;
            assert_eq!(tabs.last().unwrap().1.source.kind(), kind, "{key}");
        }
    }

    /// Renommé dans l'index puis modifié : « Modifiés » ouvre un diff sans ancien nom (l'index a déjà
    /// le nouveau) ; « Indexés » le garde.
    #[gpui::test]
    fn old_path_only_for_staged(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        let mut renamed = entry("new.png", "R", "M");
        renamed.old_path = "old.png".into();
        set_status(&fake, vec![renamed]);
        let o = opened(cx, &fake);
        for (key, old) in [
            ("changed:new.png", None),
            ("staged:new.png", Some("old.png")),
        ] {
            let mut vcx = painted(cx, &o);
            select(&mut vcx, &o, key);
            let n = diff_tabs(cx, &o).0.len();
            vcx.simulate_keystrokes("enter");
            until(cx, key, |cx| diff_tabs(cx, &o).0.len() == n + 1);
            let tabs = diff_tabs(cx, &o).0;
            assert_eq!(tabs.last().unwrap().1.old_path.as_deref(), old, "{key}");
        }
    }

    /// Même espace, source et fichier : l'onglet existant est activé, aucun second.
    #[gpui::test]
    fn same_diff_reuses_tab(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        set_status(&fake, vec![entry("src/app.rs", ".", "M")]);
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        select(&mut vcx, &o, "changed:src/app.rs");
        vcx.simulate_keystrokes("enter");
        until(cx, "onglet de diff", |cx| diff_tabs(cx, &o).0.len() == 1);
        let tab = diff_tabs(cx, &o).0[0].0.clone();
        let doc = o.link.read_with(cx, |l, _| {
            l.docs()
                .find(|(n, _)| n.as_ref() == "ws:lab")
                .map(|(_, d)| d.clone())
                .unwrap()
        });
        doc.update(cx, |d, cx| d.activate("t-l1", cx));
        cx.run_until_parked();
        assert_eq!(diff_tabs(cx, &o).1.as_deref(), Some("t-l1"));
        let mut vcx = frame(cx, o.win.1);
        select(&mut vcx, &o, "changed:src/app.rs");
        vcx.simulate_keystrokes("enter");
        until(cx, "réactivé", |cx| {
            diff_tabs(cx, &o).1.as_ref() == Some(&tab)
        });
        assert_eq!(diff_tabs(cx, &o).0.len(), 1);
    }

    /// Alt-Entrée sur un fichier : l'éditeur du système, sur le chemin canonique dans l'espace ; un
    /// chemin qui sort de l'espace n'est jamais passé au système.
    #[gpui::test]
    fn alt_enter_opens_system_editor(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("lab");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/notes.md"), "fn main() {}").unwrap();
        std::fs::write(dir.path().join("secret.txt"), "x").unwrap();
        let fake = git_fake(cx);
        let mut snap = crate::sidebar::plan::fixture();
        for w in &mut snap.workspaces {
            if w.id == "lab" {
                w.path = root.to_string_lossy().into_owned();
            }
        }
        for _ in 0..3 {
            fake.reply(
                "ProjectList",
                response::Result::ProjectSnapshot(snap.clone()),
            );
        }
        set_status(
            &fake,
            vec![
                entry("src/notes.md", ".", "M"),
                entry("../secret.txt", ".", "M"),
            ],
        );
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        select(&mut vcx, &o, "changed:../secret.txt");
        vcx.simulate_keystrokes("alt-enter");
        assert_eq!(vcx.opened_path(), None, "hors de l'espace : refusé");
        select(&mut vcx, &o, "changed:src/notes.md");
        vcx.simulate_keystrokes("alt-enter");
        let want = root.join("src/notes.md").canonicalize().unwrap();
        assert_eq!(vcx.opened_path(), Some(want));
    }

    /// Fichier ordinaire dans l'espace : ouvert ; sortie par `..` ou par un lien, dossier, caractère
    /// caché : refusé ; exécutable ou script : montré.
    /// L'éditeur de texte d'un conflit : `open -t <chemin>` sur macOS, rien d'autre ; ailleurs, aucun.
    #[test]
    fn text_editor_command_never_runs_the_file() {
        let path = std::path::Path::new("/r/lab/-x.rs");
        let command = super::text_editor(path);
        if cfg!(target_os = "macos") {
            let command = command.expect("open -t");
            assert_eq!(command.get_program(), "/usr/bin/open");
            let args: Vec<_> = command.get_args().collect();
            assert_eq!(args, ["-t", "/r/lab/-x.rs"]);
        } else {
            assert!(command.is_none());
        }
    }

    #[test]
    fn safe_target_stays_inside_and_never_runs() {
        const SHOT: &str = "Screenshot 2026-12-26 at 3.00.00\u{202f}PM.png";
        use super::{Opened, safe_target};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("ws");
        std::fs::create_dir_all(root.join("d")).unwrap();
        std::fs::write(dir.path().join("out.txt"), "x").unwrap();
        for f in [
            "a.rs",
            "run.bat",
            "x.COMMAND",
            "e\u{202e}txt.exe",
            "notes.md",
            "pic.PNG",
            "go.terminal",
            "x.py",
            "logo.svg",
            "page.html",
            "Makefile",
            "data.weird",
            SHOT,
        ] {
            std::fs::write(root.join(f), "x").unwrap();
        }
        let canon = |p: &str| root.join(p).canonicalize().unwrap();
        // Liste blanche : seuls les types inertes sont ouverts, le reste montré.
        let file = |f: &str| Some(Opened::File(canon(f)));
        let shown = |f: &str| Some(Opened::Reveal(canon(f)));
        assert_eq!(safe_target(&root, "notes.md"), file("notes.md"));
        assert_eq!(safe_target(&root, "pic.PNG"), file("pic.PNG"));
        // U+202F avant PM (macOS) : un blanc, échappé à l'affichage, jamais refusé.
        assert_eq!(safe_target(&root, SHOT), file(SHOT));
        for f in [
            "a.rs",
            "run.bat",
            "x.COMMAND",
            "go.terminal",
            "x.py",
            "logo.svg",
            "page.html",
            "Makefile",
            "data.weird",
        ] {
            assert_eq!(safe_target(&root, f), shown(f), "{f}");
        }
        assert_eq!(safe_target(&root, "../out.txt"), None);
        assert_eq!(safe_target(&root, "d"), None, "dossier");
        assert_eq!(safe_target(&root, "absent.md"), None);
        assert_eq!(
            safe_target(&root, "e\u{202e}txt.exe"),
            None,
            "caractère caché"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::os::unix::fs::symlink(dir.path().join("out.txt"), root.join("link")).unwrap();
            assert_eq!(safe_target(&root, "link"), None, "lien vers l'extérieur");
            std::fs::write(root.join("tool.txt"), "#!/bin/sh").unwrap();
            let mut perms = std::fs::metadata(root.join("tool.txt"))
                .unwrap()
                .permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(root.join("tool.txt"), perms).unwrap();
            assert_eq!(safe_target(&root, "tool.txt"), shown("tool.txt"), "bit x");
        }
    }

    /// Suppr : confirmation d'abord (rien d'envoyé), puis `GitDiscard` ; toast « Annuler : Abandon de
    /// 1 fichier », qui ouvre l'annulation (`GitUndo`).
    #[gpui::test]
    fn discard_confirms_then_toast_undo(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        set_status(&fake, vec![entry("src/app.rs", ".", "M")]);
        let o = opened(cx, &fake);
        fake.reply(
            "GitUndo",
            response::Result::UndoPlan(nyris_protocol::v1::UndoPlan {
                label: "Abandon de 1 fichier".into(),
                ..Default::default()
            }),
        );
        let mut vcx = painted(cx, &o);
        select(&mut vcx, &o, "changed:src/app.rs");
        vcx.simulate_keystrokes("delete");
        until(&mut vcx, "confirmation", |_| !confirms().is_empty());
        assert_eq!(
            confirms()[0].1,
            "1 fichier, changements perdus — on peut annuler"
        );
        assert!(discards(&fake).is_empty(), "rien avant la confirmation");
        let mut vcx = frame(cx, o.win.1);
        click(&mut vcx, "scm-confirm-ok");
        until(cx, "abandon", |_| discards(&fake).len() == 1);
        assert_eq!(discards(&fake)[0], (vec!["src/app.rs".to_owned()], false));
        until(cx, "toast", |_| {
            toasts().contains(&"Annuler : Abandon de 1 fichier".to_owned())
        });
        let undos = |fake: &crate::daemon_link::tests::Fake| fake.asked("GitUndo");
        let before = undos(&fake);
        click_toast(cx, &o, "undo-toast");
        until(cx, "annulation demandée", |_| undos(&fake) == before + 1);
    }

    /// Plus de 100 Mo de non suivis : seconde confirmation (taille, définitif), puis
    /// `allow_permanent`.
    #[gpui::test]
    fn too_large_asks_again(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        set_status(&fake, vec![entry("big.bin", "?", "?")]);
        let o = opened(cx, &fake);
        fake.reply(
            "GitDiscard",
            refused("too_large", "2469606195 bytes of untracked files"),
        );
        let mut vcx = painted(cx, &o);
        select(&mut vcx, &o, "untracked:big.bin");
        vcx.simulate_keystrokes("delete");
        until(&mut vcx, "confirmation", |_| confirms().len() == 1);
        let mut vcx = frame(cx, o.win.1);
        click(&mut vcx, "scm-confirm-ok");
        until(cx, "seconde confirmation", |_| confirms().len() == 2);
        assert_eq!(
            confirms()[1].1,
            "2,3 Go de fichiers non suivis : suppression définitive, sans annulation"
        );
        let mut vcx = frame(cx, o.win.1);
        click(&mut vcx, "scm-confirm-ok");
        until(cx, "définitif", |_| discards(&fake).len() == 2);
        assert_eq!(discards(&fake)[1], (vec!["big.bin".to_owned()], true));
        assert!(
            !toasts().iter().any(|t| t.starts_with("Annuler :")),
            "définitif : rien à annuler"
        );
    }

    /// 1 000 fichiers : seules les lignes visibles sont construites.
    #[gpui::test]
    fn uniform_list_builds_visible_rows_only(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        let many = (0..1000)
            .map(|i| entry(&format!("f{i:04}.rs"), ".", "M"))
            .collect();
        set_status(&fake, many);
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        let built = (0..1000)
            .filter(|i| {
                let key = format!("scm-line:changed:f{i:04}.rs");
                vcx.debug_bounds(Box::leak(key.into_boxed_str())).is_some()
            })
            .count();
        assert!(built > 0 && built <= 40, "{built} lignes construites");
    }

    /// AccessKit : la liste est un `Tree`, chaque fichier un `TreeItem` libellé « src/app.rs,
    /// modifié, indexé », chaque section un groupe nommé avec son compte.
    #[gpui::test]
    fn tree_roles(cx: &mut TestAppContext) {
        use crate::test_support::{a11y_role, a11y_tree};
        let fake = git_fake(cx);
        set_status(&fake, vec![entry("src/app.rs", "M", ".")]);
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        vcx.simulate_accessibility_activation();
        let mut vcx = frame(cx, o.win.1);
        let (nodes, _) = a11y_tree(&mut vcx);
        let label = |n: &&serde_json::Value| n["label"].as_str().map(str::to_owned);
        let trees: Vec<_> = a11y_role(&nodes, "Tree").iter().filter_map(label).collect();
        assert!(trees.contains(&"Fichiers modifiés".to_owned()), "{trees:?}");
        let items: Vec<_> = a11y_role(&nodes, "TreeItem")
            .iter()
            .filter_map(label)
            .collect();
        assert!(
            items.contains(&"src/app.rs, modifié, indexé".to_owned()),
            "{items:?}"
        );
        let groups: Vec<_> = a11y_role(&nodes, "Group")
            .iter()
            .filter_map(label)
            .collect();
        assert!(
            groups.contains(&"Indexés, 1 fichier".to_owned()),
            "{groups:?}"
        );
    }

    /// Zoom 200 % : une ligne de 52 px.
    #[gpui::test]
    fn rows_scale_with_zoom(cx: &mut TestAppContext) {
        let fake = git_fake(cx);
        set_status(&fake, vec![entry("src/app.rs", ".", "M")]);
        let o = opened(cx, &fake);
        let mut vcx = painted(cx, &o);
        let row = "scm-line:changed:src/app.rs";
        assert_eq!(vcx.debug_bounds(row).expect(row).size.height, px(26.));
        vcx.update(|_, cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        let mut vcx = frame(cx, o.win.1);
        assert_eq!(vcx.debug_bounds(row).expect(row).size.height, px(52.));
    }
}
