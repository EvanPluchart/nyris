//! Palette de saut ⌘J (spec J4 §5.11) : espaces, onglets ouverts, projets, groupes, création d'un
//! espace, actions rapides. Liste figée à l'ouverture (Orca) : les documents des espaces non chargés
//! sont lus d'abord, `PALETTE_LOAD_WAIT` au plus ; un document fini plus tard sert à la suivante.

pub(crate) mod model;

use std::collections::HashMap;

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, IntoElement, Render, Role, Task, WeakEntity,
    Window, actions, div, prelude::*,
};
use gpui_kit::component::IndexPath;
use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex};
use nyris_runtime::layout;

use crate::commands::{NewTerminal, NewWorkspace, OpenGitGraph};
use crate::daemon_link::{Link, PALETTE_LOAD_WAIT};
use crate::menus::show_toast;
use crate::shell::Shell;
use crate::sidebar::{delete, model as projects, new_workspace, project_conn};
use crate::tab_title::folder;
use crate::windows::doc::WinKind;
use model::{Candidates, Filter, Kind, MORE_STEP, Mode, QuickAction, SECTION_CAP, Target};

// Hors registre (comme `sidebar::`) : clavier de la palette, contexte `JumpPalette`.
actions!(jump, [SelectNext, SelectPrev, NextFilter, PrevFilter]);

/// ⌘J : rien sous un dialogue. Le dialogue s'ouvre tout de suite (son champ prend le focus : aucune
/// frappe ne va au terminal) ; ses lignes attendent les documents des espaces, `PALETTE_LOAD_WAIT`
/// au plus, « Chargement… » d'ici là.
pub(crate) fn open_jump_palette(shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>) {
    if window.has_active_dialog(cx) {
        return;
    }
    // Ctrl-Tab ouvert : annulé d'abord, le focus qu'il rend est celui que la palette rendra.
    crate::tab_switcher::close(shell, false, window, cx);
    let app_focus = window
        .focused(cx)
        .unwrap_or_else(|| shell.focus_handle.clone());
    let spaces: Vec<(String, String)> = shell
        .projects
        .read(cx)
        .snapshot()
        .map(|snap| {
            let hidden = |id: &str| {
                snap.projects
                    .iter()
                    .any(|p| p.id == id && p.hidden_at.is_some())
            };
            snap.workspaces
                .iter()
                .filter(|w| w.gone_at.is_none() && !hidden(&w.project_id))
                .map(|w| (layout::workspace_layout(&w.id), w.path.clone()))
                .collect()
        })
        .unwrap_or_default();
    let load = match Link::global(cx) {
        Some(link) => link.update(cx, |link, cx| link.load_docs(&spaces, cx)),
        None => Task::ready(()),
    };
    let shell_entity = cx.weak_entity();
    let view = cx.new(|cx| {
        let freeze = |this: WeakEntity<JumpPalette>, cx: &mut gpui::AsyncApp| {
            this.update(cx, |v, cx| v.freeze(cx)).ok();
        };
        JumpPalette {
            state: cx.new(|cx| CommandState::new(window, cx)),
            shell: shell_entity,
            app_focus,
            candidates: None,
            query: String::new(),
            filter: Filter::All,
            mode: Mode::Jump,
            shown: HashMap::new(),
            rows: Vec::new(),
            _load: [
                cx.spawn(async move |this, cx| {
                    load.await;
                    freeze(this, cx);
                }),
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(PALETTE_LOAD_WAIT).await;
                    freeze(this, cx);
                }),
            ],
        }
    });
    #[cfg(test)]
    tests::OPEN.with(|c| *c.borrow_mut() = Some(view.clone()));
    window.open_dialog(cx, move |dialog, _, cx| {
        dialog
            .keyboard(true)
            .close_button(false)
            .w(nyris_ui::zoom::scaled(640., cx))
            .child(view.clone())
    });
}

pub(crate) struct JumpPalette {
    state: Entity<CommandState>,
    shell: WeakEntity<Shell>,
    /// Focus de l'app à l'ouverture : les actions rapides y sont lancées.
    app_focus: FocusHandle,
    /// Figés au premier des deux : chargements finis, `PALETTE_LOAD_WAIT`.
    candidates: Option<Candidates>,
    query: String,
    filter: Filter,
    /// « Ouvrir dans une nouvelle fenêtre… » choisie : la ligne d'espace validée l'y ouvre. Palette
    /// neuve à chaque ouverture : revient à `Jump` à la fermeture et à Échap, comme `filter`.
    mode: Mode,
    shown: HashMap<Kind, usize>,
    /// Cibles des lignes montrées, par section.
    rows: Vec<Vec<Target>>,
    _load: [Task<()>; 2],
}

