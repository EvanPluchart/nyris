//! Vue racine de la fenêtre principale : barre de titre, barre de gauche, zone principale, barre de
//! droite et barre d'état, avec l'état du démon en direct.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, Context, Div, Entity, FocusHandle, MouseButton, MouseDownEvent, NavigationDirection, Role,
    SharedString, Stateful, Subscription, Task, Window, div, prelude::*, px, svg,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::resizable::{ResizableState, h_resizable, resizable_panel};
use gpui_kit::component::{ActiveTheme as _, TitleBar, WindowExt as _, h_flex, v_flex};
use nyris_runtime::client::{ClientError, Connection};
use nyris_runtime::layout::{self, Axis};
use nyris_ui::zoom::scaled;

use crate::commands::{
    AccelerateGitGraph, GitAbort, GitAmend, GitCommit, GitCommitAndPush, GitContinue, GitFetch,
    GitForcePush, GitPublish, GitPull, GitPush, GitSkip, GitStash, GitStashPop, GitSync, GitUndo,
    OpenCleanupPreview, OpenDiskSpace, OpenGitGraph, ShowSourceControl, TogglePortsPanel,
    ToggleRightSidebar,
};
use crate::commands::{
    AddProject, ChooseTabColor, ClearPaneTitle, ClearTabTitle, CloneRepository, CloseOtherTabs,
    ClosePane, CloseTab, CloseTabsToRight, CopyTerminalContext, CopyWorkspaceBranch,
    CopyWorkspacePath, CreateRepository, CreateReview, DeleteWorkspace, EqualizePanes,
    FocusNextPane, FocusNextRegion, FocusPrevPane, FocusPrevRegion, FontSizeDecrease,
    FontSizeIncrease, FontSizeReset, ForgeRefresh, ForgetWorkspace, GoToTab1, GoToTab2, GoToTab3,
    GoToTab4, GoToTab5, GoToTab6, GoToTab7, GoToTab8, GoToTab9, GoToWorkspace1, GoToWorkspace2,
    GoToWorkspace3, GoToWorkspace4, GoToWorkspace5, GoToWorkspace6, GoToWorkspace7, GoToWorkspace8,
    GoToWorkspace9, HideProject, HistoryBack, HistoryForward, ImportFromOrca, ImportTerminalConfig,
    MovePaneToNewTab, MoveSpaceToNewWindow, MoveTabLeft, MoveTabRight, MoveTabToNewWindow,
    MoveTabToSplit, NewTerminal, NewWindow, NewWorkspace, NewWorkspaceFromItem, NextTab,
    NextTabSameKind, NextWorkspace, OpenJumpPalette, OpenPalette, OpenQuickCommands, OpenReview,
    OpenReviewInBrowser, OpenSettings, PrevTab, PrevTabSameKind, PrevWorkspace, ProjectSettings,
    RecentTab, RemoveProject, RenamePane, RenameTab, RenameWorkspace, RerunFailedChecks,
    ResetLayout, RetryDaemon, ReturnTabToMainWindow, RevealWorkspace, RunSetup,
    SendFailuresToTerminal, ShowForgeStatus, ShowReview, SplitDown, SplitRight, TerminalClear,
    TerminalCopy, TerminalFind, TerminalFindNext, TerminalFindPrevious, TerminalPaste,
    TerminalReset, TerminalSelectAll, TerminalSelectMode, ToggleAllProjects,
    ToggleFloatingTerminal, TogglePinTab, TogglePinWorkspace, ToggleSidebar, ToggleWorkspaceUnread,
    ToggleZoomPane,
};
use crate::daemon_link::{Link, LinkEvent};
use crate::daemon_state::DaemonState;
use crate::floating::Floating;
use crate::gpui_tokio::Tokio;
use crate::history::{History, NO_SPACE};
use crate::jump::open_jump_palette;
use crate::keymap::shortcut_text;
use crate::menus::{AppSettings, show_toast};
use crate::palette::open_palette;
use crate::parking::{Policy, TabKey};
use crate::regions::Region;
use crate::right_bar::{self, RightBar};
use crate::sidebar::model::{self, ProjectsModel, ProjectsStatus};
use crate::sidebar::plan::{Plan, Row};
use crate::sidebar::state::{DEFAULT_WIDTH, MAX_WIDTH, MIN_WIDTH, clamp_width};
use crate::sidebar::view::{SidebarEvent, SidebarView};
use crate::sidebar::{
    add, clone, delete, drag, import, menu, new_workspace, pending, project_settings, setup_invite,
    trust,
};
use crate::space_doc::{Scope, SpaceDoc};
use crate::tab_area::{Emptied, SpaceGone, TabArea};
use crate::tab_bar::OpenMenu as OpenTabMenu;
use crate::tab_switcher::{self, RecentTabBack, TabSwitcher};
use crate::terminal::view::offline_hint;
use crate::windows::doc::WinKind;

/// Hauteur de la barre d'état à 100 % (le terminal flottant ne la couvre jamais) ; peinte au zoom
/// de l'interface (`nyris_ui::zoom::scaled`).
pub(crate) const STATUS_BAR_HEIGHT: f32 = 24.;

/// Espace branché à la connexion : au premier branchement de la fenêtre, celui que rend le démon
/// (`offered`), aux suivants l'espace courant ; `main` (`""`) s'il n'existe pas (plus).
fn space_on_connect(
    first: bool,
    current: &str,
    offered: Option<&str>,
    exists: impl Fn(&str) -> bool,
) -> String {
    let wanted = if first {
        offered.unwrap_or("")
    } else {
        current
    };
    if !wanted.is_empty() && exists(wanted) {
        wanted.to_owned()
    } else {
        String::new()
    }
}

/// Raccourcis annoncés par la coquille (barre de titre, état vide), lus dans le keymap : `None`
/// quand la commande n'a plus de raccourci (désactivé par `null` dans `keybindings.json`).
#[derive(Debug, PartialEq)]
struct Hints {
    palette: Option<String>,
    settings: Option<String>,
    new_terminal: Option<String>,
}

/// Espace qu'une fenêtre montre à son premier branchement.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum StartSpace {
    /// Celui que rend le démon (J3).
    LastActive,
    /// Aucun : l'état vide « Choisir un espace » (nouvelle fenêtre, espace déjà montré ailleurs).
    Empty,
    /// Celui-ci (`""` : hors projet), fenêtre restaurée.
    Space(String),
}

/// Ce qu'une fenêtre reçoit à son ouverture.
pub(crate) struct WindowInit {
    /// Identifiant de son enregistrement dans `ui.windows`.
    pub id: String,
    pub kind: WinKind,
    pub space: StartSpace,
}

#[cfg(test)]
impl WindowInit {
    /// La première fenêtre d'un test, sur l'espace que rend le démon.
    pub(crate) fn first() -> Self {
        WindowInit {
            id: "w-test".into(),
            kind: WinKind::Full,
            space: StartSpace::LastActive,
        }
    }
}

pub struct Shell {
    /// Identifiant de la fenêtre dans `ui.windows`.
    pub(crate) window_id: String,
    /// Complète, ou fenêtre d'onglets : sans barre de gauche, sa zone ne montre que ses onglets
    /// (`Scope::Window`), les actions d'espace vont à la fenêtre complète de l'espace (C5).
    pub(crate) kind: WinKind,
    /// Espace du premier branchement, pris par lui.
    start: Option<StartSpace>,
    /// Liaison au démon de l'app : connexion, état, projets, documents des espaces.
    pub(crate) link: Entity<Link>,
    /// Racine (contexte `Workspace`), qui porte les actions de la fenêtre.
    pub(crate) focus_handle: FocusHandle,
    /// Une par région, dans l'ordre de `Region::ALL`.
    regions: [FocusHandle; 5],
    pub(crate) sidebar_open: bool,
    /// Espace affiché (`main` ou celui d'un projet), l'une des `areas` ; `None` : l'état vide
    /// « Choisir un espace ».
    pub(crate) workspace: Option<Entity<TabArea>>,
    /// Zone d'onglets de chaque espace visité, par disposition : un espace quitté garde ses vues
    /// selon la règle de stationnement (spec J4 §5.5).
    pub(crate) areas: HashMap<SharedString, Entity<TabArea>>,
    /// Terminal flottant, par-dessus la zone principale ; caché au lancement.
    pub(crate) floating: Entity<Floating>,
    /// Projets du démon et document de la barre (ceux de `link`).
    pub(crate) projects: Entity<ProjectsModel>,
    /// Espaces visités dans cette fenêtre : précédent et suivant, récents (⌘J).
    pub(crate) history: History,
    /// Barre de projets, dans la région « Barre de gauche ».
    pub(crate) sidebar: Entity<SidebarView>,
    /// Barre de droite : fenêtre complète seulement ; peinte si le démon annonce `git.v1`.
    pub(crate) right_bar: Option<Entity<RightBar>>,
    /// Ligne barre de gauche | zone principale | barre de droite et ses poignées ; refaite quand
    /// `painted` change (zoom, largeurs, ouverture de la barre de droite) : un panneau ne relit sa
    /// taille qu'à sa première image.
    resizable: Entity<ResizableState>,
    painted: (f32, f32, bool, f32),
    sidebar_width: f32,
    was_empty: bool,
    /// Lancement (`new`) : le premier panneau prendra le focus s'il est encore à la racine
    /// (`watch`).
    launch_focus: bool,
    /// Titre posé sur la fenêtre, pour ne le reposer qu'à un changement ; nomme aussi son entrée du
    /// menu « Fenêtre ».
    pub(crate) window_title: String,
    /// La fenêtre s'est déjà branchée au démon : une reconnexion garde l'espace courant.
    attached: bool,
    /// Dernière activation envoyée au démon ; la suivante l'attend (ordre gardé).
    activation: Task<()>,
    /// Surcouche de Ctrl-Tab ouverte (`tab_switcher`).
    pub(crate) switcher: Option<TabSwitcher>,
    /// Sonde périodique de la barre en cours (lecteur d'écran branché, `probe_while_a11y`).
    a11y_probing: bool,
    /// Menu de la barre d'état, s'il est ouvert.
    pub(crate) status_menu: Option<crate::status_bar::Menu>,
    /// Une observation par zone d'onglets, par disposition : ses onglets cachés changés, la
    /// minuterie suit.
    _areas: HashMap<SharedString, Subscription>,
    /// Observateur « vide » et abonnement `SpaceGone` de l'espace affiché, refaits à chaque changement.
    _watch: Option<[Subscription; 2]>,
    /// Fenêtre d'onglets : sa zone vidée (`Emptied`), la fenêtre se ferme.
    _emptied: Option<Subscription>,
    /// Barre de droite changée : la ligne suit.
    _right: Option<Subscription>,
    /// Flottant vidé ; instantané relu ; espace choisi dans la barre ; focus perdu ; état et
    /// événements de la liaison ; focus entré dans la barre d'onglets.
    _observe: [Subscription; 8],
}

/// Attente avant de rattraper un focus perdu : un dialogue qui se ferme le rend lui-même à la fin de
/// sa transition (250 ms).
const FOCUS_LOST: Duration = Duration::from_millis(300);
/// Sonde de la barre pendant qu'un lecteur d'écran est branché.
const A11Y_PROBE_EVERY: Duration = Duration::from_secs(2);

impl Shell {
    /// `build` puis `launch`. L'ouverture des fenêtres de l'app suit sa fenêtre entre les deux
    /// (`windows::open_window`).
    #[cfg(test)]
    pub fn new(init: WindowInit, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut shell = Self::build(&init, window, cx);
        shell.launch(window, cx);
        shell
    }

    /// Lancement : le premier panneau prendra le focus s'il est encore libre. La liaison déjà prête
    /// (son `Connected` passé) : la fenêtre se branche tout de suite ; sinon à l'événement. Jamais
    /// de connexion ici : `windows::launch` la fait, une fois.
    pub(crate) fn launch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.launch_focus = true;
        if self.link.read(cx).ready() {
            self.connected(true, window, cx);
        }
    }

    /// La coquille sans connexion au démon (les tests s'arrêtent là). Focus sur la racine : aucune
    /// région n'a d'anneau tant que F6 n'en a pas choisi une. La liaison de l'app doit exister
    /// (`main.rs` l'installe avant toute fenêtre).
    pub(crate) fn build(init: &WindowInit, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let link = Link::global(cx).expect("liaison installée avant la fenêtre");
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        // Les indications de raccourcis se lisent dans l'arbre de la dernière image, vide à la
        // première : une image de plus, sans attendre un changement d'état du démon.
        let this = cx.entity_id();
        window.on_next_frame(move |_, cx| cx.notify(this));
        // Son premier panneau ne prend pas le focus lui-même : `watch` le lui donne s'il est libre.
        // Liaison prête : le branchement, tout de suite, monte et lit l'espace de départ, rien
        // n'est monté d'avance. Sinon (lancement), `main` en attendant la connexion, comme en J3.
        // Le flottant est partagé : branché par la première fenêtre, jamais relu par les suivantes
        // (C4).
        let ready = link.read(cx).ready();
        // Fenêtre d'onglets : jamais `main` en attendant, sa zone est montée plus bas.
        let empty = init.space == StartSpace::Empty || init.kind == WinKind::Tabs;
        let (main, floating, projects) = link.update(cx, |link, cx| {
            let floating = if link.docs().any(|(name, _)| name == layout::FLOATING) {
                link.doc_entry(layout::FLOATING, "", false, cx)
            } else {
                link.doc(layout::FLOATING, "", false, cx)
            };
            (
                (!ready && !empty).then(|| link.doc(layout::MAIN, "", false, cx)),
                floating,
                link.projects.clone(),
            )
        });
        // Avec la fenêtre : un toast d'avertissement des statuts a où paraître.
        crate::sidebar::statuses::load(&projects, cx);
        let regions: [FocusHandle; 5] = std::array::from_fn(|_| cx.focus_handle());
        let workspace = main.map(|main| {
            let name = main.read(cx).name.clone();
            (name, Self::area(main, &regions, Scope::Full, window, cx))
        });
        let floating = cx.new(|cx| Floating::new(floating, window, cx));
        // État du démon : la barre d'état le montre.
        let state = cx.observe(&link, |_, _, cx| cx.notify());
        // États des agents (J6c) : titre de la fenêtre et « vu » suivent.
        let agents = crate::agent_badge::AgentStates::install(cx);
        let agents = cx.observe(&agents, |_, _, cx| cx.notify());
        let events = cx.subscribe_in(&link, window, Self::link_event);
        // Dernier panneau du flottant fermé : il se cache.
        let emptied = cx.subscribe_in(
            &floating.read(cx).workspace.clone(),
            window,
            |shell, _, _: &Emptied, window, cx| shell.hide_floating(window, cx),
        );
        // Instantané relu sans l'espace affiché (projet retiré, espace oublié) : retour à `main` ;
        // les zones d'onglets des espaces disparus sont lâchées. Largeur du document changée
        // (chargée, glissée, venue d'ailleurs) : la barre la prend.
        let gone = cx.observe_in(&projects, window, |shell, projects, window, cx| {
            let width = projects.read(cx).state().width;
            if width != shell.sidebar_width {
                shell.sidebar_width = width;
                cx.notify();
            }
            let current = shell.shown_space(cx).unwrap_or_default();
            let projects = projects.read(cx);
            let Some(snapshot) = projects
                .snapshot()
                .filter(|_| projects.status() == ProjectsStatus::Ready)
            else {
                return;
            };
            let deleted = |id: &str| !snapshot.workspaces.iter().any(|w| w.id == id);
            let gone = !current.is_empty() && deleted(&current);
            let dropped: Vec<SharedString> = shell
                .areas
                .keys()
                .filter(|name| layout::layout_workspace_id(name).is_some_and(deleted))
                .cloned()
                .collect();
            if gone {
                shell.fall_back(window, cx);
                if shell.kind == WinKind::Tabs {
                    return;
                }
            }
            if !dropped.is_empty() {
                for name in &dropped {
                    shell.areas.remove(name);
                    shell._areas.remove(name);
                }
                shell.schedule_parking(cx);
            }
        });
        let shown = workspace.as_ref().map(|_| String::new());
        let window_id = init.id.clone();
        let sidebar = cx.new(|cx| {
            let mut view = SidebarView::new(projects.clone(), window, cx);
            view.window_id = window_id;
            view.active = shown;
            view
        });
        let activate = cx.subscribe_in(
            &sidebar,
            window,
            |shell, _, event, window, cx| match event {
                SidebarEvent::Activate(id) => shell.activate_workspace(id, true, window, cx),
                SidebarEvent::Rename { id, name } => menu::commit_rename(shell, id, name, cx),
                SidebarEvent::ShowProject(id) => menu::show_project(shell, id, cx),
                SidebarEvent::Pending(action) => {
                    pending::run(shell, (**action).clone(), window, cx)
                }
                SidebarEvent::ReviewSetup(id) => setup_invite::review(shell, id, window, cx),
                SidebarEvent::IgnoreSetup(id) => setup_invite::ignore(shell, id, cx),
                SidebarEvent::Delete(id) => delete::delete_workspace(shell, id, true, window, cx),
                SidebarEvent::Drop(e) => drag::apply(shell, e, cx),
            },
        );
        let lost = cx.on_focus_lost(window, Self::focus_lost);
        // Focus entré dans la barre d'onglets : ses onglets sondés, leur libellé lu dit s'ils ont une
        // commande en cours (clavier et lecteur d'écran ont ce que la souris a au survol).
        let bar = cx.on_focus_in(&regions[Region::Tabs as usize], window, |shell, _, cx| {
            if let Some(ws) = &shell.workspace {
                ws.update(cx, |ws, cx| ws.probe_bar(cx));
            }
        });
        let watch = workspace
            .as_ref()
            .map(|(_, ws)| Self::watch(ws, window, cx));
        let observe = workspace.as_ref().map(|(name, ws)| {
            let observe = cx.observe(ws, |shell, _, cx| shell.schedule_parking(cx));
            (name.clone(), observe)
        });
        // État relu de l'enregistrement de la fenêtre, s'il existe déjà (fenêtre restaurée).
        let right_bar = (init.kind == WinKind::Full).then(|| {
            let state = link.read(cx).record(&init.id).and_then(|r| r.right.clone());
            let focus = regions[Region::RightBar as usize].clone();
            let me = cx.weak_entity();
            let changes =
                cx.new(|cx| crate::source_control::ScPanel::new(me.clone(), &focus, window, cx));
            let review =
                cx.new(|cx| crate::review::panel::ReviewPanel::new(me.clone(), &focus, window, cx));
            let ports = cx.new(|cx| crate::ports_panel::PortsPanel::new(me, &focus, window, cx));
            cx.new(|_| {
                RightBar::new(
                    init.id.clone(),
                    focus,
                    state.as_ref(),
                    changes,
                    review,
                    ports,
                )
            })
        });
        let right = right_bar
            .as_ref()
            .map(|bar| cx.observe(bar, |_, _, cx| cx.notify()));
        let mut shell = Self {
            window_id: init.id.clone(),
            kind: init.kind,
            start: Some(init.space.clone()),
            link,
            focus_handle,
            regions,
            sidebar_open: init.kind == WinKind::Full,
            areas: workspace.iter().cloned().collect(),
            workspace: workspace.map(|(_, ws)| ws),
            floating,
            projects,
            history: History::default(),
            sidebar,
            right_bar,
            resizable: cx.new(|_| ResizableState::default()),
            painted: (0., 0., false, 0.),
            sidebar_width: DEFAULT_WIDTH,
            was_empty: true,
            launch_focus: false,
            window_title: String::new(),
            attached: false,
            activation: Task::ready(()),
            a11y_probing: false,
            switcher: None,
            status_menu: None,
            _areas: observe.into_iter().collect(),
            _watch: watch,
            _emptied: None,
            _right: right,
            _observe: [emptied, gone, activate, lost, state, events, bar, agents],
        };
        if let (WinKind::Tabs, StartSpace::Space(space)) = (init.kind, &init.space) {
            shell.mount_tabs(space, window, cx);
        }
        shell
    }

    /// Fenêtre d'onglets : la zone de ses onglets dans le document de `space` (celui de la liaison).
    /// Relu seulement si aucune fenêtre complète ne montre l'espace et qu'il n'a jamais été chargé :
    /// sinon une relecture chevaucherait l'écriture de la clé ou un chargement en cours.
    fn mount_tabs(&mut self, space: &str, window: &mut Window, cx: &mut Context<Self>) {
        let name = Self::layout_of(space);
        let dir = self
            .projects
            .read(cx)
            .snapshot()
            .and_then(|s| s.workspaces.iter().find(|w| w.id == space))
            .map(|w| w.path.clone())
            .unwrap_or_default();
        let shown = self.link.read(cx).window_showing(space).is_some();
        let doc = self.link.update(cx, |link, cx| {
            let doc = link.doc_entry(&name, &dir, false, cx);
            if !shown && doc.read(cx).loaded.count == 0 {
                // Lu sans lancer l'espace : un terminal neuf (« jamais d'écran vide ») irait dans la
                // complète, qu'aucune fenêtre ne montre ; la première complète qui le montre le fera.
                let doc = link.doc(&name, &dir, false, cx);
                doc.update(cx, |d, _| d.hold_launch());
                doc
            } else {
                doc
            }
        });
        // Ouverte hors de `load_windows` et d'`open_tab_window` (enregistrement posé à la main) :
        // vivante pour son document dès maintenant. Sans écriture.
        let id = self.window_id.clone();
        if !doc.read(cx).windows.contains_key(&id) {
            doc.update(cx, |d, cx| d.attach_window(id, None, cx));
        }
        let scope = Scope::Window(self.window_id.clone());
        let area = Self::area(doc, &self.regions, scope, window, cx);
        let name = SharedString::from(name);
        let observe = cx.observe(&area, |shell, _, cx| shell.schedule_parking(cx));
        self._areas.insert(name.clone(), observe);
        self.areas.insert(name, area.clone());
        self._watch = Some(Self::watch(&area, window, cx));
        self._emptied = Some(
            cx.subscribe_in(&area, window, |_, _, _: &Emptied, window, _| {
                window.remove_window()
            }),
        );
        // Document déjà chargé (montré par la complète, restauré) : ses vues tout de suite.
        area.update(cx, |a, cx| a.sync(window, cx));
        self.workspace = Some(area);
        self.sidebar
            .update(cx, |v, _| v.active = Some(space.to_owned()));
    }

    /// Fenêtre d'onglets : `action` (une action d'espace) envoyée à la fenêtre complète de son
    /// espace, ouverte au besoin et mise au premier plan (C5) ; vrai. Ailleurs : faux, rien.
    ///
    /// Règle des actions transmises : leur gestionnaire lit sa cible (ligne choisie de la barre)
    /// de façon synchrone. La ligne de la complète n'est prêtée à l'espace de la fenêtre d'onglets
    /// que le temps de l'appel : lue après un `cx.defer` ou un `cx.spawn`, elle serait déjà rendue à
    /// l'utilisateur, et l'action viserait son espace (une suppression viserait le mauvais).
    pub(crate) fn forward_to_full(
        &mut self,
        action: Box<dyn gpui::Action>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.kind != WinKind::Tabs {
            return false;
        }
        let space = self.current_space(cx);
        let full = crate::windows::full_window_of(&space, cx);
        cx.spawn(async move |_, cx| {
            let Some(handle) = full.await else {
                return;
            };
            cx.update(|cx| {
                crate::windows::activate(handle, cx);
                let shell = Link::global(cx).and_then(|l| {
                    let l = l.read(cx);
                    l.shells().into_iter().find(|(_, h, _)| *h == handle)
                });
                handle
                    .update(cx, |_, window, cx| {
                        // Sans focus (fenêtre neuve), l'action partirait de la racine de gpui,
                        // au-dessus des écouteurs de la coquille.
                        if window.focused(cx).is_none()
                            && let Some((.., shell)) = &shell
                        {
                            window.focus(&shell.read(cx).focus_handle.clone(), cx);
                        }
                        // Barre focalisée : les actions de carte viseraient sa ligne sélectionnée.
                        // Le temps de l'action, elle passe sur l'espace de la fenêtre d'onglets (N4),
                        // puis revient : la ligne de l'utilisateur ne bouge pas derrière lui (M2).
                        let sidebar = shell.as_ref().map(|(.., s)| s.read(cx).sidebar.clone());
                        let focused = window.focused(cx);
                        if let (Some(sidebar), Some(focused)) = (sidebar, focused)
                            && sidebar.read(cx).focus_handle().contains_focused(window, cx)
                        {
                            let key = if space.is_empty() {
                                crate::sidebar::plan::OUT_OF_PROJECT.to_owned()
                            } else {
                                format!("ws:{space}")
                            };
                            let before = sidebar.update(cx, |v, _| v.selected.replace(key));
                            // Synchrone : `Window::dispatch_action` différerait l'action après le
                            // retour de la ligne.
                            focused.dispatch_action(action.as_ref(), window, cx);
                            sidebar.update(cx, |v, cx| {
                                // Champ de renommage ouvert sur cet espace (l'action l'a ouvert) : la
                                // ligne le suit. Ouvert ailleurs, ou aucun : la ligne revient.
                                if v.editing_id() != Some(space.as_str()) {
                                    v.selected = before;
                                }
                                cx.notify();
                            });
                            return;
                        }
                        window.dispatch_action(action, cx)
                    })
                    .ok();
            });
        })
        .detach();
        true
    }

    /// Zone d'onglets de la portée `scope` de `doc`, sa barre dans la région « Onglets ».
    fn area(
        doc: Entity<SpaceDoc>,
        regions: &[FocusHandle; 5],
        scope: Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TabArea> {
        let region = regions[Region::Tabs as usize].clone();
        cx.new(|cx| {
            let mut area = TabArea::for_doc(doc, scope, window, cx);
            area.region = Some(region);
            area
        })
    }

    /// Abonnements à l'espace affiché `ws`. Dernier panneau fermé : le focus, qui y était, va à la
    /// liste de la barre de gauche ouverte qui montre des projets (spec J3 §6), sinon à la racine
    /// (où vivent les raccourcis) ; rien s'il est ailleurs (barre de gauche, barre d'état, dialogue,
    /// terminal flottant). Espace disparu chez le démon : retour à `main`.
    fn watch(
        ws: &Entity<TabArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 2] {
        let observe = cx.observe_in(ws, window, |shell, ws, window, cx| {
            let empty = ws.read(cx).is_empty(cx);
            let elsewhere = window.has_active_dialog(cx)
                || shell.floating.read(cx).contains_focus(window, cx)
                || [Region::Sidebar, Region::RightBar, Region::StatusBar]
                    .into_iter()
                    .any(|r| shell.region(r).contains_focused(window, cx));
            if empty && !shell.was_empty && !elsewhere {
                let list = shell.sidebar_list(cx).filter(|_| shell.sidebar_open);
                window.focus(list.as_ref().unwrap_or(&shell.focus_handle), cx);
            }
            // Premier panneau du lancement : il prend le focus resté à la racine, à la région
            // principale (F6) ou nulle part, jamais celui qu'un dialogue, la barre ou le flottant
            // a pris entre-temps.
            if !empty && std::mem::take(&mut shell.launch_focus) {
                let free = !window.has_active_dialog(cx)
                    && window.focused(cx).is_none_or(|f| {
                        f == shell.focus_handle || f == *shell.region(Region::Main)
                    });
                if free {
                    ws.update(cx, |ws, cx| ws.focus_active(window, cx));
                }
            }
            shell.was_empty = empty;
            cx.notify();
        });
        let gone = cx.subscribe_in(ws, window, |shell, _, _: &SpaceGone, window, cx| {
            shell.fall_back(window, cx)
        });
        [observe, gone]
    }

    /// Connexion au démon de l'app ; `None` hors ligne.
    pub(crate) fn connection(&self, cx: &App) -> Option<Arc<Connection>> {
        self.link.read(cx).connection()
    }

    /// État du démon (barre d'état).
    pub(crate) fn daemon_state<'a>(&self, cx: &'a App) -> &'a DaemonState {
        &self.link.read(cx).daemon
    }

    /// Espace affiché : `""` pour `main`, sinon l'identifiant de l'espace du projet ; `None` :
    /// l'état vide.
    pub(crate) fn shown_space(&self, cx: &App) -> Option<String> {
        let ws = self.workspace.as_ref()?;
        Some(
            layout::layout_workspace_id(ws.read(cx).layout())
                .unwrap_or_default()
                .to_owned(),
        )
    }

    /// Titre de la fenêtre (`windows::title`) : nom de l'espace affiché et titre de l'onglet que
    /// montre la portée (`TabArea::shown_id`) ; `● ` si un onglet de la portée est non lu ou,
    /// fenêtre complète, un espace qu'aucune fenêtre complète ne montre (disparu ou de projet
    /// masqué exclus : rien ne l'effacerait).
    fn title(&self, cx: &App) -> String {
        use crate::windows::title::window_title;
        let area = self.workspace.as_ref().map(|ws| ws.read(cx));
        let tab = area
            .and_then(|a| a.shown_id(cx).map(|tab| a.tab_title(&tab, cx)))
            .filter(|t| !t.is_empty());
        let snap = self.projects.read(cx).snapshot();
        let space = self.shown_space(cx);
        let name = space.as_deref().and_then(|id| match id {
            "" => Some("Hors projet".to_owned()),
            id => snap?
                .workspaces
                .iter()
                .find(|w| w.id == id)
                .map(crate::sidebar::plan::label),
        });
        let tab_unread =
            area.is_some_and(|a| a.doc.read(cx).tabs_in(&a.scope).iter().any(|t| t.unread));
        let space_unread = self.kind == WinKind::Full
            && snap.is_some_and(|snap| {
                // Fenêtres complètes seules : une fenêtre d'onglets ne montre pas son espace.
                let shown = self.link.read(cx).spaces_elsewhere(&self.window_id);
                snap.workspaces.iter().any(|w| {
                    w.unread
                        && !shown.contains(&w.id)
                        && space.as_deref() != Some(w.id.as_str())
                        && crate::jump::model::live(snap, &w.id)
                })
            });
        // Agents des terminaux des onglets que montre la fenêtre (J6c).
        let agents = crate::agent_badge::AgentStates::global(cx).map(|m| m.read(cx));
        let states: Vec<&nyris_protocol::v1::AgentState> = match (area, agents) {
            (Some(a), Some(m)) => a
                .doc
                .read(cx)
                .tabs_in(&a.scope)
                .iter()
                .flat_map(|t| t.tree.leaf_ids())
                .filter_map(|id| m.state(id))
                .collect(),
            _ => Vec::new(),
        };
        window_title(
            self.kind,
            name.as_deref(),
            tab.as_deref(),
            crate::windows::title::marker(tab_unread || space_unread, &states),
        )
    }

    /// Terminaux que la fenêtre montre à l'écran : panneaux de l'onglet affiché de sa zone (le
    /// panneau agrandi seul), et ceux de l'onglet du flottant s'il est montré.
    pub(crate) fn shown_terminals(&self, cx: &App) -> Vec<String> {
        let panes = |area: &Entity<TabArea>| -> Vec<String> {
            let area = area.read(cx);
            let doc = area.doc.read(cx);
            let Some(tab) = doc.shown(&area.scope) else {
                return Vec::new();
            };
            match crate::tab_area::zoomed_leaf(tab) {
                Some(zoomed) => vec![zoomed.to_owned()],
                None => tab.tree.leaf_ids().into_iter().map(str::to_owned).collect(),
            }
        };
        let mut out = self.workspace.as_ref().map(panes).unwrap_or_default();
        let floating = self.floating.read(cx);
        if floating.visible {
            out.extend(panes(&floating.workspace));
        }
        out
    }

    /// `shown_space`, l'état vide lu comme « Hors projet » (projet ou dossier par défaut).
    pub(crate) fn current_space(&self, cx: &App) -> String {
        self.shown_space(cx).unwrap_or_default()
    }

    /// Disposition de l'espace `id` (`""` : `main`).
    pub(crate) fn layout_of(id: &str) -> String {
        if id.is_empty() {
            layout::MAIN.to_owned()
        } else {
            layout::workspace_layout(id)
        }
    }

    /// L'autre fenêtre complète qui montre `id`, s'il y en a une.
    fn shown_elsewhere(&self, id: &str, cx: &App) -> Option<gpui::AnyWindowHandle> {
        self.link
            .read(cx)
            .window_showing(id)
            .filter(|(w, _)| *w != self.window_id)
            .map(|(_, handle)| handle)
    }

    /// Repli de l'espace affiché disparu : « Hors projet », ou l'état vide s'il est montré ailleurs
    /// (jamais le focus volé par l'autre fenêtre).
    fn fall_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Fenêtre d'onglets : son espace parti, elle se ferme.
        if self.kind == WinKind::Tabs {
            window.remove_window();
            return;
        }
        if self.shown_elsewhere("", cx).is_some() {
            if let Some(shown) = self.shown_space(cx) {
                self.release_space(&shown, window, cx);
            }
        } else {
            self.activate_workspace("", false, window, cx);
        }
    }

    /// Affiche l'espace `id` (`""` : `main`) ; inconnu de l'instantané : rien. Déjà affiché : le
    /// focus seulement. Sinon sa zone (gardée, ou neuve) remplace l'affichée, son document (gardé par
    /// la liaison) est relu, le démon retient l'espace comme dernier actif et l'historique de la
    /// fenêtre le note. `focus` : le panneau actif le prend, ou le flottant s'il est montré. Le repli
    /// sur `main` d'un espace disparu passe aussi par ici : comme un navigateur qui ouvre une page,
    /// il vide les espaces suivants de l'historique. Montré par une autre fenêtre complète : elle
    /// passe au premier plan, rien d'autre (un espace par fenêtre).
    pub fn activate_workspace(
        &mut self,
        id: &str,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Fenêtre d'onglets : jamais d'autre espace chez elle (décision 28). La complète qui montre
        // `id`, sinon une neuve sur lui, passe devant. Couvre ⌘J, la création d'espace, l'ajout de
        // projet et tout autre appelant.
        if self.kind == WinKind::Tabs {
            let full = crate::windows::full_window_of(id, cx);
            cx.spawn(async move |_, cx| {
                if let Some(handle) = full.await {
                    cx.update(|cx| crate::windows::activate(handle, cx));
                }
            })
            .detach();
            return;
        }
        if let Some(other) = self.shown_elsewhere(id, cx) {
            crate::windows::activate(other, cx);
            return;
        }
        let from = self.shown_space(cx);
        if self.show_space(from.as_deref(), id, focus, window, cx) {
            self.history.visit(from.as_deref().unwrap_or(NO_SPACE), id);
        }
    }

    /// Précédent (`back`) ou suivant de l'historique : le premier espace encore là (`space_alive`)
    /// et pas montré par une autre fenêtre (sauté, gardé), sans nouvelle visite. Rien : rien.
    pub(crate) fn history_step(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.shown_space(cx);
        if let Some(id) = self.history_target(back, current.as_deref(), cx) {
            self.show_space(current.as_deref(), &id, true, window, cx);
        }
    }

    /// Le pas d'historique depuis `current` (`None` : l'état vide), sans rien monter.
    fn history_target(&mut self, back: bool, current: Option<&str>, cx: &App) -> Option<String> {
        let from = current.unwrap_or(NO_SPACE);
        let projects = self.projects.read(cx);
        let alive = |id: &str| space_alive(projects, id);
        let link = self.link.read(cx);
        let me = self.window_id.as_str();
        let skip = |id: &str| link.window_showing(id).is_some_and(|(w, _)| w != me);
        if back {
            self.history.back(from, alive, skip)
        } else {
            self.history.forward(from, alive, skip)
        }
    }

    /// « Déplacer l'espace vers une nouvelle fenêtre » : la ligne d'espace sélectionnée si le focus
    /// est dans la barre, sinon l'espace affiché (« Hors projet » compris) ; un projet, ou l'état
    /// vide : rien.
    fn move_target(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::sidebar::menu::{Target, target};
        let sidebar = self.sidebar.read(cx);
        let in_bar = sidebar.focus_handle().contains_focused(window, cx);
        let out_row = sidebar.selected.as_deref() == Some(crate::sidebar::plan::OUT_OF_PROJECT);
        // « Hors projet » n'est pas dans l'instantané : `target` ne le rend jamais. Un espace
        // disparu : rien, comme son menu (`menu::window_items`).
        let space = match target(self, window, cx) {
            Some(Target::Space(ws)) => ws.gone_at.is_none().then_some(ws.id),
            Some(Target::Project(_)) => None,
            None if in_bar => out_row.then(String::new),
            None => self.shown_space(cx),
        };
        if let Some(space) = space {
            self.move_space_to_new_window(&space, window, cx);
        }
    }

    /// Fenêtre d'onglets : « Déplacer l'espace vers une nouvelle fenêtre » vise son espace, jamais
    /// la ligne sélectionnée dans la barre d'une complète. Montré par une complète : elle le
    /// déplace ; sinon une seule complète neuve sur lui, à côté de cette fenêtre.
    fn move_own_space(&mut self, cx: &mut Context<Self>) {
        // Sans zone (jamais attendu), `current_space` rendrait `""`, « Hors projet » : rien.
        let Some(space) = self.shown_space(cx) else {
            return;
        };
        let full = self
            .link
            .read(cx)
            .window_showing(&space)
            .and_then(|(id, handle)| {
                let shells = self.link.read(cx).shells();
                shells
                    .into_iter()
                    .find(|(w, ..)| *w == id)
                    .map(|(.., s)| (handle, s))
            });
        match full {
            // Différé : la complète, en lâchant l'espace, peut toucher cette coquille.
            Some((handle, shell)) => cx.defer(move |cx| {
                handle
                    .update(cx, |_, window, cx| {
                        shell.update(cx, |s, cx| s.move_space_to_new_window(&space, window, cx))
                    })
                    .ok();
            }),
            None if !crate::windows::refuse_new_window(cx) => {
                crate::windows::open_beside(&space, &self.window_id, cx)
            }
            None => {}
        }
    }

    /// L'espace `space` dans une nouvelle fenêtre complète (spec J4 §5.8, voie A). Montré ici : la
    /// fenêtre lâche ses vues (directement : elle est en cours de mise à jour, `claim_space` la
    /// saute), revient à l'espace précédent de son historique (`space` passe sur « suivant », sauté
    /// tant qu'une autre fenêtre le montre), sinon à l'état vide ; la nouvelle s'ouvre à ses bornes
    /// décalées de (28, 28). Montré par une autre fenêtre : elle passe devant. Aucun terminal tué ni
    /// relancé : les vues se rattachent. Démon trop ancien : refusé.
    pub(crate) fn move_space_to_new_window(
        &mut self,
        space: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Fenêtre d'onglets et son propre espace : elle ne lâche jamais sa zone (écran vide), c'est
        // la complète de l'espace qui part, ou une neuve qui s'ouvre.
        if self.kind == WinKind::Tabs && self.shown_space(cx).as_deref() == Some(space) {
            self.move_own_space(cx);
            return;
        }
        if let Some(other) = self.shown_elsewhere(space, cx) {
            crate::windows::activate(other, cx);
            return;
        }
        if crate::windows::refuse_new_window(cx) {
            return;
        }
        let back = if self.shown_space(cx).as_deref() == Some(space) {
            self.history_target(true, Some(space), cx)
        } else {
            None
        };
        // Gardé chaud ici sans être affiché : lâché aussi (un espace par fenêtre).
        self.release_space(space, window, cx);
        if let Some(back) = back {
            self.show_space(None, &back, true, window, cx);
        }
        crate::windows::open_beside(space, &self.window_id, cx);
    }

    /// Espaces récents de la fenêtre (⌘J), par activation, sans l'affiché ni un espace oublié ou
    /// disparu.
    pub(crate) fn recent_spaces(&self, cx: &App) -> Vec<String> {
        let current = self.shown_space(cx);
        let mut recent = self.history.recent(current.as_deref().unwrap_or(NO_SPACE));
        recent.retain(|id| space_alive(self.projects.read(cx), id));
        recent
    }

    /// `activate_workspace` sans l'historique ; vrai si l'espace affiché a changé. `current` :
    /// `None` dans l'état vide (« Hors projet » s'y ouvre).
    fn show_space(
        &mut self,
        current: Option<&str>,
        id: &str,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if current == Some(id) {
            if focus {
                self.focus_main(window, cx);
            }
            return false;
        }
        // Ctrl-Tab ouvert : il listait les onglets de l'espace quitté. Fermé avant le montage, qui
        // voit alors le focus rendu à la zone et le passe au nouvel espace, même sans `focus`
        // (espace supprimé, Ctrl tenu).
        tab_switcher::close(self, false, window, cx);
        // Jamais sous le flottant montré : c'est lui qui prend le focus.
        let shown = self.floating.read(cx).visible;
        if !self.mount(id, focus && !shown, window, cx) {
            return false;
        }
        if focus && shown {
            self.focus_main(window, cx);
        }
        if let Some(conn) = self.connection(cx) {
            self.tell_daemon(conn, id, cx);
        }
        self.projects.update(cx, |m, cx| m.set_active(id, cx));
        self.record_space(Some(id), cx);
        true
    }

    /// `ui.windows` note l'espace de la fenêtre (`None` : l'état vide) ; la barre de gauche le
    /// surligne.
    fn record_space(&self, id: Option<&str>, cx: &mut Context<Self>) {
        let window = self.window_id.clone();
        let space = id.map(str::to_owned);
        self.sidebar
            .update(cx, |v, cx| v.set_active(space.clone(), cx));
        self.link.update(cx, |link, cx| {
            link.update_record(&window, cx, |r| r.space = space)
        });
    }

    /// Une autre fenêtre prend `space` : sa zone, affichée ou gardée chaude, lâche ses vues tout
    /// de suite et part (ses flux se détachent ensuite, dans leurs tâches ; l'ordre avec le
    /// rattachement de l'autre est sans effet : flux distincts) ; affichée, la fenêtre passe à
    /// l'état vide. Le focus qui y était revient à la racine.
    pub(crate) fn release_space(
        &mut self,
        space: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = SharedString::from(Self::layout_of(space));
        let shown = self.shown_space(cx).as_deref() == Some(space);
        let focused = shown && self.region(Region::Main).contains_focused(window, cx);
        if let Some(area) = self.areas.remove(&name) {
            area.update(cx, |area, cx| area.drop_views(cx));
        }
        self._areas.remove(&name);
        if shown {
            tab_switcher::close(self, false, window, cx);
            self.workspace = None;
            self._watch = None;
            self.record_space(None, cx);
            if focused {
                window.focus(self.region(Region::Main), cx);
            }
        }
        self.schedule_parking(cx);
        cx.notify();
    }

    /// Document `ui.windows` arrivé après l'ouverture : la fenêtre par défaut devient l'enregistrement
    /// `id` et monte son espace (`None` : aucun, rien à monter).
    pub(crate) fn adopt(
        &mut self,
        id: String,
        space: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.window_id = id.clone();
        self.sidebar.update(cx, |v, _| v.window_id = id.clone());
        if let Some(bar) = &self.right_bar {
            let state = self.link.read(cx).record(&id).and_then(|r| r.right.clone());
            bar.update(cx, |b, cx| {
                b.window_id = id;
                b.restore(state.as_ref());
                cx.notify();
            });
        }
        match space {
            Some(space) => self.activate_workspace(&space, false, window, cx),
            None => self.record_space(self.shown_space(cx).as_deref(), cx),
        }
    }

    /// Monte l'espace `id` à la place de l'affiché, dont les onglets deviennent cachés (leurs vues
    /// suivent la règle de stationnement) ; son document, demandé à la
    /// liaison, est relu s'il est connecté. Faux si l'instantané ne le connaît pas. Son chargement
    /// prend le focus si `focus`, ou si le focus était dans l'espace quitté (il ne reste pas dans
    /// une vue cachée).
    pub(crate) fn mount(
        &mut self,
        id: &str,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let (name, dir) = if id.is_empty() {
            (layout::MAIN.to_owned(), String::new())
        } else {
            let path = self
                .projects
                .read(cx)
                .snapshot()
                .and_then(|s| s.workspaces.iter().find(|w| w.id == id))
                .map(|w| w.path.clone());
            let Some(path) = path else {
                return false;
            };
            (layout::workspace_layout(id), path)
        };
        // Un espace par fenêtre : les autres lâchent leurs vues (gardé chaud compris) avant le
        // montage ici.
        crate::windows::claim_space(id, &self.window_id, cx);
        let focus = focus || self.region(Region::Main).contains_focused(window, cx);
        // L'espace quitté garde ses vues selon la règle de stationnement (spec J4 §5.5), son
        // document suivi par la liaison ; le focus ne reste pas dans une vue cachée.
        if let Some(ws) = &self.workspace {
            ws.update(cx, |ws, cx| ws.leave(window, cx));
        }
        if focus {
            window.focus(self.region(Region::Main), cx);
        }
        let doc = self
            .link
            .update(cx, |link, cx| link.doc(&name, &dir, focus, cx));
        let name = SharedString::from(name);
        let area = match self.areas.get(&name) {
            Some(area) => {
                // Réaffiché comme au lancement : plus de terminal, un shell neuf (J2 §2).
                doc.update(cx, |doc, _| doc.reshow());
                area.clone()
            }
            None => {
                let area = Self::area(doc, &self.regions, Scope::Full, window, cx);
                let observe = cx.observe(&area, |shell, _, cx| shell.schedule_parking(cx));
                self._areas.insert(name.clone(), observe);
                self.areas.insert(name, area.clone());
                area
            }
        };
        area.update(cx, |ws, cx| {
            ws.come_back(window, cx);
            if focus {
                ws.focus_active(window, cx);
            }
        });
        self._watch = Some(Self::watch(&area, window, cx));
        self.workspace = Some(area);
        // L'entité neuve est vide jusqu'à son chargement : ce n'est pas « dernier panneau fermé ».
        self.was_empty = true;
        cx.notify();
        true
    }

    /// Le démon retient `id` comme dernier espace actif ; chaque activation attend la précédente, le
    /// démon les reçoit dans l'ordre. Démon sans projets : rien.
    fn tell_daemon(&mut self, conn: Arc<Connection>, id: &str, cx: &mut Context<Self>) {
        if !conn.supports(nyris_protocol::CAP_PROJECT) {
            return;
        }
        // Une fenêtre ouverte ensuite sur « le dernier espace actif » prend celui-ci, pas celui de
        // la connexion.
        self.link.update(cx, |link, _| {
            if link.offered.is_ok() {
                link.offered = Ok(Some(id.to_owned()));
            }
        });
        let previous = std::mem::replace(&mut self.activation, Task::ready(()));
        let id = id.to_owned();
        self.activation = cx.spawn(async move |_, cx| {
            previous.await;
            let activate = Tokio::spawn(cx, async move { conn.workspace_activate(&id).await });
            let error = match activate.await {
                // Connexion perdue (ou tâche annulée) : la reconnexion renvoie l'espace (`attach`).
                Ok(Ok(())) | Ok(Err(ClientError::Io(_))) | Err(_) => return,
                Ok(Err(e)) => e.to_string(),
            };
            tracing::error!("espace non activé : {error}");
            cx.update(|cx| show_toast(Notification::error(error).title("Espace non activé"), cx));
        });
    }

    pub(crate) fn floating_ws(&self, cx: &App) -> Entity<TabArea> {
        self.floating.read(cx).workspace.clone()
    }

    /// Toutes les zones d'onglets : espaces visités et terminal flottant.
    fn all_areas(&self, cx: &App) -> Vec<Entity<TabArea>> {
        let mut all: Vec<_> = self.areas.values().cloned().collect();
        all.push(self.floating_ws(cx));
        all
    }

    /// Règle de stationnement des réglages de l'app.
    pub(crate) fn policy(cx: &App) -> Policy {
        cx.try_global::<AppSettings>()
            .map(|s| Policy::from_settings(&s.settings))
            .unwrap_or_default()
    }

    /// Onglets cachés de tous les espaces, et depuis quand.
    fn hidden_tabs(&self, cx: &App) -> Vec<(TabKey, Instant)> {
        self.areas
            .iter()
            .flat_map(|(name, area)| {
                area.read(cx)
                    .hidden
                    .iter()
                    .map(|(tab, at)| ((name.clone(), tab.clone()), *at))
            })
            .collect()
    }

    /// Onglets cachés de la fenêtre changés : la minuterie de l'app (`Link`) suit.
    fn schedule_parking(&mut self, cx: &mut Context<Self>) {
        let hidden = self.hidden_tabs(cx);
        let window = self.window_id.clone();
        let shell = cx.weak_entity();
        self.link.update(cx, |link, cx| {
            link.hidden_changed(&window, shell, hidden, cx)
        });
    }

    /// Lecteur d'écran branché (gpui redessine à son arrivée) : les onglets de la barre montrée sont
    /// sondés tout de suite puis toutes les 2 s, leur libellé lu dit « commande en cours » sans focus
    /// ni survol. Débranché : la boucle s'arrête à son tour suivant ; sans lui, aucune sonde.
    fn probe_while_a11y(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.a11y_probing || !window.is_a11y_active() {
            return;
        }
        self.a11y_probing = true;
        cx.spawn_in(window, async move |shell, cx| {
            loop {
                let probed = shell.update_in(cx, |shell, window, cx| {
                    if !window.is_a11y_active() {
                        shell.a11y_probing = false;
                        return false;
                    }
                    if let Some(ws) = &shell.workspace {
                        ws.update(cx, |ws, cx| ws.probe_bar(cx));
                    }
                    true
                });
                if !matches!(probed, Ok(true)) {
                    return;
                }
                cx.background_executor().timer(A11Y_PROBE_EVERY).await;
            }
        })
        .detach();
    }

    /// Échéance de l'app atteinte (`windows::park_due`) : les onglets dus de cette fenêtre lâchent
    /// leurs vues.
    pub(crate) fn park_tabs(&mut self, due: &[TabKey], cx: &mut Context<Self>) {
        for (name, area) in &self.areas {
            let tabs: Vec<String> = due
                .iter()
                .filter(|(n, _)| n == name)
                .map(|(_, t)| t.clone())
                .collect();
            if !tabs.is_empty() {
                area.update(cx, |area, cx| area.park_tabs(&tabs, cx));
            }
        }
    }

    /// ⌘⌥A : le terminal flottant paraît (relu, rattaché, focalisé) ou se cache.
    pub(crate) fn toggle_floating(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.floating.read(cx).visible {
            self.hide_floating(window, cx);
            return;
        }
        let Some(conn) = self.floating_ws(cx).read(cx).connection(cx) else {
            offline_hint(cx);
            return;
        };
        // Un ancien démon lirait et écrirait la disposition principale à sa place.
        if !conn.supports(nyris_protocol::CAP_LAYOUT_NAMED) {
            struct FloatingUnavailable;
            show_toast(
                Notification::warning("Terminal flottant indisponible : redémarrez le démon")
                    .id::<FloatingUnavailable>(),
                cx,
            );
            return;
        }
        // Montré par une autre fenêtre : elle le lâche d'abord (un seul affichage, une vue par
        // terminal).
        crate::windows::claim_floating(&self.window_id, cx);
        self.floating.update(cx, |f, cx| f.show(window, cx));
        let id = self.window_id.clone();
        self.link.update(cx, |link, _| link.floating_in = Some(id));
        cx.notify();
    }

    /// Le flottant se cache (vues lâchées) ; le focus qui y était (ou dans son panneau qui vient de
    /// se fermer) revient à la zone principale. Ailleurs (régions, dialogue), il reste.
    fn hide_floating(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.floating.read(cx).visible {
            return;
        }
        let elsewhere = window.has_active_dialog(cx)
            || Region::ALL
                .into_iter()
                .any(|r| self.region(r).contains_focused(window, cx));
        if !elsewhere && !self.focus_area(window, cx) {
            window.focus(&self.focus_handle, cx);
        }
        self.floating.update(cx, |f, cx| f.hide(cx));
        let id = self.window_id.clone();
        self.link.update(cx, |link, _| {
            if link.floating_in.as_ref() == Some(&id) {
                link.floating_in = None;
            }
        });
        cx.notify();
    }

    /// Une autre fenêtre montre le flottant (`windows::claim_floating`) : caché ici, vues lâchées,
    /// le document laissé montré ; le focus qui y était revient à la zone principale.
    pub(crate) fn release_floating(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.floating.read(cx).visible {
            return;
        }
        if self.floating.read(cx).contains_focus(window, cx) && !self.focus_area(window, cx) {
            window.focus(&self.focus_handle, cx);
        }
        self.floating.update(cx, |f, cx| f.release(cx));
        cx.notify();
    }

    /// Focus au panneau actif de l'espace affiché ; faux sans espace ni panneau.
    fn focus_area(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.workspace
            .clone()
            .is_some_and(|ws| ws.update(cx, |ws, cx| ws.focus_active(window, cx)))
    }

    /// Réglages changés (police, import) : les panneaux des deux espaces les reprennent, la barre
    /// relit ses statuts.
    pub(crate) fn reload_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for ws in self.all_areas(cx) {
            ws.update(cx, |ws, cx| ws.reload_settings(window, cx));
        }
        let policy = Self::policy(cx);
        self.link.update(cx, |link, cx| {
            link.park_policy = policy;
            link.park_at = None;
            link.schedule_parking(cx);
        });
        crate::sidebar::statuses::load(&self.projects, cx);
    }

    /// Raccourcis prioritaires vus depuis la racine (contexte `Workspace`), recalculés à chaque
    /// image : un rechargement du keymap est suivi sans autre mécanisme.
    fn hints(&self, window: &Window, cx: &App) -> Hints {
        let keys =
            |action: &dyn gpui::Action| shortcut_text(action, &self.focus_handle, window, cx);
        Hints {
            palette: keys(&OpenPalette),
            settings: keys(&OpenSettings),
            new_terminal: keys(&NewTerminal),
        }
    }

    pub(crate) fn region(&self, region: Region) -> &FocusHandle {
        &self.regions[region as usize]
    }

    /// F6 / Maj-F6 : région suivante ou précédente, en sautant la barre de gauche, celle des onglets,
    /// la barre de droite et la barre d'état masquées (barre de droite fermée ou absente). Hors de
    /// toute région (focus sur la racine), on part du bout. Terminal flottant montré : il tient lieu
    /// de zone principale, qu'il couvre (barre d'onglets comprise). Barre de gauche : sa liste, si
    /// elle montre des projets ; onglets : l'onglet actif.
    fn cycle_region(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let step = |r: Region| if forward { r.next() } else { r.prev() };
        let floating = self.floating.read(cx);
        let current = if floating.visible && floating.contains_focus(window, cx) {
            Some(Region::Main)
        } else {
            Region::ALL
                .into_iter()
                .find(|r| self.region(*r).contains_focused(window, cx))
        };
        let mut target = match current {
            Some(region) => step(region),
            None if forward => Region::Sidebar,
            None => Region::StatusBar,
        };
        let tabs = !self.floating.read(cx).visible
            && self
                .workspace
                .as_ref()
                .is_some_and(|ws| ws.read(cx).show_bar(cx));
        let status = crate::status_bar::prefs(cx).visible;
        while (target == Region::Sidebar && !self.sidebar_open)
            || (target == Region::Tabs && !tabs)
            || (target == Region::RightBar && self.right_open(cx).is_none())
            || (target == Region::StatusBar && !status)
        {
            target = step(target);
        }
        match (target, self.sidebar_list(cx)) {
            (Region::Main, _) => self.focus_main(window, cx),
            (Region::Sidebar, Some(list)) => window.focus(&list, cx),
            (Region::Tabs, _) => {
                // Le seul arrêt de tabulation de la liste d'onglets est l'onglet actif, juste
                // après la région dans l'ordre : ←/→ partent de lui.
                let region = self.region(Region::Tabs).clone();
                window.focus(&region, cx);
                window.focus_next(cx);
                if !region.contains_focused(window, cx) {
                    window.focus(&region, cx);
                }
            }
            _ => window.focus(self.region(target), cx),
        }
        cx.notify();
    }

    /// ⌘L : la barre de droite fermée s'ouvre sur son panneau, qui prend le focus ; ouverte, elle se
    /// ferme, et le focus qu'elle avait revient à la zone principale. Sans barre peinte : rien.
    fn toggle_right_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bar) = self.right_shown(cx).cloned() else {
            return;
        };
        if bar.read(cx).open {
            let inside = self.region(Region::RightBar).contains_focused(window, cx);
            bar.update(cx, |b, cx| b.toggle(cx));
            if inside {
                self.focus_main(window, cx);
            }
        } else {
            let panel = bar.read(cx).current(cx);
            bar.update(cx, |b, cx| b.show(panel, window, cx));
        }
    }

    /// ⌘⇧I : la barre s'ouvre sur Ports, qui prend le focus ; déjà sur Ports, elle se ferme (le focus
    /// qu'elle avait revient à la zone principale). Démon sans `workspace.upkeep.v1` : un toast le dit.
    fn toggle_ports(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bar) = self.right_shown(cx).cloned() else {
            return;
        };
        if !right_bar::Panel::Ports.available(cx) {
            let text = crate::daemon_link::NO_UPKEEP;
            crate::source_control::toast(Notification::warning(text), text, cx);
            return;
        }
        let shown = {
            let b = bar.read(cx);
            b.open && b.current(cx) == right_bar::Panel::Ports
        };
        if shown {
            self.toggle_right_bar(window, cx);
        } else {
            bar.update(cx, |b, cx| b.show(right_bar::Panel::Ports, window, cx));
        }
    }

    /// « Ouvrir Revue » : la barre de droite ouverte sur « Revue », remis dans la bande s'il en était
    /// masqué ; démon sans `forge.v1` : dit, rien d'ouvert.
    fn show_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if crate::review::old_daemon(cx) {
            let text = crate::review::OLD_DAEMON;
            return crate::source_control::toast(Notification::info(text), text, cx);
        }
        let bar = self
            .right_shown(cx)
            .filter(|_| crate::review::supported(cx));
        let Some(bar) = bar.cloned() else {
            return crate::terminal::view::offline_hint(cx);
        };
        bar.update(cx, |b, cx| b.show(right_bar::Panel::Review, window, cx));
    }

    /// La barre de droite, si elle est peinte : fenêtre complète, démon `git.v1`.
    pub(crate) fn right_shown(&self, cx: &App) -> Option<&Entity<RightBar>> {
        let git = self
            .link
            .read(cx)
            .connection()
            .is_some_and(|c| c.supports(nyris_protocol::CAP_GIT));
        self.right_bar.as_ref().filter(|_| git)
    }

    /// La barre de droite, si elle est peinte et ouverte.
    fn right_open(&self, cx: &App) -> Option<&Entity<RightBar>> {
        self.right_shown(cx).filter(|bar| bar.read(cx).open)
    }

    /// Ce que la fenêtre a d'autre à côté de la barre de droite, à 100 % : la barre de gauche
    /// ouverte, la bande.
    fn beside_right(&self) -> f32 {
        let left = if self.sidebar_open {
            self.sidebar_width
        } else {
            0.
        };
        left + right_bar::BAND
    }

    /// Fin d'un glissement d'une poignée de la ligne : la largeur de chaque barre ouverte, ramenée à
    /// 100 % et bornée, écrite si elle change (document de la barre, `ui.windows`).
    fn resized(&mut self, sizes: &[gpui::Pixels], window: &Window, cx: &mut Context<Self>) {
        let zoom = nyris_ui::zoom::ui_zoom(cx);
        if let Some(w) = sizes.first().filter(|_| self.sidebar_open) {
            let w = clamp_width((w.as_f32() / zoom).round());
            self.projects.update(cx, |m, cx| {
                if m.state().width != w {
                    m.update_doc(cx, |d| d.set("width", Some(w)));
                }
            });
        }
        if let (Some(bar), Some(w)) = (self.right_open(cx).cloned(), sizes.get(2)) {
            let window_w = window.viewport_size().width.as_f32() / zoom;
            let w =
                right_bar::clamp_width((w.as_f32() / zoom).round(), window_w, self.beside_right());
            bar.update(cx, |b, cx| b.set_width(w, cx));
        }
    }

    /// La liste de la barre de gauche, si elle montre des projets (sinon la région en tient lieu).
    fn sidebar_list(&self, cx: &App) -> Option<FocusHandle> {
        let sidebar = self.sidebar.read(cx);
        sidebar
            .shows_projects(cx)
            .then(|| sidebar.focus_handle().clone())
    }

    /// La zone principale, c'est le panneau actif s'il y en a un ; jamais sous le terminal flottant
    /// montré : c'est lui qui prend le focus.
    pub(crate) fn focus_main(&self, window: &mut Window, cx: &mut Context<Self>) {
        // État vide : la région principale, qui tient le bouton « Palette de saut ».
        if self.floating.read(cx).visible {
            self.floating.update(cx, |f, cx| f.focus(window, cx));
            return;
        }
        if !self.focus_area(window, cx) {
            window.focus(self.region(Region::Main), cx);
        }
    }

    /// L'élément qui avait le focus a quitté la fenêtre : la zone principale le prend, si rien ne l'a
    /// pris entre-temps. Cas type : l'espace affiché a changé sous un dialogue, qui n'a plus à qui
    /// rendre le focus en se fermant.
    fn focus_lost(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Le nouveau focus, s'il y en a un, est hors de l'arbre.
        let stray = window.focused(cx);
        cx.spawn_in(window, async move |shell, cx| {
            cx.background_executor().timer(FOCUS_LOST).await;
            shell
                .update_in(cx, |shell, window, cx| {
                    let now = window.focused(cx);
                    let lost = now.is_none() || now == stray;
                    if lost
                        && !window.has_active_dialog(cx)
                        && !shell.focus_handle.contains_focused(window, cx)
                    {
                        shell.focus_main(window, cx);
                    }
                })
                .ok();
        })
        .detach();
    }

    /// Lignes de la barre pour une commande de navigation ; démon sans projets : l'avis, rien.
    fn nav_plan(&self, cx: &mut App) -> Option<Plan> {
        if self.connection(cx).is_some_and(|c| !model::supported(&c)) {
            model::unavailable(cx);
            return None;
        }
        Some(self.sidebar.read(cx).plan(cx))
    }

    /// ⌘⇧↓ / ⌘⇧↑ : l'espace suivant ou précédent dans l'ordre visible, en boucle. L'espace affiché
    /// absent des lignes (projet masqué) : le premier, ou le dernier.
    fn step_workspace(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = self.nav_plan(cx) else {
            return;
        };
        let list = plan.workspaces();
        let len = list.len();
        if len == 0 {
            return;
        }
        let current = self.current_space(cx);
        let next = match list.iter().position(|w| *w == current) {
            Some(i) if forward => (i + 1) % len,
            Some(i) => (i + len - 1) % len,
            None if forward => 0,
            None => len - 1,
        };
        let id = list[next].to_owned();
        self.activate_workspace(&id, true, window, cx);
    }

    /// ⌘`n` : le `n`-ième espace visible (« Hors projet » compris s'il est montré) ; rien s'il
    /// n'existe pas.
    fn go_to_workspace(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = self.nav_plan(cx) else {
            return;
        };
        if let Some(id) = plan.jump(n).map(str::to_owned) {
            self.activate_workspace(&id, true, window, cx);
        }
    }

    /// ⌘⌥P : un en-tête de projet ou de groupe visible déplié, tous ceux des lignes se replient ;
    /// sinon tous se déplient, cachés sous un groupe replié compris (C9). « Épinglés », masqués et
    /// statuts n'en sont pas.
    fn toggle_all_projects(&mut self, cx: &mut Context<Self>) {
        let Some(plan) = self.nav_plan(cx) else {
            return;
        };
        let is_project = |k: &str| k.starts_with("group:") || k.starts_with("project:");
        let headers: Vec<(&String, bool)> = plan
            .rows
            .iter()
            .filter_map(|r| match r {
                Row::Header { key, collapsed, .. } if is_project(key) => Some((key, *collapsed)),
                _ => None,
            })
            .collect();
        let fold = headers.iter().any(|(_, collapsed)| !collapsed);
        self.projects.update(cx, |m, cx| {
            let mut collapsed = m.state().collapsed;
            if fold {
                collapsed.extend(headers.iter().map(|(k, _)| (*k).clone()));
            } else {
                collapsed.retain(|k| !is_project(k));
            }
            // Posée même vide : retirée, `collapsed` d'Orca reviendrait.
            m.update_doc(cx, |d| d.set("collapsed", Some(collapsed)));
        });
    }

    /// Masquer la barre de gauche qui a le focus le rend à la zone principale.
    fn toggle_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Fenêtre d'onglets : pas de barre de gauche.
        if self.kind == WinKind::Tabs {
            return;
        }
        if self.sidebar_open && self.region(Region::Sidebar).contains_focused(window, cx) {
            self.focus_main(window, cx);
        }
        self.sidebar_open = !self.sidebar_open;
        cx.notify();
    }

    /// « Réessayer » (bouton ou action) : le bouton quitte l'arbre une fois cliqué, et le focus
    /// avec lui ; on le rend à la racine pour que les actions (palette…) restent accessibles, ou
    /// au terminal flottant montré. Essai tout de suite, délai remis à 500 ms.
    pub(crate) fn retry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.floating.read(cx).visible {
            self.floating.update(cx, |f, cx| f.focus(window, cx));
        } else {
            window.focus(&self.focus_handle, cx);
        }
        self.link.update(cx, |link, cx| link.retry(cx));
    }

    /// Taille de police (enregistrée par la principale), reprise par les panneaux des deux espaces.
    fn font_size(&mut self, step: Option<f32>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ws) = &self.workspace {
            ws.update(cx, |ws, cx| ws.change_font_size(step, window, cx));
        }
        self.floating_ws(cx)
            .update(cx, |ws, cx| ws.reload_settings(window, cx));
    }

    /// Import d'un autre terminal : une fois appliqué, les panneaux (principale et flottant)
    /// reprennent leurs réglages.
    fn import_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shell = cx.weak_entity();
        crate::terminal::import::preview::open(
            self.link.read(cx).paths().terminal_themes_dir(),
            move |window, cx| {
                shell
                    .update(cx, |shell, cx| shell.reload_settings(window, cx))
                    .ok();
            },
            window,
            cx,
        );
    }

    /// Événement de la liaison au démon.
    fn link_event(
        &mut self,
        _: &Entity<Link>,
        event: &LinkEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            LinkEvent::Connected { focus } => self.connected(*focus, window, cx),
            // Documents et projets déjà hors ligne ; la barre d'état suit l'état de la liaison.
            LinkEvent::Disconnected => cx.notify(),
            // Vues des onglets cachés chaudes comprises : sortie, titre, dossier, sonnerie.
            LinkEvent::Event(event) => {
                for ws in self.all_areas(cx) {
                    ws.update(cx, |ws, cx| ws.daemon_event(event, cx));
                }
            }
        }
    }

    /// Connexion faite, projets relus : l'espace à montrer s'y branche. Le flottant se cache si le
    /// démon ne connaît pas les dispositions nommées (un ancien démon écrirait la principale à sa
    /// place ; la liaison ne lui donne pas la connexion). `focus` va au flottant s'il est montré,
    /// jamais à la principale qu'il couvre.
    fn connected(&mut self, focus: bool, window: &mut Window, cx: &mut Context<Self>) {
        let link = self.link.read(cx);
        let (Some(conn), offered) = (link.connection(), link.offered.clone()) else {
            return;
        };
        let shown = self.floating.read(cx).visible;
        if !conn.supports(nyris_protocol::CAP_LAYOUT_NAMED) {
            self.hide_floating(window, cx);
        } else if focus && shown {
            self.link
                .update(cx, |link, cx| link.doc(layout::FLOATING, "", true, cx));
        }
        // Fenêtre d'onglets : son espace est fixe, sa zone montée à l'ouverture ; la liaison relit
        // les documents à la connexion.
        if self.kind == WinKind::Tabs {
            self.attached = true;
            return;
        }
        self.attach(conn, offered, focus && !shown, window, cx);
    }

    /// Branche l'espace choisi par `space_on_connect` (monté s'il change) sur `conn` ; le démon le
    /// retient comme dernier actif, sauf si les projets n'ont pas été relus à temps (`offered` en
    /// erreur) : son dernier espace n'est pas écrasé par ce repli. Son chargement est attendu par la
    /// liaison avant l'événement suivant.
    fn attach(
        &mut self,
        conn: Arc<Connection>,
        offered: Result<Option<String>, ()>,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let first = !std::mem::replace(&mut self.attached, true);
        let current = self.shown_space(cx);
        // Démon sans projets (rétrogradé) : l'instantané gardé ne compte plus, il refuserait les
        // dispositions `ws:` ; retour à `main`, comme en J2.
        let snapshot = self
            .projects
            .read(cx)
            .snapshot()
            .filter(|_| model::supported(&conn));
        let exists = |id: &str| snapshot.is_some_and(|s| s.workspaces.iter().any(|w| w.id == id));
        // Premier branchement : l'espace de départ de la fenêtre (restaurée : le sien ; nouvelle :
        // aucun). Ensuite l'affiché ; l'état vide le reste.
        let space = match (first, self.start.take()) {
            (true, Some(StartSpace::Empty)) => None,
            (true, Some(StartSpace::Space(id))) => {
                Some(space_on_connect(true, "", Some(&id), exists))
            }
            (true, _) => {
                let offered = offered.clone().ok().flatten();
                Some(space_on_connect(true, "", offered.as_deref(), exists))
            }
            (false, _) => current
                .as_deref()
                .map(|current| space_on_connect(false, current, None, exists)),
        };
        // Un espace par fenêtre : déjà montré par une autre, celle-ci reste vide (jamais prise à
        // la connexion, où toutes se branchent ensemble).
        let space = space.filter(|id| self.shown_elsewhere(id, cx).is_none());
        // Premier branchement : c'est le lancement, dont le premier panneau prend le focus par
        // `watch`, s'il est encore libre.
        let focus = focus && !first;
        let Some(space) = space else {
            if let Some(current) = current {
                self.release_space(&current, window, cx);
            }
            self.record_space(None, cx);
            return;
        };
        if current.as_deref() != Some(space.as_str()) {
            self.mount(&space, focus, window, cx);
        } else if let Some(ws) = &self.workspace {
            let name = ws.read(cx).layout().clone();
            self.link
                .update(cx, |link, cx| link.doc(&name, "", focus, cx));
        }
        if offered.is_ok() {
            self.tell_daemon(conn, &space, cx);
        }
        self.projects.update(cx, |m, cx| m.set_active(&space, cx));
        self.record_space(Some(&space), cx);
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.probe_while_a11y(window, cx);
        let hints = self.hints(window, cx);
        // Une seule chaîne : titre système (VoiceOver, menu « Fenêtre ») et barre intérieure.
        // Terminaux montrés par une fenêtre au premier plan : « vus » (J6c).
        if window.is_window_active() && crate::attention::any_wants_seen(cx) {
            let shown = self.shown_terminals(cx);
            crate::attention::sync_seen(&shown, cx);
        }
        let title = self.title(cx);
        if title != self.window_title {
            window.set_window_title(&title);
            self.window_title = title.clone();
            // La liste des fenêtres du menu « Fenêtre » suit, plus tard (jamais pendant le rendu).
            crate::menus::title_changed(cx);
        }
        let area = self.workspace.clone();
        // Ligne refaite quand une taille peinte change : ses panneaux relisent leur taille.
        let zoom = nyris_ui::zoom::ui_zoom(cx);
        let right = self.right_shown(cx).cloned();
        let right_open = self.right_open(cx).is_some();
        let right_width = right.as_ref().map_or(0., |bar| bar.read(cx).width);
        let painted = (zoom, self.sidebar_width, right_open, right_width);
        if painted != self.painted {
            self.painted = painted;
            self.resizable = cx.new(|_| ResizableState::default());
        }
        let right_max = right_bar::clamp_width(
            f32::MAX,
            window.viewport_size().width.as_f32() / zoom,
            self.beside_right(),
        );
        let empty = area.as_ref().is_some_and(|ws| ws.read(cx).is_empty(cx));
        // Espace neuf en cours de chargement : rien plutôt qu'un état vide qui clignote.
        let loading = area.as_ref().is_some_and(|ws| ws.read(cx).is_loading(cx));
        let floating = self.floating.read(cx).visible;
        let shell = cx.entity().downgrade();
        // Barre masquée (commande, autre fenêtre) : son menu ne revient pas avec elle.
        let status_visible = crate::status_bar::prefs(cx).visible;
        if !status_visible {
            self.status_menu = None;
        }
        // Le dispatch ne suit que le chemin vers le focus : chaque espace pose les actions des
        // panneaux sur sa zone (la principale, la racine du flottant), qui les reçoit d'abord quand le
        // focus est chez lui. Celles de la racine, focus dans une région (barre de gauche, barre
        // d'état), visent l'espace visible : le flottant montré couvre la principale, ⌘T ne crée
        // jamais sous lui.
        let target = if floating {
            Some(self.floating_ws(cx))
        } else {
            area.clone()
        };
        let root = match &target {
            Some(target) => pane_actions(v_flex(), target),
            // État vide : ⌘T et ⌘W n'y font rien (⌘W ne ferme pas la fenêtre).
            None => v_flex().on_action(|_: &CloseTab, _, _| {}),
        };
        let root = crate::sidebar::org::actions(jump_actions(root, cx), cx);
        let root = agent_actions(root, cx);
        root.size_full()
            .relative()
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            // Boutons précédent et suivant de la souris, en capture : un terminal ne les voit
            // jamais ; les autres boutons passent.
            .capture_any_mouse_down(cx.listener(|s, e: &MouseDownEvent, window, cx| {
                let MouseButton::Navigate(dir) = e.button else {
                    return;
                };
                if window.has_active_dialog(cx) {
                    return;
                }
                s.history_step(dir == NavigationDirection::Back, window, cx);
                cx.stop_propagation();
            }))
            .on_action(cx.listener(|s, a: &HistoryBack, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    s.history_step(true, w, cx);
                }
            }))
            .on_action(cx.listener(|s, a: &HistoryForward, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    s.history_step(false, w, cx);
                }
            }))
            // L'espace affiché, même sous le flottant (C13 : le bouton du toast vise son document).
            .on_action(cx.listener(|s, _: &ResetLayout, w, cx| {
                if let Some(ws) = &s.workspace {
                    crate::tab_area::reset_layout(ws.read(cx).doc.clone(), w, cx)
                }
            }))
            .on_action(cx.listener(|_, _: &NewWindow, _, cx| crate::windows::new_window(cx)))
            .on_action(cx.listener(|s, _: &MoveSpaceToNewWindow, w, cx| {
                if s.kind == WinKind::Tabs {
                    s.move_own_space(cx);
                } else {
                    s.move_target(w, cx);
                }
            }))
            .on_action(cx.listener(|shell, _: &RetryDaemon, window, cx| shell.retry(window, cx)))
            .on_action(cx.listener(|_, _: &OpenPalette, window, cx| open_palette(window, cx)))
            .on_action(cx.listener(|s, _: &OpenJumpPalette, w, cx| open_jump_palette(s, w, cx)))
            .on_action(
                cx.listener(|shell, _: &ToggleSidebar, window, cx| {
                    shell.toggle_sidebar(window, cx)
                }),
            )
            .on_action(cx.listener(|shell, _: &FocusNextRegion, window, cx| {
                shell.cycle_region(true, window, cx)
            }))
            .on_action(cx.listener(|s, _: &ToggleRightSidebar, w, cx| s.toggle_right_bar(w, cx)))
            .on_action(cx.listener(|s, _: &ShowSourceControl, w, cx| {
                if let Some(bar) = s.right_shown(cx).cloned() {
                    bar.update(cx, |b, cx| b.show(right_bar::Panel::Changes, w, cx));
                }
            }))
            .on_action(cx.listener(|s, a: &ShowReview, w, cx| {
                // Fenêtre d'onglets (sans barre de droite) : la complète de l'espace l'ouvre.
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    s.show_review(w, cx)
                }
            }))
            .map(|root| forge_actions(root, cx))
            .on_action(cx.listener(|s, a: &NewWorkspaceFromItem, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    new_workspace::new_workspace_from_item(s, w, cx)
                }
            }))
            .on_action(cx.listener(|s, _: &TogglePortsPanel, w, cx| s.toggle_ports(w, cx)))
            .on_action(cx.listener(|s, _: &OpenGitGraph, w, cx| crate::graph::open_graph(s, w, cx)))
            .on_action(
                cx.listener(|s, _: &OpenDiskSpace, w, cx| crate::space::open_space(s, w, cx)),
            )
            .on_action(cx.listener(|_, _: &OpenCleanupPreview, w, cx| {
                crate::space::cleanup_dialog::preview_now(w, cx)
            }))
            .on_action(cx.listener(|s, _: &AccelerateGitGraph, _, cx| {
                crate::graph::toolbar::accelerate(&s.current_space(cx), cx)
            }))
            .map(|root| git_actions(root, cx))
            .on_action(cx.listener(|shell, _: &FocusPrevRegion, window, cx| {
                shell.cycle_region(false, window, cx)
            }))
            .on_action(cx.listener(|s, _: &FontSizeIncrease, w, cx| s.font_size(Some(1.), w, cx)))
            .on_action(cx.listener(|s, _: &FontSizeDecrease, w, cx| s.font_size(Some(-1.), w, cx)))
            .on_action(cx.listener(|s, _: &FontSizeReset, w, cx| s.font_size(None, w, cx)))
            .on_action(cx.listener(|s, _: &ImportTerminalConfig, w, cx| s.import_config(w, cx)))
            .on_action(cx.listener(|s, _: &ToggleFloatingTerminal, w, cx| s.toggle_floating(w, cx)))
            .on_action(
                cx.listener(|s, _: &RecentTab, w, cx| tab_switcher::recent_tab(s, true, w, cx)),
            )
            .on_action(
                cx.listener(|s, _: &RecentTabBack, w, cx| {
                    tab_switcher::recent_tab(s, false, w, cx)
                }),
            )
            .on_action(cx.listener(|s, _: &AddProject, w, cx| add::add_project(s, w, cx)))
            .on_action(
                cx.listener(|s, _: &CreateRepository, w, cx| add::create_repository(s, w, cx)),
            )
            .on_action(
                cx.listener(|s, _: &ImportFromOrca, w, cx| import::import_from_orca(s, w, cx)),
            )
            .on_action(cx.listener(|s, a: &RenameWorkspace, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    menu::rename(s, w, cx);
                }
            }))
            .on_action(cx.listener(|s, a: &TogglePinWorkspace, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    menu::toggle_pin(s, w, cx);
                }
            }))
            .on_action(cx.listener(|s, a: &ToggleWorkspaceUnread, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    menu::toggle_unread(s, w, cx)
                }
            }))
            .on_action(cx.listener(|s, a: &CopyWorkspacePath, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    menu::copy_path(s, w, cx);
                }
            }))
            .on_action(cx.listener(|s, a: &CopyWorkspaceBranch, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    menu::copy_branch(s, w, cx);
                }
            }))
            .on_action(cx.listener(|s, a: &RevealWorkspace, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    menu::reveal(s, w, cx);
                }
            }))
            .on_action(cx.listener(|s, a: &HideProject, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    menu::hide_project(s, w, cx);
                }
            }))
            .on_action(cx.listener(|s, a: &RemoveProject, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    menu::remove_project(s, w, cx);
                }
            }))
            .on_action(cx.listener(|s, a: &ForgetWorkspace, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    menu::forget(s, w, cx);
                }
            }))
            .on_action(cx.listener(|s, a: &NextWorkspace, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    s.step_workspace(true, w, cx);
                }
            }))
            .on_action(cx.listener(|s, a: &PrevWorkspace, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    s.step_workspace(false, w, cx);
                }
            }))
            .on_action(cx.listener(|s, a: &ToggleAllProjects, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    s.toggle_all_projects(cx);
                }
            }))
            .on_action(cx.listener(|s, a: &NewWorkspace, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    new_workspace::new_workspace(s, w, cx)
                }
            }))
            .on_action(cx.listener(|s, a: &DeleteWorkspace, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    delete::delete_target(s, w, cx);
                }
            }))
            .on_action(cx.listener(|s, a: &RunSetup, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    trust::run_setup(s, w, cx);
                }
            }))
            .on_action(
                cx.listener(|s, _: &CloneRepository, w, cx| clone::clone_repository(s, w, cx)),
            )
            .on_action(cx.listener(|s, a: &ProjectSettings, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    project_settings::project_settings(s, w, cx);
                }
            }))
            .child(title_bar(&hints, &title, cx))
            // Annonce « a besoin de vous » (J6c, spec §5.23) : une région vivante hors de la vue
            // (taille nulle), toujours montée (l'activation de la fenêtre ne la relit pas), neuve à
            // chaque annonce.
            .children(
                cx.try_global::<crate::attention::Announcement>()
                    .and_then(|a| a.0.clone())
                    .map(|(n, text)| {
                        gpui_kit::component::live_region::LiveRegion::new(
                            SharedString::from(format!("agent-announce-{n}")),
                            text,
                        )
                        .absolute()
                        .size_0()
                        .overflow_hidden()
                    }),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div().flex_1().min_w_0().h_full().child(
                            h_resizable("shell-row")
                                .with_state(&self.resizable)
                                // Fin de glissement : largeurs bornées, écrites.
                                .on_resize(move |state, window, cx| {
                                    let sizes = state.read(cx).sizes().clone();
                                    shell.update(cx, |s, cx| s.resized(&sizes, window, cx)).ok();
                                })
                                .child(
                                    resizable_panel()
                                        .size(scaled(self.sidebar_width, cx))
                                        .size_range(scaled(MIN_WIDTH, cx)..scaled(MAX_WIDTH, cx))
                                        .fixed()
                                        // ⌘B : panneau caché, sa largeur gardée pour son retour.
                                        .visible(self.sidebar_open)
                                        .child(
                                            region(
                                                self.region(Region::Sidebar),
                                                "Barre de gauche",
                                                window,
                                                cx,
                                            )
                                            .debug_selector(|| "sidebar-panel".into())
                                            .size_full()
                                            .child(self.sidebar.clone()),
                                        ),
                                )
                                .child(resizable_panel().child({
                                    let main = region(
                                        self.region(Region::Main),
                                        "Zone principale",
                                        window,
                                        cx,
                                    );
                                    let main = match &area {
                                        Some(area) => pane_actions(main, area),
                                        None => main,
                                    };
                                    main.flex_1()
                                        .h_full()
                                        .min_w_0()
                                        .when(area.is_none(), |main| {
                                            main.child(choose_space(&self.focus_handle, window, cx))
                                        })
                                        .when(empty && !loading, |main| {
                                            main.child(empty_main(&hints, cx))
                                        })
                                        .when_some(
                                            area.filter(|_| !empty && !loading),
                                            |main, area| main.child(area),
                                        )
                                }))
                                // Barre de droite : son panneau, la bande à côté de la ligne.
                                .child(
                                    resizable_panel()
                                        .size(scaled(right_width.max(right_bar::MIN_WIDTH), cx))
                                        .size_range(
                                            scaled(right_bar::MIN_WIDTH, cx)..scaled(right_max, cx),
                                        )
                                        .fixed()
                                        .visible(right_open)
                                        .child(
                                            region(
                                                self.region(Region::RightBar),
                                                "Barre de droite",
                                                window,
                                                cx,
                                            )
                                            .debug_selector(|| "right-bar".into())
                                            .size_full()
                                            .children(
                                                right
                                                    .as_ref()
                                                    .filter(|_| right_open)
                                                    .map(|bar| right_bar::panel(bar, cx)),
                                            ),
                                        ),
                                ),
                        ),
                    )
                    .children(right.as_ref().map(|bar| right_bar::band(bar, cx))),
            )
            // Barre masquée : ni peinte ni atteinte par F6.
            .when(status_visible, |root| {
                root.child(crate::status_bar::render(self, window, cx))
            })
            // Peint par-dessus la zone principale (seule la surcouche de Ctrl-Tab vient après), et
            // les actions qu'il ne prend pas remontent à la coquille.
            .when(floating, |root| root.child(self.floating.clone()))
            // Par-dessus tout, flottant compris.
            .children(tab_switcher::overlay(self, cx))
    }
}

/// « Hors projet », ou un espace de l'instantané ni disparu ni d'un projet masqué (même règle que la
/// palette).
fn space_alive(projects: &ProjectsModel, id: &str) -> bool {
    id.is_empty()
        || projects
            .snapshot()
            .is_some_and(|s| crate::jump::model::live(s, id))
}

/// Commandes des agents (J6c).
fn agent_actions(el: Div, cx: &mut Context<Shell>) -> Div {
    let el = el
        .on_action(
            cx.listener(|s, _: &crate::commands::GoToNextAgentNeedingYou, _, cx| {
                let shown = s.shown_terminals(cx);
                crate::attention::go_to_next_needing_you(&shown, cx);
            }),
        )
        .on_action(
            cx.listener(|s, _: &crate::commands::ToggleAgentsSection, _, cx| {
                s.sidebar.update(cx, |v, cx| v.toggle_agents(cx));
                crate::menus::set_menus(cx);
            }),
        )
        .on_action(
            cx.listener(|s, a: &crate::commands::ToggleWorkspaceMute, w, cx| {
                if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                    crate::sidebar::menu::toggle_mute(s, w, cx);
                }
            }),
        );
    #[cfg(target_os = "macos")]
    let el = el.on_action(
        cx.listener(|_, _: &crate::commands::ToggleKeepAwake, _, cx| {
            crate::agent_badge::toggle_keep_awake(cx)
        }),
    );
    el
}

/// ⌘1–9 : `GoToWorkspace1`…`9` vers `Shell::go_to_workspace`.
fn jump_actions(el: Div, cx: &mut Context<Shell>) -> Div {
    fn on<A: gpui::Action>(el: Div, n: usize, cx: &mut Context<Shell>) -> Div {
        el.on_action(cx.listener(move |s, a: &A, w, cx| {
            if !s.forward_to_full(gpui::Action::boxed_clone(a), w, cx) {
                s.go_to_workspace(n, w, cx)
            }
        }))
    }
    let el = on::<GoToWorkspace1>(el, 1, cx);
    let el = on::<GoToWorkspace2>(el, 2, cx);
    let el = on::<GoToWorkspace3>(el, 3, cx);
    let el = on::<GoToWorkspace4>(el, 4, cx);
    let el = on::<GoToWorkspace5>(el, 5, cx);
    let el = on::<GoToWorkspace6>(el, 6, cx);
    let el = on::<GoToWorkspace7>(el, 7, cx);
    let el = on::<GoToWorkspace8>(el, 8, cx);
    on::<GoToWorkspace9>(el, 9, cx)
}

/// `f` sur `ws` à l'action `A`.
fn on<A: gpui::Action, E: InteractiveElement>(
    el: E,
    ws: &Entity<TabArea>,
    f: impl Fn(&mut TabArea, &mut Window, &mut Context<TabArea>) + 'static,
) -> E {
    let ws = ws.clone();
    el.on_action(move |_: &A, window, cx| ws.update(cx, |ws, cx| f(ws, window, cx)))
}

/// `f` sur l'onglet visé (`bar_target` : celui focalisé dans la barre, sinon l'actif) ; sans
/// barre, l'action remonte (`CloseTab` : la fenêtre, `menus::init`).
fn on_tab<A: gpui::Action, E: InteractiveElement>(
    el: E,
    ws: &Entity<TabArea>,
    f: impl Fn(&mut TabArea, String, &mut Window, &mut Context<TabArea>) + 'static,
) -> E {
    on::<A, E>(el, ws, move |ws, window, cx| {
        match ws.bar_target(window, cx) {
            Some(tab) => f(ws, tab, window, cx),
            None => cx.propagate(),
        }
    })
}

/// Actions des onglets, vers `ws` (spec J4 §5.10). `CloseTab` sans onglet, ou barre masquée
/// (flottant, démon sans `layout.tabs.v1`), remonte jusqu'à la fermeture de la fenêtre, comme ⌘W
/// en J3 : jamais tous les terminaux d'un arbre nu fermés par ⌘W hors d'un terminal.
pub(crate) fn tab_actions<E: InteractiveElement>(el: E, ws: &Entity<TabArea>) -> E {
    let el = on::<NewTerminal, _>(el, ws, |ws, w, cx| ws.new_tab(w, cx));
    let el = on_tab::<CloseTab, _>(el, ws, |ws, t, w, cx| ws.close_tab(t, w, cx));
    let el = on_tab::<CloseOtherTabs, _>(el, ws, |ws, t, w, cx| ws.close_others(t, w, cx));
    let el = on_tab::<CloseTabsToRight, _>(el, ws, |ws, t, w, cx| ws.close_to_right(t, w, cx));
    let el = on_tab::<RenameTab, _>(el, ws, |ws, t, w, cx| ws.rename_tab(t, w, cx));
    let el = on_tab::<ClearTabTitle, _>(el, ws, |ws, t, _, cx| ws.clear_tab_title(t, cx));
    let el = on_tab::<TogglePinTab, _>(el, ws, |ws, t, _, cx| ws.toggle_pin(t, cx));
    let el = on_tab::<ChooseTabColor, _>(el, ws, |ws, t, w, cx| ws.open_menu(t, true, w, cx));
    let el = on_tab::<MoveTabLeft, _>(el, ws, |ws, t, w, cx| ws.move_tab(t, -1, w, cx));
    let el = on_tab::<MoveTabRight, _>(el, ws, |ws, t, w, cx| ws.move_tab(t, 1, w, cx));
    let el = on_tab::<OpenTabMenu, _>(el, ws, |ws, t, w, cx| ws.open_menu(t, false, w, cx));
    let el = on_tab::<MoveTabToSplit, _>(el, ws, |ws, t, w, cx| ws.open_split_menu(t, w, cx));
    let el = on_tab::<MoveTabToNewWindow, _>(el, ws, |ws, t, _, cx| ws.move_to_new_window(t, cx));
    let el = on::<ReturnTabToMainWindow, _>(el, ws, |ws, _, cx| ws.return_to_main(cx));
    let el = on::<MovePaneToNewTab, _>(el, ws, |ws, w, cx| ws.active_pane_to_tab(w, cx));
    let el = on::<NextTab, _>(el, ws, |ws, w, cx| ws.step_tab(true, w, cx));
    let el = on::<PrevTab, _>(el, ws, |ws, w, cx| ws.step_tab(false, w, cx));
    let el = on::<NextTabSameKind, _>(el, ws, |ws, w, cx| ws.step_same_kind(true, w, cx));
    let el = on::<PrevTabSameKind, _>(el, ws, |ws, w, cx| ws.step_same_kind(false, w, cx));
    let el = on::<GoToTab1, _>(el, ws, |ws, w, cx| ws.go_to_tab(1, w, cx));
    let el = on::<GoToTab2, _>(el, ws, |ws, w, cx| ws.go_to_tab(2, w, cx));
    let el = on::<GoToTab3, _>(el, ws, |ws, w, cx| ws.go_to_tab(3, w, cx));
    let el = on::<GoToTab4, _>(el, ws, |ws, w, cx| ws.go_to_tab(4, w, cx));
    let el = on::<GoToTab5, _>(el, ws, |ws, w, cx| ws.go_to_tab(5, w, cx));
    let el = on::<GoToTab6, _>(el, ws, |ws, w, cx| ws.go_to_tab(6, w, cx));
    let el = on::<GoToTab7, _>(el, ws, |ws, w, cx| ws.go_to_tab(7, w, cx));
    let el = on::<GoToTab8, _>(el, ws, |ws, w, cx| ws.go_to_tab(8, w, cx));
    on::<GoToTab9, _>(el, ws, |ws, w, cx| ws.go_to_tab(9, w, cx))
}

/// Actions des onglets et des panneaux de terminal, vers `ws`. Posées sur la zone principale, sur
/// la racine du terminal flottant, et sur celle de la coquille (vers l'espace visible) : le
/// dispatch remonte depuis le focus, le premier espace rencontré est celui qui a le focus.
pub(crate) fn pane_actions<E: InteractiveElement>(el: E, ws: &Entity<TabArea>) -> E {
    let el = tab_actions(el, ws);
    let el = on::<SplitRight, _>(el, ws, |ws, _, cx| ws.new_terminal(Axis::H, cx));
    let el = on::<SplitDown, _>(el, ws, |ws, _, cx| ws.new_terminal(Axis::V, cx));
    let el = on::<ClosePane, _>(el, ws, |ws, w, cx| ws.close_active(w, cx));
    let el = on::<FocusNextPane, _>(el, ws, |ws, w, cx| ws.focus_pane(true, w, cx));
    let el = on::<FocusPrevPane, _>(el, ws, |ws, w, cx| ws.focus_pane(false, w, cx));
    let el = on::<ToggleZoomPane, _>(el, ws, |ws, w, cx| ws.toggle_zoom(w, cx));
    let el = on::<EqualizePanes, _>(el, ws, |ws, w, cx| ws.equalize(w, cx));
    let el =
        on::<crate::diff::send::SendNotesToTerminal, _>(el, ws, |ws, w, cx| ws.send_notes(w, cx));
    // Le diff ou le conflit de l'onglet actif, depuis la palette ou un menu (focus hors de la vue) ;
    // focalisée, la vue prend l'action avant (`DiffTab`, `ConflictTab`).
    let el = diff_actions_on_view(el, ws);
    let el = on::<TerminalCopy, _>(el, ws, |ws, w, cx| ws.on_focused(w, cx, |v, cx| v.copy(cx)));
    let el = on::<TerminalPaste, _>(el, ws, |ws, w, cx| {
        ws.on_focused(w, cx, |v, cx| v.paste(cx))
    });
    let el = on::<TerminalSelectAll, _>(el, ws, |ws, w, cx| {
        ws.on_focused(w, cx, |v, cx| v.select_all(cx))
    });
    let el = on::<TerminalSelectMode, _>(el, ws, |ws, w, cx| {
        ws.on_focused(w, cx, |v, cx| v.select_mode(cx))
    });
    let el = on::<TerminalClear, _>(el, ws, |ws, w, cx| {
        ws.on_active(w, cx, |v, _, cx| v.clear(false, cx))
    });
    let el = on::<TerminalReset, _>(el, ws, |ws, w, cx| {
        ws.on_active(w, cx, |v, _, cx| v.clear(true, cx))
    });
    // Recherche : jamais vers le shell, depuis le terminal, son champ ou la palette.
    let el = on::<TerminalFind, _>(el, ws, |ws, w, cx| {
        ws.on_active(w, cx, |v, w, cx| v.open_search(w, cx))
    });
    let el = on::<TerminalFindNext, _>(el, ws, |ws, w, cx| {
        ws.on_active(w, cx, |v, _, cx| v.find_step(true, cx))
    });
    let el = on::<TerminalFindPrevious, _>(el, ws, |ws, w, cx| {
        ws.on_active(w, cx, |v, _, cx| v.find_step(false, cx))
    });
    let el = on::<CopyTerminalContext, _>(el, ws, |ws, _, cx| ws.copy_context(cx));
    let el = on::<RenamePane, _>(el, ws, |ws, w, cx| ws.rename_active(w, cx));
    let el = on::<ClearPaneTitle, _>(el, ws, |ws, _, cx| ws.clear_active_title(cx));
    on::<OpenQuickCommands, _>(el, ws, |ws, w, cx| {
        ws.on_active(w, cx, |v, w, cx| v.open_quick_commands(w, cx))
    })
}

/// Commandes du diff vers la vue active de la zone `ws` (`TabArea::diff_command`).
fn diff_actions_on_view<E: InteractiveElement>(el: E, ws: &Entity<TabArea>) -> E {
    use crate::diff::{
        DiffAddNote, DiffCommand as C, DiffIgnoreWhitespace, DiffNextHunk, DiffPrevHunk,
        DiffToggleSplit, DiffToggleWrap,
    };
    let el = on::<DiffNextHunk, _>(el, ws, |ws, w, cx| ws.diff_command(C::Next, w, cx));
    let el = on::<DiffPrevHunk, _>(el, ws, |ws, w, cx| ws.diff_command(C::Prev, w, cx));
    let el = on::<DiffAddNote, _>(el, ws, |ws, w, cx| ws.diff_command(C::AddNote, w, cx));
    let el = on::<DiffToggleWrap, _>(el, ws, |ws, w, cx| ws.diff_command(C::Wrap, w, cx));
    let el = on::<DiffToggleSplit, _>(el, ws, |ws, w, cx| ws.diff_command(C::Split, w, cx));
    on::<DiffIgnoreWhitespace, _>(el, ws, |ws, w, cx| {
        ws.diff_command(C::IgnoreWhitespace, w, cx)
    })
}

/// Les commandes « Git » sur la racine (spec J5 §5.19) : l'espace de la fenêtre
/// (`source_control::run`).
fn git_actions(root: Div, cx: &mut Context<Shell>) -> Div {
    use crate::source_control::Command as C;
    fn on<A: gpui::Action>(root: Div, command: C, cx: &mut Context<Shell>) -> Div {
        root.on_action(
            cx.listener(move |s, _: &A, w, cx| crate::source_control::run(s, command, w, cx)),
        )
    }
    let root = on::<GitFetch>(root, C::Fetch, cx);
    let root = on::<GitPull>(root, C::Pull, cx);
    let root = on::<GitPush>(root, C::Push, cx);
    let root = on::<GitForcePush>(root, C::ForcePush, cx);
    let root = on::<GitSync>(root, C::Sync, cx);
    let root = on::<GitPublish>(root, C::Publish, cx);
    let root = on::<GitCommit>(root, C::Commit, cx);
    let root = on::<GitCommitAndPush>(root, C::CommitAndPush, cx);
    let root = on::<GitAmend>(root, C::Amend, cx);
    let root = on::<GitStash>(root, C::Stash, cx);
    let root = on::<GitStashPop>(root, C::StashPop, cx);
    let root = on::<GitUndo>(root, C::Undo, cx);
    let root = on::<crate::source_control::UndoFromMenu>(root, C::Undo, cx);
    let root = diff_actions(root, cx);
    let root = on::<GitContinue>(root, C::Continue, cx);
    let root = on::<GitAbort>(root, C::Abort, cx);
    on::<GitSkip>(root, C::Skip, cx)
}

/// Hébergeurs (J5d, spec J5 §5.19) : la PR de l'espace de la fenêtre (`review::command`).
fn forge_actions(root: Div, cx: &mut Context<Shell>) -> Div {
    use crate::review::command::{Cmd, run};
    fn on<A: gpui::Action>(root: Div, cmd: Cmd, cx: &mut Context<Shell>) -> Div {
        root.on_action(cx.listener(move |s, _: &A, w, cx| run(s, cmd, w, cx)))
    }
    let root = on::<CreateReview>(root, Cmd::Create, cx);
    let root = on::<OpenReview>(root, Cmd::Open, cx);
    let root = on::<OpenReviewInBrowser>(root, Cmd::Browser, cx);
    let root = on::<ForgeRefresh>(root, Cmd::Refresh, cx);
    let root = on::<RerunFailedChecks>(root, Cmd::Rerun, cx);
    let root = on::<SendFailuresToTerminal>(root, Cmd::SendFailures, cx);
    on::<ShowForgeStatus>(root, Cmd::Hosts, cx)
}

/// Diffs de l'espace de la fenêtre (spec J5 §5.8) : combinés, ou un onglet par fichier.
fn diff_actions(root: Div, cx: &mut Context<Shell>) -> Div {
    use crate::diff::{
        OpenBranchChanges, OpenChangesInTabs, OpenStagedChanges, OpenWorkspaceChanges, open_changes,
    };
    use nyris_protocol::v1::DiffSourceKind as K;
    fn on<A: gpui::Action>(root: Div, kind: K, cx: &mut Context<Shell>) -> Div {
        root.on_action(cx.listener(move |s, _: &A, _, cx| {
            let space = s.current_space(cx);
            open_changes(&space, kind, cx)
        }))
    }
    let root = on::<OpenWorkspaceChanges>(root, K::DiffSourceHead, cx);
    let root = on::<OpenBranchChanges>(root, K::DiffSourceBranch, cx);
    let root = on::<OpenStagedChanges>(root, K::DiffSourceStaged, cx);
    root.on_action(cx.listener(|s, _: &OpenChangesInTabs, w, cx| {
        let space = s.current_space(cx);
        crate::diff::open_changes_in_tabs(&space, w, cx)
    }))
}

/// Conteneur d'une région F6 : focusable, nommé, anneau de focus ambre (`ring`) au clavier et
/// fenêtre active seulement. Bordure transparente au repos : l'anneau ne décale rien.
pub(crate) fn region(
    handle: &FocusHandle,
    label: &'static str,
    window: &Window,
    cx: &Context<Shell>,
) -> Stateful<Div> {
    let ring = cx.theme().ring;
    let active = window.is_window_active();
    div()
        .id(label)
        .role(Role::Region)
        .aria_label(label)
        .track_focus(handle)
        .flex()
        .flex_col()
        .border_2()
        .border_color(cx.theme().transparent)
        .when(active, |region| {
            region.focus_visible(move |style| style.border_color(ring))
        })
}

// ponytail: texte agrandi par le zoom dans la hauteur fixe de la barre de titre de gpui-kit
// (`TITLE_BAR_HEIGHT`), à revoir si la vérification à 200 % la montre coupée.
fn title_bar(hints: &Hints, title: &str, cx: &mut Context<Shell>) -> impl IntoElement {
    TitleBar::new().child(
        h_flex()
            .w_full()
            .pr_3()
            .justify_between()
            .child(
                div()
                    .text_sm()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(gpui::Text::new(
                        "window-title".into(),
                        title.to_owned().into(),
                    )),
            )
            .when_some(hints.palette.clone(), |bar, keys| {
                bar.child(
                    h_flex()
                        .gap_1p5()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .debug_selector(|| "title-hint-palette".into())
                        .child(Kbd::label(keys))
                        .child("Palette"),
                )
            }),
    )
}

fn empty_main(hints: &Hints, cx: &mut Context<Shell>) -> impl IntoElement {
    let muted = cx.theme().muted_foreground;
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_4()
        .child(
            svg()
                .path(nyris_ui::MARK_PATH)
                .size(px(64.))
                .text_color(muted),
        )
        .child("Rien d'ouvert pour l'instant.")
        .child(
            v_flex()
                .gap_2()
                .text_sm()
                .text_color(muted)
                .when_some(hints.new_terminal.clone(), |col, keys| {
                    col.child(hint("main-hint-new-terminal", keys, "Nouvel onglet"))
                })
                .when_some(hints.palette.clone(), |col, keys| {
                    col.child(hint("main-hint-palette", keys, "Palette de commandes"))
                })
                .when_some(hints.settings.clone(), |col, keys| {
                    col.child(hint("main-hint-settings", keys, "Réglages"))
                }),
        )
}

/// État vide de la fenêtre (nouvelle, ou son espace parti ailleurs) : « Choisir un espace » et le
/// bouton « Palette de saut », jamais un écran vide.
fn choose_space(focus: &FocusHandle, window: &Window, cx: &mut Context<Shell>) -> impl IntoElement {
    let muted = cx.theme().muted_foreground;
    let keys = shortcut_text(&OpenJumpPalette, focus, window, cx);
    v_flex()
        .debug_selector(|| "choose-space".into())
        .size_full()
        .items_center()
        .justify_center()
        .gap(nyris_ui::zoom::scaled(16., cx))
        .child(
            svg()
                .path(nyris_ui::MARK_PATH)
                .size(nyris_ui::zoom::scaled(64., cx))
                .text_color(muted),
        )
        .child("Choisir un espace")
        .child(
            h_flex()
                .gap(nyris_ui::zoom::scaled(8., cx))
                .child(
                    Button::new("choose-space-jump")
                        .label("Palette de saut")
                        .min_w(nyris_ui::zoom::scaled(160., cx))
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(OpenJumpPalette), cx)
                        }),
                )
                .when_some(keys, |row, keys| {
                    row.child(div().text_sm().text_color(muted).child(Kbd::label(keys)))
                }),
        )
}

/// Indication « raccourci, libellé » ; `id` ne sert qu'aux tests.
fn hint(id: &'static str, keys: String, label: &'static str) -> impl IntoElement {
    h_flex()
        .gap_2()
        .debug_selector(|| id.into())
        .child(Kbd::label(keys))
        .child(label)
}

#[cfg(test)]
pub(crate) mod tests {
    use gpui::{Entity, TestAppContext, VisualTestContext};
    use gpui_kit::component::Root;
    use nyris_ui::ThemeChoice;

    use nyris_protocol::term::modes;
    use nyris_protocol::v1;
    use nyris_protocol::v1::{request::Method, response};

    use nyris_runtime::Paths;

    use super::*;
    use crate::commands::commands;
    use crate::keymap::{app_key, install_defaults, load_keymap};
    use crate::settings::Settings;
    use crate::sidebar::new_workspace::tests as spaces;
    use crate::terminal::link::{Inbound, Outbound};
    use crate::terminal::view::TerminalView;
    use nyris_runtime::client::TerminalUpdate;

    /// La vraie coquille, sans `connect` (qui démarrerait le démon), dans une fenêtre à `Root`.
    /// `user_keymap` : contenu de keybindings.json.
    pub(crate) fn setup<'a>(
        cx: &'a mut TestAppContext,
        user_keymap: &str,
    ) -> (Entity<Shell>, &'a mut VisualTestContext) {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        let keymap = dir.path().join("keybindings.json");
        std::fs::write(&keymap, user_keymap).unwrap();
        cx.update(|cx| {
            nyris_ui::init(cx, ThemeChoice::System, &dir.path().join("themes"));
            cx.set_global(AppSettings {
                settings: Settings::default(),
                path: None,
            });
            install_defaults(cx);
            assert!(load_keymap(&keymap, cx).is_empty());
            crate::menus::init(cx);
        });
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        // Une liaison neuve par coquille : un test qui en ouvre plusieurs ne les fait pas partager.
        cx.update(|cx| {
            if cx.has_global::<crate::daemon_link::LinkHandle>() {
                cx.remove_global::<crate::daemon_link::LinkHandle>();
            }
            Link::install(paths, cx);
        });
        let mut shell = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| Shell::build(&WindowInit::first(), window, cx));
            shell = Some(view.clone());
            Root::new(view, window, cx)
        });
        frame(cx);
        (shell.unwrap(), cx)
    }

    /// Liaison déjà prête (son `Connected` passé), puis une coquille sur l'espace `lab` : montré
    /// tout de suite, sans nouvel événement de la liaison ; `main` jamais lue.
    #[gpui::test]
    fn shell_built_after_ready_attaches_at_once(cx: &mut TestAppContext) {
        use crate::daemon_link::tests::{Fake, barrier, until};
        let fake = Fake::new(cx, &[], Vec::new());
        crate::windows::tests::app(cx, fake.paths());
        let link = fake.link(cx);
        link.update(cx, |l, cx| {
            for load in l.connected(fake.conn.clone(), false, cx) {
                load.detach();
            }
        });
        until(cx, "prête", |cx| link.read_with(cx, |l, _| l.ready()));
        let events = std::rc::Rc::new(std::cell::Cell::new(0));
        let seen = events.clone();
        cx.update(|cx| {
            cx.subscribe(&link, move |_, _, _| seen.set(seen.get() + 1))
                .detach()
        });
        let mut shell = None;
        cx.add_window(|window, cx| {
            let init = WindowInit {
                id: "w-a".into(),
                kind: WinKind::Full,
                space: StartSpace::Space("lab".into()),
            };
            let view = cx.new(|cx| Shell::new(init, window, cx));
            shell = Some(view.clone());
            Root::new(view, window, cx)
        });
        let shell = shell.unwrap();
        assert_eq!(shell.read_with(cx, |s, cx| s.current_space(cx)), "lab");
        cx.run_until_parked();
        barrier(cx, &fake.conn);
        assert_eq!(events.get(), 0, "aucun événement de la liaison");
        assert_eq!(fake.asked("LayoutGet:main"), 0, "main jamais lue");
        assert_eq!(fake.asked("LayoutGet:ws:lab"), 1);
    }

    pub(crate) fn frame(cx: &mut VisualTestContext) {
        // Rappels « image suivante » compris : la liste d'onglets y règle son arrêt de tabulation.
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.refresh();
        });
        cx.run_until_parked();
    }

    /// Région qui contient le focus (la zone principale contient les panneaux).
    fn focused_region(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<Region> {
        cx.update(|window, cx| {
            let shell = shell.read(cx);
            Region::ALL
                .into_iter()
                .find(|r| shell.region(*r).contains_focused(window, cx))
        })
    }

    /// Un raccourci lié au contexte `Workspace` ouvre la palette, Échap rend le focus à la
    /// racine (pas à une région : pas d'anneau après une commande de la palette).
    #[gpui::test]
    fn workspace_binding_opens_palette(cx: &mut TestAppContext) {
        let (shell, cx) = setup(
            cx,
            r#"[{"context":"Workspace","bindings":{"cmd-j":"nyris::OpenPalette"}}]"#,
        );
        cx.simulate_keystrokes("cmd-j");
        frame(cx);
        cx.update(|window, cx| assert!(window.has_active_dialog(cx), "palette non ouverte"));
        cx.simulate_keystrokes("escape");
        frame(cx);
        cx.update(|window, cx| {
            assert!(!window.has_active_dialog(cx));
            assert!(shell.read(cx).focus_handle.is_focused(window));
        });
        assert_eq!(focused_region(&shell, cx), None);
    }

    /// Raccourci affiché pour `keys` (écrit comme gpui, `cmd-j`), tel que la palette le montre.
    fn shown(keys: &str, cx: &mut VisualTestContext) -> String {
        cx.update(|_, cx| {
            let os = cx.platform_info().os;
            let stroke = gpui::Keystroke::parse_with_os(keys, os).unwrap();
            crate::keymap::key_label(stroke.display(os), &stroke.key, os)
        })
    }

    fn hints(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Hints {
        cx.update(|window, cx| shell.read(cx).hints(window, cx))
    }

    fn hint_shown(selector: &'static str, cx: &mut VisualTestContext) -> bool {
        cx.debug_bounds(selector).is_some()
    }

    /// Installation neuve : la barre de titre et l'état vide annoncent ⌘K et ⌘, (les défauts),
    /// lus dans le keymap et non écrits en dur.
    #[gpui::test]
    fn hints_show_the_default_shortcuts(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let expected = Hints {
            palette: Some(shown(&app_key("k"), cx)),
            settings: Some(shown("secondary-,", cx)),
            new_terminal: Some(shown(&app_key("t"), cx)),
        };
        assert_eq!(hints(&shell, cx), expected);
        for selector in [
            "title-hint-palette",
            "main-hint-palette",
            "main-hint-settings",
            "main-hint-new-terminal",
        ] {
            assert!(hint_shown(selector, cx), "{selector} absent");
        }
    }

    /// `keybindings.json` relie la palette à une autre frappe : c'est elle qu'on annonce.
    #[gpui::test]
    fn hints_follow_a_user_rebinding(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, r#"[{"bindings":{"cmd-j":"nyris::OpenPalette"}}]"#);
        assert_eq!(hints(&shell, cx).palette, Some(shown("cmd-j", cx)));
        // Rebranchement à chaud : la vue suit sans rien d'autre qu'une image de plus.
        cx.update(|_, cx| {
            cx.bind_keys([gpui::KeyBinding::new("cmd-g", OpenPalette, None)]);
        });
        frame(cx);
        assert_eq!(hints(&shell, cx).palette, Some(shown("cmd-g", cx)));
    }

    /// Commande sans raccourci (`null` sur chacune de ses frappes) : l'indication disparaît, avec
    /// son libellé ; l'autre reste.
    #[gpui::test]
    fn hints_hide_a_command_without_shortcut(cx: &mut TestAppContext) {
        let keymap = r#"[{"bindings":{"secondary-k":null,"secondary-shift-p":null}}]"#
            .replace("secondary-k", &app_key("k"));
        let (shell, cx) = setup(cx, &keymap);
        let found = hints(&shell, cx);
        assert_eq!(found.palette, None);
        assert_eq!(found.settings, Some(shown("secondary-,", cx)));
        assert_eq!(found.new_terminal, Some(shown(&app_key("t"), cx)));
        assert!(!hint_shown("title-hint-palette", cx));
        assert!(!hint_shown("main-hint-palette", cx));
        assert!(hint_shown("main-hint-settings", cx));
    }

    /// Chaque commande du registre a un gestionnaire joignable depuis la coquille : sur sa racine
    /// ou global. Une commande sans gestionnaire serait une ligne morte de la palette.
    #[gpui::test]
    fn every_command_is_wired(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        cx.update(|window, cx| {
            let focus = shell.read(cx).focus_handle.clone();
            for command in commands()
                .into_iter()
                .chain(crate::commands::tab_bar_commands())
            {
                assert!(
                    window.is_action_available_in(command.action.as_ref(), &focus, cx),
                    "{} sans gestionnaire",
                    command.action.name()
                );
            }
        });
    }

    /// Espaces supprimés (absents de l'instantané) : leurs zones d'onglets lâchées, l'affiché
    /// compris (retour à `main`) ; `main` et les autres restent.
    #[gpui::test]
    fn deleted_spaces_drop_their_areas(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| {
            m.set_snapshot(crate::sidebar::plan::fixture(), cx)
        });
        for id in ["w2", "w10", "api"] {
            shell.update_in(cx, |s, window, cx| {
                s.activate_workspace(id, false, window, cx)
            });
        }
        frame(cx);
        let areas = |cx: &mut VisualTestContext| {
            let mut areas: Vec<String> =
                shell.read_with(cx, |s, _| s.areas.keys().map(|k| k.to_string()).collect());
            areas.sort();
            areas
        };
        assert_eq!(areas(cx), [layout::MAIN, "ws:api", "ws:w10", "ws:w2"]);
        let mut snapshot = crate::sidebar::plan::fixture();
        snapshot
            .workspaces
            .retain(|w| w.id != "w2" && w.id != "api");
        projects.update(cx, |m, cx| m.set_snapshot(snapshot, cx));
        frame(cx);
        assert_eq!(shell.read_with(cx, |s, cx| s.current_space(cx)), "");
        assert_eq!(areas(cx), [layout::MAIN, "ws:w10"]);
    }

    /// Espace affiché illisible : son toast porte « Réinitialiser… » ; confirmé, la disposition est
    /// réécrite (une écriture, aucun terminal tué) et la lecture seule levée. Sur un espace lisible,
    /// `ResetLayout` est refusé par un toast, sans dialogue ni écriture.
    #[gpui::test]
    fn unreadable_toast_resets_after_confirm(cx: &mut TestAppContext) {
        use crate::daemon_link::tests::{Fake, in_space};
        use crate::space_doc::ReadOnly;
        let z =
            r#"{"v":2,"tabs":[{"id":"t-z","tree":{"terminal":"z","active":true}}],"active":"t-z"}"#;
        let terminals = vec![
            in_space("x", "w2"),
            in_space("y", "w2"),
            in_space("z", "w10"),
        ];
        let fake = Fake::new(cx, &[("ws:w2", "{"), ("ws:w10", z)], terminals);
        let (shell, cx) = setup(cx, "[]");
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| {
            m.set_snapshot(crate::sidebar::plan::fixture(), cx)
        });
        fake.link(cx);
        let show = |id: &str, cx: &mut VisualTestContext| {
            shell.update_in(cx, |s, window, cx| {
                s.activate_workspace(id, false, window, cx)
            });
            let doc = shell.read_with(cx, |s, cx| {
                s.workspace.as_ref().unwrap().read(cx).doc.clone()
            });
            spaces::wait_for(cx, "espace chargé", |cx| {
                doc.read_with(cx, |d, _| d.loaded.count) > 0
            });
            doc
        };
        let click = |selector: &'static str, cx: &mut VisualTestContext| {
            let at = cx.debug_bounds(selector).expect(selector).center();
            cx.simulate_click(at, gpui::Modifiers::none());
            frame(cx);
        };
        let w2 = show("w2", cx);
        assert_eq!(
            w2.read_with(cx, |d, _| d.read_only()),
            Some(ReadOnly::Unreadable)
        );
        // Toast entré (fin de sa transition) : le bouton est à sa place.
        cx.executor().advance_clock(Duration::from_secs(1));
        frame(cx);
        click("reset-layout", cx);
        assert!(
            cx.update(|window, cx| window.has_active_dialog(cx)),
            "confirmation"
        );
        click("sidebar-confirm-ok", cx);
        spaces::wait_for(cx, "réinitialisé", |cx| {
            w2.read_with(cx, |d, _| d.read_only()).is_none()
        });
        assert_eq!(fake.asked("LayoutSet:ws:w2"), 1);
        assert_eq!(fake.asked("TerminalKill"), 0);
        // Lisible : refusé tout de suite.
        show("w10", cx);
        let toasts = spaces::toasts(cx);
        cx.dispatch_action(ResetLayout);
        frame(cx);
        assert!(
            !cx.update(|window, cx| window.has_active_dialog(cx)),
            "sans dialogue"
        );
        assert_eq!(spaces::toasts(cx), toasts + 1, "refus annoncé");
        assert_eq!(fake.asked("LayoutSet:ws:w10"), 0);
    }

    /// Deux onglets, `t-b` actif, sans démon : la barre se montre (forme v2 imposée).
    const TWO_TABS: &str = r#"{"v":2,"tabs":[
        {"id":"t-a","tree":{"terminal":"a","active":true},"pinned":true},
        {"id":"t-b","tree":{"split":"h","children":[{"terminal":"b","active":true},{"terminal":"c"}]}}
    ],"active":"t-b"}"#;

    fn with_tabs(area: &Entity<TabArea>, json: &str, cx: &mut VisualTestContext) {
        let doc = area.read_with(cx, |a, _| a.doc.clone());
        doc.update(cx, |doc, cx| {
            doc.set_format(crate::space_doc::Format::V2);
            doc.doc = nyris_runtime::tabs::parse_doc(json).unwrap();
            cx.notify();
        });
        frame(cx);
        // La liste d'onglets règle son arrêt de tabulation à une image, le prend à la suivante.
        frame(cx);
    }

    /// Menu ▾ « Nouveau… » ouvert, posé dans la barre d'onglets : Suppr, ⌫, F2, Alt-←/→, Maj-F10 et
    /// Menu n'y atteignent pas les gestes de la barre (M3) ; sans démon ici, `CloseTab` reçue laisserait
    /// l'avis « Démon déconnecté ».
    #[gpui::test]
    fn bar_keys_stay_out_of_new_menu(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let area = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        area.update(cx, |a, cx| a.doc.update(cx, |d, _| d.launched = true));
        with_tabs(&area, TWO_TABS, cx);
        cx.update(|window, _| window.activate_window());
        let at = cx.debug_bounds("tab-new-more").unwrap().center();
        cx.simulate_click(at, gpui::Modifiers::default());
        frame(cx);
        let in_menu = |cx: &mut VisualTestContext| {
            cx.update(|window, _| {
                window
                    .context_stack()
                    .iter()
                    .any(|c| c.contains("PopupMenu"))
            })
        };
        assert!(in_menu(cx), "menu ▾ ouvert et focalisé");
        for keys in [
            "delete",
            "backspace",
            "f2",
            "alt-left",
            "alt-right",
            "shift-f10",
            "menu",
        ] {
            cx.simulate_keystrokes(keys);
            frame(cx);
            assert!(area.read_with(cx, |a, _| a.bar.menu.is_none()), "{keys}");
            cx.update(|window, cx| {
                assert_eq!(
                    window.notifications(cx).len(),
                    0,
                    "{keys} : geste de la barre"
                );
            });
            assert!(
                area.read_with(cx, |a, _| a.bar.renaming.is_none()),
                "{keys}"
            );
        }
        assert!(in_menu(cx), "menu toujours ouvert");
    }

    /// F6 parcourt barre de gauche → onglets → zone → barre d'état ; la barre d'onglets cachée
    /// (arbre nu, aucun onglet) est sautée.
    #[gpui::test]
    fn f6_moves_focus_between_regions(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        assert_eq!(focused_region(&shell, cx), None);
        let cycle = |cx: &mut VisualTestContext, steps: &[(&str, Region)]| {
            for (keys, expected) in steps {
                cx.simulate_keystrokes(keys);
                frame(cx);
                assert_eq!(focused_region(&shell, cx), Some(*expected), "après {keys}");
            }
        };
        // Arbre nu : pas de barre d'onglets.
        cycle(
            cx,
            &[
                ("f6", Region::Sidebar),
                ("f6", Region::Main),
                ("f6", Region::StatusBar),
                ("shift-f6", Region::Main),
                ("shift-f6", Region::Sidebar),
            ],
        );
        let area = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        with_tabs(&area, TWO_TABS, cx);
        cycle(
            cx,
            &[
                ("f6", Region::Tabs),
                ("f6", Region::Main),
                ("f6", Region::StatusBar),
                ("f6", Region::Sidebar),
                ("f6", Region::Tabs),
                ("shift-f6", Region::Sidebar),
                ("shift-f6", Region::StatusBar),
                ("secondary-alt-left", Region::Main),
                ("secondary-alt-left", Region::Tabs),
                ("secondary-alt-right", Region::Main),
            ],
        );
        // Dans la barre, c'est l'onglet actif qui a le focus : ←/→ partent de lui.
        cx.simulate_keystrokes("shift-f6");
        frame(cx);
        cx.update(|window, cx| {
            let area = area.read(cx);
            assert_eq!(area.bar_target(window, cx).as_deref(), Some("t-b"));
        });
    }

    /// Barre d'onglets : jamais en arbre nu ni pour le terminal flottant, même à onglets.
    #[gpui::test]
    fn bar_hidden_for_floating_and_bare(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let (main, floating) = shell.read_with(cx, |s, cx| {
            (s.workspace.clone().unwrap(), s.floating_ws(cx))
        });
        let tree = nyris_runtime::layout::parse(r#"{"terminal":"a","active":true}"#)
            .unwrap()
            .unwrap();
        let main_doc = main.read_with(cx, |a, _| a.doc.clone());
        main_doc.update(cx, |doc, _| doc.set_tree(Some(tree)));
        frame(cx);
        assert!(!main.read_with(cx, |a, cx| a.show_bar(cx)), "arbre nu");
        assert!(cx.debug_bounds("tab-new").is_none());
        with_tabs(&main, TWO_TABS, cx);
        assert!(main.read_with(cx, |a, cx| a.show_bar(cx)));
        assert!(cx.debug_bounds("tab-new").is_some(), "barre montrée");
        with_tabs(&floating, TWO_TABS, cx);
        assert!(!floating.read_with(cx, |a, cx| a.show_bar(cx)), "flottant");
        cx.update(|window, cx| {
            assert_eq!(floating.read(cx).bar_target(window, cx), None);
        });
    }

    /// Document v2 sur un vieux démon : la barre se montre quand même (lecture seule). Changer
    /// d'onglet reste local ; créer, fermer, déplacer sont refusés et le document ne bouge pas.
    #[gpui::test]
    fn old_daemon_v2_shows_bar_read_only(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let area = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        let doc = area.read_with(cx, |a, _| a.doc.clone());
        let list: Vec<v1::TerminalInfo> = ["a", "b", "c"]
            .iter()
            .map(|id| v1::TerminalInfo {
                terminal_id: (*id).into(),
                pid: 1,
                ..Default::default()
            })
            .collect();
        doc.update(cx, |doc, cx| {
            doc.set_format(crate::space_doc::Format::Bare);
            doc.launched = true;
            doc.apply(TWO_TABS, &list, false, cx);
        });
        frame(cx);
        frame(cx);
        assert_eq!(
            doc.read_with(cx, |d, _| d.read_only()),
            Some(crate::space_doc::ReadOnly::OldDaemon)
        );
        assert!(
            area.read_with(cx, |a, cx| a.show_bar(cx)),
            "onglets montrés"
        );
        assert!(cx.debug_bounds("tab-new").is_some());
        let order = |cx: &mut VisualTestContext| {
            doc.read_with(cx, |d, _| {
                let d = d.doc.as_ref().unwrap();
                (
                    d.tabs.iter().map(|t| t.id.clone()).collect::<Vec<_>>(),
                    d.active.clone(),
                )
            })
        };
        let tabs = vec!["t-a".to_owned(), "t-b".to_owned()];
        area.update_in(cx, |a, w, cx| a.activate("t-a".into(), w, cx));
        frame(cx);
        assert_eq!(order(cx), (tabs.clone(), Some("t-a".into())), "activé ici");
        cx.dispatch_action(crate::commands::MoveTabRight);
        cx.dispatch_action(crate::commands::CloseTab);
        cx.dispatch_action(crate::commands::NewTerminal);
        frame(cx);
        assert_eq!(order(cx), (tabs, Some("t-a".into())), "rien changé");
        cx.update(|window, cx| {
            assert_eq!(window.notifications(cx).len(), 1, "toast lecture seule")
        });
    }

    /// Arbre AccessKit de la barre : une liste d'onglets, un onglet par onglet dont l'actif
    /// sélectionné et nommé avec son état, et la zone, panneau de l'onglet nommé par son titre.
    #[gpui::test]
    fn bar_roles(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let area = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        with_tabs(&area, TWO_TABS, cx);
        cx.simulate_accessibility_activation();
        frame(cx);
        let json = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
        let nodes: Vec<&serde_json::Value> = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .map(|n| &n["aria"])
            .collect();
        let role = |r: &str| nodes.iter().filter(|n| n["role"] == r).collect::<Vec<_>>();
        assert_eq!(role("TabList").len(), 1);
        let tabs = role("Tab");
        assert_eq!(tabs.len(), 2, "{tabs:?}");
        let selected: Vec<_> = tabs.iter().filter(|t| t["selected"] == true).collect();
        assert_eq!(selected.len(), 1, "{tabs:?}");
        assert_eq!(selected[0]["label"], "Terminal 2, 2 panneaux");
        assert!(
            tabs.iter().any(|t| t["label"] == "Terminal 1, épinglé"),
            "{tabs:?}"
        );
        let panels = role("TabPanel");
        assert_eq!(panels.len(), 1);
        assert_eq!(panels[0]["label"], "Terminal 2");
    }

    /// Onglet où tourne une commande : au clavier (focus entré dans la barre), sans survol, son
    /// libellé lu dit « commande en cours » (règle : clavier et lecteur d'écran ont la même
    /// information que la souris).
    #[gpui::test]
    fn busy_tab_label_without_hover(cx: &mut TestAppContext) {
        use crate::terminal::close_guard::tests::FAKE;
        let (conn, _dir) = fake_conn(cx, &["mux.v1"]);
        let (shell, cx) = setup(cx, "[]");
        let area = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        area.update(cx, |a, cx| {
            a.set_connection(conn, cx);
            a.doc.update(cx, |d, _| d.launched = true);
        });
        with_tabs(&area, TWO_TABS, cx);
        // Un dossier aux caractères de contrôle et de sens : nettoyé dans le libellé.
        area.update(cx, |a, cx| {
            a.doc.update(cx, |d, cx| {
                d.infos.entry("a".into()).or_default().cwd = "/code/a\u{202e}pi\u{7}".into();
                cx.notify();
            })
        });
        FAKE.with(|f| *f.borrow_mut() = Some(Some(v1::ProbeState::Busy)));
        cx.simulate_accessibility_activation();
        // Fenêtre active : gpui n'annonce le focus entré que dans celle-ci.
        cx.update(|window, _| window.activate_window());
        shell.update_in(cx, |s, window, cx| window.focus(s.region(Region::Tabs), cx));
        frame(cx);
        frame(cx);
        let json = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
        let labels: Vec<String> = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .filter(|n| n["aria"]["role"] == "Tab")
            .map(|n| n["aria"]["label"].as_str().unwrap_or_default().to_owned())
            .collect();
        assert_eq!(labels.len(), 2);
        assert!(
            labels.iter().all(|l| l.ends_with(", commande en cours")),
            "{labels:?}"
        );
        assert!(
            labels.iter().any(|l| l.contains(", dossier /code/api,")),
            "{labels:?}"
        );
    }

    /// Lecteur d'écran branché : les onglets de la barre montrée sont sondés tout de suite puis
    /// toutes les 2 s, leur libellé lu dit s'ils ont une commande en cours sans focus ni survol.
    /// Sans lecteur d'écran : aucune sonde. (La plateforme de test ne sait pas débrancher le
    /// lecteur d'écran : l'arrêt n'est pas testé.)
    #[gpui::test]
    fn a11y_probes_bar_every_2s(cx: &mut TestAppContext) {
        use crate::terminal::close_guard::tests::{FAKE, PROBES};
        let (conn, _dir) = fake_conn(cx, &["mux.v1"]);
        let (shell, cx) = setup(cx, "[]");
        let area = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        area.update(cx, |a, cx| {
            a.set_connection(conn, cx);
            a.doc.update(cx, |d, _| d.launched = true);
        });
        with_tabs(&area, TWO_TABS, cx);
        FAKE.with(|f| *f.borrow_mut() = Some(Some(v1::ProbeState::Busy)));
        let probes = || PROBES.with(|n| n.get());
        let idle = probes();
        cx.executor().advance_clock(Duration::from_secs(6));
        frame(cx);
        assert_eq!(probes(), idle, "sans lecteur d'écran : aucune sonde");
        cx.simulate_accessibility_activation();
        frame(cx);
        let first = probes();
        assert_eq!(first, idle + 3, "tout de suite : les trois panneaux");
        cx.executor().advance_clock(Duration::from_secs(2));
        frame(cx);
        assert_eq!(probes(), first + 3, "2 s plus tard, de nouveau");
        let json = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
        let busy = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .filter(|n| n["aria"]["role"] == "Tab")
            .filter(|n| {
                n["aria"]["label"]
                    .as_str()
                    .is_some_and(|l| l.ends_with(", commande en cours"))
            })
            .count();
        assert_eq!(busy, 2, "sans focus ni survol");
    }

    /// Zone principale avec des panneaux : F6 donne le focus au panneau actif, pas à la région ;
    /// F6 suivant en repart vers la barre d'état.
    #[gpui::test]
    fn f6_lands_in_active_pane(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let tree = nyris_runtime::layout::parse(
            r#"{"split":"h","children":[{"terminal":"a"},{"terminal":"b","active":true}]}"#,
        )
        .unwrap()
        .unwrap();
        let ws = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        cx.update(|window, cx| {
            window.activate_window();
            ws.update(cx, |ws, cx| ws.show_offline(tree, window, cx));
        });
        frame(cx);
        cx.simulate_keystrokes("f6 f6");
        frame(cx);
        assert_eq!(focused_region(&shell, cx), Some(Region::Main));
        cx.update(|window, cx| {
            let active = ws.read(cx).active_view(cx).unwrap();
            assert_eq!(active.read(cx).terminal_id, "b");
            assert!(
                active.read(cx).focus_handle().is_focused(window),
                "panneau actif"
            );
            assert!(!shell.read(cx).region(Region::Main).is_focused(window));
        });
        cx.simulate_keystrokes("f6");
        frame(cx);
        assert_eq!(focused_region(&shell, cx), Some(Region::StatusBar));
    }

    /// `OpenQuickCommands` lancée depuis le panneau actif (comme la palette, par la racine de la
    /// coquille) : menu en haut du panneau ; Échap le ferme, rend le focus au terminal, et rien ne
    /// part au shell.
    #[gpui::test]
    fn quick_commands_from_shell_root(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let tree = nyris_runtime::layout::parse(
            r#"{"split":"h","children":[{"terminal":"a"},{"terminal":"b","active":true}]}"#,
        )
        .unwrap()
        .unwrap();
        let ws = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        let mut ends = cx.update(|window, cx| {
            window.activate_window();
            ws.update(cx, |ws, cx| {
                let ends = ws.show_offline(tree, window, cx);
                ws.focus_active(window, cx);
                ends
            })
        });
        frame(cx);
        let active = cx.update(|_, cx| ws.read(cx).active_view(cx).unwrap());
        cx.update(|window, cx| assert!(active.read(cx).focus_handle().is_focused(window)));
        cx.dispatch_action(OpenQuickCommands);
        frame(cx);
        assert!(cx.debug_bounds("terminal-menu").is_some(), "menu ouvert");
        assert!(cx.debug_bounds("menu-quick-empty").is_some());
        cx.update(|window, cx| {
            assert!(
                !active.read(cx).focus_handle().is_focused(window),
                "focus au menu"
            );
        });
        cx.simulate_keystrokes("escape");
        frame(cx);
        assert!(cx.debug_bounds("terminal-menu").is_none(), "Échap ferme");
        cx.update(|window, cx| {
            assert!(
                active.read(cx).focus_handle().is_focused(window),
                "focus rendu"
            );
        });
        for (id, (out, _)) in &mut ends {
            while let Ok(msg) = out.try_recv() {
                assert!(
                    !matches!(msg, Outbound::Input(_)),
                    "{id} : {msg:?} au shell"
                );
            }
        }
    }

    /// Barre d'onglets masquée (arbre nu : démon sans `layout.tabs.v1`) : ⌘W (Ctrl+Maj+W) dans un
    /// terminal vise le panneau (le contexte `Terminal` l'emporte sur `CloseTab`, global) ; hors
    /// terminal, la fenêtre, comme en J3, sans qu'aucun terminal de l'arbre soit tué. Le panneau
    /// reste ici (aucune écriture possible sans document à onglets accordé) : l'avis « Démon
    /// déconnecté » prouve que `ClosePane` a été reçue.
    #[gpui::test]
    fn cmd_w_bar_hidden_closes_pane_or_window(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let tree = nyris_runtime::layout::parse(
            r#"{"split":"h","children":[{"terminal":"a"},{"terminal":"b","active":true}]}"#,
        )
        .unwrap()
        .unwrap();
        let ws = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        cx.update(|window, cx| {
            window.activate_window();
            ws.update(cx, |ws, cx| {
                ws.show_offline(tree, window, cx);
                ws.focus_active(window, cx);
            });
        });
        frame(cx);
        cx.simulate_keystrokes(&app_key("w"));
        frame(cx);
        assert_eq!(cx.windows().len(), 1, "fenêtre fermée");
        cx.update(|window, cx| {
            assert_eq!(window.notifications(cx).len(), 1, "ClosePane non reçue");
            let active = ws
                .read(cx)
                .active_view(cx)
                .expect("panneau fermé sans démon");
            assert_eq!(active.read(cx).terminal_id, "b");
            assert!(!ws.read(cx).show_bar(cx), "barre masquée");
        });
        // Hors terminal, branché à un démon qui note les terminaux tués : la fenêtre, rien de tué.
        let killed = crate::test_support::Killed::default();
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        cx.update(|_, cx| crate::gpui_tokio::init(cx));
        let conn = cx
            .update(|_, cx| Tokio::handle(cx))
            .block_on(crate::test_support::fake_daemon(paths, killed.clone()));
        ws.update(cx, |ws, cx| ws.set_connection(Arc::new(conn), cx));
        cx.update(|window, cx| {
            let root = shell.read(cx).focus_handle.clone();
            window.focus(&root, cx)
        });
        cx.simulate_keystrokes(&app_key("w"));
        cx.run_until_parked();
        assert!(cx.windows().is_empty(), "fenêtre gardée");
        assert!(killed.lock().unwrap().is_empty(), "{killed:?}");
    }

    /// Un panneau « a » sans démon, focalisé, qui affiche `lines` ; ses bouts de lien.
    pub(crate) fn offline_pane(
        shell: &Entity<Shell>,
        lines: &[&str],
        cx: &mut VisualTestContext,
    ) -> (Entity<TerminalView>, crate::tab_area::TestLinkEnds) {
        let tree = nyris_runtime::layout::parse(r#"{"terminal":"a","active":true}"#)
            .unwrap()
            .unwrap();
        let ws = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        let mut ends = cx.update(|window, cx| {
            window.activate_window();
            ws.update(cx, |ws, cx| {
                let ends = ws.show_offline(tree, window, cx);
                // Montrée comme une disposition chargée : une connexion posée ensuite ne la cache
                // pas.
                ws.doc.update(cx, |doc, _| doc.launched = true);
                ws.focus_active(window, cx);
                ends
            })
        });
        let view = ws.read_with(cx, |ws, cx| ws.active_view(cx).unwrap());
        let rows = lines
            .iter()
            .map(|text| v1::Row {
                runs: vec![v1::StyleRun {
                    text: (*text).into(),
                    fg: 256,
                    bg: 257,
                    ..Default::default()
                }],
                wrapped: false,
                ..Default::default()
            })
            .collect();
        let snapshot = v1::TerminalSnapshot {
            cols: 20,
            rows: 3,
            primary: Some(v1::TerminalGrid {
                rows,
                ..Default::default()
            }),
            ..Default::default()
        };
        view.update(cx, |v, _| {
            v.model = crate::terminal::model::ScreenModel::from_snapshot(&snapshot)
        });
        frame(cx);
        (view, ends.remove("a").unwrap())
    }

    pub(crate) fn sent(ends: &mut crate::tab_area::TestLinkEnds) -> Vec<Outbound> {
        std::iter::from_fn(|| ends.0.try_recv().ok()).collect()
    }

    pub(crate) fn inputs(ends: &mut crate::tab_area::TestLinkEnds) -> Vec<Vec<u8>> {
        sent(ends)
            .into_iter()
            .filter_map(|m| match m {
                Outbound::Input(bytes) => Some(bytes),
                _ => None,
            })
            .collect()
    }

    fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
        cx.read_from_clipboard().and_then(|item| item.text())
    }

    /// ⌘A puis ⌘C (Ctrl+Maj+A, Ctrl+Maj+C ailleurs) : tout l'écran au presse-papiers, rien au shell.
    /// Sans sélection, la copie ne fait rien : ni presse-papiers touché, ni `^C`. Ctrl-C reste
    /// SIGINT.
    #[gpui::test]
    fn copy_writes_selection_to_clipboard(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let (view, mut ends) = offline_pane(&shell, &["$ ls", "", "a"], cx);
        cx.simulate_keystrokes(&app_key("a"));
        // L'état d'un agent redessiné pendant ce temps : la sélection de tout reste, relue à la copie.
        ends.1
            .try_send(Inbound::Update(TerminalUpdate::Frame(v1::Frame {
                cols: 20,
                lines: 3,
                rows: vec![v1::FrameRow {
                    index: 2,
                    row: Some(v1::Row {
                        runs: vec![v1::StyleRun {
                            text: "a  b".into(),
                            fg: 256,
                            bg: 257,
                            ..Default::default()
                        }],
                        wrapped: false,
                        ..Default::default()
                    }),
                }],
                ..Default::default()
            })))
            .unwrap();
        frame(cx);
        cx.simulate_keystrokes(&app_key("c"));
        frame(cx);
        assert_eq!(clipboard(cx).as_deref(), Some("$ ls\n\na  b"));
        assert!(inputs(&mut ends).is_empty(), "rien au shell");
        // Défauts Linux et Windows liés en plus : Ctrl+Maj+C copie, Ctrl+C part au shell.
        for os in [crate::keymap::Os::Linux, crate::keymap::Os::Windows] {
            cx.update(|_, cx| crate::keymap::install_defaults_for(os, cx));
            view.update(cx, |v, _| v.selection = None);
            cx.write_to_clipboard(gpui::ClipboardItem::new_string("avant".into()));
            cx.simulate_keystrokes("ctrl-shift-c");
            frame(cx);
            assert_eq!(clipboard(cx).as_deref(), Some("avant"), "{os:?}");
            assert!(inputs(&mut ends).is_empty(), "{os:?} : pas de ^C");
            cx.simulate_keystrokes("ctrl-shift-a ctrl-shift-c");
            frame(cx);
            assert_eq!(clipboard(cx).as_deref(), Some("$ ls\n\na  b"), "{os:?}");
            cx.simulate_keystrokes("ctrl-c");
            frame(cx);
            assert_eq!(inputs(&mut ends), [b"\x03".to_vec()], "{os:?}");
        }
    }

    /// `ctrl-shift-a` (Linux, Windows) est « Tout sélectionner » dans un terminal : J5b le lie aussi à
    /// « Noter la ligne », mais dans le contexte `Diff` seulement.
    #[gpui::test]
    fn ctrl_shift_a_still_selects_in_terminal(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let (view, mut ends) = offline_pane(&shell, &["$ ls", "", "a"], cx);
        for os in [crate::keymap::Os::Linux, crate::keymap::Os::Windows] {
            cx.update(|_, cx| crate::keymap::install_defaults_for(os, cx));
            view.update(cx, |v, _| v.selection = None);
            cx.simulate_keystrokes("ctrl-shift-a");
            frame(cx);
            assert!(view.read_with(cx, |v, _| v.selection.is_some()), "{os:?}");
            assert!(inputs(&mut ends).is_empty(), "{os:?} : rien au shell");
        }
    }

    /// F7 et Maj-F7 dans un diff, puis dans une vue de conflit ouverte dans la même fenêtre : chacun
    /// va au bloc suivant de sa vue.
    #[gpui::test]
    fn f7_in_diff_and_conflict(cx: &mut TestAppContext) {
        use crate::conflict::{ConflictTab, tests as conflict};
        use crate::diff::tests as diff;
        let d = diff::diff_fake(
            cx,
            diff::LEAF,
            vec![response::Result::DiffPatch(diff::text_patch())],
        );
        d.fake
            .reply("GitConflictGet", conflict::got(conflict::uu()));
        let t = diff::tab(cx, &d);
        diff::loaded(cx, &t, 1);
        let mut vcx = diff::painted(cx, &d);
        vcx.update(|w, cx| t.read(cx).focus_target(cx).focus(w, cx));
        vcx.simulate_keystrokes("f7");
        let block = |vcx: &VisualTestContext| t.read_with(vcx, |t, _| t.announce.clone());
        assert_eq!(
            block(&vcx).as_deref(),
            Some("src/app.rs : bloc 1 sur 2, lignes 1 à 2")
        );
        vcx.simulate_keystrokes("f7");
        assert_eq!(
            block(&vcx).as_deref(),
            Some("src/app.rs : bloc 2 sur 2, lignes 10 à 11")
        );
        vcx.simulate_keystrokes("shift-f7");
        assert_eq!(
            block(&vcx).as_deref(),
            Some("src/app.rs : bloc 1 sur 2, lignes 1 à 2")
        );
        cx.update(|cx| crate::conflict::open_conflict("lab", "src/app.rs", cx));
        let area = d.win.2.read_with(cx, |s, _| s.workspace.clone().unwrap());
        let find = |cx: &mut TestAppContext| {
            area.read_with(cx, |a, _| {
                a.leaf_views
                    .values()
                    .find_map(|v| v.clone().downcast::<ConflictTab>().ok())
            })
        };
        crate::daemon_link::tests::until(cx, "conflit lu", |cx| {
            find(cx).is_some_and(|c| c.read_with(cx, |c, _| c.conflict.is_some()))
        });
        let c = find(cx).unwrap();
        let mut vcx = diff::painted(cx, &d);
        vcx.update(|w, cx| c.read(cx).focus_target(cx).focus(w, cx));
        vcx.simulate_keystrokes("f7");
        assert_eq!(c.read_with(&vcx, |c, _| c.ix), 1, "conflit : F7");
        vcx.simulate_keystrokes("shift-f7");
        assert_eq!(c.read_with(&vcx, |c, _| c.ix), 0, "conflit : Maj-F7");
    }

    /// Presse-papiers « ls\n » → `Input("ls\r")`, sélection effacée ; en mode collage, encadré.
    /// Ctrl+Maj+V et Maj+Inser collent aussi sous Linux et Windows.
    #[gpui::test]
    fn paste_goes_through_input_queue(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let (view, mut ends) = offline_pane(&shell, &["$ ls"], cx);
        cx.simulate_keystrokes(&app_key("a"));
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("ls\n".into()));
        cx.simulate_keystrokes(&app_key("v"));
        frame(cx);
        assert_eq!(inputs(&mut ends), [b"ls\r".to_vec()]);
        assert!(
            view.read_with(cx, |v, _| v.selection.is_none()),
            "sélection"
        );
        view.update(cx, |v, _| v.model.modes = modes::BRACKETED_PASTE);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("a\x1b[201~\r\nb".into()));
        for os in [crate::keymap::Os::Linux, crate::keymap::Os::Windows] {
            cx.update(|_, cx| crate::keymap::install_defaults_for(os, cx));
            cx.simulate_keystrokes("ctrl-shift-v shift-insert");
            frame(cx);
            let pasted = b"\x1b[200~a\rb\x1b[201~".to_vec();
            assert_eq!(inputs(&mut ends), [pasted.clone(), pasted], "{os:?}");
        }
    }

    /// Raccourci du mode marque : ⌘⇧M sur macOS, Ctrl+Maj+M ailleurs.
    const MARK_KEY: &str = if cfg!(target_os = "macos") {
        "cmd-shift-m"
    } else {
        "ctrl-shift-m"
    };

    fn marking(
        view: &Entity<TerminalView>,
        cx: &mut VisualTestContext,
    ) -> Option<crate::terminal::selection::GridPoint> {
        view.read_with(cx, |v, _| v.marking)
    }

    /// Mode marque au clavier de bout en bout : la marque part du curseur, Maj+→ ×6 sélectionne
    /// « bonjour » (la cellule de la marque comprise), Entrée copie et sort ; vers la gauche et par
    /// la touche de copie du système de même ; rien au shell.
    #[gpui::test]
    fn mark_mode_extends_and_copies(cx: &mut TestAppContext) {
        use crate::terminal::selection::GridPoint;
        let (shell, cx) = setup(cx, "[]");
        let (view, mut ends) = offline_pane(&shell, &["bonjour monde"], cx);
        sent(&mut ends);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("avant".into()));
        cx.simulate_keystrokes(MARK_KEY);
        frame(cx);
        assert_eq!(marking(&view, cx), Some(GridPoint::new(0, 0)));
        cx.simulate_keystrokes("shift-right shift-right shift-right shift-right shift-right");
        frame(cx);
        assert_eq!(clipboard(cx).as_deref(), Some("avant"), "pas encore copié");
        cx.simulate_keystrokes("shift-right enter");
        frame(cx);
        assert_eq!(clipboard(cx).as_deref(), Some("bonjour"));
        assert_eq!(marking(&view, cx), None, "mode quitté");
        // Vers la gauche : de « r » au début, copié par ⌘C (Ctrl+Maj+C).
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("avant".into()));
        cx.simulate_keystrokes(MARK_KEY);
        cx.simulate_keystrokes("right right right right right right");
        cx.simulate_keystrokes("shift-left shift-left shift-left shift-left shift-left shift-left");
        frame(cx);
        assert_eq!(marking(&view, cx), Some(GridPoint::new(0, 0)));
        cx.simulate_keystrokes(&app_key("c"));
        frame(cx);
        assert_eq!(clipboard(cx).as_deref(), Some("bonjour"));
        assert_eq!(marking(&view, cx), None, "mode quitté");
        assert!(inputs(&mut ends).is_empty(), "rien au shell");
        // Le raccourci bascule : une seconde fois, il quitte.
        cx.simulate_keystrokes(MARK_KEY);
        cx.simulate_keystrokes(MARK_KEY);
        frame(cx);
        assert_eq!(marking(&view, cx), None);
    }

    /// Le collage ne part pas au shell en mode marque (⌘V, Ctrl+Maj+V, Maj+Inser) ; sorti, il part.
    #[gpui::test]
    fn mark_mode_blocks_paste(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let (view, mut ends) = offline_pane(&shell, &["bonjour monde"], cx);
        sent(&mut ends);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("x".into()));
        cx.simulate_keystrokes(MARK_KEY);
        cx.simulate_keystrokes(&app_key("v"));
        if cfg!(not(target_os = "macos")) {
            cx.simulate_keystrokes("shift-insert");
        }
        frame(cx);
        assert!(inputs(&mut ends).is_empty());
        assert!(marking(&view, cx).is_some(), "toujours en mode marque");
        cx.simulate_keystrokes("escape");
        cx.simulate_keystrokes(&app_key("v"));
        frame(cx);
        assert_eq!(inputs(&mut ends), [b"x".to_vec()]);
    }

    /// Les actions de copie, de collage et de sélection n'agissent que sur la vue qui a le focus :
    /// un champ du panneau (sous le même contexte `Terminal`) garde ses touches. La palette, qui
    /// rend le focus à la vue avant, les lance.
    #[gpui::test]
    fn terminal_actions_need_the_view_focus(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let (view, mut ends) = offline_pane(&shell, &["bonjour monde"], cx);
        sent(&mut ends);
        cx.update(|window, cx| shell.read(cx).focus_handle.clone().focus(window, cx));
        frame(cx);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("x".into()));
        cx.dispatch_action(TerminalSelectMode);
        cx.dispatch_action(TerminalSelectAll);
        cx.dispatch_action(TerminalPaste);
        frame(cx);
        assert_eq!(marking(&view, cx), None);
        assert!(view.read_with(cx, |v, _| v.selection.is_none()));
        assert!(inputs(&mut ends).is_empty(), "rien collé");
        // Le focus à la vue : les touches du système agissent.
        cx.update(|window, cx| view.read(cx).focus_handle().clone().focus(window, cx));
        frame(cx);
        cx.simulate_keystrokes(&app_key("a"));
        frame(cx);
        assert!(view.read_with(cx, |v, _| v.selection.is_some()));
        cx.simulate_keystrokes(MARK_KEY);
        frame(cx);
        assert!(marking(&view, cx).is_some());
        cx.simulate_keystrokes("escape");
        frame(cx);
        assert_eq!(marking(&view, cx), None);
        // Depuis la palette : le dialogue a pris le focus, l'action revient à la vue.
        cx.simulate_keystrokes(&app_key("k"));
        frame(cx);
        cx.simulate_input("selection au clavier");
        frame(cx);
        cx.simulate_keystrokes("enter");
        frame(cx);
        assert!(marking(&view, cx).is_some(), "lancé depuis la palette");
    }

    fn search_text(view: &Entity<TerminalView>, cx: &mut VisualTestContext) -> Option<String> {
        view.read_with(cx, |v, cx| v.search_text(cx))
    }

    /// Barre de recherche (⌘F, Ctrl+Maj+F) : la frappe, le collage par toutes les touches du système
    /// (⌘V ; Ctrl+V, Ctrl+Maj+V, Maj+Inser ailleurs), Entrée, la sélection et la copie restent au
    /// champ, rien n'atteint le shell (F4) ; Échap la ferme et rend le focus au terminal.
    #[gpui::test]
    fn search_typing_never_reaches_shell(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let (view, mut ends) = offline_pane(&shell, &["bonjour monde"], cx);
        sent(&mut ends);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("x".into()));
        cx.simulate_keystrokes(&app_key("f"));
        frame(cx);
        assert_eq!(search_text(&view, cx).as_deref(), Some(""), "barre ouverte");
        cx.simulate_keystrokes("l s secondary-v");
        let mut expected = String::from("lsx");
        if cfg!(target_os = "macos") {
            cx.simulate_keystrokes("cmd-v");
            expected.push('x');
        }
        // Collage du terminal sous Linux et Windows (liés en plus ici sous macOS) : au champ.
        cx.update(|_, cx| crate::keymap::install_defaults_for(crate::keymap::Os::Linux, cx));
        cx.simulate_keystrokes("ctrl-shift-v shift-insert");
        expected.push_str("xx");
        cx.simulate_keystrokes("enter shift-enter backspace");
        expected.pop();
        frame(cx);
        assert_eq!(search_text(&view, cx), Some(expected.clone()));
        // Tout sélectionner et copier (Ctrl+Maj+C, celui de Linux et Windows) : le texte du champ,
        // pas l'écran.
        cx.simulate_keystrokes(&app_key("a"));
        cx.simulate_keystrokes("ctrl-shift-c");
        frame(cx);
        assert_eq!(clipboard(cx), Some(expected));
        assert!(view.read_with(cx, |v, _| v.selection.is_none()));
        assert!(inputs(&mut ends).is_empty(), "rien au shell");

        cx.simulate_keystrokes("escape");
        frame(cx);
        assert_eq!(search_text(&view, cx), None, "fermée");
        cx.update(|window, cx| assert!(view.read(cx).focus_handle().is_focused(window)));
        cx.simulate_keystrokes("l s");
        frame(cx);
        assert_eq!(inputs(&mut ends), [b"l".to_vec(), b"s".to_vec()]);
    }

    /// Mode marque puis recherche : le mode s'arrête, les touches vont au champ (report de la
    /// tâche 6) ; la palette ouvre la barre aussi.
    #[gpui::test]
    fn search_ends_mark_mode(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let (view, mut ends) = offline_pane(&shell, &["bonjour monde"], cx);
        sent(&mut ends);
        cx.simulate_keystrokes(MARK_KEY);
        frame(cx);
        assert!(marking(&view, cx).is_some());
        cx.simulate_keystrokes(&app_key("f"));
        cx.simulate_keystrokes("a b left");
        frame(cx);
        assert_eq!(marking(&view, cx), None);
        assert_eq!(search_text(&view, cx).as_deref(), Some("ab"));
        cx.simulate_keystrokes("escape");
        frame(cx);
        cx.dispatch_action(TerminalFind);
        frame(cx);
        assert_eq!(
            search_text(&view, cx).as_deref(),
            Some("ab"),
            "requête gardée"
        );
        // ⌘F depuis le champ (sélection défaite) : le texte est resélectionné, la frappe le remplace.
        cx.simulate_keystrokes("right");
        cx.simulate_keystrokes(&app_key("f"));
        cx.simulate_keystrokes("c");
        frame(cx);
        assert_eq!(search_text(&view, cx).as_deref(), Some("c"));
        assert!(inputs(&mut ends).is_empty(), "rien au shell");
    }

    /// Barre ouverte dans le panneau inactif : un clic dans son champ rend son panneau actif, et
    /// ⌘F comme la palette le visent ensuite.
    #[gpui::test]
    fn search_field_focus_activates_its_pane(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let tree = nyris_runtime::layout::parse(
            r#"{"split":"h","children":[{"terminal":"a"},{"terminal":"b","active":true}]}"#,
        )
        .unwrap()
        .unwrap();
        let ws = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        cx.update(|window, cx| {
            window.activate_window();
            ws.update(cx, |ws, cx| {
                ws.show_offline(tree, window, cx);
                ws.focus_active(window, cx);
            });
        });
        frame(cx);
        let active =
            |cx: &mut VisualTestContext| ws.read_with(cx, |ws, cx| ws.active_view(cx).unwrap());
        let b = active(cx);
        cx.simulate_keystrokes(&app_key("f"));
        cx.simulate_input("ab");
        frame(cx);
        assert_eq!(search_text(&b, cx).as_deref(), Some("ab"));
        cx.dispatch_action(FocusNextPane);
        frame(cx);
        let a = active(cx);
        assert_ne!(a, b);

        let bar = cx.debug_bounds("search-bar").expect("barre de b");
        cx.simulate_click(
            gpui::point(bar.left() + gpui::px(40.), bar.center().y),
            gpui::Modifiers::default(),
        );
        frame(cx);
        assert_eq!(active(cx), b, "le panneau du champ devient actif");
        cx.simulate_keystrokes(&app_key("f"));
        cx.simulate_input("c");
        frame(cx);
        assert_eq!(search_text(&b, cx).as_deref(), Some("c"), "⌘F vise b");
        cx.dispatch_action(TerminalFind);
        frame(cx);
        assert_eq!(search_text(&a, cx), None, "la palette vise b");
        assert_eq!(search_text(&b, cx).as_deref(), Some("c"));
    }

    /// Le flottant montré sans démon, sur les panneaux `json` (liens factices) ; son espace de
    /// travail et les bouts des liens.
    fn offline_floating(
        shell: &Entity<Shell>,
        json: &str,
        cx: &mut VisualTestContext,
    ) -> (
        Entity<TabArea>,
        std::collections::HashMap<String, crate::tab_area::TestLinkEnds>,
    ) {
        let tree = nyris_runtime::layout::parse(json).unwrap().unwrap();
        let floating = shell.read_with(cx, |s, _| s.floating.clone());
        let ws = floating.read_with(cx, |f, _| f.workspace.clone());
        let ends = cx.update(|window, cx| {
            window.activate_window();
            floating.update(cx, |f, cx| {
                f.visible = true;
                cx.notify();
            });
            ws.update(cx, |ws, cx| ws.show_offline(tree, window, cx))
        });
        frame(cx);
        (ws, ends)
    }

    fn active_id(ws: &Entity<TabArea>, cx: &mut VisualTestContext) -> String {
        ws.read_with(cx, |ws, cx| {
            ws.active_view(cx).unwrap().read(cx).terminal_id.clone()
        })
    }

    fn pane_view(ws: &Entity<TabArea>, cx: &mut VisualTestContext) -> Entity<TerminalView> {
        ws.read_with(cx, |ws, cx| ws.active_view(cx).unwrap())
    }

    /// Raccourci du terminal flottant sur cet OS.
    fn floating_key() -> &'static str {
        if cfg!(target_os = "macos") {
            "cmd-alt-a"
        } else {
            "ctrl-alt-a"
        }
    }

    /// Commandes des panneaux : vers l'espace de travail qui a le focus, flottant ou principal,
    /// jamais l'autre.
    #[gpui::test]
    fn commands_target_focused_workspace(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let main = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        let two = nyris_runtime::layout::parse(
            r#"{"split":"h","children":[{"terminal":"a"},{"terminal":"b","active":true}]}"#,
        )
        .unwrap()
        .unwrap();
        cx.update(|window, cx| {
            window.activate_window();
            main.update(cx, |ws, cx| {
                ws.show_offline(two, window, cx);
            });
        });
        let (floating, _ends) = offline_floating(
            &shell,
            r#"{"split":"v","children":[{"terminal":"f"},{"terminal":"g","active":true}]}"#,
            cx,
        );
        assert!(
            cx.debug_bounds("floating-terminal").is_some(),
            "panneau peint"
        );
        cx.update(|window, cx| floating.update(cx, |ws, cx| ws.focus_active(window, cx)));
        frame(cx);
        cx.dispatch_action(FocusNextPane);
        frame(cx);
        assert_eq!(active_id(&floating, cx), "f");
        assert_eq!(active_id(&main, cx), "b", "la principale n'a pas bougé");
        // La recherche s'ouvre dans le panneau actif du flottant.
        cx.dispatch_action(TerminalFind);
        frame(cx);
        let (f, b) = (pane_view(&floating, cx), pane_view(&main, cx));
        assert!(search_text(&f, cx).is_some(), "recherche du flottant");
        assert_eq!(search_text(&b, cx), None);
        // Focus à la principale : les mêmes commandes la visent.
        cx.update(|window, cx| main.update(cx, |ws, cx| ws.focus_active(window, cx)));
        frame(cx);
        cx.dispatch_action(FocusNextPane);
        frame(cx);
        assert_eq!(active_id(&main, cx), "a");
        assert_eq!(active_id(&floating, cx), "f");
        cx.dispatch_action(TerminalFind);
        frame(cx);
        let a = pane_view(&main, cx);
        assert!(search_text(&a, cx).is_some(), "recherche de la principale");
        // La palette commande depuis le panneau du flottant qui avait le focus.
        cx.update(|window, cx| floating.update(cx, |ws, cx| ws.focus_active(window, cx)));
        frame(cx);
        cx.simulate_keystrokes(&app_key("k"));
        frame(cx);
        cx.simulate_input("Panneau suivant");
        frame(cx);
        cx.simulate_keystrokes("enter");
        frame(cx);
        assert_eq!(active_id(&floating, cx), "g", "la palette vise le flottant");
        assert_eq!(active_id(&main, cx), "a");
    }

    /// Flottant montré, focus dans une région (barre de gauche, barre d'état) : les commandes des
    /// panneaux (⌘T compris, posé au même endroit) visent le flottant, jamais la principale cachée
    /// dessous.
    #[gpui::test]
    fn region_commands_target_visible_floating(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let main = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        let two = nyris_runtime::layout::parse(
            r#"{"split":"h","children":[{"terminal":"a"},{"terminal":"b","active":true}]}"#,
        )
        .unwrap()
        .unwrap();
        cx.update(|window, cx| {
            window.activate_window();
            main.update(cx, |ws, cx| {
                ws.show_offline(two, window, cx);
            });
        });
        let (floating, _ends) = offline_floating(
            &shell,
            r#"{"split":"v","children":[{"terminal":"f"},{"terminal":"g","active":true}]}"#,
            cx,
        );
        for region in [Region::Sidebar, Region::StatusBar] {
            cx.update(|window, cx| {
                let handle = shell.read(cx).region(region).clone();
                window.focus(&handle, cx)
            });
            frame(cx);
            assert_eq!(focused_region(&shell, cx), Some(region));
            let before = active_id(&floating, cx);
            cx.dispatch_action(FocusNextPane);
            frame(cx);
            assert_ne!(
                active_id(&floating, cx),
                before,
                "{region:?} : le flottant bouge"
            );
            assert_eq!(
                active_id(&main, cx),
                "b",
                "{region:?} : la principale n'a pas bougé"
            );
        }
        cx.dispatch_action(TerminalFind);
        frame(cx);
        let (f, b) = (pane_view(&floating, cx), pane_view(&main, cx));
        assert!(search_text(&f, cx).is_some(), "recherche du flottant");
        assert_eq!(search_text(&b, cx), None);
    }

    /// Démon sans dispositions nommées (`CAP_LAYOUT_NAMED`) : ⌘⌥A depuis un terminal affiche
    /// « Terminal flottant indisponible : redémarrez le démon » et ne crée rien ; rien n'atteint
    /// le shell.
    #[gpui::test]
    fn floating_disabled_on_old_daemon(cx: &mut TestAppContext) {
        cx.update(crate::gpui_tokio::init);
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let conn = cx
            .update(|cx| Tokio::handle(cx))
            .block_on(crate::test_support::fake_daemon(paths, Default::default()));
        assert!(!conn.supports(nyris_protocol::CAP_LAYOUT_NAMED));
        let (shell, cx) = setup(cx, "[]");
        let (_, mut ends) = offline_pane(&shell, &[], cx);
        let main = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        main.update(cx, |ws, cx| ws.set_connection(Arc::new(conn), cx));
        cx.simulate_keystrokes(floating_key());
        frame(cx);
        let floating = shell.read_with(cx, |s, _| s.floating.clone());
        assert!(!floating.read_with(cx, |f, _| f.visible), "panneau caché");
        let ws = floating.read_with(cx, |f, _| f.workspace.clone());
        assert!(ws.read_with(cx, |ws, cx| ws.is_empty(cx)), "rien de créé");
        assert!(cx.debug_bounds("floating-terminal").is_none());
        cx.update(|window, cx| assert_eq!(window.notifications(cx).len(), 1, "un avis"));
        assert!(inputs(&mut ends).is_empty(), "rien au shell");
    }

    /// Touches d'onglet sans barre et leurs octets au programme : Ctrl-PgSuiv / PgPréc, Ctrl-Tab, puis
    /// l'onglet 2 (Ctrl-2 sous macOS, `^@` ; Alt-2 ailleurs, `digit-argument` de readline).
    const TAB_KEYS: [(&str, &[u8]); 4] = [
        ("ctrl-pagedown", b"\x1b[6;5~"),
        ("ctrl-pageup", b"\x1b[5;5~"),
        // Ctrl-Tab (J4b) : sans barre, la tabulation du programme.
        ("ctrl-tab", b"\t"),
        if cfg!(target_os = "macos") {
            ("ctrl-2", b"\x00")
        } else {
            ("alt-2", b"\x1b2")
        },
    ];

    /// Terminal flottant (arbre nu, jamais de barre) : les touches d'onglet vont au programme, comme
    /// en J3 ; la principale, à onglets dessous, ne change pas d'onglet.
    #[gpui::test]
    fn tab_keys_reach_floating_program(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let main = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        main.update(cx, |a, cx| a.doc.update(cx, |d, _| d.launched = true));
        with_tabs(&main, TWO_TABS, cx);
        let (floating, mut ends) =
            offline_floating(&shell, r#"{"terminal":"f","active":true}"#, cx);
        cx.update(|window, cx| floating.update(cx, |ws, cx| ws.focus_active(window, cx)));
        frame(cx);
        let ends = ends.get_mut("f").unwrap();
        for (keys, bytes) in TAB_KEYS {
            cx.simulate_keystrokes(keys);
            frame(cx);
            assert_eq!(inputs(ends), [bytes.to_vec()], "{keys}");
        }
        let active = main.read_with(cx, |a, cx| {
            a.doc.read(cx).doc.as_ref().unwrap().active.clone()
        });
        assert_eq!(
            active.as_deref(),
            Some("t-b"),
            "la principale garde son onglet"
        );
    }

    /// Ancien démon (sans `layout.tabs.v1`), arbre nu sans barre : les touches d'onglet vont au
    /// programme, comme en J3.
    #[gpui::test]
    fn tab_keys_reach_program_on_old_daemon(cx: &mut TestAppContext) {
        cx.update(crate::gpui_tokio::init);
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let conn = cx
            .update(|cx| Tokio::handle(cx))
            .block_on(crate::test_support::fake_daemon(paths, Default::default()));
        assert!(!conn.supports(nyris_protocol::CAP_LAYOUT_TABS));
        let (shell, cx) = setup(cx, "[]");
        let (_, mut ends) = offline_pane(&shell, &[], cx);
        let main = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        main.update(cx, |ws, cx| ws.set_connection(Arc::new(conn), cx));
        assert!(!main.read_with(cx, |a, cx| a.show_bar(cx)), "pas de barre");
        for (keys, bytes) in TAB_KEYS {
            cx.simulate_keystrokes(keys);
            frame(cx);
            assert_eq!(inputs(&mut ends), [bytes.to_vec()], "{keys}");
        }
    }

    /// Connexion à un faux démon qui annonce `capabilities` (et son dossier, à garder).
    fn fake_conn(
        cx: &mut TestAppContext,
        capabilities: &[&str],
    ) -> (Arc<Connection>, tempfile::TempDir) {
        cx.update(crate::gpui_tokio::init);
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let conn =
            cx.update(|cx| Tokio::handle(cx))
                .block_on(crate::test_support::fake_daemon_with(
                    paths,
                    Default::default(),
                    capabilities,
                ));
        (Arc::new(conn), dir)
    }

    /// ⌘⌥A depuis un terminal de la principale : le focus passe tout de suite au panneau flottant,
    /// avant que ses terminaux ne soient lus (ce faux démon ne les donne jamais). La frappe qui suit
    /// n'atteint pas le shell caché dessous.
    #[gpui::test]
    fn show_focuses_panel_before_load(cx: &mut TestAppContext) {
        let (conn, _dir) = fake_conn(cx, &["mux.v1", nyris_protocol::CAP_LAYOUT_NAMED]);
        let (shell, cx) = setup(cx, "[]");
        let (main_view, mut ends) = offline_pane(&shell, &[], cx);
        let main = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        let floating = shell.read_with(cx, |s, cx| s.floating_ws(cx));
        main.update(cx, |ws, cx| ws.set_connection(conn.clone(), cx));
        floating.update(cx, |ws, cx| ws.set_connection(conn, cx));
        cx.simulate_keystrokes(floating_key());
        cx.simulate_keystrokes("l s enter");
        frame(cx);
        assert!(shell.read_with(cx, |s, cx| s.floating.read(cx).visible));
        assert!(
            floating.read_with(cx, |ws, cx| ws.is_empty(cx)),
            "rien de lu"
        );
        cx.update(|window, cx| {
            assert!(!main_view.read(cx).focus_handle().is_focused(window));
            assert!(window.focused(cx).is_some(), "focus quelque part");
        });
        assert!(inputs(&mut ends).is_empty(), "rien au shell caché");
    }

    /// Flottant montré : F6 s'y arrête à la place de la zone principale qu'il couvre (jamais sur un
    /// panneau principal dessous), dans les deux sens ; « Réessayer » le laisse au flottant.
    #[gpui::test]
    fn f6_and_retry_reach_floating(cx: &mut TestAppContext) {
        cx.update(crate::gpui_tokio::init);
        let (shell, cx) = setup(cx, "[]");
        let main = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        let two = nyris_runtime::layout::parse(
            r#"{"split":"h","children":[{"terminal":"a"},{"terminal":"b","active":true}]}"#,
        )
        .unwrap()
        .unwrap();
        cx.update(|window, cx| {
            window.activate_window();
            main.update(cx, |ws, cx| {
                ws.show_offline(two, window, cx);
            });
        });
        let (floating, _ends) = offline_floating(&shell, r#"{"terminal":"f","active":true}"#, cx);
        let f = pane_view(&floating, cx);
        let in_floating = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| f.read(cx).focus_handle().is_focused(window))
        };
        let in_main = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                main.read(cx)
                    .active_view(cx)
                    .is_some_and(|v| v.read(cx).focus_handle().contains_focused(window, cx))
                    || shell.read(cx).region(Region::Main).is_focused(window)
            })
        };
        cx.update(|window, cx| floating.update(cx, |ws, cx| ws.focus_active(window, cx)));
        frame(cx);
        for (keys, expected) in [
            ("f6", Some(Region::StatusBar)),
            ("f6", Some(Region::Sidebar)),
            ("f6", None),
            ("shift-f6", Some(Region::Sidebar)),
            ("shift-f6", Some(Region::StatusBar)),
            ("shift-f6", None),
        ] {
            cx.simulate_keystrokes(keys);
            frame(cx);
            assert_eq!(focused_region(&shell, cx), expected, "après {keys}");
            assert!(!in_main(cx), "après {keys} : focus sous le flottant");
            if expected.is_none() {
                assert!(in_floating(cx), "après {keys} : au flottant");
            }
        }
        cx.dispatch_action(RetryDaemon);
        frame(cx);
        assert!(in_floating(cx), "« Réessayer » : focus gardé au flottant");
        assert!(!in_main(cx));
    }

    /// Reconnexion à un démon sans dispositions nommées (rétrogradé) : le flottant se cache et ne
    /// reçoit pas la connexion (rien ne lui ferait lire ni écrire la principale).
    #[gpui::test]
    fn old_daemon_reconnect_hides_floating(cx: &mut TestAppContext) {
        let (conn, _dir) = fake_conn(cx, &["mux.v1"]);
        let (shell, cx) = setup(cx, "[]");
        let (floating, _ends) = offline_floating(&shell, r#"{"terminal":"f","active":true}"#, cx);
        link_connected(conn, cx);
        frame(cx);
        assert!(!shell.read_with(cx, |s, cx| s.floating.read(cx).visible));
        assert!(floating.read_with(cx, |ws, cx| ws.connection(cx).is_none()));
        assert!(cx.debug_bounds("floating-terminal").is_none());
    }

    /// La liaison de la coquille branchée sur `conn`, comme par sa boucle (chargements détachés).
    fn link_connected(conn: Arc<Connection>, cx: &mut VisualTestContext) {
        cx.update(|_, cx| {
            let link = Link::global(cx).unwrap();
            for load in link.update(cx, |l, cx| l.connected(conn, false, cx)) {
                load.detach();
            }
        });
    }

    /// Faux démon qui répond `answer(méthode)` et annonce `capabilities` (et son dossier, à garder).
    /// Tokio déjà prêt : le relancer couperait les connexions d'avant.
    fn fake_answering(
        cx: &mut TestAppContext,
        capabilities: &[&str],
        answer: impl Fn(Option<&Method>) -> response::Result + Send + 'static,
    ) -> (Arc<Connection>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let conn =
            cx.update(|cx| Tokio::handle(cx))
                .block_on(crate::test_support::fake_daemon_answering(
                    paths,
                    capabilities,
                    answer,
                ));
        (Arc::new(conn), dir)
    }

    /// Branche la coquille sur `conn` (tâches de chargement détachées) puis attend `cond`, E/S
    /// réelles du faux démon (10 s au plus).
    fn connect_until(
        conn: Arc<Connection>,
        cx: &mut VisualTestContext,
        what: &str,
        cond: impl Fn(&mut VisualTestContext) -> bool,
    ) {
        link_connected(conn, cx);
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            frame(cx);
            if cond(cx) {
                return;
            }
            assert!(std::time::Instant::now() < deadline, "jamais : {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Branché, premier chargement en échec (le démon refuse la disposition) : la zone principale
    /// n'est jamais vide, l'état vide et ses raccourcis s'y montrent (jamais d'écran vide).
    #[gpui::test]
    fn failed_load_never_leaves_main_blank(cx: &mut TestAppContext) {
        cx.update(crate::gpui_tokio::init);
        let (conn, _dir) = fake_answering(cx, &["mux.v1"], |method| match method {
            Some(Method::LayoutGet(_)) => response::Result::Error(v1::Error {
                code: "internal".into(),
                message: String::new(),
            }),
            Some(Method::TerminalList(_)) => response::Result::Terminals(Default::default()),
            _ => response::Result::Ok(v1::Empty {}),
        });
        let (shell, cx) = setup(cx, "[]");
        connect_until(conn, cx, "état vide montré, branché", |cx| {
            let connected = shell.read_with(cx, |s, cx| {
                s.workspace
                    .as_ref()
                    .unwrap()
                    .read(cx)
                    .doc
                    .read(cx)
                    .conn
                    .is_some()
            });
            connected && cx.debug_bounds("main-hint-new-terminal").is_some()
        });
    }

    /// Reconnexion à un démon sans projets alors qu'un espace de projet est affiché : retour à
    /// `main`, chargée (l'ancien démon refuse les dispositions `ws:`, l'espace resterait vide).
    #[gpui::test]
    fn old_daemon_reconnect_falls_back_to_main(cx: &mut TestAppContext) {
        use Method as M;
        let layout = |name: &str, tree: &str| {
            response::Result::Layout(v1::Layout {
                tree_json: tree.into(),
                version: 1,
                name: name.into(),
            })
        };
        cx.update(crate::gpui_tokio::init);
        let caps = [
            nyris_protocol::CAP_PROJECT,
            nyris_protocol::CAP_LAYOUT_WORKSPACE,
        ];
        let (new, _new_dir) = fake_answering(cx, &caps, move |method| match method {
            Some(M::ProjectList(_)) => {
                response::Result::ProjectSnapshot(crate::sidebar::plan::fixture())
            }
            Some(M::LayoutGet(get)) if get.name == nyris_runtime::layout::SIDEBAR => {
                layout(&get.name, r#"{"version":1}"#)
            }
            Some(M::LayoutGet(get)) => layout(&get.name, ""),
            Some(M::TerminalList(_)) => response::Result::Terminals(Default::default()),
            Some(M::WorkspaceActivate(_)) => response::Result::Ok(v1::Empty {}),
            _ => response::Result::Error(v1::Error {
                code: "orca_not_found".into(),
                message: String::new(),
            }),
        });
        // Démon de J2 : `main` seule, avec son terminal.
        let (old, _old_dir) = fake_answering(cx, &["mux.v1"], move |method| match method {
            Some(M::LayoutGet(get)) => layout(&get.name, r#"{"terminal":"t1","active":true}"#),
            Some(M::TerminalList(_)) => response::Result::Terminals(v1::Terminals {
                items: vec![v1::TerminalInfo {
                    terminal_id: "t1".into(),
                    pid: 1,
                    ..Default::default()
                }],
            }),
            _ => response::Result::Error(v1::Error {
                code: "unknown_method".into(),
                message: String::new(),
            }),
        });
        let (shell, cx) = setup(cx, "[]");
        connect_until(new, cx, "branchée au démon à projets", |cx| {
            shell.read_with(cx, |s, cx| {
                s.attached && s.projects.read(cx).status() == ProjectsStatus::Ready
            })
        });
        activate(&shell, "w2", cx);
        assert_eq!(space(&shell, cx), "w2");
        connect_until(old, cx, "main chargée sur l'ancien démon", |cx| {
            shell.read_with(cx, |s, cx| {
                let ws = s.workspace.as_ref().unwrap().read(cx);
                s.current_space(cx).is_empty() && !ws.is_loading(cx) && !ws.is_empty(cx)
            })
        });
    }

    /// Police changée depuis la principale (et import appliqué, même chemin) : les panneaux du
    /// flottant reprennent leurs réglages et renvoient une grille plus étroite.
    #[gpui::test]
    fn settings_reload_reaches_floating(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        offline_pane(&shell, &[], cx);
        let (_, mut ends) = offline_floating(&shell, r#"{"terminal":"f","active":true}"#, cx);
        let mut f = ends.remove("f").unwrap();
        let mut resize = |cx: &mut VisualTestContext| {
            frame(cx);
            cx.executor().advance_clock(Duration::from_millis(60));
            frame(cx);
            let sizes: Vec<(u16, u16)> = sent(&mut f)
                .into_iter()
                .filter_map(|m| match m {
                    Outbound::Resize(c, r) => Some((c, r)),
                    _ => None,
                })
                .collect();
            sizes.last().copied()
        };
        let at_14 = resize(cx).expect("taille du panneau flottant");
        cx.dispatch_action(FontSizeIncrease);
        let at_15 = resize(cx).expect("un Resize suit le changement de police");
        assert!(at_15.0 < at_14.0, "{at_15:?} après {at_14:?}");
        // Import appliqué : `Shell::reload_settings`, le rappel de l'aperçu.
        cx.update(|_, cx| {
            cx.global_mut::<AppSettings>()
                .settings
                .set_terminal_font_size(Some(20.))
        });
        cx.update(|window, cx| shell.update(cx, |s, cx| s.reload_settings(window, cx)));
        let at_20 = resize(cx).expect("un Resize suit l'import");
        assert!(at_20.0 < at_15.0, "{at_20:?} après {at_15:?}");
    }

    /// Réglages relus (`reload_settings`) : les statuts de `settings.json` aussi, et les en-têtes de
    /// la barre regroupée par statut suivent.
    #[gpui::test]
    fn settings_reload_updates_status_headers(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        cx.update(|_, cx| cx.set_global(crate::settings::SettingsPath(path.clone())));
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        cx.update(|_, cx| {
            projects.update(cx, |m, cx| {
                m.set_snapshot(crate::sidebar::plan::fixture(), cx);
                m.update_doc(cx, |d| {
                    d.set("groupBy", Some(crate::sidebar::state::GroupBy::Status))
                });
            })
        });
        frame(cx);
        let painted = |cx: &mut VisualTestContext, key: &str| {
            cx.debug_bounds(format!("sidebar-row-status:{key}").leak())
                .is_some()
        };
        assert!(painted(cx, "todo"), "défauts d'abord");
        let statuses = r##"{"workspaces": {"statuses": [
            {"id": "doing", "label": "Doing", "color": "#112233"}
        ]}}"##;
        std::fs::write(&path, statuses).unwrap();
        cx.update(|window, cx| shell.update(cx, |s, cx| s.reload_settings(window, cx)));
        frame(cx);
        assert!(painted(cx, "doing"), "statut réglé peint");
        assert!(!painted(cx, "todo"), "défauts remplacés");
    }

    /// Effacer et réinitialiser partent à leur place parmi les frappes ; sans démon, un avis et
    /// rien d'envoyé.
    #[gpui::test]
    fn clear_and_reset_keep_typing_order(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let (view, mut ends) = offline_pane(&shell, &[], cx);
        sent(&mut ends);
        cx.simulate_input("a");
        cx.dispatch_action(TerminalClear);
        cx.simulate_input("b");
        cx.dispatch_action(TerminalReset);
        frame(cx);
        let order: Vec<Outbound> = sent(&mut ends)
            .into_iter()
            .filter(|m| !matches!(m, Outbound::ClientInfo(_) | Outbound::Resize(..)))
            .collect();
        assert_eq!(
            order,
            [
                Outbound::Input(b"a".to_vec()),
                Outbound::Clear,
                Outbound::Input(b"b".to_vec()),
                Outbound::Reset,
            ]
        );
        view.update(cx, |v, cx| v.relink(None, cx));
        cx.dispatch_action(TerminalClear);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("x".into()));
        cx.dispatch_action(TerminalPaste);
        frame(cx);
        assert!(sent(&mut ends).is_empty());
        cx.update(|window, cx| assert_eq!(window.notifications(cx).len(), 1, "avis"));
    }

    /// `settings.json` valide : ⌘= écrit `font_size` 15 sans toucher aux autres sous-clés, et le
    /// panneau focalisé renvoie une grille plus étroite ; ⌘0 retire la clé. Fichier invalide au
    /// lancement (`path` absent) : la taille change, rien n'est écrit.
    #[gpui::test]
    fn font_size_commands_save_and_resize(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, r#"{"terminal":{"shell_integration":false}}"#).unwrap();
        let crate::settings::Loaded::Ok(settings) = crate::settings::load(&path) else {
            panic!("réglages valides attendus")
        };
        let (shell, cx) = setup(cx, "[]");
        cx.update(|_, cx| {
            cx.set_global(AppSettings {
                settings,
                path: Some(path.clone()),
            })
        });
        let (_, mut ends) = offline_pane(&shell, &[], cx);
        let mut resize = |cx: &mut VisualTestContext| {
            cx.executor().advance_clock(Duration::from_millis(60));
            frame(cx);
            let sizes: Vec<(u16, u16)> = sent(&mut ends)
                .into_iter()
                .filter_map(|m| match m {
                    Outbound::Resize(c, r) => Some((c, r)),
                    _ => None,
                })
                .collect();
            sizes.last().copied()
        };
        let saved = |key: &str| -> serde_json::Value {
            let text = std::fs::read_to_string(&path).unwrap();
            serde_json::from_str::<serde_json::Value>(&text).unwrap()["terminal"][key].clone()
        };
        // ⌘= / ⌘0 font la police seulement focus dans un terminal (contexte `Terminal`).
        assert_eq!(focused_region(&shell, cx), Some(Region::Main));
        let at_14 = resize(cx).expect("taille du panneau focalisé");
        // Déjà à la taille par défaut : ⌘0 ne réécrit pas le fichier.
        let untouched = std::fs::read_to_string(&path).unwrap();
        cx.simulate_keystrokes("secondary-0");
        frame(cx);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), untouched);
        cx.simulate_keystrokes("secondary-=");
        frame(cx);
        assert_eq!(saved("font_size"), 15);
        assert_eq!(saved("shell_integration"), false);
        let at_15 = resize(cx).expect("un Resize suit");
        assert!(at_15.0 < at_14.0, "{at_15:?} après {at_14:?}");
        cx.simulate_keystrokes("secondary-0");
        frame(cx);
        assert_eq!(saved("font_size"), serde_json::Value::Null, "clé retirée");
        assert_eq!(saved("shell_integration"), false);
        assert_eq!(resize(cx), Some(at_14));
        let before = std::fs::read_to_string(&path).unwrap();
        cx.update(|_, cx| cx.global_mut::<AppSettings>().path = None);
        cx.dispatch_action(FontSizeIncrease);
        frame(cx);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            before,
            "rien écrit"
        );
        let size = cx.update(|_, cx| cx.global::<AppSettings>().settings.terminal().0.font_size);
        assert_eq!(size, 15.0);
        assert_eq!(resize(cx), Some(at_15));
    }

    /// Réglages lus depuis `json`, enregistrés dans un `settings.json` neuf.
    fn settings_file(
        json: &str,
        cx: &mut VisualTestContext,
    ) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, json).unwrap();
        let crate::settings::Loaded::Ok(settings) = crate::settings::load(&path) else {
            panic!("réglages valides attendus")
        };
        cx.update(|_, cx| {
            cx.set_global(AppSettings {
                settings,
                path: Some(path.clone()),
            })
        });
        (dir, path)
    }

    fn saved_json(path: &std::path::Path) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// Focus dans la liste de la barre de gauche : ⌘= zoome l'interface, enregistre `ui.zoom`, ne
    /// touche ni `terminal.font_size` ni les cellules du panneau.
    #[gpui::test]
    fn cmd_eq_outside_terminal_zooms_ui(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let (_dir, path) = settings_file("{}", cx);
        let (_, mut ends) = offline_pane(&shell, &[], cx);
        frame(cx);
        let cells = |ends: &mut crate::tab_area::TestLinkEnds| -> Vec<(u32, u32)> {
            sent(ends)
                .into_iter()
                .filter_map(|m| match m {
                    Outbound::ClientInfo(i) => Some((i.cell_width, i.cell_height)),
                    _ => None,
                })
                .collect()
        };
        let before = *cells(&mut ends)
            .last()
            .expect("cellules du panneau focalisé");
        with_projects(&shell, cx);
        cx.simulate_keystrokes("shift-f6");
        frame(cx);
        assert_eq!(focused_region(&shell, cx), Some(Region::Sidebar));
        assert!(list_focused(&shell, cx));
        cx.simulate_keystrokes("secondary-=");
        frame(cx);
        assert_eq!(cx.update(|_, cx| nyris_ui::zoom::ui_zoom(cx)), 1.1);
        let saved = saved_json(&path);
        assert_eq!(saved["ui"]["zoom"], 1.1);
        assert_eq!(saved["terminal"]["font_size"], serde_json::Value::Null);
        let font = cx.update(|_, cx| cx.global::<AppSettings>().settings.terminal().0.font_size);
        assert_eq!(font, 14.0);
        // Un `Resize` peut suivre (la zone a rétréci), jamais d'autres cellules.
        assert!(cells(&mut ends).iter().all(|c| *c == before));
    }

    /// Hors terminal, ⌘0 ramène le zoom à 100 % et retire `ui.zoom`.
    #[gpui::test]
    fn secondary_0_resets_zoom_and_removes_key(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let (_dir, path) = settings_file(r#"{"ui":{"zoom":1.2}}"#, cx);
        cx.update(|_, cx| nyris_ui::zoom::set_ui_zoom(1.2, cx));
        with_projects(&shell, cx);
        cx.simulate_keystrokes("f6");
        frame(cx);
        assert_eq!(focused_region(&shell, cx), Some(Region::Sidebar));
        cx.simulate_keystrokes("secondary-0");
        frame(cx);
        assert_eq!(cx.update(|_, cx| nyris_ui::zoom::ui_zoom(cx)), 1.0);
        let saved = saved_json(&path);
        assert!(saved["ui"].get("zoom").is_none(), "{saved}");
    }

    /// La barre d'état suit le zoom : 24 px à 200 % → 48 px, dans sa région (bordure de 2 px en
    /// haut et en bas, fixe).
    #[gpui::test]
    fn status_bar_height_scales(cx: &mut TestAppContext) {
        let (_shell, cx) = setup(cx, "[]");
        let region = |cx: &mut VisualTestContext| {
            cx.debug_bounds("status-bar")
                .expect("barre d'état peinte")
                .size
                .height
        };
        let borders = crate::floating::REGION_BORDERS;
        assert_eq!(region(cx), px(24. + borders));
        cx.update(|_, cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        frame(cx);
        assert_eq!(region(cx), px(48. + borders));
    }

    /// Liaison de `shell` branchée sur `conn`, démon connecté (`live` terminaux vivants).
    fn status_link(conn: &Arc<Connection>, live: u32, cx: &mut VisualTestContext) -> Entity<Link> {
        let link = cx.update(|_, cx| Link::global(cx)).unwrap();
        link.update(cx, |l, cx| {
            l.daemon = DaemonState::Connected(v1::Status {
                terminals_live: live,
                ..Default::default()
            });
            l.set_connection(conn.clone());
            l.sync_status_poll(cx);
        });
        frame(cx);
        link
    }

    /// Menu de la barre (clic droit), « Ressources » décoché : `status_bar.hidden` vaut
    /// `["resources"]` dans `settings.json` (ses autres clés gardées), l'élément disparaît et le
    /// relevé s'arrête.
    #[gpui::test]
    fn hiding_item_writes_settings(cx: &mut TestAppContext) {
        use std::sync::atomic::Ordering::SeqCst;

        use crate::daemon_link::tests::{J5, barrier, status_fake};
        let (conn, _daemon, asked) = status_fake(cx, &J5, true);
        let (_shell, cx) = setup(cx, "[]");
        let (_dir, path) = settings_file(r#"{"status_bar":{"autre":1}}"#, cx);
        cx.update(|_, cx| crate::status_bar::install(cx));
        status_link(&conn, 0, cx);
        spaces::wait_for(cx, "ressources relevées", |cx| {
            asked.load(SeqCst) >= 1 && cx.debug_bounds("status-resources").is_some()
        });
        let at = cx.debug_bounds("status-bar").unwrap().center();
        cx.simulate_mouse_down(at, MouseButton::Right, gpui::Modifiers::none());
        cx.simulate_mouse_up(at, MouseButton::Right, gpui::Modifiers::none());
        frame(cx);
        let item = cx
            .debug_bounds("status-menu-resources")
            .expect("menu ouvert")
            .center();
        cx.simulate_click(item, gpui::Modifiers::none());
        frame(cx);
        let saved = saved_json(&path);
        assert_eq!(
            saved["status_bar"]["hidden"],
            serde_json::json!(["resources"])
        );
        assert_eq!(saved["status_bar"]["autre"], 1);
        assert!(cx.debug_bounds("status-resources").is_none());
        assert!(
            cx.debug_bounds("status-menu-resources").is_none(),
            "menu fermé"
        );
        let before = asked.load(SeqCst);
        cx.executor().advance_clock(Duration::from_secs(20));
        cx.run_until_parked();
        barrier(cx, &conn);
        assert_eq!(asked.load(SeqCst), before, "relevé arrêté");
    }

    /// F6 jusqu'à la barre d'état, puis Maj-F10 : le menu de la barre ouvert.
    fn open_status_menu_by_keyboard(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
        cx.update(|window, _| window.activate_window());
        for _ in 0..Region::ALL.len() {
            if focused_region(shell, cx) == Some(Region::StatusBar) {
                break;
            }
            cx.simulate_keystrokes("f6");
            frame(cx);
        }
        assert_eq!(focused_region(shell, cx), Some(Region::StatusBar));
        cx.simulate_keystrokes("shift-f10");
        frame(cx);
        assert!(cx.debug_bounds("status-menu").is_some(), "menu ouvert");
    }

    /// Clavier seul : F6 jusqu'à la barre d'état, Maj-F10, ↓, Entrée : « Ressources » basculé.
    #[gpui::test]
    fn status_menu_by_keyboard(cx: &mut TestAppContext) {
        use crate::daemon_link::tests::{J5, status_fake};
        use crate::status_bar::{Item, prefs};
        let (conn, _daemon, _asked) = status_fake(cx, &J5, false);
        let (shell, cx) = setup(cx, "[]");
        let (_dir, path) = settings_file("{}", cx);
        cx.update(|_, cx| crate::status_bar::install(cx));
        status_link(&conn, 0, cx);
        open_status_menu_by_keyboard(&shell, cx);
        cx.simulate_keystrokes("down");
        cx.simulate_keystrokes("enter");
        frame(cx);
        assert!(!cx.update(|_, cx| prefs(cx)).shows(Item::Resources));
        assert!(cx.debug_bounds("status-menu").is_none(), "menu fermé");
        assert_eq!(
            saved_json(&path)["status_bar"]["hidden"],
            serde_json::json!(["resources"])
        );
        // Le focus est revenu à la barre.
        assert_eq!(focused_region(&shell, cx), Some(Region::StatusBar));
    }

    /// Hors ligne, « Ressources » n'est pas montré : son entrée n'est pas cochée et ne fait rien
    /// (elle masquerait l'élément pour son retour, sans rien changer à l'écran).
    #[gpui::test]
    fn resources_entry_inert_while_unavailable(cx: &mut TestAppContext) {
        use crate::status_bar::{Item, prefs};
        let (shell, cx) = setup(cx, "[]");
        let (_dir, path) = settings_file("{}", cx);
        cx.update(|_, cx| crate::status_bar::install(cx));
        cx.simulate_accessibility_activation();
        open_status_menu_by_keyboard(&shell, cx);
        let json = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
        let entry: Vec<&serde_json::Value> = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .map(|n| &n["aria"])
            .filter(|n| {
                n["label"]
                    .as_str()
                    .is_some_and(|l| l.starts_with("Ressources"))
            })
            .collect();
        assert_eq!(entry.len(), 1, "{entry:?}");
        assert_ne!(entry[0]["toggled"], "True", "pas coché : {entry:?}");
        cx.simulate_keystrokes("down");
        cx.simulate_keystrokes("enter");
        frame(cx);
        assert!(cx.update(|_, cx| prefs(cx)).shows(Item::Resources));
        assert!(saved_json(&path).get("status_bar").is_none());
    }

    /// Barre masquée : non peinte, F6 et Maj-F6 la sautent.
    #[gpui::test]
    fn f6_skips_hidden_status_bar(cx: &mut TestAppContext) {
        use crate::status_bar::{Prefs, set_prefs};
        let (shell, cx) = setup(cx, "[]");
        let (_dir, path) = settings_file("{}", cx);
        cx.update(|_, cx| {
            crate::status_bar::install(cx);
            set_prefs(
                Prefs {
                    visible: false,
                    ..Prefs::default()
                },
                cx,
            );
        });
        frame(cx);
        assert_eq!(saved_json(&path)["status_bar"]["visible"], false);
        assert!(cx.debug_bounds("status-bar").is_none());
        cx.simulate_keystrokes("shift-f6");
        frame(cx);
        assert_eq!(focused_region(&shell, cx), Some(Region::Main));
        for _ in 0..Region::ALL.len() {
            cx.simulate_keystrokes("f6");
            frame(cx);
            assert_ne!(focused_region(&shell, cx), Some(Region::StatusBar));
        }
    }

    /// Onglet affiché à deux panneaux, onglet caché encore chaud à un panneau : « 3 terminaux · 2
    /// affichés », infobulle « Chauds : 1 ».
    #[gpui::test]
    fn resources_counts_shown_and_warm(cx: &mut TestAppContext) {
        use crate::daemon_link::tests::{J5, status_fake};
        use crate::status_bar::{resources, resources_detail, resources_label};
        let (conn, _daemon, _asked) = status_fake(cx, &J5, false);
        let (shell, cx) = setup(cx, "[]");
        let main = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        let show = |json: &str, cx: &mut VisualTestContext| {
            let tree = nyris_runtime::layout::parse(json).unwrap().unwrap();
            cx.update(|window, cx| {
                main.update(cx, |ws, cx| {
                    ws.show_offline(tree, window, cx);
                    ws.doc.update(cx, |doc, _| doc.launched = true);
                })
            });
            frame(cx);
        };
        // `t-a` montré (sa vue `a`), puis `t-b` : `t-a` caché garde sa vue, chaude.
        with_tabs(
            &main,
            &TWO_TABS.replace(r#""active":"t-b""#, r#""active":"t-a""#),
            cx,
        );
        show(r#"{"terminal":"a","active":true}"#, cx);
        with_tabs(&main, TWO_TABS, cx);
        show(
            r#"{"split":"h","children":[{"terminal":"b","active":true},{"terminal":"c"}]}"#,
            cx,
        );
        status_link(&conn, 3, cx);
        let found = shell.read_with(cx, resources).expect("connecté");
        assert_eq!(resources_label(&found), "3 terminaux · 2 affichés");
        assert!(
            resources_detail(&found).starts_with("Chauds : 1 · "),
            "{found:?}"
        );
        assert!(cx.debug_bounds("status-resources").is_some());
    }

    /// Onglet à deux panneaux dont `c` est agrandi : seul `c` est peint, « 1 affiché » ; une vue
    /// agrandie : aucun terminal peint.
    #[gpui::test]
    fn resources_count_only_zoomed_pane(cx: &mut TestAppContext) {
        use crate::daemon_link::tests::{J5, status_fake};
        use crate::status_bar::{resources, resources_label};
        let (conn, _daemon, _asked) = status_fake(cx, &J5, false);
        let (shell, cx) = setup(cx, "[]");
        let main = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        with_tabs(
            &main,
            &TWO_TABS.replace(
                r#"{"terminal":"c"}]}}"#,
                r#"{"terminal":"c"}]},"zoomed":"c"}"#,
            ),
            cx,
        );
        status_link(&conn, 3, cx);
        let found = shell.read_with(cx, resources).expect("connecté");
        assert_eq!(resources_label(&found), "3 terminaux · 1 affiché");
        // Une vue agrandie : aucun terminal peint.
        with_tabs(
            &main,
            r#"{"v":2,"tabs":[{"id":"t-b","tree":{"split":"h","children":[
                {"terminal":"b"},{"view":"editor","id":"v-1","active":true}]},"zoomed":"v-1"}
            ],"active":"t-b"}"#,
            cx,
        );
        let found = shell.read_with(cx, resources).expect("connecté");
        assert_eq!(found.shown, 0, "vue agrandie");
    }

    /// La barre d'onglets suit le zoom de l'interface : 32 px à 100 %, 64 px à 200 %.
    #[gpui::test]
    fn tab_bar_height_scales(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let main = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        with_tabs(&main, TWO_TABS, cx);
        let bar = |cx: &mut VisualTestContext| {
            cx.debug_bounds("tab-bar-region")
                .expect("barre d'onglets peinte")
                .size
                .height
        };
        assert_eq!(bar(cx), px(32.));
        cx.update(|_, cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        frame(cx);
        assert_eq!(bar(cx), px(64.));
    }

    /// L'en-tête d'un panneau (deux panneaux côte à côte) suit le zoom : 22 px à 200 % → 44 px.
    #[gpui::test]
    fn pane_header_height_scales(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let tree = nyris_runtime::layout::parse(
            r#"{"split":"h","children":[{"terminal":"a"},{"terminal":"b","active":true}]}"#,
        )
        .unwrap()
        .unwrap();
        let ws = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        let _ends = cx.update(|window, cx| {
            ws.update(cx, |ws, cx| {
                let ends = ws.show_offline(tree, window, cx);
                ws.doc.update(cx, |doc, _| doc.launched = true);
                ends
            })
        });
        frame(cx);
        let header = |cx: &mut VisualTestContext| {
            cx.debug_bounds("pane-header-a")
                .expect("en-tête du panneau peint")
                .size
                .height
        };
        assert_eq!(header(cx), px(22.));
        cx.update(|_, cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        frame(cx);
        assert_eq!(header(cx), px(44.));
    }

    /// Deux panneaux côte à côte, `b` focalisé : `a`, sans focus, envoie aussi sa taille, puis une
    /// grille plus étroite quand la police grandit.
    #[gpui::test]
    fn font_change_resizes_unfocused_pane(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        let tree = nyris_runtime::layout::parse(
            r#"{"split":"h","children":[{"terminal":"a"},{"terminal":"b","active":true}]}"#,
        )
        .unwrap()
        .unwrap();
        let ws = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        let mut ends = cx.update(|window, cx| {
            window.activate_window();
            ws.update(cx, |ws, cx| {
                let ends = ws.show_offline(tree, window, cx);
                ws.focus_active(window, cx);
                ends
            })
        });
        let mut a = ends.remove("a").unwrap();
        let mut resize = |cx: &mut VisualTestContext| {
            frame(cx);
            cx.executor().advance_clock(Duration::from_millis(60));
            frame(cx);
            let sizes: Vec<(u16, u16)> = sent(&mut a)
                .into_iter()
                .filter_map(|m| match m {
                    Outbound::Resize(c, r) => Some((c, r)),
                    _ => None,
                })
                .collect();
            sizes.last().copied()
        };
        let at_14 = resize(cx).expect("taille du panneau sans focus");
        cx.dispatch_action(FontSizeIncrease);
        let at_15 = resize(cx).expect("un Resize suit le changement de police");
        assert!(at_15.0 < at_14.0, "{at_15:?} après {at_14:?}");
    }

    /// Clic sur une carte de la barre : la coquille affiche cet espace.
    #[gpui::test]
    fn sidebar_click_activates_space(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        with_projects(&shell, cx);
        for (row, space) in [("sidebar-row-ws:api", "api"), ("sidebar-row-ws:w2", "w2")] {
            let b = cx.debug_bounds(row).expect(row);
            cx.simulate_click(b.center(), gpui::Modifiers::none());
            frame(cx);
            assert_eq!(shell.read_with(cx, |s, cx| s.current_space(cx)), space);
        }
    }

    /// Largeur lue après la première image (document du démon chargé) : la barre la prend, la
    /// garde après ⌘B, et la zone principale prend le reste.
    #[gpui::test]
    fn sidebar_width_follows_doc(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        with_projects(&shell, cx);
        let width =
            |cx: &mut VisualTestContext| cx.debug_bounds("sidebar-panel").unwrap().size.width;
        assert_eq!(width(cx), px(280.));
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| m.update_doc(cx, |d| d.set("width", Some(320))));
        frame(cx);
        assert_eq!(width(cx), px(320.));
        cx.dispatch_action(ToggleSidebar);
        frame(cx);
        assert!(cx.debug_bounds("sidebar-panel").is_none());
        cx.dispatch_action(ToggleSidebar);
        frame(cx);
        assert_eq!(width(cx), px(320.));
        projects.update(cx, |m, cx| m.update_doc(cx, |d| d.set("width", Some(900))));
        frame(cx);
        assert_eq!(width(cx), px(480.), "bornée");
    }

    /// Hors ligne : ⊕ de la barre et les commandes « Projets » arrivent à la coquille, qui dit que
    /// le démon manque, sans sélecteur de dossier ni dialogue.
    #[gpui::test]
    fn project_commands_reach_shell_offline(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        with_projects(&shell, cx);
        let b = cx.debug_bounds("sidebar-add").expect("⊕");
        cx.simulate_click(b.center(), gpui::Modifiers::none());
        frame(cx);
        cx.simulate_keystrokes("down enter");
        frame(cx);
        cx.update(|window, cx| assert_eq!(window.notifications(cx).len(), 1, "par ⊕"));
        cx.dispatch_action(CreateRepository);
        cx.dispatch_action(ImportFromOrca);
        cx.dispatch_action(CloneRepository);
        cx.dispatch_action(ProjectSettings);
        frame(cx);
        assert!(!cx.did_prompt_for_paths());
        cx.update(|window, cx| {
            assert!(!window.has_active_dialog(cx));
            assert_eq!(window.notifications(cx).len(), 1, "« Démon déconnecté »");
        });
    }

    /// Démon sans projets (J2) : les commandes « Projets » restent dans la palette (spec §5.4,
    /// comme le flottant de J2c2) et disent « Barre de projets indisponible », sans sélecteur ni
    /// dialogue ni requête.
    #[gpui::test]
    fn project_commands_on_old_daemon(cx: &mut TestAppContext) {
        let (conn, _dir) = fake_conn(cx, &["mux.v1"]);
        let (shell, cx) = setup(cx, "[]");
        let main = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        main.update(cx, |ws, cx| ws.set_connection(conn, cx));
        // Navigation (tâche 6) : l'avis aussi, rien d'écrit au document.
        cx.dispatch_action(NextWorkspace);
        cx.dispatch_action(GoToWorkspace1);
        cx.dispatch_action(ToggleAllProjects);
        frame(cx);
        cx.update(|window, cx| assert_eq!(window.notifications(cx).len(), 1, "navigation"));
        cx.dispatch_action(AddProject);
        cx.dispatch_action(CreateRepository);
        cx.dispatch_action(ImportFromOrca);
        frame(cx);
        assert!(!cx.did_prompt_for_paths());
        cx.update(|window, cx| {
            assert!(!window.has_active_dialog(cx));
            assert_eq!(window.notifications(cx).len(), 1, "un seul avis");
            let focus = shell.read(cx).focus_handle.clone();
            assert!(
                window.is_action_available_in(&AddProject, &focus, cx),
                "dans la palette"
            );
        });
    }

    fn with_projects(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| {
            m.set_snapshot(crate::sidebar::plan::fixture(), cx)
        });
        frame(cx);
    }

    fn list_focused(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| {
            shell
                .read(cx)
                .sidebar
                .read(cx)
                .focus_handle()
                .is_focused(window)
        })
    }

    /// La barre montre des projets : F6 entre dans sa liste, dans la région « Barre de gauche ».
    #[gpui::test]
    fn f6_lands_in_sidebar_list(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        with_projects(&shell, cx);
        cx.simulate_keystrokes("f6");
        frame(cx);
        assert!(list_focused(&shell, cx));
        assert_eq!(focused_region(&shell, cx), Some(Region::Sidebar));
        cx.simulate_keystrokes("f6 shift-f6");
        frame(cx);
        assert!(list_focused(&shell, cx), "Maj-F6 aussi");
    }

    /// F6, ↓ ×3 (« Hors projet », « Épinglés », `feat-a`), Entrée : la coquille affiche `feat-a`.
    #[gpui::test]
    fn arrows_and_enter_activate(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        with_projects(&shell, cx);
        cx.simulate_keystrokes("f6 down down down");
        frame(cx);
        let selected = shell.read_with(cx, |s, cx| s.sidebar.read(cx).selected.clone());
        assert_eq!(selected.as_deref(), Some("ws:feat-a"));
        cx.simulate_keystrokes("enter");
        frame(cx);
        assert_eq!(shell.read_with(cx, |s, cx| s.current_space(cx)), "feat-a");
    }

    /// Commandes des menus : la ligne sélectionnée, liste focalisée (espace, ou racine d'un projet
    /// sur son en-tête) ; hors de la barre, l'espace affiché (hors projet : rien). « Oublier » une
    /// racine : refus local, sans dialogue.
    #[gpui::test]
    fn menu_commands_target_selection(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        with_projects(&shell, cx);
        let select = |key: &str, cx: &mut VisualTestContext| {
            let sidebar = shell.read_with(cx, |s, _| s.sidebar.clone());
            cx.update(|window, cx| {
                window.focus(&sidebar.read(cx).focus_handle().clone(), cx);
                sidebar.update(cx, |v, _| v.selected = Some(key.into()));
            });
            frame(cx);
        };
        select("ws:w2", cx);
        cx.dispatch_action(CopyWorkspacePath);
        frame(cx);
        assert_eq!(clipboard(cx).as_deref(), Some("/r/w2"));
        cx.dispatch_action(CopyWorkspaceBranch);
        frame(cx);
        assert_eq!(clipboard(cx).as_deref(), Some("w2"));
        select("project:p-orca", cx);
        cx.dispatch_action(CopyWorkspacePath);
        frame(cx);
        assert_eq!(
            clipboard(cx).as_deref(),
            Some("/r/orca"),
            "racine du projet"
        );
        // Hors de la barre, hors projet : rien.
        cx.update(|window, cx| window.focus(&shell.read(cx).focus_handle.clone(), cx));
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("avant".into()));
        cx.dispatch_action(CopyWorkspacePath);
        frame(cx);
        assert_eq!(clipboard(cx).as_deref(), Some("avant"));
        select("ws:orca", cx);
        cx.dispatch_action(ForgetWorkspace);
        frame(cx);
        cx.update(|window, cx| {
            assert!(!window.has_active_dialog(cx), "pas de confirmation");
            assert_eq!(window.notifications(cx).len(), 1, "refus local");
        });
    }

    /// L'espace affiché change sous un dialogue : le panneau à qui le dialogue rendrait le focus n'est
    /// plus là. Fermé, la zone principale le prend ; un dialogue ouvert entre-temps le garde.
    #[gpui::test]
    fn lost_focus_returns_to_main(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        with_projects(&shell, cx);
        let open = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| window.open_alert_dialog(cx, |a, _, _| a.title("?")));
            frame(cx);
        };
        let settle = |cx: &mut VisualTestContext| {
            cx.executor().advance_clock(FOCUS_LOST);
            frame(cx);
        };
        let (pane, _ends) = offline_pane(&shell, &[], cx);
        drop(pane);
        open(cx);
        shell.update_in(cx, |s, window, cx| {
            s.activate_workspace("api", false, window, cx)
        });
        frame(cx);
        cx.simulate_keystrokes("escape");
        frame(cx);
        settle(cx);
        assert_eq!(focused_region(&shell, cx), Some(Region::Main));

        open(cx);
        shell.update_in(cx, |s, window, cx| {
            s.activate_workspace("w2", false, window, cx)
        });
        cx.simulate_keystrokes("escape");
        frame(cx);
        open(cx);
        settle(cx);
        assert_eq!(focused_region(&shell, cx), None, "au dialogue");
        assert!(cx.update(|window, cx| window.focused(cx).is_some()));
    }

    fn delete_keys() -> (&'static str, &'static str) {
        if cfg!(target_os = "macos") {
            ("backspace", "cmd-shift-backspace")
        } else {
            ("delete", "ctrl-shift-backspace")
        }
    }

    /// Faux démon de J3c qui dit chaque espace propre, et la coquille sur `w2`.
    fn with_clean_spaces(
        cx: &mut TestAppContext,
    ) -> (
        Entity<Shell>,
        spaces::Asked,
        tempfile::TempDir,
        &mut VisualTestContext,
    ) {
        let (conn, dir, asked) = spaces::fake_with(cx, &spaces::WORKTREE, |m| match m {
            Method::WorkspaceDeleteCheck(_) => {
                Some(response::Result::DeleteCheck(v1::DeleteCheck {
                    mode: "worktree".into(),
                    ..Default::default()
                }))
            }
            _ => None,
        });
        let (shell, cx) = spaces::shell_on(cx, conn, "w2");
        (shell, asked, dir, cx)
    }

    fn select(shell: &Entity<Shell>, key: &str, cx: &mut VisualTestContext) {
        let sidebar = shell.read_with(cx, |s, _| s.sidebar.clone());
        cx.update(|window, cx| {
            window.focus(&sidebar.read(cx).focus_handle().clone(), cx);
            sidebar.update(cx, |v, _| v.selected = Some(key.into()));
        });
        frame(cx);
    }

    /// « Nouvel espace » ouvert, ⌘⇧⌫ et ⌘N dans « Nom » : ni suppression ni second dialogue, le texte
    /// reste. Les commandes, dispatchées à la coquille, ne font rien non plus.
    #[gpui::test]
    fn shortcuts_inert_while_dialog_open(cx: &mut TestAppContext) {
        let (shell, asked, _dir, cx) = with_clean_spaces(cx);
        let view = spaces::open_by_keys(cx);
        cx.simulate_keystrokes("a b");
        cx.simulate_keystrokes(delete_keys().1);
        cx.simulate_keystrokes(spaces::new_keys());
        let root = shell.read_with(cx, |s, _| s.focus_handle.clone());
        cx.update(|window, cx| {
            for action in [
                Box::new(DeleteWorkspace) as Box<dyn gpui::Action>,
                Box::new(NewWorkspace),
                Box::new(RunSetup),
            ] {
                root.dispatch_action(action.as_ref(), window, cx);
            }
        });
        frame(cx);
        let name = view.read_with(cx, |v, cx| v.name.read(cx).value().to_string());
        assert_eq!(name, "ab");
        assert!(cx.debug_bounds("delete-confirm").is_none());
        let deletions = |m: &Method| {
            matches!(m, Method::WorkspaceDeleteCheck(_) | Method::SetupRun(_))
                || matches!(m, Method::WorkspaceCreatePreview(p) if !p.workspace_id.is_empty())
        };
        assert!(!asked.lock().unwrap().iter().any(deletions));
        // Un seul dialogue : Échap une fois.
        cx.simulate_keystrokes("escape");
        frame(cx);
        assert!(!spaces::dialog_open(cx));
    }

    /// Suppr (⌫ sous macOS) sur la carte sélectionnée : la suppression de cet espace, pas de celui
    /// affiché. Sur un en-tête : rien.
    #[gpui::test]
    fn delete_key_in_sidebar_opens_delete(cx: &mut TestAppContext) {
        let (shell, asked, _dir, cx) = with_clean_spaces(cx);
        select(&shell, "project:p-orca", cx);
        cx.simulate_keystrokes(delete_keys().0);
        cx.simulate_keystrokes("delete");
        frame(cx);
        assert!(!spaces::dialog_open(cx), "en-tête");
        select(&shell, "ws:w10", cx);
        cx.simulate_keystrokes(delete_keys().0);
        spaces::wait_for(cx, "dialogue", spaces::dialog_open);
        let of_w10 =
            |m: &Method| matches!(m, Method::WorkspaceDeleteCheck(c) if c.workspace_id == "w10");
        spaces::wait_for(cx, "vérification", |_| {
            asked.lock().unwrap().iter().any(of_w10)
        });
    }

    /// `confirm_delete` à faux (C11) : la touche seule passe toujours par le dialogue ; ⌘⇧⌫, non.
    #[gpui::test]
    fn bare_delete_key_always_confirms(cx: &mut TestAppContext) {
        let (shell, asked, _dir, cx) = with_clean_spaces(cx);
        cx.update(|_, cx| {
            let state = cx.global_mut::<AppSettings>();
            let off = serde_json::json!({"confirm_delete": false});
            state.settings.set_root_value("workspaces", off);
        });
        let deleted = || {
            let asked = asked.lock().unwrap();
            asked
                .iter()
                .any(|m| matches!(m, Method::WorkspaceDelete(_)))
        };
        select(&shell, "ws:w10", cx);
        cx.simulate_keystrokes("delete");
        spaces::wait_for(cx, "dialogue", |cx| {
            cx.debug_bounds("delete-confirm").is_some()
        });
        assert!(!deleted());
        cx.simulate_keystrokes("escape");
        frame(cx);
        select(&shell, "ws:w10", cx);
        cx.simulate_keystrokes(delete_keys().1);
        spaces::wait_for(cx, "supprimé", |cx| {
            assert!(!spaces::dialog_open(cx));
            deleted()
        });
    }

    /// Champ de renommage : ⌫ efface un caractère ; menu de la ligne : rien. Aucun dialogue.
    #[gpui::test]
    fn delete_key_stops_at_edit_and_menu(cx: &mut TestAppContext) {
        let (shell, asked, _dir, cx) = with_clean_spaces(cx);
        select(&shell, "ws:w10", cx);
        cx.simulate_keystrokes("f2");
        frame(cx);
        cx.simulate_keystrokes("end backspace home delete");
        frame(cx);
        let sidebar = shell.read_with(cx, |s, _| s.sidebar.clone());
        let text = sidebar.read_with(cx, |v, cx| v.editing_text(cx));
        assert_eq!(text.as_deref(), Some("1"), "`w10` moins ses deux bouts");
        cx.simulate_keystrokes("escape shift-f10");
        frame(cx);
        assert!(cx.debug_bounds("sidebar-menu").is_some());
        cx.simulate_keystrokes("backspace delete");
        frame(cx);
        assert!(!spaces::dialog_open(cx));
        assert!(asked.lock().unwrap().is_empty());
    }

    /// ⌫ avec le focus sur un bouton posé dans la liste : rien, même une carte sélectionnée (C12).
    /// Ici celui de l'état vide, que Tab atteint ; « Annuler » d'une ligne en attente ne prend le
    /// focus que d'un lecteur d'écran.
    #[gpui::test]
    fn delete_key_ignored_on_list_buttons(cx: &mut TestAppContext) {
        let (shell, asked, _dir, cx) = with_clean_spaces(cx);
        shell.update_in(cx, |s, window, cx| {
            s.activate_workspace("", false, window, cx)
        });
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| {
            let only_empty = serde_json::json!({"projects": ["p-empty"]});
            m.update_doc(cx, |d| d.set("filters", Some(only_empty)))
        });
        frame(cx);
        select(&shell, "ws:w10", cx);
        cx.update(|window, cx| window.focus_next(cx));
        frame(cx);
        let list = shell.read_with(cx, |s, cx| s.sidebar.read(cx).focus_handle().clone());
        cx.update(|window, cx| {
            assert!(!list.is_focused(window) && list.contains_focused(window, cx));
        });
        let selected = shell.read_with(cx, |s, cx| s.sidebar.read(cx).selected.clone());
        assert_eq!(selected.as_deref(), Some("ws:w10"));
        cx.simulate_keystrokes("backspace delete");
        frame(cx);
        cx.executor().advance_clock(Duration::from_secs(1));
        frame(cx);
        assert!(!spaces::dialog_open(cx));
        let check = |m: &Method| matches!(m, Method::WorkspaceDeleteCheck(_));
        assert!(!asked.lock().unwrap().iter().any(check));
    }

    /// « Oublier » hors du menu (palette) suit la règle du menu : un worktree vivant ne s'oublie
    /// pas (le démon répondrait `not_gone`), refus local sans dialogue ; un espace disparu, oui.
    #[gpui::test]
    fn forget_live_worktree_refused_locally(cx: &mut TestAppContext) {
        let (conn, _dir) = fake_conn(
            cx,
            &[
                nyris_protocol::CAP_PROJECT,
                nyris_protocol::CAP_LAYOUT_WORKSPACE,
            ],
        );
        let (shell, cx) = setup(cx, "[]");
        with_projects(&shell, cx);
        let main = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        main.update(cx, |ws, cx| ws.set_connection(conn, cx));
        let forget = |key: &str, cx: &mut VisualTestContext| {
            let sidebar = shell.read_with(cx, |s, _| s.sidebar.clone());
            cx.update(|window, cx| {
                window.focus(&sidebar.read(cx).focus_handle().clone(), cx);
                sidebar.update(cx, |v, _| v.selected = Some(key.into()));
            });
            cx.dispatch_action(ForgetWorkspace);
            frame(cx);
        };
        forget("ws:w10", cx);
        cx.update(|window, cx| {
            assert!(!window.has_active_dialog(cx), "pas de confirmation");
            assert_eq!(window.notifications(cx).len(), 1, "refus local");
        });
        forget("ws:gone", cx);
        cx.update(|window, cx| assert!(window.has_active_dialog(cx), "disparu : confirmation"));
    }

    /// ⌘`n` sous macOS, Ctrl+`n` ailleurs (spec J3 §5.10).
    fn jump_key(n: usize) -> String {
        match crate::keymap::Os::current() {
            crate::keymap::Os::MacOs => format!("cmd-{n}"),
            _ => format!("ctrl-{n}"),
        }
    }

    /// Fixture de la barre, avec un terminal dans `main` : « Hors projet » reste montré.
    fn with_projects_and_main(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
        with_projects(shell, cx);
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| m.set_main_terminals(1, cx));
        frame(cx);
    }

    fn space(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> String {
        shell.read_with(cx, |s, cx| s.current_space(cx))
    }

    fn activate(shell: &Entity<Shell>, id: &str, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            shell.update(cx, |s, cx| s.activate_workspace(id, false, window, cx))
        });
        frame(cx);
    }

    /// ⌘1–9 suivent l'ordre visible : « Hors projet » en 1 ; « Épinglés » replié, ⌘2 va au
    /// premier espace visible ; « Hors projet » masqué (aucun terminal, pas affiché), tout remonte.
    #[gpui::test]
    fn go_to_workspace_follows_visible_order(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        with_projects_and_main(&shell, cx);
        cx.simulate_keystrokes(&jump_key(2));
        frame(cx);
        assert_eq!(space(&shell, cx), "feat-a");
        cx.simulate_keystrokes(&jump_key(1));
        frame(cx);
        assert_eq!(space(&shell, cx), "");
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| {
            m.update_doc(cx, |d| d.set("collapsed", Some(["pinned"])))
        });
        frame(cx);
        cx.simulate_keystrokes(&jump_key(2));
        frame(cx);
        assert_eq!(space(&shell, cx), "notes");
        projects.update(cx, |m, cx| m.set_main_terminals(0, cx));
        frame(cx);
        cx.simulate_keystrokes(&jump_key(2));
        frame(cx);
        assert_eq!(space(&shell, cx), "review", "« Hors projet » masqué");
    }

    /// Suivant et précédent dans l'ordre visible, en boucle par « Hors projet ».
    #[gpui::test]
    fn next_prev_workspace_wrap(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        with_projects_and_main(&shell, cx);
        activate(&shell, "lab", cx);
        cx.dispatch_action(NextWorkspace);
        frame(cx);
        assert_eq!(space(&shell, cx), "w2");
        cx.dispatch_action(PrevWorkspace);
        frame(cx);
        assert_eq!(space(&shell, cx), "lab");
        activate(&shell, "same", cx);
        cx.dispatch_action(NextWorkspace);
        frame(cx);
        assert_eq!(space(&shell, cx), "", "dernier, suivant : le premier");
        cx.dispatch_action(PrevWorkspace);
        frame(cx);
        assert_eq!(space(&shell, cx), "same", "premier, précédent : le dernier");
        // Espace d'un projet masqué, même affiché : hors des lignes, suivant part du premier.
        activate(&shell, "old", cx);
        assert_eq!(space(&shell, cx), "old");
        cx.dispatch_action(NextWorkspace);
        frame(cx);
        assert_eq!(space(&shell, cx), "");
    }

    /// Point de la zone principale, juste au-dessus de la barre d'état (le panneau unique, sans barre
    /// d'onglets, l'occupe).
    fn main_point(cx: &mut VisualTestContext) -> gpui::Point<gpui::Pixels> {
        let sidebar = cx.debug_bounds("sidebar-panel").expect("barre de gauche");
        let status = cx.debug_bounds("status-bar").expect("barre d'état");
        gpui::point(sidebar.right() + px(60.), status.top() - px(20.))
    }

    /// Bouton précédent puis suivant de la souris au-dessus d'un panneau qui suit la souris
    /// (`\e[?1000h`) : l'espace change, rien n'atteint le terminal ; un clic gauche, lui, l'atteint.
    #[gpui::test]
    fn navigate_over_pane_walks_history(cx: &mut TestAppContext) {
        use gpui::NavigationDirection as Dir;
        let (shell, cx) = setup(cx, "[]");
        with_projects(&shell, cx);
        activate(&shell, "api", cx);
        activate(&shell, "w2", cx);
        let (view, mut ends) = offline_pane(&shell, &[], cx);
        view.update(cx, |v, cx| {
            v.model.modes = modes::MOUSE_REPORT_CLICK;
            cx.notify();
        });
        frame(cx);
        let at = main_point(cx);
        let none = gpui::Modifiers::default();
        let downs = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.mouse_downs);
        cx.simulate_mouse_down(at, MouseButton::Left, none);
        cx.simulate_mouse_up(at, MouseButton::Left, none);
        frame(cx);
        assert!(
            !inputs(&mut ends).is_empty(),
            "clic gauche rapporté : pointeur sur le panneau"
        );
        assert_eq!(downs(cx), 1);
        cx.simulate_mouse_down(at, MouseButton::Navigate(Dir::Back), none);
        frame(cx);
        assert_eq!(space(&shell, cx), "api");
        cx.simulate_mouse_down(at, MouseButton::Navigate(Dir::Forward), none);
        frame(cx);
        assert_eq!(space(&shell, cx), "w2");
        assert!(inputs(&mut ends).is_empty(), "rien au terminal");
        assert_eq!(
            downs(cx),
            1,
            "le terminal ne voit pas les boutons (capture)"
        );
    }

    /// Les mêmes boutons au-dessus du terminal flottant, qui couvre la racine : l'historique avance
    /// et recule, son panneau ne les voit pas.
    #[gpui::test]
    fn navigate_over_floating_walks_history(cx: &mut TestAppContext) {
        use gpui::NavigationDirection as Dir;
        let (shell, cx) = setup(cx, "[]");
        with_projects(&shell, cx);
        activate(&shell, "api", cx);
        activate(&shell, "w2", cx);
        let (ws, _ends) = offline_floating(&shell, r#"{"terminal":"f","active":true}"#, cx);
        let view = pane_view(&ws, cx);
        let at = cx.debug_bounds("floating-terminal").unwrap().center();
        let none = gpui::Modifiers::default();
        let downs = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.mouse_downs);
        cx.simulate_mouse_down(at, MouseButton::Left, none);
        cx.simulate_mouse_up(at, MouseButton::Left, none);
        frame(cx);
        assert_eq!(downs(cx), 1, "pointeur sur le panneau flottant");
        cx.simulate_mouse_down(at, MouseButton::Navigate(Dir::Back), none);
        frame(cx);
        assert_eq!(space(&shell, cx), "api");
        cx.simulate_mouse_down(at, MouseButton::Navigate(Dir::Forward), none);
        frame(cx);
        assert_eq!(space(&shell, cx), "w2");
        assert_eq!(downs(cx), 1, "le panneau flottant ne voit pas les boutons");
    }

    /// A → B → C, B oublié entre-temps : précédent depuis C va à A ; la palette fait de même.
    #[gpui::test]
    fn navigate_skips_forgotten_space(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        with_projects(&shell, cx);
        activate(&shell, "api", cx);
        activate(&shell, "w2", cx);
        activate(&shell, "lab", cx);
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| {
            let mut snap = m.snapshot().unwrap().clone();
            snap.workspaces.retain(|w| w.id != "w2");
            m.set_snapshot(snap, cx);
        });
        frame(cx);
        assert_eq!(space(&shell, cx), "lab");
        cx.update(|window, cx| shell.update(cx, |s, cx| s.history_step(true, window, cx)));
        frame(cx);
        assert_eq!(space(&shell, cx), "api");
        cx.dispatch_action(HistoryForward);
        frame(cx);
        assert_eq!(space(&shell, cx), "lab");
        cx.dispatch_action(HistoryBack);
        frame(cx);
        assert_eq!(space(&shell, cx), "api");
        // Les récents ne rendent jamais un espace oublié.
        let recent = shell.read_with(cx, |s, cx| s.recent_spaces(cx));
        assert_eq!(recent, ["lab", ""]);
    }

    /// Ctrl-Tab ouvert sur les onglets de `w2`, pas d'historique : annulé dès le pas, rien
    /// d'activé dans `w2`, même Ctrl relâché ensuite.
    #[gpui::test]
    fn history_step_cancels_switcher(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        with_projects(&shell, cx);
        activate(&shell, "api", cx);
        activate(&shell, "w2", cx);
        let w2 = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        with_tabs(&w2, TWO_TABS, cx);
        cx.update(|window, cx| {
            window.activate_window();
            let root = shell.read(cx).focus_handle.clone();
            window.focus(&root, cx);
        });
        frame(cx);
        cx.simulate_modifiers_change(gpui::Modifiers::control());
        cx.simulate_keystrokes("ctrl-tab");
        frame(cx);
        assert!(cx.debug_bounds("tab-switcher").is_some(), "surcouche");
        cx.dispatch_action(HistoryBack);
        assert!(
            shell.read_with(cx, |s, _| s.switcher.is_none()),
            "annulée par le pas"
        );
        cx.simulate_modifiers_change(gpui::Modifiers::none());
        frame(cx);
        assert_eq!(space(&shell, cx), "api");
        assert!(cx.debug_bounds("tab-switcher").is_none());
        let active = w2.read_with(cx, |a, cx| a.doc.read(cx).doc.as_ref()?.active.clone());
        assert_eq!(active.as_deref(), Some("t-b"), "rien d'activé dans w2");
    }

    /// Ctrl-Tab ouvert sur les onglets de `w2`, Ctrl tenu, `w2` supprimé : la coquille revient sur
    /// `main` sans déplacer le focus, et la surcouche se ferme quand même ; rien d'activé dans `w2`
    /// au relâché.
    #[gpui::test]
    fn deleting_shown_space_cancels_switcher(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        with_projects(&shell, cx);
        activate(&shell, "w2", cx);
        let w2 = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        with_tabs(&w2, TWO_TABS, cx);
        cx.update(|window, cx| {
            window.activate_window();
            let root = shell.read(cx).focus_handle.clone();
            window.focus(&root, cx);
        });
        frame(cx);
        cx.simulate_modifiers_change(gpui::Modifiers::control());
        cx.simulate_keystrokes("ctrl-tab");
        frame(cx);
        assert!(cx.debug_bounds("tab-switcher").is_some(), "surcouche");
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| {
            let mut snap = m.snapshot().unwrap().clone();
            snap.workspaces.retain(|w| w.id != "w2");
            m.set_snapshot(snap, cx);
        });
        frame(cx);
        assert_eq!(space(&shell, cx), "");
        assert!(
            shell.read_with(cx, |s, _| s.switcher.is_none()),
            "annulée avec l'espace"
        );
        cx.simulate_modifiers_change(gpui::Modifiers::none());
        frame(cx);
        let active = w2.read_with(cx, |a, cx| a.doc.read(cx).doc.as_ref()?.active.clone());
        assert_eq!(active.as_deref(), Some("t-b"), "rien d'activé dans w2");
    }

    /// A → B → C, le projet de B masqué entre-temps : précédent depuis C va à A, et B sort des
    /// récents, comme dans la palette (`jump::model::live`).
    #[gpui::test]
    fn navigate_skips_space_of_hidden_project(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        with_projects(&shell, cx);
        activate(&shell, "api", cx);
        activate(&shell, "w2", cx);
        activate(&shell, "lab", cx);
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| {
            let mut snap = m.snapshot().unwrap().clone();
            let orca = snap.projects.iter_mut().find(|p| p.id == "p-orca").unwrap();
            orca.hidden_at = Some(1);
            m.set_snapshot(snap, cx);
        });
        frame(cx);
        let recent = shell.read_with(cx, |s, cx| s.recent_spaces(cx));
        assert!(!recent.iter().any(|id| id == "w2"), "{recent:?}");
        cx.update(|window, cx| shell.update(cx, |s, cx| s.history_step(true, window, cx)));
        frame(cx);
        assert_eq!(space(&shell, cx), "api");
    }

    /// Un en-tête de projet ou de groupe déplié : tout se replie (« Épinglés » non) ; sinon tout se
    /// déplie, en-têtes cachés sous un groupe replié compris (C9).
    #[gpui::test]
    fn toggle_all_projects(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        with_projects(&shell, cx);
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        let collapsed =
            |cx: &mut VisualTestContext| projects.read_with(cx, |m, _| m.state().collapsed);
        cx.dispatch_action(ToggleAllProjects);
        frame(cx);
        let first = collapsed(cx);
        for key in ["project:p-orca", "group:g-work", "group:g-nested"] {
            assert!(first.contains(key), "{key} replié");
        }
        assert!(!first.contains("pinned"));
        cx.dispatch_action(ToggleAllProjects);
        frame(cx);
        assert!(collapsed(cx).is_empty());
    }

    /// Tout replier puis tout déplier ne touche pas aux replis de lignée `children:` (C9 ; vert dès
    /// l'écriture, C4).
    #[gpui::test]
    fn toggle_all_keeps_children_keys(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        with_projects(&shell, cx);
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| {
            m.update_doc(cx, |d| d.set("collapsed", Some(["children:w2"])))
        });
        frame(cx);
        let collapsed =
            |cx: &mut VisualTestContext| projects.read_with(cx, |m, _| m.state().collapsed);
        cx.dispatch_action(ToggleAllProjects);
        frame(cx);
        assert!(collapsed(cx).contains("project:p-orca"));
        assert!(collapsed(cx).contains("children:w2"), "repli");
        cx.dispatch_action(ToggleAllProjects);
        frame(cx);
        let keys: Vec<String> = collapsed(cx).into_iter().collect();
        assert_eq!(keys, ["children:w2"], "dépli");
    }

    /// Barre de gauche masquée : F6 la saute ; la masquer quand elle a le focus le rend à la zone
    /// principale.
    #[gpui::test]
    fn toggle_sidebar_skips_and_moves_focus(cx: &mut TestAppContext) {
        let (shell, cx) = setup(cx, "[]");
        cx.simulate_keystrokes("f6");
        frame(cx);
        assert_eq!(focused_region(&shell, cx), Some(Region::Sidebar));
        cx.simulate_keystrokes(&app_key("b"));
        frame(cx);
        assert_eq!(focused_region(&shell, cx), Some(Region::Main));
        cx.simulate_keystrokes("f6 f6");
        frame(cx);
        assert_eq!(focused_region(&shell, cx), Some(Region::Main));
        cx.simulate_keystrokes(&format!("{} f6 f6", app_key("b")));
        frame(cx);
        assert_eq!(focused_region(&shell, cx), Some(Region::Sidebar));
    }

    /// « Tri passé en manuel » : clé posée, toast présent à 7,9 s, fermé à 8,1 s (C13 ; compté
    /// parti à la fin de sa sortie animée).
    #[gpui::test]
    fn manual_sort_toast_lasts_eight_seconds(cx: &mut TestAppContext) {
        use crate::sidebar::drag::{self, Switch};
        use crate::sidebar::state::SortBy;
        let (shell, cx) = setup(cx, "[]");
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        cx.update(|_, cx| drag::to_manual(&projects, Switch::Sort(SortBy::Name), cx));
        frame(cx);
        let sort = |cx: &mut VisualTestContext| projects.read_with(cx, |m, _| m.state().sort_by);
        assert_eq!(sort(cx), SortBy::Manual);
        let count =
            |cx: &mut VisualTestContext| cx.update(|window, cx| window.notifications(cx).len());
        assert_eq!(count(cx), 1);
        cx.executor().advance_clock(Duration::from_millis(7900));
        frame(cx);
        assert_eq!(count(cx), 1, "à 7,9 s");
        assert!(cx.debug_bounds("sidebar-sort-back").is_some());
        // 8,1 s, puis la sortie animée de gpui-kit (200 ms).
        cx.executor()
            .advance_clock(Duration::from_millis(200 + 250));
        frame(cx);
        assert_eq!(count(cx), 0, "à 8,1 s");
        // Un second toast n'est pas retiré par le minuteur du premier.
        cx.update(|_, cx| drag::to_manual(&projects, Switch::Sort(SortBy::Name), cx));
        frame(cx);
        cx.executor().advance_clock(Duration::from_millis(4000));
        cx.update(|_, cx| drag::to_manual(&projects, Switch::Sort(SortBy::Name), cx));
        frame(cx);
        cx.executor()
            .advance_clock(Duration::from_millis(4100 + 250));
        frame(cx);
        assert_eq!(count(cx), 1, "le second reste");
        let back = cx.debug_bounds("sidebar-sort-back").unwrap().center();
        cx.simulate_click(back, gpui::Modifiers::none());
        frame(cx);
        assert_eq!(sort(cx), SortBy::Name, "Revenir à Nom");
    }

    /// Review Important 3 : une autre fenêtre devient active pendant les 8 s ; le minuteur retire
    /// quand même le toast de la fenêtre qui l'a reçu.
    #[gpui::test]
    fn manual_toast_expires_in_its_own_window(cx: &mut TestAppContext) {
        use crate::sidebar::drag::{self, Switch};
        use crate::sidebar::state::SortBy;
        let (shell, cx) = setup(cx, "[]");
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        cx.update(|_, cx| drag::to_manual(&projects, Switch::Sort(SortBy::Name), cx));
        frame(cx);
        let count =
            |cx: &mut VisualTestContext| cx.update(|window, cx| window.notifications(cx).len());
        assert_eq!(count(cx), 1);
        let other = cx.add_window(|window, cx| {
            gpui_kit::component::Root::new(cx.new(|_| gpui::EmptyView), window, cx)
        });
        other
            .update(cx, |_, window, _| window.activate_window())
            .unwrap();
        cx.run_until_parked();
        assert_eq!(
            cx.update(|_, cx| crate::menus::toast_window(cx)),
            Some(other.into()),
            "l'autre fenêtre est active"
        );
        cx.executor()
            .advance_clock(Duration::from_millis(8000 + 450));
        frame(cx);
        assert_eq!(count(cx), 0, "retiré de la fenêtre d'origine");
    }
}

#[cfg(test)]
mod reconnect_tests {
    use super::*;

    /// Au premier branchement, l'espace rendu par le démon s'il existe ; ensuite, l'espace courant
    /// s'il existe encore ; sinon `main`.
    #[test]
    fn space_on_connect_rules() {
        let exists = |id: &str| ["w", "v"].contains(&id);
        assert_eq!(space_on_connect(true, "", Some("w"), exists), "w");
        assert_eq!(space_on_connect(true, "", None, exists), "");
        assert_eq!(space_on_connect(true, "", Some("x"), exists), "");
        assert_eq!(space_on_connect(false, "w", Some("v"), exists), "w");
        assert_eq!(space_on_connect(false, "", Some("v"), exists), "");
        assert_eq!(space_on_connect(false, "x", Some("w"), exists), "");
    }
}

/// Reconnexion sur un vrai démon : tué puis relancé, ou arrêté proprement.
#[cfg(all(test, unix))]
mod daemon_tests {
    use nyris_protocol::v1;
    use std::time::Instant;

    use gpui::{Entity, TestAppContext, VisualTestContext};
    use gpui_kit::component::Root;
    use nyris_ui::ThemeChoice;

    use super::*;
    use crate::keymap::install_defaults;
    use crate::menus::AppSettings;
    use crate::settings::Settings;
    use crate::test_support::Daemon;

    const WAIT: Duration = Duration::from_secs(20);

    /// La coquille, connectée au démon du test ; `None` si ses binaires manquent.
    fn open(cx: &mut TestAppContext) -> Option<(Daemon, Entity<Shell>, &mut VisualTestContext)> {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        cx.update(|cx| {
            crate::gpui_tokio::init(cx);
            nyris_ui::init(cx, ThemeChoice::Dark, &dir.path().join("themes"));
            cx.set_global(AppSettings {
                settings: Settings::default(),
                path: None,
            });
            install_defaults(cx);
        });
        let daemon = cx
            .update(|cx| Tokio::handle(cx))
            .block_on(Daemon::start())?;
        let link = cx.update(|cx| Link::install(daemon.paths.clone(), cx));
        let mut shell = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| Shell::new(WindowInit::first(), window, cx));
            shell = Some(view.clone());
            Root::new(view, window, cx)
        });
        link.update(cx, |l, cx| l.connect(true, cx));
        Some((daemon, shell.unwrap(), cx))
    }

    fn state(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> DaemonState {
        shell.read_with(cx, |s, cx| s.link.read(cx).daemon.clone())
    }

    /// Attend `cond` sur l'état du démon, en laissant tourner la fenêtre (E/S réelles), sans
    /// avancer l'horloge : aucun minuteur de reconnexion ne part tout seul.
    fn wait(
        shell: &Entity<Shell>,
        cx: &mut VisualTestContext,
        what: &str,
        cond: impl Fn(&DaemonState) -> bool,
    ) {
        let deadline = Instant::now() + WAIT;
        loop {
            cx.run_until_parked();
            let state = state(shell, cx);
            if cond(&state) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "jamais : {what} ; état {state:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Attend `cond` sur la fenêtre, E/S réelles, sans avancer l'horloge.
    fn until(
        cx: &mut VisualTestContext,
        what: &str,
        cond: impl Fn(&mut VisualTestContext) -> bool,
    ) {
        let deadline = Instant::now() + WAIT;
        loop {
            cx.run_until_parked();
            if cond(cx) {
                return;
            }
            assert!(Instant::now() < deadline, "jamais : {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn connected(s: &DaemonState) -> bool {
        matches!(s, DaemonState::Connected(_))
    }

    /// Nouvel essai programmé dans `ms`.
    fn retrying(ms: u64) -> impl Fn(&DaemonState) -> bool {
        move |s| matches!(s, DaemonState::Retrying { delay, .. } if *delay == Duration::from_millis(ms))
    }

    /// Démon tué : nouvel essai après 500 ms, puis 1 s s'il échoue, la cause affichée ; relancé,
    /// la coquille se reconnecte sans clic, et l'espace de travail avec elle.
    #[gpui::test]
    fn closed_connection_reconnects_without_click(cx: &mut TestAppContext) {
        let Some((mut daemon, shell, cx)) = open(cx) else {
            return;
        };
        wait(&shell, cx, "connecté", connected);
        let ws = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        // Premier terminal créé avant la coupure : sinon l'espace reste vide (état vide) à bon droit.
        until(cx, "premier panneau", |cx| {
            !ws.read_with(cx, |ws, cx| ws.is_empty(cx))
        });
        daemon.stop_daemon();
        wait(&shell, cx, "nouvel essai dans 500 ms", retrying(500));
        // Démon toujours absent : l'essai échoue, le suivant attend deux fois plus, la cause
        // (connexion refusée, démon absent) n'est pas masquée.
        cx.executor().advance_clock(Duration::from_millis(500));
        wait(&shell, cx, "nouvel essai dans 1 s", retrying(1000));
        assert!(
            matches!(
                state(&shell, cx),
                DaemonState::Retrying { error: Some(_), .. }
            ),
            "{:?}",
            state(&shell, cx)
        );
        let rt = cx.update(|_, cx| Tokio::handle(cx));
        rt.block_on(daemon.start_daemon());
        cx.executor().advance_clock(Duration::from_secs(1));
        wait(&shell, cx, "reconnecté", connected);
        until(cx, "panneau rattaché", |cx| {
            ws.read_with(cx, |ws, cx| {
                !ws.is_empty(cx) && ws.active_view(cx).is_some_and(|v| v.read(cx).is_linked())
            })
        });
    }

    /// Bout en bout (J6a) : vrai démon, app sans fenêtre. Un faux agent `claude` (copie de `bash`
    /// sous ce nom) au premier plan du premier panneau lance de vrais hooks par la commande figée :
    /// la pastille de l'onglet et son libellé lu passent de « Claude travaille » à « Claude a fini ».
    #[cfg(unix)]
    #[gpui::test]
    fn tab_badge_end_to_end(cx: &mut TestAppContext) {
        use crate::test_support::{a11y_role, a11y_tree};
        let Some((daemon, shell, cx)) = open(cx) else {
            return;
        };
        // `nyris` (le hook) vit à côté du démon ; absent, les hooks restent inertes.
        let hook = std::env::current_exe().ok().and_then(|exe| {
            exe.ancestors()
                .skip(1)
                .take(5)
                .map(|d| d.join("nyris"))
                .find(|p| p.is_file())
        });
        if hook.is_none() {
            let required = std::env::var("NYRIS_REQUIRE_DAEMON_TESTS").is_ok_and(|v| v == "1");
            assert!(!required, "binaire nyris absent de target/<profil>/");
            eprintln!("test sauté : binaire nyris absent");
            return;
        }
        wait(&shell, cx, "connecté", connected);
        let ws = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        until(cx, "premier panneau", |cx| {
            ws.read_with(cx, |ws, cx| {
                ws.active_view(cx).is_some_and(|v| v.read(cx).is_linked())
            })
        });
        let id = ws.read_with(cx, |ws, cx| {
            ws.active_view(cx).unwrap().read(cx).terminal_id.clone()
        });
        // Faux agent : `hook EV` envoie l'événement EV sur stdin de la commande figée, comme Claude ;
        // `gate N` attend le fichier `gate-N` du test.
        let dir = tempfile::tempdir().unwrap();
        let bash = ["/bin/bash", "/bin/sh"]
            .into_iter()
            .find(|s| std::path::Path::new(s).is_file())
            .unwrap();
        let claude = dir.path().join("claude");
        std::fs::copy(bash, &claude).unwrap();
        // macOS 27 tue au lancement la copie d'un binaire système (SIGKILL) : signature ad hoc.
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("/usr/bin/codesign")
            .args(["-f", "-s", "-"])
            .arg(&claude)
            .output();
        let frozen = r#"[ -z "$NYRIS_HOOK" ] || "$NYRIS_HOOK" hook claude >/dev/null 2>&1 || : # nyris-agent-hook"#
            .replace('\'', r"'\''");
        let gates = dir.path().display().to_string();
        let script = format!(
            "hook() {{ printf '{{\"session_id\":\"s1\",\"hook_event_name\":\"%s\",\"cwd\":\"%s\"}}' \"$1\" \"$PWD\" | /bin/sh -c '{frozen}'; }}\n\
             gate() {{ while [ ! -e '{gates}/gate-'\"$1\" ]; do sleep 0.02; done; }}\n\
             hook SessionStart; hook UserPromptSubmit; gate 1; hook Stop; gate 2\n"
        );
        let file = dir.path().join("agent.sh");
        std::fs::write(&file, script).unwrap();
        let line = format!("'{}' '{}'\n", claude.display(), file.display());
        let rt = cx.update(|_, cx| Tokio::handle(cx));
        let conn = rt.block_on(daemon.connect());
        rt.block_on(conn.terminal_input(&id, line.as_bytes()))
            .unwrap();
        cx.simulate_accessibility_activation();
        let label = |cx: &mut VisualTestContext| {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            let (nodes, _) = a11y_tree(cx);
            a11y_role(&nodes, "Tab")
                .iter()
                .filter_map(|t| t["label"].as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        };
        until(cx, "Claude travaille", |cx| {
            label(cx).iter().any(|l| l.contains(", Claude travaille"))
        });
        assert!(cx.debug_bounds("tab-agent-0").is_some(), "point montré");
        std::fs::write(dir.path().join("gate-1"), "").unwrap();
        until(cx, "Claude a fini", |cx| {
            label(cx).iter().any(|l| l.contains(", Claude a fini"))
        });
        std::fs::write(dir.path().join("gate-2"), "").unwrap();
    }

    /// Bout en bout (J6c) : vrai démon, app sans tête, identité posée, paquet simulé. Un faux agent
    /// `claude` dans le panneau montré, fenêtre au second plan : `UserPromptSubmit` → travaille ;
    /// `Stop` → une notification « Claude a fini — … » ; clic de la notification puis fenêtre au
    /// premier plan → `AgentSeen` envoyé, l'état relu au démon est `idle` vu.
    #[cfg(unix)]
    #[gpui::test]
    fn attention_end_to_end(cx: &mut TestAppContext) {
        use gpui::SystemNotificationResponse;
        cx.update(|cx| cx.set_app_identity("dev.nyris.app", "Nyris"));
        let Some((daemon, shell, cx)) = open(cx) else {
            return;
        };
        let hook = std::env::current_exe().ok().and_then(|exe| {
            exe.ancestors()
                .skip(1)
                .take(5)
                .map(|d| d.join("nyris"))
                .find(|p| p.is_file())
        });
        if hook.is_none() {
            let required = std::env::var("NYRIS_REQUIRE_DAEMON_TESTS").is_ok_and(|v| v == "1");
            assert!(!required, "binaire nyris absent de target/<profil>/");
            return;
        }
        let link = shell.read_with(cx, |s, _| s.link.clone());
        let notifier = cx.update(|_, cx| crate::notify::Notifier::install(&link, cx));
        notifier.update(cx, |n, _| n.set_outside_bundle(false));
        wait(&shell, cx, "connecté", connected);
        let ws = shell.read_with(cx, |s, _| s.workspace.clone().unwrap());
        until(cx, "premier panneau", |cx| {
            ws.read_with(cx, |ws, cx| {
                ws.active_view(cx).is_some_and(|v| v.read(cx).is_linked())
            })
        });
        let id = ws.read_with(cx, |ws, cx| {
            ws.active_view(cx).unwrap().read(cx).terminal_id.clone()
        });
        cx.deactivate_window();
        let dir = tempfile::tempdir().unwrap();
        let bash = ["/bin/bash", "/bin/sh"]
            .into_iter()
            .find(|s| std::path::Path::new(s).is_file())
            .unwrap();
        let claude = dir.path().join("claude");
        std::fs::copy(bash, &claude).unwrap();
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("/usr/bin/codesign")
            .args(["-f", "-s", "-"])
            .arg(&claude)
            .output();
        let frozen = r#"[ -z "$NYRIS_HOOK" ] || "$NYRIS_HOOK" hook claude >/dev/null 2>&1 || : # nyris-agent-hook"#
            .replace('\'', r"'\''");
        let gates = dir.path().display().to_string();
        let script = format!(
            "hook() {{ printf '{{\"session_id\":\"s1\",\"hook_event_name\":\"%s\",\"cwd\":\"%s\"}}' \"$1\" \"$PWD\" | /bin/sh -c '{frozen}'; }}\n\
             gate() {{ while [ ! -e '{gates}/gate-'\"$1\" ]; do sleep 0.02; done; }}\n\
             hook SessionStart; hook UserPromptSubmit; gate 1; hook Stop; gate 2\n"
        );
        let file = dir.path().join("agent.sh");
        std::fs::write(&file, script).unwrap();
        let line = format!("'{}' '{}'\n", claude.display(), file.display());
        let rt = cx.update(|_, cx| Tokio::handle(cx));
        let conn = rt.block_on(daemon.connect());
        rt.block_on(conn.terminal_input(&id, line.as_bytes()))
            .unwrap();
        let status = |cx: &mut VisualTestContext| {
            cx.update(|_, cx| {
                crate::agent_badge::AgentStates::global(cx)
                    .and_then(|m| m.read(cx).state(&id).map(|s| (s.status(), s.seen)))
            })
        };
        until(cx, "travaille", |cx| {
            cx.run_until_parked();
            status(cx).is_some_and(|(s, _)| s == v1::AgentStatus::Working)
        });
        std::fs::write(dir.path().join("gate-1"), "").unwrap();
        until(cx, "notification", |cx| {
            cx.run_until_parked();
            !cx.shown_system_notifications().is_empty()
        });
        let shown = cx.shown_system_notifications();
        assert_eq!(shown.len(), 1, "{shown:?}");
        assert_eq!(shown[0].tag.as_ref(), id.as_str());
        assert!(
            shown[0].title.starts_with("Claude a fini — "),
            "{}",
            shown[0].title
        );
        cx.simulate_system_notification_response(SystemNotificationResponse {
            tag: id.clone().into(),
            action_id: None,
        });
        cx.update(|window, _| window.activate_window());
        until(cx, "vu", |cx| {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            status(cx) == Some((v1::AgentStatus::Idle, true))
        });
        std::fs::write(dir.path().join("gate-2"), "").unwrap();
    }

    /// Démon qui tombe juste après la poignée de main : le délai continue de doubler. Il ne repart
    /// de 500 ms qu'après 10 s de connexion.
    #[gpui::test]
    fn quick_crash_keeps_backoff(cx: &mut TestAppContext) {
        let Some((mut daemon, shell, cx)) = open(cx) else {
            return;
        };
        let rt = cx.update(|_, cx| Tokio::handle(cx));
        wait(&shell, cx, "connecté", connected);
        daemon.stop_daemon();
        wait(&shell, cx, "nouvel essai dans 500 ms", retrying(500));
        rt.block_on(daemon.start_daemon());
        cx.executor().advance_clock(Duration::from_millis(500));
        wait(&shell, cx, "reconnecté", connected);
        daemon.stop_daemon();
        wait(&shell, cx, "délai doublé, pas remis à zéro", retrying(1000));
        rt.block_on(daemon.start_daemon());
        cx.executor().advance_clock(Duration::from_secs(1));
        wait(&shell, cx, "reconnecté", connected);
        cx.executor()
            .advance_clock(crate::daemon_link::RECONNECT_STABLE);
        cx.run_until_parked();
        assert_eq!(
            shell.read_with(cx, |s, cx| s.link.read(cx).delay),
            None,
            "10 s de connexion"
        );
        daemon.stop_daemon();
        wait(&shell, cx, "délai reparti de 500 ms", retrying(500));
    }

    /// Arrêt annoncé (`nyris daemon stop`) : « Démon arrêté », aucun nouvel essai, même longtemps
    /// après et le démon de nouveau là ; « Réessayer » reconnecte.
    #[gpui::test]
    fn shutting_down_stays_stopped(cx: &mut TestAppContext) {
        let Some((mut daemon, shell, cx)) = open(cx) else {
            return;
        };
        wait(&shell, cx, "connecté", connected);
        let rt = cx.update(|_, cx| Tokio::handle(cx));
        let other = rt
            .block_on(nyris_runtime::client::connect(
                &daemon.paths,
                v1::ClientKind::Cli,
            ))
            .unwrap();
        rt.block_on(other.shutdown()).unwrap();
        wait(&shell, cx, "arrêté", |s| *s == DaemonState::Stopped);
        daemon.stop_daemon();
        rt.block_on(daemon.start_daemon());
        cx.executor().advance_clock(Duration::from_secs(30));
        cx.run_until_parked();
        assert_eq!(
            state(&shell, cx),
            DaemonState::Stopped,
            "aucun nouvel essai"
        );
        cx.dispatch_action(RetryDaemon);
        wait(&shell, cx, "reconnecté", connected);
    }

    /// Course du lancement : un dialogue (la palette) ou la liste de la barre qui a pris le focus
    /// avant que le premier panneau n'arrive le garde ; le panneau ne le reprend pas. La coquille
    /// est construite sans connexion, le focus déplacé, puis le lancement part (`launch`) : aucun
    /// panneau ne peut arriver avant.
    fn launch_race(cx: &mut TestAppContext, sidebar: bool) {
        use crate::test_support::{Harness, frame, init, wait as wait_for};
        let Some((daemon, conn)) = init(cx) else {
            return;
        };
        let link = cx.update(|cx| {
            if cx.has_global::<crate::daemon_link::LinkHandle>() {
                cx.remove_global::<crate::daemon_link::LinkHandle>();
            }
            Link::install(daemon.paths.clone(), cx)
        });
        let mut shell = None;
        let (_, vcx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| Shell::build(&WindowInit::first(), window, cx));
            shell = Some(view.clone());
            Root::new(view, window, cx)
        });
        vcx.simulate_resize(gpui::size(px(1200.), px(800.)));
        vcx.update(|window, _| window.activate_window());
        let shell = shell.unwrap();
        let mut h = Harness {
            daemon,
            conn,
            shell: Some(shell.clone()),
            target: None,
            cx: vcx,
        };
        let list = shell.read_with(h.cx, |s, cx| s.sidebar.read(cx).focus_handle().clone());
        h.cx.update(|window, cx| {
            let root = shell.read(cx).focus_handle.clone();
            assert!(root.is_focused(window), "focus de départ à la racine");
            if sidebar {
                window.focus(&list, cx);
            } else {
                window.dispatch_action(Box::new(OpenPalette), cx);
            }
        });
        frame(h.cx);
        h.cx.update(|window, cx| shell.update(cx, |s, cx| s.launch(window, cx)));
        link.update(h.cx, |l, cx| l.connect(true, cx));
        wait_for(&mut h, "premier panneau", |h| h.panes().len() == 1);
        let first = h.panes()[0].clone();
        // Quelques images de plus : un focus en retard aurait le temps d'arriver.
        for _ in 0..5 {
            frame(h.cx);
        }
        assert!(!h.focused(&first), "panneau focalisé");
        if sidebar {
            h.cx.update(|window, _| assert!(list.is_focused(window), "liste"));
        } else {
            assert!(h.dialog(), "palette fermée");
        }
    }

    /// Coquille au démon du test, `workspaces.dir` sous `dir` (jamais le vrai `~/nyris/workspaces`),
    /// et le projet du dossier `path` déclaré (`folder` : en dossier) ; rend aussi son identifiant.
    fn with_project<'a>(
        cx: &'a mut TestAppContext,
        dir: &std::path::Path,
        path: &std::path::Path,
        folder: bool,
    ) -> Option<(crate::test_support::Harness<'a>, Entity<Shell>, String)> {
        use crate::test_support::{init, open_shell, wait};
        let (daemon, conn) = init(cx)?;
        let settings = serde_json::json!({ "workspaces": { "dir": dir.join("workspaces") } });
        std::fs::write(daemon.paths.settings_path(), settings.to_string()).unwrap();
        let (mut h, shell) = open_shell(cx, daemon, conn);
        wait(&mut h, "premier panneau", |h| h.panes().len() == 1);
        let conn = h.conn.clone();
        let path = path.display().to_string();
        let id = h
            .block(async move { conn.project_add(&path, folder).await })
            .unwrap()
            .id;
        wait(&mut h, "projet dans la barre", |h| {
            snapshot(h, &shell).is_some_and(|s| s.projects.iter().any(|p| p.id == id))
        });
        Some((h, shell, id))
    }

    fn snapshot(
        h: &mut crate::test_support::Harness,
        shell: &Entity<Shell>,
    ) -> Option<v1::ProjectSnapshot> {
        shell.read_with(h.cx, |s, cx| s.projects.read(cx).snapshot().cloned())
    }

    /// ⌘N, `name` tapé, ⌘Entrée.
    fn create_by_keys(h: &mut crate::test_support::Harness, name: &str) {
        use crate::sidebar::new_workspace::tests::{new_keys, submit_keys};
        use crate::test_support::wait;
        h.cx.simulate_keystrokes(new_keys());
        wait(h, "« Nouvel espace » ouvert", |h| h.dialog());
        h.cx.simulate_input(name);
        h.cx.simulate_keystrokes(submit_keys());
    }

    /// Bout en bout, démon réel et dépôt synthétique : ⌘N, nom tapé, ⌘Entrée → ligne en attente (un
    /// crochet `post-checkout` la tient le temps de la voir), puis carte de l'espace, affiché, son
    /// panneau focalisé ; ⌘⇧⌫ → dialogue, « Supprimer » → carte partie, dossier effacé.
    #[gpui::test]
    fn create_and_delete_end_to_end(cx: &mut TestAppContext) {
        use std::os::unix::fs::PermissionsExt as _;

        use crate::test_support::{git_repo, wait};
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let gate = dir.path().join("gate");
        let hook = repo.join(".git/hooks/post-checkout");
        // Borné au dossier du test : un échec avant `gate` ne laisse pas tourner le crochet.
        let script = format!(
            "#!/bin/sh\nwhile [ ! -e '{}' ] && [ -d '{}' ]; do sleep 0.05; done\n",
            gate.display(),
            dir.path().display()
        );
        std::fs::write(&hook, script).unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        let Some((mut h, shell, project)) = with_project(cx, dir.path(), &repo, false) else {
            return;
        };
        create_by_keys(&mut h, "essai");
        wait(&mut h, "ligne en attente", |h| {
            snapshot(h, &shell).is_some_and(|s| {
                s.operations
                    .iter()
                    .any(|o| o.kind == "create" && o.label == "essai")
            })
        });
        assert!(!h.dialog(), "dialogue fermé à l'envoi");
        std::fs::write(&gate, "").unwrap();
        let path = dir.path().join("workspaces/repo/essai");
        let created = |h: &mut crate::test_support::Harness| {
            let s = snapshot(h, &shell)?;
            let ws = s
                .workspaces
                .iter()
                .find(|w| w.project_id == project && w.kind == "worktree")?;
            s.operations.is_empty().then(|| ws.id.clone())
        };
        wait(&mut h, "carte de l'espace, affichée", |h| {
            created(h).is_some_and(|id| shell.read_with(h.cx, |s, cx| s.current_space(cx)) == id)
        });
        let id = created(&mut h).unwrap();
        let ws = snapshot(&mut h, &shell).unwrap();
        let ws = ws.workspaces.iter().find(|w| w.id == id).unwrap();
        assert_eq!(
            std::fs::canonicalize(&ws.path).unwrap(),
            std::fs::canonicalize(&path).unwrap()
        );
        // Le dialogue sous lequel la création a fini est parti : le clavier va au panneau de l'espace.
        wait(&mut h, "panneau de l'espace focalisé", |h| {
            h.active().is_some_and(|p| h.focused(&p))
        });

        h.cx.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-shift-backspace"
        } else {
            "ctrl-shift-backspace"
        });
        wait(&mut h, "dialogue de suppression", |h| {
            h.cx.debug_bounds("delete-confirm").is_some()
        });
        // « Supprimer » s'arme après lecture de l'état et 500 ms : cliqué jusqu'à ce que la
        // suppression parte.
        wait(&mut h, "suppression lancée", |h| {
            if let Some(b) = h.cx.debug_bounds("delete-confirm") {
                h.cx.executor().advance_clock(Duration::from_millis(500));
                h.cx.simulate_click(b.center(), gpui::Modifiers::none());
            }
            !h.dialog()
        });
        wait(&mut h, "carte partie", |h| {
            snapshot(h, &shell)
                .is_some_and(|s| s.workspaces.iter().all(|w| w.id != id) && s.operations.is_empty())
        });
        assert!(!path.exists(), "worktree effacé");
    }

    /// Démon réel : une commande du dépôt avec un contrôle (ESC) fait refuser le fichier ; une
    /// commande de plusieurs lignes s'envoie octet pour octet telle que l'invite la montre et que le
    /// démon la hache (`commands_content`).
    #[gpui::test]
    fn file_command_sent_as_reviewed(cx: &mut TestAppContext) {
        use crate::terminal::quick_commands::{for_workspace, input_bytes};
        use crate::test_support::git_repo;
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let Some((mut h, _shell, id)) = with_project(cx, dir.path(), &repo, false) else {
            return;
        };
        let read = |h: &mut crate::test_support::Harness, yaml: &str| {
            std::fs::write(repo.join("orca.yaml"), yaml).unwrap();
            let (conn, id) = (h.conn.clone(), id.clone());
            h.block(async move { conn.project_settings_get(&id).await })
                .unwrap()
        };
        let escaped = read(
            &mut h,
            "commands:\n  - name: A\n    command: \"a\\x1b[2Jb\"\n",
        );
        assert!(
            escaped.file_error.contains("caractère de contrôle"),
            "{escaped:?}"
        );
        assert!(escaped.commands.is_empty());
        let forged = read(
            &mut h,
            "commands:\n  - name: A\n    command: \"x\\n# commands[2] B\\ny\"\n",
        );
        assert!(forged.file_error.contains("# commands["), "{forged:?}");
        assert!(forged.commands.is_empty());
        let s = read(
            &mut h,
            "commands:\n  - name: Build\n    command: |\n      make\n        make test\n",
        );
        let list = for_workspace(&Settings::default(), Some(&id), &s.commands, true);
        let sent = input_bytes(&list[0]);
        assert_eq!(sent, b"make\r  make test\r");
        crate::terminal::quick_commands::tests::assert_sent_as_reviewed(&s.commands_content, &sent);
    }

    /// C8, démon réel : dans un projet dossier, la création finit au plus vite, `OperationDone` peut
    /// précéder la réponse ; l'espace créé s'affiche quand même.
    #[gpui::test]
    fn folder_creation_activates(cx: &mut TestAppContext) {
        use crate::test_support::wait;
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("dossier");
        std::fs::create_dir(&folder).unwrap();
        let Some((mut h, shell, project)) = with_project(cx, dir.path(), &folder, true) else {
            return;
        };
        let before: Vec<String> = snapshot(&mut h, &shell)
            .unwrap()
            .workspaces
            .iter()
            .map(|w| w.id.clone())
            .collect();
        create_by_keys(&mut h, "note");
        wait(&mut h, "espace du dossier affiché", |h| {
            let Some(s) = snapshot(h, &shell) else {
                return false;
            };
            let current = shell.read_with(h.cx, |s, cx| s.current_space(cx));
            s.workspaces
                .iter()
                .any(|w| w.project_id == project && !before.contains(&w.id) && w.id == current)
        });
    }

    #[gpui::test]
    fn launch_pane_leaves_focus_to_dialog(cx: &mut TestAppContext) {
        launch_race(cx, false);
    }

    #[gpui::test]
    fn launch_pane_leaves_focus_to_sidebar(cx: &mut TestAppContext) {
        launch_race(cx, true);
    }

    /// Démon réel, tri « Récent » : un dépôt pose ses rangs et passe le tri en manuel ; « Revenir à
    /// Récent » remet seulement la clé, les rangs restent.
    #[gpui::test]
    fn drop_switches_sort_and_offers_undo(cx: &mut TestAppContext) {
        use crate::sidebar::drag::{self, DropEffect, Switch};
        use crate::sidebar::state::SortBy;
        use crate::test_support::{git_repo, wait};
        let dir = tempfile::tempdir().unwrap();
        let repo = git_repo(dir.path());
        let Some((mut h, shell, project)) = with_project(cx, dir.path(), &repo, false) else {
            return;
        };
        let projects = shell.read_with(h.cx, |s, _| s.projects.clone());
        projects.update(h.cx, |m, cx| {
            m.update_doc(cx, |d| d.set("sortBy", Some(SortBy::Recent)))
        });
        let id = snapshot(&mut h, &shell)
            .unwrap()
            .workspaces
            .iter()
            .find(|w| w.project_id == project)
            .unwrap()
            .id
            .clone();
        let effect = DropEffect::Ranks {
            ranks: vec![v1::Rank {
                kind: "workspace".into(),
                id: id.clone(),
                value: 5000.,
            }],
            switch: Some(Switch::Sort(SortBy::Recent)),
        };
        shell.update(h.cx, |s, cx| drag::apply(s, &effect, cx));
        let rank = |h: &mut crate::test_support::Harness| {
            snapshot(h, &shell)
                .and_then(|s| s.workspaces.into_iter().find(|w| w.id == id))
                .and_then(|w| w.manual_order)
        };
        let sort = |h: &mut crate::test_support::Harness| {
            projects.read_with(h.cx, |m, _| m.state().sort_by)
        };
        wait(&mut h, "rang posé, tri manuel", |h| {
            rank(h) == Some(5000.) && sort(h) == SortBy::Manual
        });
        wait(&mut h, "« Revenir à Récent »", |h| {
            h.cx.debug_bounds("sidebar-sort-back").is_some()
        });
        // Entrée animée du toast finie (400 ms d'horloge de test).
        h.cx.executor().advance_clock(Duration::from_millis(500));
        crate::test_support::frame(h.cx);
        let back = h.cx.debug_bounds("sidebar-sort-back").unwrap().center();
        h.cx.simulate_click(back, gpui::Modifiers::none());
        wait(&mut h, "tri remis", |h| sort(h) == SortBy::Recent);
        assert_eq!(rank(&mut h), Some(5000.), "rangs gardés");
        h.cx.executor().advance_clock(Duration::from_millis(250));
        crate::test_support::frame(h.cx);
        assert!(
            h.cx.debug_bounds("sidebar-sort-back").is_none(),
            "toast fermé"
        );
    }

    /// Onglets de `main` et l'actif, lus dans l'app.
    fn tab_state(h: &mut crate::test_support::Harness) -> (Vec<String>, Option<String>) {
        h.doc().read_with(h.cx, |doc, _| {
            let doc = doc.doc.as_ref();
            let tabs = doc.map(|d| d.tabs.iter().map(|t| t.id.clone()).collect());
            (tabs.unwrap_or_default(), doc.and_then(|d| d.active.clone()))
        })
    }

    /// La coquille sur un vrai démon, `n` onglets ouverts par ⌘T, le premier actif et focalisé ;
    /// les actions globales (`menus::init`) posées. `None` si les binaires manquent.
    fn with_tabs(
        cx: &mut TestAppContext,
        n: usize,
    ) -> Option<(crate::test_support::Harness<'_>, Entity<Shell>)> {
        use crate::test_support::{init, open_shell, wait};
        let (daemon, conn) = init(cx)?;
        cx.update(crate::menus::init);
        let (mut h, shell) = open_shell(cx, daemon, conn);
        wait(&mut h, "un panneau", |h| h.panes().len() == 1);
        for i in 1..n {
            h.cx.simulate_keystrokes(&crate::keymap::app_key("t"));
            wait(&mut h, "onglet ouvert", |h| tab_state(h).0.len() == i + 1);
        }
        let first = tab_state(&mut h).0[0].clone();
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.activate(first.clone(), w, cx));
        wait(&mut h, "premier onglet focalisé", |h| {
            let pane = h.pane_of(&first);
            h.focused(&pane)
        });
        Some((h, shell))
    }

    /// Onglet `n` : Ctrl-n sous macOS (⌘n reste aux espaces), Alt-n ailleurs (Ctrl-n aux espaces).
    fn tab_key(n: usize) -> String {
        match crate::keymap::Os::current() {
            crate::keymap::Os::MacOs => format!("ctrl-{n}"),
            _ => format!("alt-{n}"),
        }
    }

    /// Ctrl-2 (Alt-2 hors macOS) : deuxième onglet, depuis le terminal ; ⌘2 (Ctrl-2) n'y touche
    /// pas, il va aux espaces ; un rang sans onglet ne change rien (la touche va au programme).
    #[gpui::test]
    fn ctrl_digits_go_to_tabs_cmd_digits_to_spaces(cx: &mut TestAppContext) {
        use crate::test_support::wait;
        let Some((mut h, _shell)) = with_tabs(cx, 3) else {
            return;
        };
        let ids = tab_state(&mut h).0;
        h.cx.simulate_keystrokes(&tab_key(2));
        wait(&mut h, "deuxième onglet", |h| {
            tab_state(h).1.as_ref() == Some(&ids[1])
        });
        let pane = h.pane_of(&ids[1]);
        wait(&mut h, "son panneau focalisé", |h| h.focused(&pane));
        h.cx.simulate_keystrokes(&tab_key(9));
        crate::test_support::frame(h.cx);
        assert_eq!(
            tab_state(&mut h).1.as_ref(),
            Some(&ids[1]),
            "pas d'onglet 9"
        );
        let space = match crate::keymap::Os::current() {
            crate::keymap::Os::MacOs => "cmd-3",
            _ => "ctrl-3",
        };
        h.cx.simulate_keystrokes(space);
        crate::test_support::frame(h.cx);
        assert_eq!(
            tab_state(&mut h).1.as_ref(),
            Some(&ids[1]),
            "{space} : un espace"
        );
        h.cx.simulate_keystrokes(&tab_key(3));
        wait(&mut h, "troisième onglet", |h| {
            tab_state(h).1.as_ref() == Some(&ids[2])
        });
    }

    /// Champ de renommage ouvert : Maj-F10 et la touche Menu n'ouvrent pas le menu de l'onglet ; le
    /// titre tapé reste, Entrée l'écrit.
    #[gpui::test]
    fn menu_keys_keep_rename_field(cx: &mut TestAppContext) {
        use crate::test_support::{frame, wait};
        let Some((mut h, _shell)) = with_tabs(cx, 2) else {
            return;
        };
        let first = tab_state(&mut h).0[0].clone();
        h.ws()
            .update_in(h.cx, |ws, w, cx| ws.rename_tab(first.clone(), w, cx));
        frame(h.cx);
        h.cx.simulate_input("logs");
        for keys in ["shift-f10", "menu"] {
            // Frappe sans texte, comme la livre la plateforme : celle du test taperait « menu ».
            let keystroke = gpui::Keystroke::parse(keys).unwrap();
            h.cx.update(|window, cx| {
                let down = gpui::KeyDownEvent {
                    keystroke,
                    is_held: false,
                    prefer_character_input: false,
                };
                window.dispatch_event(gpui::PlatformInput::KeyDown(down), cx);
            });
            frame(h.cx);
            let (text, menu) = h.ws().read_with(h.cx, |ws, cx| {
                let text = ws.bar.renaming.as_ref();
                let text = text.map(|r| r.1.read(cx).value().to_string());
                (text, ws.bar.menu.is_some())
            });
            assert_eq!(text.as_deref(), Some("logs"), "{keys} : champ gardé");
            assert!(!menu, "{keys} : aucun menu");
        }
        h.cx.simulate_keystrokes("enter");
        wait(&mut h, "titre écrit", |h| {
            let doc = h.stored_doc(layout::MAIN).unwrap();
            doc.tab(&first).and_then(|t| t.title.clone()).as_deref() == Some("logs")
        });
    }

    /// Ctrl-PgSuiv / PgPréc (et ⌘} / ⌘{ sous macOS) : onglet suivant, précédent, en boucle.
    #[gpui::test]
    fn next_prev_tab_wrap(cx: &mut TestAppContext) {
        use crate::test_support::wait;
        let Some((mut h, _shell)) = with_tabs(cx, 3) else {
            return;
        };
        let ids = tab_state(&mut h).0;
        let mut steps = vec![
            ("ctrl-pagedown", 1),
            ("ctrl-pagedown", 2),
            ("ctrl-pagedown", 0),
            ("ctrl-pageup", 2),
            ("ctrl-pageup", 1),
        ];
        if crate::keymap::Os::current() == crate::keymap::Os::MacOs {
            steps.extend([("cmd-}", 2), ("cmd-}", 0), ("cmd-{", 2)]);
        }
        for (keys, at) in steps {
            h.cx.simulate_keystrokes(keys);
            wait(&mut h, keys, |h| tab_state(h).1.as_ref() == Some(&ids[at]));
        }
    }

    /// ⌘W (Ctrl+Maj+W) : dans un terminal à deux panneaux, le panneau ; puis l'onglet avec son
    /// dernier ; hors terminal, l'onglet visé (la fenêtre reste) ; sans onglet, la fenêtre.
    #[gpui::test]
    fn cmd_w_closes_pane_then_tab_then_window(cx: &mut TestAppContext) {
        use crate::test_support::wait;
        let Some((mut h, shell)) = with_tabs(cx, 2) else {
            return;
        };
        let w = crate::keymap::app_key("w");
        let ids = tab_state(&mut h).0;
        h.cx.dispatch_action(SplitRight);
        wait(&mut h, "scindé", |h| h.panes().len() == 2);
        for pane in h.panes() {
            h.ready(&pane);
        }
        let second = h.active().unwrap();
        wait(&mut h, "nouveau panneau focalisé", |h| h.focused(&second));
        h.cx.simulate_keystrokes(&w);
        wait(&mut h, "panneau fermé", |h| h.panes().len() == 1);
        assert_eq!(tab_state(&mut h).0, ids, "l'onglet reste");
        let last = h.active().unwrap();
        wait(&mut h, "dernier panneau focalisé", |h| h.focused(&last));
        h.cx.simulate_keystrokes(&w);
        wait(&mut h, "onglet fermé avec son dernier panneau", |h| {
            tab_state(h).0 == ids[1..]
        });
        // Hors terminal : l'onglet visé, la fenêtre reste.
        let pane = h.pane_of(&ids[1]);
        h.ready(&pane);
        h.cx.update(|window, cx| {
            let root = shell.read(cx).focus_handle.clone();
            window.focus(&root, cx)
        });
        h.cx.simulate_keystrokes(&w);
        wait(&mut h, "dernier onglet fermé", |h| {
            tab_state(h).0.is_empty()
        });
        assert_eq!(h.cx.windows().len(), 1, "la fenêtre reste");
        // Sans onglet : la fenêtre.
        h.cx.simulate_keystrokes(&w);
        h.cx.run_until_parked();
        assert!(h.cx.windows().is_empty(), "fenêtre fermée");
    }
}

/// Ctrl-Tab et la surcouche des onglets récents (J4b), sur un faux démon à onglets.
#[cfg(test)]
mod switcher_tests {
    use gpui::{Modifiers, TestAppContext};
    use nyris_runtime::tabs;

    use crate::commands::RecentTab;
    use crate::view_slot::daemon_tests::{Fake, fake};

    /// A..D, A actif ; ordre de Ctrl-Tab (MRU) : A, B, D, C.
    const DOC: &str = r#"{"v":2,"tabs":[
        {"id":"A","tree":{"terminal":"a","active":true}},
        {"id":"B","tree":{"terminal":"b","active":true}},
        {"id":"C","tree":{"terminal":"c","active":true}},
        {"id":"D","tree":{"split":"h","children":[{"terminal":"d","active":true},{"terminal":"e"}]},
            "unread":true}
    ],"active":"A","mru":["C","D","B","A"]}"#;

    /// Le document chargé, ses terminaux `terminals` vivants, le panneau `a` focalisé (fenêtre
    /// active).
    fn setup_with<'a>(
        cx: &'a mut TestAppContext,
        doc: &'static str,
        terminals: &'static [&'static str],
    ) -> Fake<'a> {
        let mut f = fake(cx, doc, terminals);
        f.wait("onglets montrés", |f| {
            f.cx.debug_bounds("tab-0").is_some()
                && f.area.read_with(f.cx, |a, _| a.views.contains_key("a"))
        });
        let area = f.area.clone();
        f.cx.update(|window, cx| {
            window.activate_window();
            area.update(cx, |a, cx| a.focus_active(window, cx));
        });
        f.frame();
        f
    }

    fn setup<'a>(cx: &'a mut TestAppContext, doc: &'static str) -> Fake<'a> {
        setup_with(cx, doc, &["a", "b", "c", "d", "e"])
    }

    fn sets(f: &Fake) -> Vec<String> {
        f.noted()
            .into_iter()
            .filter_map(|n| n.strip_prefix("set ").map(str::to_owned))
            .collect()
    }

    fn shown(f: &mut Fake) -> bool {
        f.frame();
        f.cx.debug_bounds("tab-switcher").is_some()
    }

    /// Le panneau `id` a le focus.
    fn focused(f: &mut Fake, id: &str) -> bool {
        let area = f.area.clone();
        f.cx.update(|window, cx| {
            area.read(cx)
                .views
                .get(id)
                .is_some_and(|v| v.read(cx).focus_handle().is_focused(window))
        })
    }

    /// Ctrl tenu, Ctrl-Tab deux fois depuis le terminal `a` : la surcouche, rien d'activé ni
    /// d'envoyé au programme ; Ctrl relâché : D (troisième de l'ordre) actif, focus à son panneau,
    /// une écriture retenue partie après 300 ms.
    #[gpui::test]
    fn ctrl_tab_release_commits(cx: &mut TestAppContext) {
        let mut f = setup(cx, DOC);
        assert!(focused(&mut f, "a"));
        f.cx.simulate_modifiers_change(Modifiers::control());
        f.cx.simulate_keystrokes("ctrl-tab ctrl-tab");
        assert!(shown(&mut f), "surcouche");
        assert_eq!(f.doc().active.as_deref(), Some("A"), "rien d'activé");
        f.cx.simulate_modifiers_change(Modifiers::none());
        assert!(!shown(&mut f), "fermée");
        assert_eq!(f.doc().active.as_deref(), Some("D"));
        f.frame();
        assert!(focused(&mut f, "d"), "focus au panneau actif de D");
        assert!(sets(&f).is_empty(), "retenue");
        f.cx.executor()
            .advance_clock(crate::space_doc::ACTIVE_SAVE_DELAY);
        f.wait("écrit", |f| !sets(f).is_empty());
        let written = sets(&f);
        assert_eq!(written.len(), 1, "{written:?}");
        let doc = tabs::parse_doc(&written[0]).unwrap().unwrap();
        assert_eq!(doc.active.as_deref(), Some("D"));
        // Témoin : une frappe du terminal arrive bien au démon ; Ctrl-Tab n'y était pas allé.
        f.cx.simulate_keystrokes("x");
        f.wait("x tapé", |f| !f.inputs().is_empty());
        assert_eq!(f.inputs(), ["x"]);
    }

    /// Ctrl-Maj-Tab : la sélection part de la fin (C) ; Ctrl-Échap (Ctrl tenu) annule : A reste
    /// actif, rien d'écrit, focus rendu à `a`. Rouverte, Ctrl-Entrée prend la sélection.
    #[gpui::test]
    fn escape_cancels(cx: &mut TestAppContext) {
        let mut f = setup(cx, DOC);
        f.cx.simulate_modifiers_change(Modifiers::control());
        f.cx.simulate_keystrokes("ctrl-shift-tab");
        assert!(shown(&mut f));
        f.cx.simulate_keystrokes("ctrl-escape");
        assert!(!shown(&mut f), "annulée");
        assert_eq!(f.doc().active.as_deref(), Some("A"));
        assert!(focused(&mut f, "a"), "focus rendu");
        f.cx.executor()
            .advance_clock(crate::space_doc::ACTIVE_SAVE_DELAY);
        f.frame();
        assert!(sets(&f).is_empty(), "aucune écriture : {:?}", f.noted());
        f.cx.simulate_keystrokes("ctrl-shift-tab");
        assert!(shown(&mut f));
        f.cx.simulate_keystrokes("ctrl-enter");
        assert!(!shown(&mut f));
        assert_eq!(f.doc().active.as_deref(), Some("C"));
        // Témoin : seul `x` arrive au programme, ni Échap ni Entrée.
        f.cx.simulate_modifiers_change(Modifiers::none());
        f.cx.simulate_keystrokes("x");
        f.wait("x tapé", |f| !f.inputs().is_empty());
        assert_eq!(f.inputs(), ["x"]);
    }

    /// Ctrl tenu, ⌘Tab vers une autre app : la fenêtre désactivée annule la surcouche (le
    /// relâchement de Ctrl n'arrivera pas) ; de retour, la frappe suivante va au programme.
    #[gpui::test]
    fn deactivation_cancels(cx: &mut TestAppContext) {
        let mut f = setup(cx, DOC);
        f.cx.simulate_modifiers_change(Modifiers::control());
        f.cx.simulate_keystrokes("ctrl-tab");
        assert!(shown(&mut f));
        f.cx.deactivate_window();
        assert!(!shown(&mut f), "annulée");
        assert_eq!(f.doc().active.as_deref(), Some("A"));
        f.cx.update(|window, _| window.activate_window());
        f.cx.simulate_modifiers_change(Modifiers::none());
        f.frame();
        assert_eq!(
            f.doc().active.as_deref(),
            Some("A"),
            "rien de validé au retour"
        );
        f.cx.simulate_keystrokes("x");
        f.wait("x tapé", |f| !f.inputs().is_empty());
        assert_eq!(f.inputs(), ["x"]);
    }

    /// Clic sur une ligne : son onglet actif, comme Ctrl relâché sur elle.
    #[gpui::test]
    fn row_click_activates(cx: &mut TestAppContext) {
        let mut f = setup(cx, DOC);
        f.cx.simulate_modifiers_change(Modifiers::control());
        f.cx.simulate_keystrokes("ctrl-tab");
        assert!(shown(&mut f));
        let row = f.cx.debug_bounds("tab-switcher-row-3").unwrap();
        f.cx.simulate_click(row.center(), Modifiers::control());
        assert!(!shown(&mut f));
        assert_eq!(f.doc().active.as_deref(), Some("C"));
    }

    /// Surcouche ouverte, le focus va ailleurs (la racine) : annulée, rien d'activé ni d'écrit.
    #[gpui::test]
    fn focus_loss_cancels(cx: &mut TestAppContext) {
        let mut f = setup(cx, DOC);
        f.cx.simulate_modifiers_change(Modifiers::control());
        f.cx.simulate_keystrokes("ctrl-tab");
        assert!(shown(&mut f));
        let shell = f.shell.clone();
        f.cx.update(|window, cx| {
            let root = shell.read(cx).focus_handle.clone();
            window.focus(&root, cx);
        });
        assert!(!shown(&mut f), "annulée");
        let root_focused =
            f.cx.update(|window, cx| shell.read(cx).focus_handle.is_focused(window));
        assert!(root_focused, "le focus reste où il est allé");
        f.cx.simulate_modifiers_change(Modifiers::none());
        f.frame();
        assert_eq!(f.doc().active.as_deref(), Some("A"));
        f.cx.executor()
            .advance_clock(crate::space_doc::ACTIVE_SAVE_DELAY);
        f.frame();
        assert!(sets(&f).is_empty(), "{:?}", f.noted());
    }

    /// Surcouche ouverte, ⌘J : annulée tout de suite, rien d'activé, la palette ouverte ; Échap
    /// ferme la palette et rend le focus au panneau `a`, pas à la surcouche disparue.
    #[gpui::test]
    fn jump_palette_cancels(cx: &mut TestAppContext) {
        let mut f = setup(cx, DOC);
        f.cx.simulate_modifiers_change(Modifiers::control());
        f.cx.simulate_keystrokes("ctrl-tab");
        assert!(shown(&mut f));
        use gpui_kit::component::WindowExt as _;
        f.cx.dispatch_action(crate::commands::OpenJumpPalette);
        let shell = f.shell.clone();
        assert!(
            f.cx.read(|cx| shell.read(cx).switcher.is_none()),
            "annulée par ⌘J"
        );
        f.cx.simulate_modifiers_change(Modifiers::none());
        assert!(!shown(&mut f));
        assert_eq!(f.doc().active.as_deref(), Some("A"), "rien d'activé");
        assert!(
            f.cx.update(|window, cx| window.has_active_dialog(cx)),
            "palette"
        );
        f.cx.simulate_keystrokes("escape");
        f.frame();
        assert!(!f.cx.update(|window, cx| window.has_active_dialog(cx)));
        assert!(focused(&mut f, "a"), "focus rendu au panneau");
    }

    /// Sans Ctrl tenu (la palette) : « Onglet récent » active B, l'onglet d'avant, sans surcouche.
    #[gpui::test]
    fn palette_recent_tab_switches_directly(cx: &mut TestAppContext) {
        let mut f = setup(cx, DOC);
        f.cx.dispatch_action(RecentTab);
        assert!(!shown(&mut f), "aucune surcouche");
        assert_eq!(f.doc().active.as_deref(), Some("B"));
        assert!(focused(&mut f, "b"));
    }

    /// Un seul onglet : Ctrl-Tab ne fait rien, ni surcouche ni octet au programme.
    #[gpui::test]
    fn single_tab_no_overlay(cx: &mut TestAppContext) {
        const ONE: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"terminal":"a","active":true}}
        ],"active":"A","mru":["A"]}"#;
        let mut f = setup_with(cx, ONE, &["a"]);
        f.cx.simulate_modifiers_change(Modifiers::control());
        f.cx.simulate_keystrokes("ctrl-tab");
        assert!(!shown(&mut f));
        f.cx.simulate_keystrokes("x");
        f.wait("x tapé", |f| !f.inputs().is_empty());
        assert_eq!(f.inputs(), ["x"], "Ctrl-Tab gardé");
    }

    /// Arbre AccessKit : une liste « Onglets récents », une option par onglet, une sélectionnée
    /// (B), le titre sélectionné dans le libellé de la liste ; D dit non lu et ses deux panneaux.
    #[gpui::test]
    fn switcher_roles(cx: &mut TestAppContext) {
        let mut f = setup(cx, DOC);
        f.cx.simulate_accessibility_activation();
        f.cx.simulate_modifiers_change(Modifiers::control());
        f.cx.simulate_keystrokes("ctrl-tab");
        assert!(shown(&mut f));
        let json =
            f.cx.update(|window, _| window.debug_a11y_tree_json())
                .unwrap();
        let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
        let nodes: Vec<&serde_json::Value> = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .map(|n| &n["aria"])
            .collect();
        let role = |r: &str| nodes.iter().filter(|n| n["role"] == r).collect::<Vec<_>>();
        let lists = role("ListBox");
        assert_eq!(lists.len(), 1, "{lists:?}");
        assert_eq!(lists[0]["label"], "Onglets récents : Terminal 2");
        let options = role("ListBoxOption");
        assert_eq!(options.len(), 4, "{options:?}");
        let selected: Vec<_> = options.iter().filter(|o| o["selected"] == true).collect();
        assert_eq!(selected.len(), 1, "{options:?}");
        assert_eq!(selected[0]["label"], "Terminal 2, 1 panneau");
        assert!(
            options
                .iter()
                .any(|o| o["label"] == "Terminal 4, non lu, 2 panneaux"),
            "{options:?}"
        );
    }

    // ---- J4b T6 : onglet de même sorte (⌘⌥] ⌘⌥[), panneaux au crochet (⌘] ⌘[) ----

    /// A terminal, B éditeur, C terminal ; A actif.
    const KINDS: &str = r#"{"v":2,"tabs":[
        {"id":"A","tree":{"terminal":"a","active":true}},
        {"id":"B","tree":{"view":"editor","id":"v-1","active":true}},
        {"id":"C","tree":{"terminal":"c","active":true}}
    ],"active":"A","mru":["C","B","A"]}"#;

    /// `keys` sous macOS, où elles sont liées ; ailleurs l'action, sans raccourci.
    fn press(f: &mut Fake, keys: &str, action: impl gpui::Action) {
        if crate::keymap::Os::current() == crate::keymap::Os::MacOs {
            f.cx.simulate_keystrokes(keys);
        } else {
            f.cx.dispatch_action(action);
        }
        f.frame();
    }

    /// ⌘⌥] depuis A saute l'éditeur : C ; puis A, en boucle ; ⌘⌥[ revient à C. Seul de sa sorte
    /// (B), rien ne bouge.
    #[gpui::test]
    fn same_kind_skips_other_kinds(cx: &mut TestAppContext) {
        use crate::commands::{NextTabSameKind, PrevTabSameKind};
        let mut f = setup_with(cx, KINDS, &["a", "c"]);
        for (keys, next, to) in [
            ("cmd-alt-]", true, "C"),
            ("cmd-alt-]", true, "A"),
            ("cmd-alt-[", false, "C"),
        ] {
            match next {
                true => press(&mut f, keys, NextTabSameKind),
                false => press(&mut f, keys, PrevTabSameKind),
            }
            assert_eq!(f.doc().active.as_deref(), Some(to), "{keys}");
        }
        assert!(focused(&mut f, "c"), "focus au panneau de C");
        let area = f.area.clone();
        f.cx.update(|window, cx| area.update(cx, |a, cx| a.activate("B".into(), window, cx)));
        f.frame();
        press(&mut f, "cmd-alt-]", NextTabSameKind);
        assert_eq!(f.doc().active.as_deref(), Some("B"), "seul éditeur");
    }

    /// Deux panneaux dans un terminal : ⌘] va au second, ⌘[ revient au premier.
    #[gpui::test]
    fn cmd_brackets_cycle_panes_in_terminal(cx: &mut TestAppContext) {
        use crate::commands::{FocusNextPane, FocusPrevPane};
        const SPLIT: &str = r#"{"v":2,"tabs":[
            {"id":"A","tree":{"split":"h","children":[{"terminal":"a","active":true},
                {"terminal":"b"}]}}
        ],"active":"A","mru":["A"]}"#;
        let mut f = setup_with(cx, SPLIT, &["a", "b"]);
        assert!(focused(&mut f, "a"));
        press(&mut f, "cmd-]", FocusNextPane);
        assert!(focused(&mut f, "b"), "⌘] : second panneau");
        press(&mut f, "cmd-[", FocusPrevPane);
        assert!(focused(&mut f, "a"), "⌘[ : premier panneau");
    }
}

/// Titre de la fenêtre et indicateur (J4c T6), sur le faux démon des fenêtres.
#[cfg(test)]
mod title_tests {
    use gpui::{Entity, TestAppContext, VisualTestContext};
    use nyris_protocol::v1;

    use super::Shell;

    /// Titre système de la fenêtre, lu sans la forcer à se repeindre.
    fn system_title(cx: &mut TestAppContext, win: &crate::windows::tests::Win) -> String {
        cx.run_until_parked();
        VisualTestContext::from_window(win.1, cx)
            .window_title()
            .unwrap_or_default()
    }

    /// Instantané du faux démon sans espace non lu (`w2` l'est dans `plan::fixture`).
    fn all_read(cx: &mut TestAppContext, shell: &Entity<Shell>) {
        let mut snap = crate::sidebar::plan::fixture();
        for w in &mut snap.workspaces {
            w.unread = false;
        }
        let projects = shell.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| m.set_snapshot(snap, cx));
    }

    /// Sonnerie dans l'onglet caché de `api` : « ● api — Serveur » ; l'onglet activé, plus de « ● ».
    #[gpui::test]
    fn unread_hidden_tab_marks_title(cx: &mut TestAppContext) {
        use crate::daemon_link::tests::{Fake, in_space, registered, until};
        use crate::windows::tests::{first, in_win, launched, show};
        const API: &str = r#"{"v":2,"tabs":[
            {"id":"t-a1","title":"Serveur","tree":{"terminal":"a1","active":true}},
            {"id":"t-a2","tree":{"terminal":"a2","active":true}}],"active":"t-a1"}"#;
        let fake = Fake::new(
            cx,
            &[("ws:api", API)],
            vec![in_space("a1", "api"), in_space("a2", "api")],
        );
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "api");
        all_read(cx, &a.2);
        until(cx, "titre de api", |cx| {
            system_title(cx, &a) == "api — Serveur"
        });
        let bell = v1::Event {
            kind: Some(v1::event::Kind::TerminalBell(v1::TerminalBell {
                terminal_id: "a2".into(),
            })),
        };
        let doc = registered(&link, "ws:api", cx);
        doc.update(cx, |d, cx| {
            d.on_event(&bell, cx);
        });
        until(cx, "indicateur", |cx| {
            system_title(cx, &a) == "● api — Serveur"
        });
        in_win(cx, &a, |s, w, cx| {
            let area = s.workspace.clone().unwrap();
            area.update(cx, |area, cx| area.activate("t-a2".into(), w, cx));
        });
        until(cx, "lu", |cx| !system_title(cx, &a).starts_with('●'));
        assert!(system_title(cx, &a).starts_with("api — "));
    }

    /// `w2` non lu, montré par aucune fenêtre : « ● » dans A ; montré par B, plus de « ● ».
    #[gpui::test]
    fn unread_space_marks_title_unless_shown(cx: &mut TestAppContext) {
        use crate::daemon_link::tests::until;
        use crate::windows::tests::{first, launched, new_win, show, spaces_fake};
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        until(cx, "indicateur", |cx| {
            system_title(cx, &a).starts_with("● lab")
        });
        let b = new_win(cx, &link);
        show(cx, &b, "w2");
        until(cx, "montré par B", |cx| {
            system_title(cx, &a).starts_with("lab")
        });
        assert!(!system_title(cx, &b).starts_with('●'), "son propre espace");
    }

    /// Espace non lu disparu (`gone`) ou d'un projet masqué (`old`) : pas de « ● », rien ne
    /// l'effacerait.
    #[gpui::test]
    fn unread_dead_space_never_marks_title(cx: &mut TestAppContext) {
        use crate::daemon_link::tests::until;
        use crate::windows::tests::{first, launched, show, spaces_fake};
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        let mut snap = crate::sidebar::plan::fixture();
        for w in &mut snap.workspaces {
            w.unread = matches!(w.id.as_str(), "gone" | "old");
        }
        let projects = a.2.read_with(cx, |s, _| s.projects.clone());
        projects.update(cx, |m, cx| m.set_snapshot(snap, cx));
        until(cx, "titre", |cx| system_title(cx, &a).starts_with("lab"));
    }

    /// La barre de titre intérieure dit la même chaîne que le titre système (accessibilité comprise).
    #[gpui::test]
    fn inner_title_bar_matches_window_title(cx: &mut TestAppContext) {
        use crate::daemon_link::tests::until;
        use crate::windows::tests::{first, frame, launched, show, spaces_fake};
        let fake = spaces_fake(cx);
        let link = launched(cx, &fake);
        let a = first(cx, &link);
        show(cx, &a, "lab");
        // Titre complet, onglet compris : l'onglet du document arrive après l'espace, plus tard
        // sous Windows ; « ● lab » seul est un état intermédiaire.
        until(cx, "titre", |cx| system_title(cx, &a).contains("lab — "));
        let mut vcx = frame(cx, a.1);
        vcx.simulate_accessibility_activation();
        let mut vcx = frame(cx, a.1);
        let (nodes, _) = crate::test_support::a11y_tree(&mut vcx);
        // Titre système de la même image que l'arbre lu.
        let title = vcx.window_title().unwrap_or_default();
        let labels: Vec<&str> = crate::test_support::a11y_role(&nodes, "Label")
            .iter()
            .filter_map(|n| n["value"].as_str())
            .collect();
        assert!(
            labels.contains(&title.as_str()),
            "{title:?} dans {labels:?}"
        );
    }
}

/// Barre de droite (J5a, tâche 9) : fenêtres lancées sur un faux démon, `ui.windows` compris.
#[cfg(test)]
mod right_bar_tests {
    use std::time::Duration;

    use gpui::{Entity, Pixels, TestAppContext, VisualTestContext, px, size};

    use super::*;
    use crate::daemon_link::LinkHandle;
    use crate::daemon_link::tests::{Fake, J4, J5, barrier, in_space, until, wait};
    use crate::right_bar::Panel;
    use crate::windows::WINDOWS_SAVE_DELAY;
    use crate::windows::doc::{RightState, parse_windows};
    use crate::windows::tests::{Win, first, frame, launched};

    fn sets(fake: &Fake) -> usize {
        fake.asked("LayoutSet:ui.windows")
    }

    /// `right` de l'enregistrement `id` tel que le démon le tient.
    fn stored_right(fake: &Fake, id: &str) -> Option<RightState> {
        let json = fake.docs.lock().unwrap().get("ui.windows")?.0.clone();
        parse_windows(&json)
            .unwrap()
            .windows
            .into_iter()
            .find(|r| r.id == id)?
            .right
    }

    /// Barre de droite au clavier : ⌘L, Ctrl+Maj+L hors macOS.
    const TOGGLE_RIGHT: &str = if cfg!(target_os = "macos") {
        "cmd-l"
    } else {
        "ctrl-shift-l"
    };

    fn bar(cx: &mut TestAppContext, win: &Win) -> Entity<RightBar> {
        win.2
            .read_with(cx, |s, _| s.right_bar.clone())
            .expect("barre de droite")
    }

    fn settled(cx: &mut TestAppContext, link: &Entity<Link>) {
        let conn = link.read_with(cx, |l, _| l.connection()).unwrap();
        barrier(cx, &conn);
    }

    /// Fenêtre lancée et branchée, sa première écriture d'`ui.windows` faite.
    fn launched_win(cx: &mut TestAppContext, fake: &Fake) -> (Entity<Link>, Win) {
        let link = launched(cx, fake);
        let win = first(cx, &link);
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        until(cx, "première écriture", |_| sets(fake) >= 1);
        settled(cx, &link);
        (link, win)
    }

    fn width(vcx: &mut VisualTestContext, selector: &'static str) -> Pixels {
        vcx.debug_bounds(selector).expect(selector).size.width
    }

    fn focused(shell: &Entity<Shell>, vcx: &mut VisualTestContext) -> Option<Region> {
        vcx.update(|window, cx| {
            let shell = shell.read(cx);
            Region::ALL
                .into_iter()
                .find(|r| shell.region(*r).contains_focused(window, cx))
        })
    }

    /// Fermée par défaut : la bande peinte, le panneau non ; rien d'écrit pour elle.
    #[gpui::test]
    fn right_bar_closed_by_default(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[], Vec::new());
        let (_link, win) = launched_win(cx, &fake);
        assert!(!bar(cx, &win).read_with(cx, |b, _| b.open));
        let mut vcx = frame(cx, win.1);
        assert!(vcx.debug_bounds("right-bar-band").is_some(), "bande peinte");
        assert!(vcx.debug_bounds("right-bar").is_none(), "panneau fermé");
        assert_eq!(stored_right(&fake, &win.0), None);
    }

    /// Ouverte, largeur 300 : `ui.windows` porte `right` 500 ms après, pas avant ; après une
    /// relance, la barre revient ouverte, à 300 px.
    #[gpui::test]
    fn toggle_persists_in_windows_doc(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[], Vec::new());
        let (link, win) = launched_win(cx, &fake);
        let before = sets(&fake);
        bar(cx, &win).update(cx, |b, cx| {
            b.toggle(cx);
            b.set_width(300., cx);
        });
        cx.executor()
            .advance_clock(WINDOWS_SAVE_DELAY - Duration::from_millis(1));
        cx.run_until_parked();
        settled(cx, &link);
        assert_eq!(sets(&fake), before, "rien avant 500 ms");
        cx.executor().advance_clock(Duration::from_millis(1));
        until(cx, "écrit", |_| sets(&fake) == before + 1);
        let want = RightState {
            open: true,
            panel: "changes".into(),
            width: 300.,
        };
        assert_eq!(stored_right(&fake, &win.0), Some(want));

        // Relance : sortie, fenêtres fermées, liaison neuve, `launch` sur le même démon.
        link.update(cx, |l, _| l.begin_quit());
        let flush = link.update(cx, |l, cx| l.flush_all(cx));
        let flush = cx.update(|cx| cx.foreground_executor().spawn(flush));
        wait(cx, flush);
        for (_, handle, _) in link.read_with(cx, |l, _| l.shells()) {
            cx.update(|cx| handle.update(cx, |_, w, _| w.remove_window()))
                .unwrap();
        }
        cx.run_until_parked();
        drop(link);
        cx.update(|cx| drop(cx.remove_global::<LinkHandle>()));
        let link = cx.update(|cx| Link::install(fake.paths(), cx));
        cx.update(|cx| crate::windows::launch(cx, |_, _| {}));
        let again = first(cx, &link);
        assert_eq!(again.0, win.0);
        let state = bar(cx, &again).read_with(cx, |b, _| (b.open, b.panel, b.width));
        assert_eq!(state, (true, Panel::Changes, 300.));
        let mut vcx = frame(cx, again.1);
        assert_eq!(width(&mut vcx, "right-bar"), px(300.));
    }

    /// F6 depuis la zone principale : barre fermée, la barre d'état ; ouverte, la barre de droite,
    /// puis Maj-F6 rend la zone principale.
    #[gpui::test]
    fn f6_reaches_right_bar_when_open(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[], Vec::new());
        let (_link, win) = launched_win(cx, &fake);
        let shell = win.2.clone();
        let mut vcx = frame(cx, win.1);
        vcx.update(|window, _| window.activate_window());
        let from_main = |vcx: &mut VisualTestContext| {
            vcx.update(|window, cx| {
                let main = shell.read(cx).region(Region::Main).clone();
                window.focus(&main, cx);
            });
            vcx.run_until_parked();
            vcx.simulate_keystrokes("f6");
            vcx.run_until_parked();
            focused(&shell, vcx)
        };
        assert_eq!(
            from_main(&mut vcx),
            Some(Region::StatusBar),
            "fermée : sautée"
        );
        let right = bar(cx, &win);
        let mut vcx = frame(cx, win.1);
        right.update(&mut vcx, |b, cx| b.toggle(cx));
        vcx.run_until_parked();
        assert_eq!(from_main(&mut vcx), Some(Region::RightBar));
        vcx.simulate_keystrokes("shift-f6");
        vcx.run_until_parked();
        assert_eq!(focused(&shell, &mut vcx), Some(Region::Main));
    }

    /// Fenêtre d'onglets restaurée (J4c, tâche 4) : aucune barre de droite, rien de peint ; la
    /// complète en a une.
    #[gpui::test]
    fn no_right_bar_in_tab_window(cx: &mut TestAppContext) {
        const LAB: &str = r#"{"v":2,"tabs":[{"id":"t-l1","tree":{"terminal":"l1","active":true}},
            {"id":"t-l2","window":"w-2","tree":{"terminal":"l2","active":true}}],"active":"t-l1"}"#;
        const DOC: &str = r#"{"windows":[{"id":"w-1","kind":"full","space":"lab",
            "bounds":{"x":40,"y":60,"w":1000,"h":700},"state":"windowed"},
            {"id":"w-2","kind":"tabs","space":"lab","active_tab":"t-l2",
            "bounds":{"x":80,"y":90,"w":700,"h":500},"state":"windowed"}]}"#;
        let fake = Fake::new(
            cx,
            &[("ws:lab", LAB), ("ui.windows", DOC)],
            vec![in_space("l1", "lab"), in_space("l2", "lab")],
        );
        let link = launched(cx, &fake);
        until(cx, "deux fenêtres", |cx| {
            link.read_with(cx, |l, _| l.shells().len() == 2)
        });
        let wins = link.read_with(cx, |l, _| l.shells());
        let (full, tabs) = (&wins[0], &wins[1]);
        assert_eq!(tabs.2.read_with(cx, |s, _| s.kind), WinKind::Tabs);
        assert!(full.2.read_with(cx, |s, _| s.right_bar.is_some()));
        assert!(tabs.2.read_with(cx, |s, _| s.right_bar.is_none()));
        let mut vcx = frame(cx, tabs.1);
        assert!(vcx.debug_bounds("right-bar-band").is_none());
        // ⌘L (tâche 12) n'y fait rien.
        vcx.simulate_keystrokes(TOGGLE_RIGHT);
        vcx.run_until_parked();
        assert!(vcx.debug_bounds("right-bar").is_none());
        assert!(tabs.2.read_with(cx, |s, _| s.right_bar.is_none()));
        // Valider, Modifier : pas de message ici, un toast le dit.
        crate::source_control::tests::clear_toasts();
        for action in [
            Box::new(GitCommit) as Box<dyn gpui::Action>,
            Box::new(GitAmend),
        ] {
            vcx.update(|window, cx| window.dispatch_action(action, cx));
            vcx.run_until_parked();
        }
        assert_eq!(
            crate::source_control::tests::toasts(),
            [crate::source_control::FULL_WINDOW_ONLY; 2]
        );
    }

    /// ⌘L (Ctrl+Maj+L hors macOS) : la barre de droite s'ouvre et prend le focus ; encore, elle se
    /// ferme et le focus revient à la zone principale.
    #[gpui::test]
    fn cmd_l_toggles_right_bar(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[], Vec::new());
        let (_link, win) = launched_win(cx, &fake);
        let shell = win.2.clone();
        let mut vcx = frame(cx, win.1);
        vcx.update(|window, cx| {
            let main = shell.read(cx).region(Region::Main).clone();
            window.focus(&main, cx);
        });
        vcx.simulate_keystrokes(TOGGLE_RIGHT);
        vcx.run_until_parked();
        assert!(bar(cx, &win).read_with(cx, |b, _| b.open), "ouverte");
        let mut vcx = frame(cx, win.1);
        assert!(vcx.debug_bounds("right-bar").is_some());
        assert_eq!(focused(&shell, &mut vcx), Some(Region::RightBar));
        vcx.simulate_keystrokes(TOGGLE_RIGHT);
        vcx.run_until_parked();
        assert!(!bar(cx, &win).read_with(cx, |b, _| b.open), "fermée");
        let mut vcx = frame(cx, win.1);
        assert_eq!(focused(&shell, &mut vcx), Some(Region::Main));
    }

    /// La bande au clavier : son onglet « Modifications » est un arrêt de tabulation ; Entrée
    /// (appui puis relâche) ouvre la barre.
    #[gpui::test]
    fn band_reachable_by_keyboard(cx: &mut TestAppContext) {
        use crate::test_support::a11y_tree;
        let fake = Fake::new(cx, &[], Vec::new());
        let (_link, win) = launched_win(cx, &fake);
        let mut vcx = frame(cx, win.1);
        vcx.update(|window, _| window.activate_window());
        vcx.simulate_accessibility_activation();
        let mut reached = false;
        for _ in 0..80 {
            vcx.simulate_keystrokes("tab");
            let mut f = frame(cx, win.1);
            let (nodes, focus) = a11y_tree(&mut f);
            let node = focus.and_then(|k| nodes.get(&k).cloned());
            let tab = node.is_some_and(|n| {
                n["aria"]["label"].as_str() == Some(Panel::Changes.label())
                    && n["aria"]["role"] == "Tab"
            });
            if tab {
                reached = true;
                let enter = gpui::Keystroke::parse("enter").unwrap();
                f.simulate_event(gpui::KeyDownEvent {
                    keystroke: enter.clone(),
                    is_held: false,
                    prefer_character_input: false,
                });
                f.simulate_event(gpui::KeyUpEvent { keystroke: enter });
                f.run_until_parked();
                break;
            }
        }
        assert!(reached, "l'onglet de la bande, atteint par Tab");
        assert!(bar(cx, &win).read_with(cx, |b, _| b.open), "Entrée l'ouvre");
    }

    /// ⌘Z (Ctrl-Z hors macOS) dans la liste du panneau : `GitUndo { dry_run }` ; dans le message,
    /// l'annulation du texte, aucune requête.
    #[gpui::test]
    fn cmd_z_undoes_in_panel_but_not_in_message(cx: &mut TestAppContext) {
        use crate::source_control::tests::{git_fake, opened, painted, select, set_status};
        use nyris_protocol::v1::request::Method;
        let undo = if cfg!(target_os = "macos") {
            "cmd-z"
        } else {
            "ctrl-z"
        };
        let fake = git_fake(cx);
        set_status(&fake, Vec::new());
        let o = opened(cx, &fake);
        let dry_runs = |fake: &Fake| {
            fake.sent(|m| match m {
                Method::GitUndo(u) => Some(u.dry_run),
                _ => None,
            })
        };
        let mut vcx = painted(cx, &o);
        let message = o.panel.read_with(&vcx, |p, _| p.message.clone());
        vcx.update(|window, cx| message.update(cx, |s, cx| s.focus(window, cx)));
        vcx.run_until_parked();
        vcx.simulate_input("ab");
        vcx.simulate_keystrokes(undo);
        vcx.run_until_parked();
        let text = message.read_with(&vcx, |s, _| s.value().to_string());
        assert_ne!(text, "ab", "le texte est annulé");
        barrier(cx, &fake.conn);
        assert!(
            dry_runs(&fake).is_empty(),
            "aucune requête depuis le message"
        );
        let mut vcx = painted(cx, &o);
        select(&mut vcx, &o, "staged");
        vcx.simulate_keystrokes(undo);
        until(cx, "annulation demandée", |_| dry_runs(&fake) == [true]);
    }

    /// À 200 % : bande peinte 80 px, largeur enregistrée 320 peinte 640, barre de gauche 280
    /// peinte 560 ; `ui.windows` non réécrit par le zoom.
    #[gpui::test]
    fn right_bar_scales_with_zoom(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[], Vec::new());
        let (link, win) = launched_win(cx, &fake);
        cx.simulate_window_resize(win.1, size(px(2000.), px(1000.)));
        bar(cx, &win).update(cx, |b, cx| b.toggle(cx));
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        cx.run_until_parked();
        settled(cx, &link);
        let written = sets(&fake);
        let mut vcx = frame(cx, win.1);
        assert_eq!(width(&mut vcx, "right-bar-band"), px(40.));
        assert_eq!(width(&mut vcx, "right-bar"), px(320.));
        assert_eq!(width(&mut vcx, "sidebar-panel"), px(280.));
        vcx.update(|_, cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        let mut vcx = frame(cx, win.1);
        assert_eq!(width(&mut vcx, "right-bar-band"), px(80.));
        assert_eq!(width(&mut vcx, "right-bar"), px(640.));
        assert_eq!(width(&mut vcx, "sidebar-panel"), px(560.));
        assert_eq!(bar(cx, &win).read_with(cx, |b, _| b.width), 320.);
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY * 2);
        cx.run_until_parked();
        settled(cx, &link);
        assert_eq!(sets(&fake), written, "ui.windows non réécrit");
    }

    /// Poignée de la barre de droite glissée de 200 px à 200 %, barre de gauche fermée : la largeur
    /// relâchée enregistrée à 100 % ((640 + 200) / 2 = 420), une seule écriture d'`ui.windows` ; la
    /// largeur de la barre de gauche, fermée, reste la sienne.
    #[gpui::test]
    fn right_handle_release_writes_width_at_100(cx: &mut TestAppContext) {
        use gpui::{Modifiers, MouseButton, point};
        let fake = Fake::new(cx, &[], Vec::new());
        let (link, win) = launched_win(cx, &fake);
        cx.simulate_window_resize(win.1, size(px(2000.), px(1000.)));
        bar(cx, &win).update(cx, |b, cx| b.toggle(cx));
        crate::windows::tests::in_win(cx, &win, |s, w, cx| s.toggle_sidebar(w, cx));
        cx.update(|cx| nyris_ui::zoom::set_ui_zoom(2.0, cx));
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        cx.run_until_parked();
        settled(cx, &link);
        let written = sets(&fake);
        let projects = win.2.read_with(cx, |s, _| s.projects.clone());
        let left = projects.read_with(cx, |m, _| m.state().width);
        let mut vcx = frame(cx, win.1);
        assert_eq!(width(&mut vcx, "right-bar"), px(640.));
        let edge = vcx.debug_bounds("right-bar").unwrap().left();
        let (y, none) = (px(400.), Modifiers::default());
        vcx.simulate_mouse_down(point(edge - px(2.), y), MouseButton::Left, none);
        vcx.simulate_mouse_move(point(edge - px(10.), y), Some(MouseButton::Left), none);
        vcx.simulate_mouse_move(point(edge - px(200.), y), Some(MouseButton::Left), none);
        vcx.simulate_mouse_up(point(edge - px(200.), y), MouseButton::Left, none);
        vcx.run_until_parked();
        assert_eq!(bar(cx, &win).read_with(cx, |b, _| b.width), 420.);
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        until(cx, "écrit", |_| sets(&fake) > written);
        settled(cx, &link);
        assert_eq!(sets(&fake), written + 1, "une écriture");
        assert_eq!(stored_right(&fake, &win.0).map(|r| r.width), Some(420.));
        assert_eq!(projects.read_with(cx, |m, _| m.state().width), left);
    }

    /// Fenêtre de 1000 px à 100 %, barre de gauche ouverte (280) : la poignée tirée tout à gauche
    /// s'arrête au maximum, 1000 − 320 − 280 − bande de 40 = 360, enregistré tel quel.
    #[gpui::test]
    fn right_width_max_counts_the_band(cx: &mut TestAppContext) {
        use gpui::{Modifiers, MouseButton, point};
        let fake = Fake::new(cx, &[], Vec::new());
        let (link, win) = launched_win(cx, &fake);
        cx.simulate_window_resize(win.1, size(px(1000.), px(700.)));
        bar(cx, &win).update(cx, |b, cx| b.toggle(cx));
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        cx.run_until_parked();
        settled(cx, &link);
        let mut vcx = frame(cx, win.1);
        assert_eq!(width(&mut vcx, "sidebar-panel"), px(280.));
        let edge = vcx.debug_bounds("right-bar").unwrap().left();
        let (y, none) = (px(400.), Modifiers::default());
        let far = px(300.);
        vcx.simulate_mouse_down(point(edge - px(2.), y), MouseButton::Left, none);
        vcx.simulate_mouse_move(point(edge - px(10.), y), Some(MouseButton::Left), none);
        vcx.simulate_mouse_move(point(far, y), Some(MouseButton::Left), none);
        vcx.simulate_mouse_up(point(far, y), MouseButton::Left, none);
        vcx.run_until_parked();
        assert_eq!(bar(cx, &win).read_with(cx, |b, _| b.width), 360.);
        cx.executor().advance_clock(WINDOWS_SAVE_DELAY);
        cx.run_until_parked();
        settled(cx, &link);
        assert_eq!(stored_right(&fake, &win.0).map(|r| r.width), Some(360.));
    }

    /// ⌘⇧I (Ctrl+Maj+I hors macOS) : la barre s'ouvre sur Ports, dont la liste prend le focus ; F6
    /// depuis la zone principale y revient ; encore ⌘⇧I, la barre se ferme et le focus revient.
    #[gpui::test]
    fn cmd_shift_i_opens_ports(cx: &mut TestAppContext) {
        let toggle = if cfg!(target_os = "macos") {
            "cmd-shift-i"
        } else {
            "ctrl-shift-i"
        };
        let caps = [
            J5[0],
            J5[1],
            J5[2],
            J5[3],
            J5[4],
            nyris_protocol::CAP_UPKEEP,
        ];
        let fake = Fake::with(cx, &caps, &[], Vec::new());
        let (_link, win) = launched_win(cx, &fake);
        let shell = win.2.clone();
        let mut vcx = frame(cx, win.1);
        vcx.update(|window, cx| {
            window.activate_window();
            let main = shell.read(cx).region(Region::Main).clone();
            window.focus(&main, cx);
        });
        vcx.simulate_keystrokes(toggle);
        vcx.run_until_parked();
        let state = bar(cx, &win).read_with(cx, |b, cx| (b.open, b.current(cx)));
        assert_eq!(state, (true, Panel::Ports));
        let list = bar(cx, &win).read_with(cx, |b, cx| b.ports.read(cx).list_focus.clone());
        let mut vcx = frame(cx, win.1);
        assert!(vcx.debug_bounds("ports-panel").is_some());
        assert!(
            vcx.update(|window, _| list.is_focused(window)),
            "liste de Ports"
        );
        // F6 depuis la zone principale : la liste de Ports, pas celle de Modifications.
        vcx.update(|window, cx| {
            let main = shell.read(cx).region(Region::Main).clone();
            window.focus(&main, cx);
        });
        vcx.run_until_parked();
        vcx.simulate_keystrokes("f6");
        let mut vcx = frame(cx, win.1);
        assert!(
            vcx.update(|window, _| list.is_focused(window)),
            "F6 : Ports"
        );
        vcx.simulate_keystrokes(toggle);
        vcx.run_until_parked();
        assert!(!bar(cx, &win).read_with(cx, |b, _| b.open), "fermée");
        let mut vcx = frame(cx, win.1);
        assert_eq!(focused(&shell, &mut vcx), Some(Region::Main));
    }

    /// Démon J5 sans `workspace.upkeep.v1` : pas d'icône Ports ; un panneau Ports enregistré montre
    /// Modifications (l'état gardé tel quel) ; ⌘⇧I le dit par un toast.
    #[gpui::test]
    fn old_daemon_has_no_ports_icon(cx: &mut TestAppContext) {
        let fake = Fake::new(cx, &[], Vec::new());
        let (_link, win) = launched_win(cx, &fake);
        let mut vcx = frame(cx, win.1);
        assert!(vcx.debug_bounds("right-bar-tab-changes").is_some());
        assert!(vcx.debug_bounds("right-bar-tab-ports").is_none());
        bar(cx, &win).update(cx, |b, cx| b.reveal(Panel::Ports, cx));
        let mut vcx = frame(cx, win.1);
        assert!(vcx.debug_bounds("scm-panel").is_some());
        assert!(vcx.debug_bounds("ports-panel").is_none());
        assert_eq!(bar(cx, &win).read_with(cx, |b, _| b.panel), Panel::Ports);
        crate::source_control::tests::clear_toasts();
        vcx.dispatch_action(TogglePortsPanel);
        vcx.run_until_parked();
        assert_eq!(
            crate::source_control::tests::toasts(),
            [crate::daemon_link::NO_UPKEEP]
        );
        assert!(
            fake.sent(
                |m| matches!(m, nyris_protocol::v1::request::Method::PortsList(_)).then_some(())
            )
            .is_empty()
        );
    }

    /// Toasts « Démon trop ancien » montrés à la connexion d'un démon aux capacités `caps`.
    fn old_daemon_toasts(cx: &mut TestAppContext, caps: &[&str]) -> Vec<String> {
        let fake = Fake::with(cx, caps, &[], Vec::new());
        let (_shell, cx) = super::tests::setup(cx, "[]");
        let link = cx.update(|_, cx| Link::global(cx)).unwrap();
        link.update(cx, |l, cx| {
            for load in l.connected(fake.conn.clone(), false, cx) {
                load.detach();
            }
        });
        until(cx, "prête", |cx| link.read_with(cx, |l, _| l.ready()));
        crate::daemon_link::OLD_DAEMON_TOASTS.with(|t| t.borrow().clone())
    }

    /// Démon J5 (sans `agent.v1`) : le toast « Démon trop ancien » des agents (spec J6 §3).
    #[gpui::test]
    fn old_daemon_without_agents_toasts(cx: &mut TestAppContext) {
        let toasts = old_daemon_toasts(cx, &crate::daemon_link::tests::J5);
        assert_eq!(toasts, [crate::daemon_link::NO_AGENT]);
    }

    /// Démon J6a (`agent.v1`) : aucun toast « Démon trop ancien ».
    #[gpui::test]
    fn agent_daemon_has_no_old_toast(cx: &mut TestAppContext) {
        let mut caps = crate::daemon_link::tests::J5.to_vec();
        caps.push(nyris_protocol::CAP_AGENT);
        assert!(old_daemon_toasts(cx, &caps).is_empty());
    }

    /// Démon J4 (`layout.tabs.v1` sans `git.v1`) : barre absente, même ouverte ; un toast « Démon
    /// trop ancien : git indisponible » avec « Redémarrer le démon ».
    #[gpui::test]
    fn old_daemon_hides_right_bar(cx: &mut TestAppContext) {
        let fake = Fake::with(cx, &J4, &[], Vec::new());
        let (shell, cx) = super::tests::setup(cx, "[]");
        let link = cx.update(|_, cx| Link::global(cx)).unwrap();
        link.update(cx, |l, cx| {
            for load in l.connected(fake.conn.clone(), false, cx) {
                load.detach();
            }
        });
        until(cx, "prête", |cx| link.read_with(cx, |l, _| l.ready()));
        super::tests::frame(cx);
        assert!(cx.debug_bounds("right-bar-band").is_none());
        crate::daemon_link::OLD_DAEMON_TOASTS.with(|t| {
            assert_eq!(*t.borrow(), [crate::daemon_link::NO_GIT]);
        });
        // D'autres toasts peuvent paraître (harnais sans réglages) : seul celui-ci compte.
        assert!(cx.debug_bounds("restart-daemon").is_some());
        let right = shell.read_with(cx, |s, _| s.right_bar.clone()).unwrap();
        right.update(cx, |b, cx| b.toggle(cx));
        super::tests::frame(cx);
        assert!(cx.debug_bounds("right-bar").is_none());
        assert!(cx.debug_bounds("right-bar-band").is_none());
    }
}