impl JumpPalette {
    /// Candidats lus une fois : instantané, historique de la fenêtre, documents de la liaison.
    fn freeze(&mut self, cx: &mut Context<Self>) {
        if self.candidates.is_some() {
            return;
        }
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        let shell = shell.read(cx);
        let snap = shell
            .projects
            .read(cx)
            .snapshot()
            .cloned()
            .unwrap_or_default();
        let current = shell.current_space(cx);
        let history = shell.recent_spaces(cx);
        // Onglet montré par cette fenêtre (sa portée), omis des « Onglets récents ».
        let shown_here = shell.workspace.as_ref().and_then(|area| {
            let area = area.read(cx);
            Some(area.doc.read(cx).shown(&area.scope)?.id.clone())
        });
        // Les documents des espaces supprimés restent à la liaison : `candidates` les écarte.
        let docs: Vec<_> = Link::global(cx)
            .map(|link| {
                link.read(cx)
                    .docs()
                    .filter_map(|(name, doc)| {
                        let space = if name == layout::MAIN {
                            String::new()
                        } else {
                            layout::layout_workspace_id(name)?.to_owned()
                        };
                        let doc = doc.read(cx);
                        let tabs = doc.doc.clone()?;
                        let dirs = tabs
                            .tabs
                            .iter()
                            .map(|t| {
                                t.tree
                                    .active()
                                    .and_then(|p| doc.infos.get(p))
                                    .and_then(|i| folder(&i.cwd))
                                    .unwrap_or_default()
                            })
                            .collect();
                        Some((space, tabs, doc.tab_titles(), dirs))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut c = model::candidates(&snap, &docs, &history, &current);
        c.current_tab = shown_here.map(|t| (current.clone(), t));
        c.needs = Self::needs(&c, &docs, cx);
        self.candidates = Some(c);
        cx.notify();
    }

    /// Terminaux qui ont besoin de vous (J6c), à leur onglet ; un terminal sans onglet connu est omis.
    fn needs(
        c: &Candidates,
        docs: &[(String, nyris_runtime::tabs::Doc, Vec<String>, Vec<String>)],
        cx: &gpui::App,
    ) -> Vec<model::NeedItem> {
        let Some(agents) = crate::agent_badge::AgentStates::global(cx) else {
            return Vec::new();
        };
        let agents = agents.read(cx);
        let tokens = nyris_ui::tokens(cx);
        let mut out: Vec<model::NeedItem> = agents
            .states()
            .iter()
            .filter(|(_, s)| crate::attention::model::needs_you(s))
            .filter_map(|(terminal, s)| {
                let space = agents.space_of(terminal)?;
                let (_, doc, ..) = docs.iter().find(|(id, ..)| id == space)?;
                let tab = doc.tab_of(terminal)?.to_owned();
                let item = c.spaces.iter().find(|i| i.id == space)?;
                Some(model::NeedItem {
                    space: space.to_owned(),
                    space_label: item.label.clone(),
                    project_id: item.project_id.clone(),
                    tab,
                    terminal: terminal.clone(),
                    label: crate::agent_badge::badge(s, tokens)?.label.to_string(),
                    title: s.title.clone(),
                    rank: crate::attention::model::rank(s),
                    since_ms: s.since_ms,
                })
            })
            .collect();
        model::sort_needs(&mut out);
        out
    }

    /// Texte montré sans ligne.
    fn empty_text(&self) -> &'static str {
        match &self.candidates {
            None => "Chargement…",
            Some(c)
                if model::sections(c, &self.query, &self.filter, &self.shown, self.mode)
                    .is_err() =>
            {
                "Requête trop longue (2 Kio au plus)"
            }
            Some(_) => "Aucun résultat",
        }
    }

    fn confirm(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shell) = self.shell.upgrade() else {
            return;
        };
        // Liste figée : l'espace a pu être supprimé, disparaître ou être masqué depuis (CLI, démon).
        // Rien d'autre qu'un toast, pas même l'écriture de son document resté à la liaison.
        let space = match &target {
            Target::Space(id) | Target::Tab { space: id, .. } => Some(id.as_str()),
            _ => None,
        };
        if let Some(space) = space {
            let projects = shell.read(cx).projects.read(cx);
            let live = projects
                .snapshot()
                .map_or(space.is_empty(), |snap| model::live(snap, space));
            if !live {
                window.close_dialog(cx);
                show_toast(
                    Notification::warning("Cet espace a été supprimé ou masqué"),
                    cx,
                );
                return;
            }
        }
        match target {
            // Montré ici, ailleurs ou nulle part : `move_space_to_new_window` tranche (décision 8).
            Target::Space(id) if self.mode == Mode::NewWindow => {
                window.close_dialog(cx);
                window.defer(cx, move |window, cx| {
                    shell.update(cx, |s, cx| s.move_space_to_new_window(&id, window, cx))
                });
            }
            Target::Space(id) => {
                window.close_dialog(cx);
                shell.update(cx, |s, cx| {
                    // Fenêtre d'onglets : la complète de son espace change d'espace, elle non (C5).
                    if s.kind == WinKind::Tabs {
                        let full = crate::windows::full_window_of(&s.current_space(cx), cx);
                        cx.spawn(async move |_, cx| {
                            let Some(handle) = full.await else {
                                return;
                            };
                            cx.update(|cx| {
                                crate::windows::activate(handle, cx);
                                crate::windows::show_space(handle, &id, cx);
                            });
                        })
                        .detach();
                    } else {
                        s.activate_workspace(&id, true, window, cx)
                    }
                });
            }
            Target::Tab { space, tab } => {
                window.close_dialog(cx);
                shell.update(cx, |s, cx| activate_tab(s, &space, tab, window, cx));
            }
            Target::Narrow(filter) => {
                self.filter = filter;
                self.query.clear();
                self.state.update(cx, |s, cx| s.set_query("", window, cx));
                cx.notify();
            }
            // Comme `Narrow` : la palette reste ouverte, saisie vidée, espaces seulement.
            Target::Action(QuickAction::OpenInNewWindow) => {
                self.mode = Mode::NewWindow;
                self.query.clear();
                self.state.update(cx, |s, cx| s.set_query("", window, cx));
                cx.notify();
            }
            // La ligne « Voir plus » devient la première des lignes montrées en plus : la sélection
            // (même chemin) reste dessus.
            Target::More(kind) => {
                *self.shown.entry(kind).or_insert(SECTION_CAP) += MORE_STEP;
                cx.notify();
            }
            Target::Create { project, name } => {
                window.close_dialog(cx);
                window.defer(cx, move |window, cx| {
                    shell.update(cx, |s, cx| {
                        let Some(conn) = project_conn(s, cx) else {
                            return;
                        };
                        let supported = projects::worktree_supported(&conn);
                        new_workspace::open(s, project, Some(name), None, supported, window, cx);
                    })
                });
            }
            Target::CreateFrom { project, query } => {
                window.close_dialog(cx);
                window.defer(cx, move |window, cx| {
                    shell.update(cx, |s, cx| {
                        let Some(conn) = project_conn(s, cx) else {
                            return;
                        };
                        let supported = projects::worktree_supported(&conn);
                        new_workspace::open_item(s, project, query, supported, window, cx);
                    })
                });
            }
            Target::Action(action) => {
                window.close_dialog(cx);
                let focus = self.app_focus.clone();
                window.defer(cx, move |window, cx| match action {
                    QuickAction::NewTab => focus.dispatch_action(&NewTerminal, window, cx),
                    QuickAction::NewSpace => focus.dispatch_action(&NewWorkspace, window, cx),
                    QuickAction::OpenGraph => focus.dispatch_action(&OpenGitGraph, window, cx),
                    QuickAction::OpenChanges => {
                        focus.dispatch_action(&crate::diff::OpenWorkspaceChanges, window, cx)
                    }
                    QuickAction::OpenReview(r) => {
                        let space = shell.read(cx).current_space(cx);
                        crate::review::page::open_page(
                            &space, &r.project, &r.forge, r.number, &r.title, cx,
                        );
                    }
                    // Toujours le dialogue de J3c, même avec « Ne plus demander ».
                    QuickAction::DeleteSpace { id, .. } => shell.update(cx, |s, cx| {
                        delete::delete_workspace(s, &id, true, window, cx)
                    }),
                    // Traitée plus haut, palette ouverte.
                    QuickAction::OpenInNewWindow => {}
                });
            }
        }
    }

    /// Ctrl-N / Ctrl-P : ligne suivante ou précédente, en boucle.
    fn step(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let paths: Vec<IndexPath> = self
            .rows
            .iter()
            .enumerate()
            .flat_map(|(s, rows)| (0..rows.len()).map(move |r| IndexPath::new(r).section(s)))
            .collect();
        let n = paths.len();
        if n == 0 {
            return;
        }
        let at = self
            .state
            .read(cx)
            .selected_index()
            .and_then(|s| paths.iter().position(|p| *p == s));
        let next = match (at, forward) {
            (Some(at), true) => (at + 1) % n,
            (Some(at), false) => (at + n - 1) % n,
            (None, true) => 0,
            (None, false) => n - 1,
        };
        self.state.update(cx, |s, cx| {
            s.set_selected_index(Some(paths[next]), window, cx)
        });
    }

    /// Tab / Maj-Tab : filtre suivant ou précédent (« Tous », puis les projets), en boucle.
    fn cycle_filter(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(c) = &self.candidates else {
            return;
        };
        let all = model::filters(c);
        let n = all.len();
        let at = all.iter().position(|f| *f == self.filter).unwrap_or(0);
        self.filter = all[if forward {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        }]
        .clone();
        cx.notify();
    }

    /// Puces du filtre : « Tous », les projets, et le groupe posé ; la puce active nommée
    /// « Filtre : <nom> ».
    fn chips(&self) -> Vec<(Filter, String, bool)> {
        let Some(c) = &self.candidates else {
            return Vec::new();
        };
        let mut all = model::filters(c);
        if matches!(self.filter, Filter::Group(_)) {
            all.push(self.filter.clone());
        }
        all.into_iter()
            .map(|f| {
                let name = match &f {
                    Filter::All => "Tous".to_owned(),
                    Filter::Project(id) => c
                        .projects
                        .iter()
                        .find(|p| p.id == *id)
                        .map_or(id.clone(), |p| p.name.clone()),
                    Filter::Group(id) => c
                        .groups
                        .iter()
                        .find(|g| g.id == *id)
                        .map_or(id.clone(), |g| g.path.clone()),
                };
                let active = f == self.filter;
                (f, name, active)
            })
            .collect()
    }
}

/// Onglet `tab` de l'espace `space` : dans l'affiché, activé ; ailleurs, retenu actif dans son
/// document puis l'espace affiché.
pub(crate) fn activate_tab(
    shell: &mut Shell,
    space: &str,
    tab: String,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    // Dans la portée de cette fenêtre : activé ici. Tenu par une autre (fenêtre d'onglets, ou la
    // complète vue d'une fenêtre d'onglets) : elle passe devant et le montre.
    if shell.shown_space(cx).as_deref() == Some(space)
        && let Some(ws) = shell.workspace.clone()
    {
        let mine = {
            let ws = ws.read(cx);
            ws.doc.read(cx).scope_of(&tab) == ws.scope
        };
        if mine {
            ws.update(cx, |ws, cx| ws.activate(tab, window, cx));
            return;
        }
    }
    if crate::windows::reveal(space, Some(&tab), cx) {
        return;
    }
    // Fenêtre d'onglets : jamais d'autre espace chez elle ; la complète de l'espace s'ouvre sur
    // l'onglet.
    if shell.kind == WinKind::Tabs {
        if let Some(doc) = crate::windows::space_doc(space, cx) {
            doc.update(cx, |d, cx| d.activate(&tab, cx));
        }
        let full = crate::windows::full_window_of(space, cx);
        cx.spawn(async move |_, cx| {
            if let Some(handle) = full.await {
                cx.update(|cx| crate::windows::activate(handle, cx));
            }
        })
        .detach();
        return;
    }
    // Montré par une autre fenêtre : elle passe devant, son onglet actif ne change pas (un espace
    // par fenêtre).
    if let Some((window_id, other)) =
        Link::global(cx).and_then(|l| l.read(cx).window_showing(space))
        && window_id != shell.window_id
    {
        crate::windows::activate(other, cx);
        return;
    }
    let name = if space.is_empty() {
        layout::MAIN.to_owned()
    } else {
        layout::workspace_layout(space)
    };
    let doc = Link::global(cx).and_then(|link| {
        link.read(cx)
            .docs()
            .find(|(n, _)| n.as_ref() == name)
            .map(|(_, d)| d.clone())
    });
    if let Some(doc) = doc {
        doc.update(cx, |d, cx| d.activate(&tab, cx));
    }
    shell.activate_workspace(space, true, window, cx);
}

impl Render for JumpPalette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sections = self
            .candidates
            .as_ref()
            .and_then(|c| {
                model::sections(c, &self.query, &self.filter, &self.shown, self.mode).ok()
            })
            .unwrap_or_default();
        self.rows = sections
            .iter()
            .map(|s| s.rows.iter().map(|r| r.target.clone()).collect())
            .collect();
        let targets = self.rows.clone();
        let theme = cx.theme();
        let (muted, chip_bg, border) = (theme.muted_foreground, theme.secondary, theme.border);
        let empty = self.empty_text();
        let chips = self.chips();
        let this = cx.weak_entity();
        let mut command = Command::new(&self.state)
            .filterable(false)
            .placeholder(match self.mode {
                Mode::Jump => "Aller à un espace, un onglet, un projet…",
                Mode::NewWindow => "Espace à ouvrir dans une nouvelle fenêtre…",
            })
            .aria_label("Palette de saut")
            .bordered(false)
            .empty(move |_, _, _| div().p_3().text_color(muted).child(empty));
        if !chips.is_empty() {
            let this = this.clone();
            command =
                command.header(move |_, _, _| {
                    h_flex().flex_wrap().gap_1().px_3().pt_2().children(
                        chips
                            .iter()
                            .enumerate()
                            .map(|(ix, (filter, name, active))| {
                                let (filter, this) = (filter.clone(), this.clone());
                                let label = if *active {
                                    format!("Filtre : {name}")
                                } else {
                                    name.clone()
                                };
                                div()
                                    .id(("jump-filter", ix))
                                    .role(Role::Button)
                                    .aria_label(label)
                                    .aria_selected(*active)
                                    .px_2()
                                    .rounded_full()
                                    .text_xs()
                                    .border_1()
                                    .border_color(border)
                                    // Neutre : l'ambre est réservé au focus, au non-lu, au setup et au glisser.
                                    .when(*active, |chip| chip.bg(chip_bg))
                                    .child(name.clone())
                                    .on_click(move |_, _, cx| {
                                        this.update(cx, |v, cx| {
                                            v.filter = filter.clone();
                                            cx.notify();
                                        })
                                        .ok();
                                    })
                            }),
                    )
                });
        }
        for section in sections {
            let heading = section.kind.heading();
            let group = if heading.is_empty() {
                CommandGroup::new()
            } else {
                CommandGroup::new().label(heading)
            };
            command = command.group(group.items(section.rows.into_iter().map(|row| {
                let spoken = if row.detail.is_empty() {
                    row.label.clone()
                } else {
                    format!("{}, {}", row.label, row.detail)
                };
                // Lu par le lecteur d'écran : la ligne du kit (`ListBoxOption`, sélectionnée quand
                // surlignée) porte ce nom. Pas d'`aria_active_descendant` : gpui ne l'honore que
                // sous un ancêtre focalisé, et le focus reste au champ, voisin de la liste.
                CommandItem::new().label(spoken).child(move |_, _| {
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_3()
                        .child(div().flex_1().min_w_0().truncate().child(row.label.clone()))
                        .child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(muted)
                                .child(row.detail.clone()),
                        )
                })
            })));
        }
        let on_query = this.clone();
        let command = command
            .on_query(move |query, _, cx| {
                on_query
                    .update(cx, |v, cx| {
                        v.query = query.to_owned();
                        cx.notify();
                    })
                    .ok();
            })
            .on_confirm(move |ix, window, cx| {
                let Some(target) = targets.get(ix.section).and_then(|s| s.get(ix.row)) else {
                    return;
                };
                let target = target.clone();
                this.update(cx, |v, cx| v.confirm(target, window, cx)).ok();
            });
        div()
            .key_context("JumpPalette")
            .on_action(cx.listener(|v, _: &SelectNext, w, cx| v.step(true, w, cx)))
            .on_action(cx.listener(|v, _: &SelectPrev, w, cx| v.step(false, w, cx)))
            .on_action(cx.listener(|v, _: &NextFilter, _, cx| v.cycle_filter(true, cx)))
            .on_action(cx.listener(|v, _: &PrevFilter, _, cx| v.cycle_filter(false, cx)))
            .child(command)
    }
}

#[cfg(test)]
pub(crate) mod tests;
