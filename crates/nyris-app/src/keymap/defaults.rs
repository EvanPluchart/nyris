//! Raccourcis par défaut, par OS.
//!
//! ⌘⌥T (nouvel onglet d'agent, macOS seulement) repris d'Orca (MIT, « Copyright (c) 2026 Lovecast
//! Inc. », commit `aa011193`) : `tab.newAgent`. Valeur seulement, code écrit pour Nyris.

use gpui::{Action, NoAction};

use crate::agents::launch_dialog::{NextField as AgentNextField, PrevField as AgentPrevField};
use crate::commands::{
    AddProject, ClosePane, CloseTab, CloseWindow, DeleteWorkspace, FocusNextPane, FocusNextRegion,
    FocusPrevPane, FocusPrevRegion, FontSizeDecrease, FontSizeIncrease, FontSizeReset, GitUndo,
    GoToTab1, GoToTab2, GoToTab3, GoToTab4, GoToTab5, GoToTab6, GoToTab7, GoToTab8, GoToTab9,
    GoToWorkspace1, GoToWorkspace2, GoToWorkspace3, GoToWorkspace4, GoToWorkspace5, GoToWorkspace6,
    GoToWorkspace7, GoToWorkspace8, GoToWorkspace9, MinimizeWindow, MoveTabLeft, MoveTabRight,
    NewAgentTab, NewTerminal, NewWindow, NewWorkspace, NextTab, NextTabSameKind, NextWorkspace,
    OpenGitGraph, OpenJumpPalette, OpenKeybindings, OpenPalette, OpenSettings, PrevTab,
    PrevTabSameKind, PrevWorkspace, Quit, RecentTab, RenameTab, RenameWorkspace, ShowSourceControl,
    SplitDown, SplitRight, TerminalCopy, TerminalFind, TerminalFindNext, TerminalFindPrevious,
    TerminalPaste, TerminalSelectAll, TerminalSelectMode, ToggleAllProjects,
    ToggleFloatingTerminal, ToggleFullScreen, TogglePortsPanel, ToggleRightSidebar, ToggleSidebar,
    ToggleZoomPane, ZoomIn, ZoomOut, ZoomReset,
};
use crate::conflict::ConflictSave;
use crate::diff::notes::DiffAddNote;
use crate::diff::{DiffFind, DiffNextHunk, DiffPrevHunk, DiffToggleWrap};
use crate::jump::{NextFilter, PrevFilter, SelectNext as JumpNext, SelectPrev as JumpPrev};
use crate::sidebar::nav::{
    CollapseOrParent, Confirm, DeleteSelected, ExpandOrChild, MoveDown, MoveUp, OpenMenu,
    SelectFirst, SelectLast, SelectNext, SelectPageDown, SelectPageUp, SelectPrev, ToggleCollapse,
};
use crate::status_bar::OpenMenu as OpenStatusMenu;
use crate::tab_bar::OpenMenu as OpenTabMenu;
use crate::tab_switcher::{
    RecentTabBack, SwitcherCancel, SwitcherConfirm, SwitcherNext, SwitcherPrev,
};

/// Système d'exploitation, au sens des raccourcis (pas de `gpui::OperatingSystem` : les défauts
/// se calculent sans `App`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::enum_variant_names)] // `MacOs` est le nom fixé par le plan J1b
pub enum Os {
    MacOs,
    Linux,
    Windows,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(target_os = "macos") {
            Os::MacOs
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

/// Frappes, action, contexte (`None` = global).
pub type Binding = (&'static str, Box<dyn Action>, Option<&'static str>);

/// Raccourcis par défaut de `os`. `KeyBinding::new` ne comprend pas `secondary-` : chaque
/// frappe est écrite en toutes lettres. L'app prend ⌘ sur macOS, Ctrl+Maj ailleurs pour ce qu'un
/// terminal attend en Ctrl+lettre (spec J2 §5.7 point 7) ; Ctrl seul reste au terminal.
pub fn default_bindings(os: Os) -> Vec<Binding> {
    let mac = os == Os::MacOs;
    let pick = |mac_keys, other_keys| if mac { mac_keys } else { other_keys };
    let mut bindings: Vec<Binding> = vec![
        // L'ordre compte : le dernier lié a la priorité à l'affichage (palette, barre de titre).
        // ⌘K, le raccourci annoncé partout, doit donc venir après ⌘⇧P.
        (
            pick("cmd-shift-p", "ctrl-shift-p"),
            Box::new(OpenPalette),
            None,
        ),
        (pick("cmd-k", "ctrl-shift-k"), Box::new(OpenPalette), None),
        (
            pick("cmd-j", "ctrl-shift-j"),
            Box::new(OpenJumpPalette),
            None,
        ),
        (pick("cmd-,", "ctrl-,"), Box::new(OpenSettings), None),
        (
            pick("cmd-shift-,", "ctrl-shift-,"),
            Box::new(OpenKeybindings),
            None,
        ),
        (pick("cmd-b", "ctrl-shift-b"), Box::new(ToggleSidebar), None),
        ("f6", Box::new(FocusNextRegion), None),
        ("shift-f6", Box::new(FocusPrevRegion), None),
        (
            pick("cmd-alt-right", "ctrl-alt-right"),
            Box::new(FocusNextRegion),
            None,
        ),
        (
            pick("cmd-alt-left", "ctrl-alt-left"),
            Box::new(FocusPrevRegion),
            None,
        ),
        // Onglets (spec J4 §5.10) : ⌘T ouvre un onglet ; ⌘W ferme l'onglet visé (sans onglet ou
        // barre masquée, la fenêtre), le panneau dans un terminal ou une vue (`ClosePane`
        // plus bas).
        (pick("cmd-t", "ctrl-shift-t"), Box::new(NewTerminal), None),
        (pick("cmd-w", "ctrl-shift-w"), Box::new(CloseTab), None),
        (
            pick("cmd-d", "ctrl-shift-d"),
            Box::new(SplitRight),
            Some("Terminal"),
        ),
        (
            pick("cmd-shift-d", "alt-shift-d"),
            Box::new(SplitDown),
            Some("Terminal"),
        ),
        (
            pick("cmd-w", "ctrl-shift-w"),
            Box::new(ClosePane),
            Some("Terminal"),
        ),
        (
            pick("cmd-alt-down", "ctrl-alt-down"),
            Box::new(FocusNextPane),
            Some("Terminal"),
        ),
        (
            pick("cmd-alt-up", "ctrl-alt-up"),
            Box::new(FocusPrevPane),
            Some("Terminal"),
        ),
        // Place d'une vue non terminal focalisée (J4b) : ⌘W ferme la vue, ⌘⌥↓/↑ changent de panneau
        // comme dans un terminal (sans les touches du shell : Tab y mène à « Fermer »).
        (
            pick("cmd-w", "ctrl-shift-w"),
            Box::new(ClosePane),
            Some("ViewSlot"),
        ),
        (
            pick("cmd-alt-down", "ctrl-alt-down"),
            Box::new(FocusNextPane),
            Some("ViewSlot"),
        ),
        (
            pick("cmd-alt-up", "ctrl-alt-up"),
            Box::new(FocusPrevPane),
            Some("ViewSlot"),
        ),
        // Zoom du panneau actif (Orca `terminal.expandPane`), partout : le bandeau l'annonce.
        (
            pick("cmd-shift-enter", "ctrl-shift-enter"),
            Box::new(ToggleZoomPane),
            None,
        ),
        // Terminal focalisé : ces touches vont au shell, pas au focus suivant de `Root` (Tab), au
        // menu contextuel de gpui-kit (Maj-F10) ni à la copie de `Root` (Ctrl-C hors macOS : SIGINT).
        ("tab", Box::new(NoAction), Some("Terminal")),
        ("shift-tab", Box::new(NoAction), Some("Terminal")),
        ("shift-f10", Box::new(NoAction), Some("Terminal")),
        // Presse-papiers du terminal : ⌘ sur macOS, Ctrl+Maj ailleurs (Ctrl-C reste SIGINT).
        (
            pick("cmd-c", "ctrl-shift-c"),
            Box::new(TerminalCopy),
            Some("Terminal"),
        ),
        (
            pick("cmd-a", "ctrl-shift-a"),
            Box::new(TerminalSelectAll),
            Some("Terminal"),
        ),
        // Mode marque de Windows Terminal : sélection au clavier.
        (
            pick("cmd-shift-m", "ctrl-shift-m"),
            Box::new(TerminalSelectMode),
            Some("Terminal"),
        ),
        // Recherche (Orca). Suivant et précédent : Entrée et Maj-Entrée dans le champ (événement
        // `PressEnter` de l'`Input`, qui lie ces touches plus bas que nous), ⌘G et ⌘⇧G sous macOS.
        (
            pick("cmd-f", "ctrl-shift-f"),
            Box::new(TerminalFind),
            Some("Terminal"),
        ),
        // Zoom de l'interface partout, taille de police dans un terminal (spec J4 §5.10) ; ⌘= (Ctrl+=)
        // affiché plutôt que ⌘+.
        (pick("cmd-+", "ctrl-+"), Box::new(ZoomIn), None),
        (pick("cmd-=", "ctrl-="), Box::new(ZoomIn), None),
        (pick("cmd--", "ctrl--"), Box::new(ZoomOut), None),
        (pick("cmd-0", "ctrl-0"), Box::new(ZoomReset), None),
        (
            pick("cmd-+", "ctrl-+"),
            Box::new(FontSizeIncrease),
            Some("Terminal"),
        ),
        (
            pick("cmd-=", "ctrl-="),
            Box::new(FontSizeIncrease),
            Some("Terminal"),
        ),
        (
            pick("cmd--", "ctrl--"),
            Box::new(FontSizeDecrease),
            Some("Terminal"),
        ),
        (
            pick("cmd-0", "ctrl-0"),
            Box::new(FontSizeReset),
            Some("Terminal"),
        ),
        // Terminal flottant, partout, terminal compris (Orca, `floatingTerminal.toggle`, Mod+Alt+A).
        (
            pick("cmd-alt-a", "ctrl-alt-a"),
            Box::new(ToggleFloatingTerminal),
            None,
        ),
        // Projets, partout (spec J3 §5.10).
        (pick("cmd-o", "ctrl-shift-o"), Box::new(AddProject), None),
        (
            pick("cmd-shift-down", "ctrl-shift-down"),
            Box::new(NextWorkspace),
            None,
        ),
        (
            pick("cmd-shift-up", "ctrl-shift-up"),
            Box::new(PrevWorkspace),
            None,
        ),
        (
            pick("cmd-alt-p", "ctrl-shift-h"),
            Box::new(ToggleAllProjects),
            None,
        ),
        // J3c : ⌘N n'est lié nulle part ailleurs (menus macOS, gpui-kit) ; Ctrl+Maj hors macOS.
        (pick("cmd-n", "ctrl-shift-n"), Box::new(NewWorkspace), None),
        (
            pick("cmd-shift-backspace", "ctrl-shift-backspace"),
            Box::new(DeleteWorkspace),
            None,
        ),
        // Barre de gauche, liste focalisée (spec J3 §5.10, Orca `use-keyboard.ts`). Un champ ou un
        // menu posé dans la barre prend son propre contexte et y lie `NoAction` à ces touches.
        ("up", Box::new(SelectPrev), Some("Sidebar")),
        ("down", Box::new(SelectNext), Some("Sidebar")),
        ("home", Box::new(SelectFirst), Some("Sidebar")),
        ("end", Box::new(SelectLast), Some("Sidebar")),
        ("pageup", Box::new(SelectPageUp), Some("Sidebar")),
        ("pagedown", Box::new(SelectPageDown), Some("Sidebar")),
        ("enter", Box::new(Confirm), Some("Sidebar")),
        ("left", Box::new(CollapseOrParent), Some("Sidebar")),
        ("right", Box::new(ExpandOrChild), Some("Sidebar")),
        ("space", Box::new(ToggleCollapse), Some("Sidebar")),
        // Menus de la barre (spec J3 §5.10) ; la touche menu de Windows (`VK_APPS`) aussi.
        ("f2", Box::new(RenameWorkspace), Some("Sidebar")),
        ("shift-f10", Box::new(OpenMenu), Some("Sidebar")),
        ("menu", Box::new(OpenMenu), Some("Sidebar")),
        // Suppression de la ligne sélectionnée : une action à part, un dialogue la suit toujours.
        ("delete", Box::new(DeleteSelected), Some("Sidebar")),
        // J3d : déplacer la carte ou l'en-tête sélectionné d'un rang (spec J3 §5.10).
        ("alt-up", Box::new(MoveUp), Some("Sidebar")),
        ("alt-down", Box::new(MoveDown), Some("Sidebar")),
    ];
    // Fermer la fenêtre : ⌘⇧W ; `alt-f4` sous Windows ; sous Linux, le gestionnaire de fenêtres.
    // Quitter : ⌘Q, Ctrl+Maj+Q sous Linux ; sous Windows, la palette ou la dernière fenêtre fermée.
    match os {
        Os::MacOs => {
            bindings.push(("cmd-shift-w", Box::new(CloseWindow), None));
            bindings.push(("cmd-q", Box::new(Quit), None));
            // Nouvelle fenêtre : ⌘⇧N sous macOS seulement (Ctrl+Maj+N est « Nouvel espace » ailleurs).
            bindings.push(("cmd-shift-n", Box::new(NewWindow), None));
            // Menu « Fenêtre » (C22) ; ailleurs, Ctrl-M est Entrée dans un terminal et F11 reste aux
            // programmes.
            bindings.push(("cmd-m", Box::new(MinimizeWindow), None));
            bindings.push(("ctrl-cmd-f", Box::new(ToggleFullScreen), None));
        }
        Os::Linux => bindings.push(("ctrl-shift-q", Box::new(Quit), None)),
        Os::Windows => bindings.push(("alt-f4", Box::new(CloseWindow), None)),
    }
    // Onglet suivant, précédent : le chemin qui marche sur toute disposition. Lié avant ⌘} ⌘{ :
    // sous macOS, la palette et les menus montrent ceux-là (le dernier lié l'emporte).
    bindings.push(("ctrl-pagedown", Box::new(NextTab), None));
    bindings.push(("ctrl-pageup", Box::new(PrevTab), None));
    // Ctrl-Tab : onglets récents, Ctrl sur les trois OS (aucun terminal n'en attend autre chose
    // qu'une tabulation). La surcouche ouverte, focalisée, prend les siennes.
    bindings.push(("ctrl-tab", Box::new(RecentTab), None));
    bindings.push(("ctrl-shift-tab", Box::new(RecentTabBack), None));
    bindings.push(("ctrl-tab", Box::new(SwitcherNext), Some("TabSwitcher")));
    bindings.push((
        "ctrl-shift-tab",
        Box::new(SwitcherPrev),
        Some("TabSwitcher"),
    ));
    bindings.push(("enter", Box::new(SwitcherConfirm), Some("TabSwitcher")));
    bindings.push(("escape", Box::new(SwitcherCancel), Some("TabSwitcher")));
    if mac {
        // La touche Suppr d'un clavier Mac ; fn-⌫ est `delete`.
        bindings.push(("backspace", Box::new(DeleteSelected), Some("Sidebar")));
        // ⌘⇧] / ⌘⇧[ tels que macOS les livre (C15) ; équivalents de touche (AZERTY : ⌘⇧ sur $ / ^).
        bindings.push(("cmd-}", Box::new(NextTab), None));
        bindings.push(("cmd-{", Box::new(PrevTab), None));
        // J4b : onglet de même sorte (⌘⌥] ⌘⌥[, AZERTY : ⌘⌥ sur $ / ^) ; panneau suivant, précédent
        // dans un terminal (⌘] ⌘[, Orca et iTerm), montrés plutôt que ⌘⌥↓ ⌘⌥↑ (liés après).
        bindings.push(("cmd-alt-]", Box::new(NextTabSameKind), None));
        bindings.push(("cmd-alt-[", Box::new(PrevTabSameKind), None));
        bindings.push(("cmd-]", Box::new(FocusNextPane), Some("Terminal")));
        bindings.push(("cmd-[", Box::new(FocusPrevPane), Some("Terminal")));
        bindings.push(("cmd-]", Box::new(FocusNextPane), Some("ViewSlot")));
        bindings.push(("cmd-[", Box::new(FocusPrevPane), Some("ViewSlot")));
        // Ctrl-R reste la recherche du shell : ⌘R sous macOS seulement.
        bindings.push(("cmd-r", Box::new(RenameTab), None));
        bindings.push(("backspace", Box::new(CloseTab), Some("TabBar")));
        // J6b : nouvel onglet d'agent, ⌘⌥T sous macOS seulement (Orca : `tab.newAgent`) ; aucun défaut
        // ailleurs : Ctrl-Alt est AltGr sous Windows et Ctrl-Alt-T ouvre un terminal sous Linux.
        bindings.push(("cmd-alt-t", Box::new(NewAgentTab), None));
    }
    // Palette de saut (J4d) : mêmes frappes partout, hors terminal (son champ a le focus).
    bindings.push(("ctrl-n", Box::new(JumpNext), Some("JumpPalette")));
    bindings.push(("ctrl-p", Box::new(JumpPrev), Some("JumpPalette")));
    bindings.push(("tab", Box::new(NextFilter), Some("JumpPalette")));
    bindings.push(("shift-tab", Box::new(PrevFilter), Some("JumpPalette")));
    // Champs d'agent (J6b) : Tab quitte l'invite multiligne au lieu d'y écrire une tabulation.
    bindings.push(("tab", Box::new(AgentNextField), Some("AgentFields > Input")));
    bindings.push((
        "shift-tab",
        Box::new(AgentPrevField),
        Some("AgentFields > Input"),
    ));
    // Barre d'onglets focalisée (spec J4 §5.10).
    bindings.push(("f2", Box::new(RenameTab), Some("TabBar")));
    bindings.push(("alt-left", Box::new(MoveTabLeft), Some("TabBar")));
    bindings.push(("alt-right", Box::new(MoveTabRight), Some("TabBar")));
    bindings.push(("delete", Box::new(CloseTab), Some("TabBar")));
    bindings.push(("shift-f10", Box::new(OpenTabMenu), Some("TabBar")));
    bindings.push(("menu", Box::new(OpenTabMenu), Some("TabBar")));
    // Barre d'état focalisée (F6) : son menu à cocher (J4d).
    bindings.push(("shift-f10", Box::new(OpenStatusMenu), Some("StatusBar")));
    bindings.push(("menu", Box::new(OpenStatusMenu), Some("StatusBar")));
    // Champ de renommage, menu de l'onglet et menu ▾ « Nouveau… » (`PopupMenu` du kit), posés dans
    // la barre : ses touches n'y vont pas (M3) ; celles de l'`Input`, plus profond, l'emportent.
    for context in ["TabRename", "TabMenu", "TabBar > PopupMenu"] {
        for keys in [
            "delete",
            "backspace",
            "alt-left",
            "alt-right",
            "f2",
            "shift-f10",
            "menu",
        ] {
            bindings.push((keys, Box::new(NoAction), Some(context)));
        }
    }
    // ⌘1–9 : Ctrl+chiffre hors macOS, que readline ne lie pas (spec J3 §5.10).
    let jumps: [(&str, &str, Box<dyn Action>); 9] = [
        ("cmd-1", "ctrl-1", Box::new(GoToWorkspace1)),
        ("cmd-2", "ctrl-2", Box::new(GoToWorkspace2)),
        ("cmd-3", "ctrl-3", Box::new(GoToWorkspace3)),
        ("cmd-4", "ctrl-4", Box::new(GoToWorkspace4)),
        ("cmd-5", "ctrl-5", Box::new(GoToWorkspace5)),
        ("cmd-6", "ctrl-6", Box::new(GoToWorkspace6)),
        ("cmd-7", "ctrl-7", Box::new(GoToWorkspace7)),
        ("cmd-8", "ctrl-8", Box::new(GoToWorkspace8)),
        ("cmd-9", "ctrl-9", Box::new(GoToWorkspace9)),
    ];
    for (mac_keys, other_keys, action) in jumps {
        bindings.push((pick(mac_keys, other_keys), action, None));
    }
    // Onglet 1–9 : Ctrl+chiffre sous macOS (⌘ reste aux espaces), Alt+chiffre ailleurs (Orca).
    let tabs: [Box<dyn Action>; 9] = [
        Box::new(GoToTab1),
        Box::new(GoToTab2),
        Box::new(GoToTab3),
        Box::new(GoToTab4),
        Box::new(GoToTab5),
        Box::new(GoToTab6),
        Box::new(GoToTab7),
        Box::new(GoToTab8),
        Box::new(GoToTab9),
    ];
    let mac_tabs = [
        "ctrl-1", "ctrl-2", "ctrl-3", "ctrl-4", "ctrl-5", "ctrl-6", "ctrl-7", "ctrl-8", "ctrl-9",
    ];
    let other_tabs = [
        "alt-1", "alt-2", "alt-3", "alt-4", "alt-5", "alt-6", "alt-7", "alt-8", "alt-9",
    ];
    for ((mac_keys, other_keys), action) in mac_tabs.into_iter().zip(other_tabs).zip(tabs) {
        bindings.push((pick(mac_keys, other_keys), action, None));
    }
    // Champ de renommage et menu posés dans la barre : ses touches de liste n'y vont pas (C7) ; le
    // menu garde Tab pour passer d'une entrée à l'autre sans en sortir.
    for context in ["SidebarEdit", "SidebarMenu"] {
        for keys in [
            "up",
            "down",
            "home",
            "end",
            "pageup",
            "pagedown",
            "enter",
            "left",
            "right",
            "space",
            "delete",
            "backspace",
            "alt-up",
            "alt-down",
        ] {
            bindings.push((keys, Box::new(NoAction), Some(context)));
        }
    }
    bindings.push(("tab", Box::new(NoAction), Some("SidebarMenu")));
    bindings.push(("shift-tab", Box::new(NoAction), Some("SidebarMenu")));
    if mac {
        bindings.push(("cmd-g", Box::new(TerminalFindNext), Some("TerminalSearch")));
        bindings.push((
            "cmd-shift-g",
            Box::new(TerminalFindPrevious),
            Some("TerminalSearch"),
        ));
    } else {
        bindings.push(("ctrl-c", Box::new(NoAction), Some("Terminal")));
        bindings.push(("shift-insert", Box::new(TerminalPaste), Some("Terminal")));
    }
    // Après Maj-Inser : Ctrl+Maj+V est celui qu'on affiche.
    bindings.push((
        pick("cmd-v", "ctrl-shift-v"),
        Box::new(TerminalPaste),
        Some("Terminal"),
    ));
    // Barre de droite et panneau « Modifications » (J5a, spec J5 §5.19) : Ctrl+Maj hors macOS (Ctrl-L
    // nu efface l'écran du shell) ; dans le champ de recherche du terminal, ⌘⇧G reste « précédent ».
    bindings.push((
        pick("cmd-l", "ctrl-shift-l"),
        Box::new(ToggleRightSidebar),
        None,
    ));
    bindings.push((
        pick("cmd-shift-g", "ctrl-shift-g"),
        Box::new(ShowSourceControl),
        None,
    ));
    // Panneau Ports (J5e, spec J5 §5.19) : ⌘⇧I, Ctrl+Maj+I hors macOS.
    bindings.push((
        pick("cmd-shift-i", "ctrl-shift-i"),
        Box::new(TogglePortsPanel),
        None,
    ));
    // Annuler la dernière opération git : dans le panneau seulement (exception Ctrl+lettre, aucun
    // terminal n'y vit) ; dans le message, l'`Input`, plus profond, annule le texte.
    bindings.push((
        pick("cmd-z", "ctrl-z"),
        Box::new(GitUndo),
        Some("SourceControl"),
    ));
    // Diff et vue de conflit (J5b, spec J5 §5.19). F7 (Fn sur un MacBook) : bloc suivant, précédent. Le
    // contexte `Diff` ne contient jamais de terminal : `ctrl-f` y est permis (exception Ctrl+lettre),
    // `ctrl-shift-a` y note la ligne et reste « Tout sélectionner » dans `Terminal`, `cmd-f` y cherche
    // dans le diff comme `TerminalFind` cherche dans le terminal. `ctrl-s` n'existe que dans `Conflict`.
    for context in ["Diff", "Conflict"] {
        bindings.push(("f7", Box::new(DiffNextHunk), Some(context)));
        bindings.push(("shift-f7", Box::new(DiffPrevHunk), Some(context)));
    }
    bindings.push((
        pick("cmd-shift-a", "ctrl-shift-a"),
        Box::new(DiffAddNote),
        Some("Diff"),
    ));
    bindings.push(("alt-z", Box::new(DiffToggleWrap), Some("Diff")));
    bindings.push((pick("cmd-f", "ctrl-f"), Box::new(DiffFind), Some("Diff")));
    bindings.push((
        pick("cmd-s", "ctrl-s"),
        Box::new(ConflictSave),
        Some("Conflict"),
    ));
    // Liste du panneau « Modifications » (J5a) : touches nues, jamais atteintes depuis le message.
    bindings.extend(crate::source_control::list::bindings(mac));
    // Graphe (J5c, spec J5 §5.19) : ⌘⇧H sous macOS, la palette ailleurs ; sa liste reprend les
    // déplacements de celle de J5a.
    if mac {
        bindings.push(("cmd-shift-h", Box::new(OpenGitGraph), None));
    }
    {
        use crate::source_control::list::{
            SelectFirst, SelectLast, SelectNext, SelectPageDown, SelectPageUp, SelectPrev,
        };
        let graph = Some("Graph");
        bindings.push(("down", Box::new(SelectNext), graph));
        bindings.push(("up", Box::new(SelectPrev), graph));
        bindings.push(("pagedown", Box::new(SelectPageDown), graph));
        bindings.push(("pageup", Box::new(SelectPageUp), graph));
        bindings.push(("home", Box::new(SelectFirst), graph));
        bindings.push(("end", Box::new(SelectLast), graph));
        // Rechercher (spec §5.19, exception Ctrl+lettre : aucun terminal dans `Graph`).
        bindings.push((
            pick("cmd-f", "ctrl-f"),
            Box::new(crate::graph::toolbar::GraphFind),
            graph,
        ));
        // Annuler la dernière action du graphe (même exception) ; menu de la ligne choisie.
        bindings.push((pick("cmd-z", "ctrl-z"), Box::new(GitUndo), graph));
        bindings.push(("shift-f10", Box::new(crate::graph::GraphRowMenu), graph));
        bindings.push(("menu", Box::new(crate::graph::GraphRowMenu), graph));
        // Liste des fichiers du détail : ↑/↓ de `Graph` y changent de fichier, Entrée ouvre son diff.
        bindings.push((
            "enter",
            Box::new(crate::source_control::list::OpenEntry),
            Some("GraphFiles"),
        ));
    }
    // Champ du message, frère de la liste : ses touches n'y vont pas (comme `SidebarEdit`).
    for keys in [
        "space",
        "enter",
        "alt-enter",
        "delete",
        "backspace",
        "up",
        "down",
        "pageup",
        "pagedown",
        "home",
        "end",
    ] {
        bindings.push((keys, Box::new(NoAction), Some("CommitMessage")));
    }
    bindings
}

#[cfg(test)]
mod tests {
    use gpui::Keystroke;

    use super::*;

    const ALL: [Os; 3] = [Os::MacOs, Os::Linux, Os::Windows];

    /// Table de la spec J1 §5.5 (mise à jour par la spec J2 §5.7 point 7, puis J4 §5.10) : (macOS,
    /// Linux, Windows, action, contexte) ; `""` : pas de raccourci sur cet OS.
    const SPEC: &[(&str, &str, &str, &str, Option<&str>)] = &[
        (
            "cmd-shift-p",
            "ctrl-shift-p",
            "ctrl-shift-p",
            "nyris::OpenPalette",
            None,
        ),
        (
            "cmd-k",
            "ctrl-shift-k",
            "ctrl-shift-k",
            "nyris::OpenPalette",
            None,
        ),
        ("cmd-,", "ctrl-,", "ctrl-,", "nyris::OpenSettings", None),
        (
            "cmd-shift-,",
            "ctrl-shift-,",
            "ctrl-shift-,",
            "nyris::OpenKeybindings",
            None,
        ),
        (
            "cmd-b",
            "ctrl-shift-b",
            "ctrl-shift-b",
            "nyris::ToggleSidebar",
            None,
        ),
        ("f6", "f6", "f6", "nyris::FocusNextRegion", None),
        (
            "shift-f6",
            "shift-f6",
            "shift-f6",
            "nyris::FocusPrevRegion",
            None,
        ),
        (
            "cmd-alt-right",
            "ctrl-alt-right",
            "ctrl-alt-right",
            "nyris::FocusNextRegion",
            None,
        ),
        (
            "cmd-alt-left",
            "ctrl-alt-left",
            "ctrl-alt-left",
            "nyris::FocusPrevRegion",
            None,
        ),
        // J4 §5.10 : ⌘W ferme l'onglet (sans onglet, la fenêtre) ; Linux laisse la fermeture de la
        // fenêtre au gestionnaire de fenêtres ; `alt-f4` passe de Quitter à Fermer la fenêtre.
        (
            "cmd-w",
            "ctrl-shift-w",
            "ctrl-shift-w",
            "nyris::CloseTab",
            None,
        ),
        // J4d : palette de saut ⌘J ; dans la palette, Ctrl-N / Ctrl-P et Tab / Maj-Tab (filtre).
        (
            "cmd-j",
            "ctrl-shift-j",
            "ctrl-shift-j",
            "nyris::OpenJumpPalette",
            None,
        ),
        (
            "ctrl-n",
            "ctrl-n",
            "ctrl-n",
            "jump::SelectNext",
            Some("JumpPalette"),
        ),
        (
            "ctrl-p",
            "ctrl-p",
            "ctrl-p",
            "jump::SelectPrev",
            Some("JumpPalette"),
        ),
        ("tab", "tab", "tab", "jump::NextFilter", Some("JumpPalette")),
        (
            "tab",
            "tab",
            "tab",
            "agent_fields::NextField",
            Some("AgentFields > Input"),
        ),
        (
            "shift-tab",
            "shift-tab",
            "shift-tab",
            "agent_fields::PrevField",
            Some("AgentFields > Input"),
        ),
        (
            "shift-tab",
            "shift-tab",
            "shift-tab",
            "jump::PrevFilter",
            Some("JumpPalette"),
        ),
        ("cmd-shift-w", "", "alt-f4", "nyris::CloseWindow", None),
        // J4c : nouvelle fenêtre, macOS seulement (`ctrl-shift-n` est `NewWorkspace` ailleurs).
        ("cmd-shift-n", "", "", "nyris::NewWindow", None),
        ("cmd-q", "ctrl-shift-q", "", "nyris::Quit", None),
        // J4d (C22) : menu « Fenêtre » de macOS ; ailleurs Ctrl-M est Entrée pour un terminal et F11
        // reste aux programmes.
        ("cmd-m", "", "", "nyris::MinimizeWindow", None),
        ("ctrl-cmd-f", "", "", "nyris::ToggleFullScreen", None),
        // Onglets (J4 §5.10) : `cmd-}` / `cmd-{`, ⌘⇧] / ⌘⇧[ tels que macOS les livre (C15).
        ("cmd-}", "", "", "nyris::NextTab", None),
        ("cmd-{", "", "", "nyris::PrevTab", None),
        (
            "ctrl-pagedown",
            "ctrl-pagedown",
            "ctrl-pagedown",
            "nyris::NextTab",
            None,
        ),
        (
            "ctrl-pageup",
            "ctrl-pageup",
            "ctrl-pageup",
            "nyris::PrevTab",
            None,
        ),
        // Ctrl-Tab (J4b) : onglets récents, Ctrl sur les trois OS ; la surcouche ouverte a les siennes.
        ("ctrl-tab", "ctrl-tab", "ctrl-tab", "nyris::RecentTab", None),
        (
            "ctrl-shift-tab",
            "ctrl-shift-tab",
            "ctrl-shift-tab",
            "tab_switcher::RecentTabBack",
            None,
        ),
        (
            "ctrl-tab",
            "ctrl-tab",
            "ctrl-tab",
            "tab_switcher::SwitcherNext",
            Some("TabSwitcher"),
        ),
        (
            "ctrl-shift-tab",
            "ctrl-shift-tab",
            "ctrl-shift-tab",
            "tab_switcher::SwitcherPrev",
            Some("TabSwitcher"),
        ),
        (
            "enter",
            "enter",
            "enter",
            "tab_switcher::SwitcherConfirm",
            Some("TabSwitcher"),
        ),
        (
            "escape",
            "escape",
            "escape",
            "tab_switcher::SwitcherCancel",
            Some("TabSwitcher"),
        ),
        ("ctrl-1", "alt-1", "alt-1", "nyris::GoToTab1", None),
        ("ctrl-2", "alt-2", "alt-2", "nyris::GoToTab2", None),
        ("ctrl-3", "alt-3", "alt-3", "nyris::GoToTab3", None),
        ("ctrl-4", "alt-4", "alt-4", "nyris::GoToTab4", None),
        ("ctrl-5", "alt-5", "alt-5", "nyris::GoToTab5", None),
        ("ctrl-6", "alt-6", "alt-6", "nyris::GoToTab6", None),
        ("ctrl-7", "alt-7", "alt-7", "nyris::GoToTab7", None),
        ("ctrl-8", "alt-8", "alt-8", "nyris::GoToTab8", None),
        ("ctrl-9", "alt-9", "alt-9", "nyris::GoToTab9", None),
        ("cmd-r", "", "", "nyris::RenameTab", None),
        (
            "cmd-shift-enter",
            "ctrl-shift-enter",
            "ctrl-shift-enter",
            "nyris::ToggleZoomPane",
            None,
        ),
        // J4b : onglet de même sorte (⌘⌥] / ⌘⌥[), panneau suivant / précédent dans un terminal
        // (⌘] / ⌘[, qui doublent ⌘⌥↓ / ⌘⌥↑ de J2) ; macOS seulement.
        ("cmd-alt-]", "", "", "nyris::NextTabSameKind", None),
        ("cmd-alt-[", "", "", "nyris::PrevTabSameKind", None),
        ("cmd-]", "", "", "nyris::FocusNextPane", Some("Terminal")),
        ("cmd-[", "", "", "nyris::FocusPrevPane", Some("Terminal")),
        // J6b : nouvel onglet d'agent (⌘⌥T) ; macOS seulement (Ctrl-Alt est AltGr sous Windows,
        // Ctrl-Alt-T ouvre un terminal sous Linux).
        ("cmd-alt-t", "", "", "nyris::NewAgentTab", None),
        // J4b T8 : la place d'une vue non terminal focalisée a les touches de panneau d'un terminal.
        (
            "cmd-w",
            "ctrl-shift-w",
            "ctrl-shift-w",
            "nyris::ClosePane",
            Some("ViewSlot"),
        ),
        (
            "cmd-alt-down",
            "ctrl-alt-down",
            "ctrl-alt-down",
            "nyris::FocusNextPane",
            Some("ViewSlot"),
        ),
        (
            "cmd-alt-up",
            "ctrl-alt-up",
            "ctrl-alt-up",
            "nyris::FocusPrevPane",
            Some("ViewSlot"),
        ),
        ("cmd-]", "", "", "nyris::FocusNextPane", Some("ViewSlot")),
        ("cmd-[", "", "", "nyris::FocusPrevPane", Some("ViewSlot")),
        // Barre d'onglets focalisée.
        ("f2", "f2", "f2", "nyris::RenameTab", Some("TabBar")),
        (
            "alt-left",
            "alt-left",
            "alt-left",
            "nyris::MoveTabLeft",
            Some("TabBar"),
        ),
        (
            "alt-right",
            "alt-right",
            "alt-right",
            "nyris::MoveTabRight",
            Some("TabBar"),
        ),
        (
            "delete",
            "delete",
            "delete",
            "nyris::CloseTab",
            Some("TabBar"),
        ),
        ("backspace", "", "", "nyris::CloseTab", Some("TabBar")),
        (
            "shift-f10",
            "shift-f10",
            "shift-f10",
            "tab_bar::OpenMenu",
            Some("TabBar"),
        ),
        ("menu", "menu", "menu", "tab_bar::OpenMenu", Some("TabBar")),
        (
            "shift-f10",
            "shift-f10",
            "shift-f10",
            "status_bar::OpenMenu",
            Some("StatusBar"),
        ),
        (
            "menu",
            "menu",
            "menu",
            "status_bar::OpenMenu",
            Some("StatusBar"),
        ),
        // Champ de renommage et menu de l'onglet, posés dans la barre : ses touches n'y vont pas (M3).
        (
            "delete",
            "delete",
            "delete",
            "zed::NoAction",
            Some("TabRename"),
        ),
        (
            "backspace",
            "backspace",
            "backspace",
            "zed::NoAction",
            Some("TabRename"),
        ),
        (
            "alt-left",
            "alt-left",
            "alt-left",
            "zed::NoAction",
            Some("TabRename"),
        ),
        (
            "alt-right",
            "alt-right",
            "alt-right",
            "zed::NoAction",
            Some("TabRename"),
        ),
        ("f2", "f2", "f2", "zed::NoAction", Some("TabRename")),
        (
            "shift-f10",
            "shift-f10",
            "shift-f10",
            "zed::NoAction",
            Some("TabRename"),
        ),
        ("menu", "menu", "menu", "zed::NoAction", Some("TabRename")),
        (
            "delete",
            "delete",
            "delete",
            "zed::NoAction",
            Some("TabMenu"),
        ),
        (
            "backspace",
            "backspace",
            "backspace",
            "zed::NoAction",
            Some("TabMenu"),
        ),
        (
            "alt-left",
            "alt-left",
            "alt-left",
            "zed::NoAction",
            Some("TabMenu"),
        ),
        (
            "alt-right",
            "alt-right",
            "alt-right",
            "zed::NoAction",
            Some("TabMenu"),
        ),
        ("f2", "f2", "f2", "zed::NoAction", Some("TabMenu")),
        (
            "shift-f10",
            "shift-f10",
            "shift-f10",
            "zed::NoAction",
            Some("TabMenu"),
        ),
        ("menu", "menu", "menu", "zed::NoAction", Some("TabMenu")),
        // Menu ▾ « Nouveau… » (`PopupMenu` du kit), posé dans la barre : de même.
        (
            "delete",
            "delete",
            "delete",
            "zed::NoAction",
            Some("TabBar > PopupMenu"),
        ),
        (
            "backspace",
            "backspace",
            "backspace",
            "zed::NoAction",
            Some("TabBar > PopupMenu"),
        ),
        (
            "alt-left",
            "alt-left",
            "alt-left",
            "zed::NoAction",
            Some("TabBar > PopupMenu"),
        ),
        (
            "alt-right",
            "alt-right",
            "alt-right",
            "zed::NoAction",
            Some("TabBar > PopupMenu"),
        ),
        (
            "f2",
            "f2",
            "f2",
            "zed::NoAction",
            Some("TabBar > PopupMenu"),
        ),
        (
            "shift-f10",
            "shift-f10",
            "shift-f10",
            "zed::NoAction",
            Some("TabBar > PopupMenu"),
        ),
        (
            "menu",
            "menu",
            "menu",
            "zed::NoAction",
            Some("TabBar > PopupMenu"),
        ),
        (
            "cmd-t",
            "ctrl-shift-t",
            "ctrl-shift-t",
            "nyris::NewTerminal",
            None,
        ),
        (
            "cmd-d",
            "ctrl-shift-d",
            "ctrl-shift-d",
            "nyris::SplitRight",
            Some("Terminal"),
        ),
        (
            "cmd-shift-d",
            "alt-shift-d",
            "alt-shift-d",
            "nyris::SplitDown",
            Some("Terminal"),
        ),
        (
            "cmd-w",
            "ctrl-shift-w",
            "ctrl-shift-w",
            "nyris::ClosePane",
            Some("Terminal"),
        ),
        (
            "cmd-alt-down",
            "ctrl-alt-down",
            "ctrl-alt-down",
            "nyris::FocusNextPane",
            Some("Terminal"),
        ),
        (
            "cmd-alt-up",
            "ctrl-alt-up",
            "ctrl-alt-up",
            "nyris::FocusPrevPane",
            Some("Terminal"),
        ),
        // Le terminal les reçoit : ni focus suivant (`Root`), ni menu contextuel, ni copie.
        ("tab", "tab", "tab", "zed::NoAction", Some("Terminal")),
        (
            "shift-tab",
            "shift-tab",
            "shift-tab",
            "zed::NoAction",
            Some("Terminal"),
        ),
        (
            "shift-f10",
            "shift-f10",
            "shift-f10",
            "zed::NoAction",
            Some("Terminal"),
        ),
        ("", "ctrl-c", "ctrl-c", "zed::NoAction", Some("Terminal")),
        (
            "cmd-c",
            "ctrl-shift-c",
            "ctrl-shift-c",
            "nyris::TerminalCopy",
            Some("Terminal"),
        ),
        (
            "cmd-v",
            "ctrl-shift-v",
            "ctrl-shift-v",
            "nyris::TerminalPaste",
            Some("Terminal"),
        ),
        (
            "",
            "shift-insert",
            "shift-insert",
            "nyris::TerminalPaste",
            Some("Terminal"),
        ),
        (
            "cmd-a",
            "ctrl-shift-a",
            "ctrl-shift-a",
            "nyris::TerminalSelectAll",
            Some("Terminal"),
        ),
        // Mode marque de Windows Terminal.
        (
            "cmd-shift-m",
            "ctrl-shift-m",
            "ctrl-shift-m",
            "nyris::TerminalSelectMode",
            Some("Terminal"),
        ),
        // Recherche (Orca) ; Entrée et Maj-Entrée viennent du champ (`PressEnter`), sans liaison.
        (
            "cmd-f",
            "ctrl-shift-f",
            "ctrl-shift-f",
            "nyris::TerminalFind",
            Some("Terminal"),
        ),
        (
            "cmd-g",
            "",
            "",
            "nyris::TerminalFindNext",
            Some("TerminalSearch"),
        ),
        (
            "cmd-shift-g",
            "",
            "",
            "nyris::TerminalFindPrevious",
            Some("TerminalSearch"),
        ),
        ("cmd-=", "ctrl-=", "ctrl-=", "nyris::ZoomIn", None),
        ("cmd-+", "ctrl-+", "ctrl-+", "nyris::ZoomIn", None),
        ("cmd--", "ctrl--", "ctrl--", "nyris::ZoomOut", None),
        ("cmd-0", "ctrl-0", "ctrl-0", "nyris::ZoomReset", None),
        (
            "cmd-=",
            "ctrl-=",
            "ctrl-=",
            "nyris::FontSizeIncrease",
            Some("Terminal"),
        ),
        (
            "cmd-+",
            "ctrl-+",
            "ctrl-+",
            "nyris::FontSizeIncrease",
            Some("Terminal"),
        ),
        (
            "cmd--",
            "ctrl--",
            "ctrl--",
            "nyris::FontSizeDecrease",
            Some("Terminal"),
        ),
        (
            "cmd-0",
            "ctrl-0",
            "ctrl-0",
            "nyris::FontSizeReset",
            Some("Terminal"),
        ),
        (
            "cmd-alt-a",
            "ctrl-alt-a",
            "ctrl-alt-a",
            "nyris::ToggleFloatingTerminal",
            None,
        ),
        // `TerminalClear`, `TerminalReset`, `CopyTerminalContext` : sans raccourci (Orca).
        // Projets (spec J3 §5.10).
        (
            "cmd-o",
            "ctrl-shift-o",
            "ctrl-shift-o",
            "nyris::AddProject",
            None,
        ),
        (
            "cmd-shift-down",
            "ctrl-shift-down",
            "ctrl-shift-down",
            "nyris::NextWorkspace",
            None,
        ),
        (
            "cmd-shift-up",
            "ctrl-shift-up",
            "ctrl-shift-up",
            "nyris::PrevWorkspace",
            None,
        ),
        ("cmd-1", "ctrl-1", "ctrl-1", "nyris::GoToWorkspace1", None),
        ("cmd-2", "ctrl-2", "ctrl-2", "nyris::GoToWorkspace2", None),
        ("cmd-3", "ctrl-3", "ctrl-3", "nyris::GoToWorkspace3", None),
        ("cmd-4", "ctrl-4", "ctrl-4", "nyris::GoToWorkspace4", None),
        ("cmd-5", "ctrl-5", "ctrl-5", "nyris::GoToWorkspace5", None),
        ("cmd-6", "ctrl-6", "ctrl-6", "nyris::GoToWorkspace6", None),
        ("cmd-7", "ctrl-7", "ctrl-7", "nyris::GoToWorkspace7", None),
        ("cmd-8", "ctrl-8", "ctrl-8", "nyris::GoToWorkspace8", None),
        ("cmd-9", "ctrl-9", "ctrl-9", "nyris::GoToWorkspace9", None),
        (
            "cmd-alt-p",
            "ctrl-shift-h",
            "ctrl-shift-h",
            "nyris::ToggleAllProjects",
            None,
        ),
        // Barre de gauche, liste focalisée (spec J3 §5.10) : mêmes touches partout.
        ("up", "up", "up", "sidebar::SelectPrev", Some("Sidebar")),
        (
            "down",
            "down",
            "down",
            "sidebar::SelectNext",
            Some("Sidebar"),
        ),
        (
            "home",
            "home",
            "home",
            "sidebar::SelectFirst",
            Some("Sidebar"),
        ),
        ("end", "end", "end", "sidebar::SelectLast", Some("Sidebar")),
        (
            "pageup",
            "pageup",
            "pageup",
            "sidebar::SelectPageUp",
            Some("Sidebar"),
        ),
        (
            "pagedown",
            "pagedown",
            "pagedown",
            "sidebar::SelectPageDown",
            Some("Sidebar"),
        ),
        (
            "enter",
            "enter",
            "enter",
            "sidebar::Confirm",
            Some("Sidebar"),
        ),
        (
            "left",
            "left",
            "left",
            "sidebar::CollapseOrParent",
            Some("Sidebar"),
        ),
        (
            "right",
            "right",
            "right",
            "sidebar::ExpandOrChild",
            Some("Sidebar"),
        ),
        (
            "space",
            "space",
            "space",
            "sidebar::ToggleCollapse",
            Some("Sidebar"),
        ),
        // Menus de la barre (tâche 8) ; la touche menu (`VK_APPS`) aussi, inerte sans elle.
        ("f2", "f2", "f2", "nyris::RenameWorkspace", Some("Sidebar")),
        (
            "shift-f10",
            "shift-f10",
            "shift-f10",
            "sidebar::OpenMenu",
            Some("Sidebar"),
        ),
        ("menu", "menu", "menu", "sidebar::OpenMenu", Some("Sidebar")),
        // Champ de renommage et menu posés dans la barre : ses touches n'y vont pas (C7) ; le menu
        // garde Tab pour lui.
        ("up", "up", "up", "zed::NoAction", Some("SidebarEdit")),
        ("down", "down", "down", "zed::NoAction", Some("SidebarEdit")),
        ("home", "home", "home", "zed::NoAction", Some("SidebarEdit")),
        ("end", "end", "end", "zed::NoAction", Some("SidebarEdit")),
        (
            "pageup",
            "pageup",
            "pageup",
            "zed::NoAction",
            Some("SidebarEdit"),
        ),
        (
            "pagedown",
            "pagedown",
            "pagedown",
            "zed::NoAction",
            Some("SidebarEdit"),
        ),
        (
            "enter",
            "enter",
            "enter",
            "zed::NoAction",
            Some("SidebarEdit"),
        ),
        ("left", "left", "left", "zed::NoAction", Some("SidebarEdit")),
        (
            "right",
            "right",
            "right",
            "zed::NoAction",
            Some("SidebarEdit"),
        ),
        (
            "space",
            "space",
            "space",
            "zed::NoAction",
            Some("SidebarEdit"),
        ),
        ("up", "up", "up", "zed::NoAction", Some("SidebarMenu")),
        ("down", "down", "down", "zed::NoAction", Some("SidebarMenu")),
        ("home", "home", "home", "zed::NoAction", Some("SidebarMenu")),
        ("end", "end", "end", "zed::NoAction", Some("SidebarMenu")),
        (
            "pageup",
            "pageup",
            "pageup",
            "zed::NoAction",
            Some("SidebarMenu"),
        ),
        (
            "pagedown",
            "pagedown",
            "pagedown",
            "zed::NoAction",
            Some("SidebarMenu"),
        ),
        (
            "enter",
            "enter",
            "enter",
            "zed::NoAction",
            Some("SidebarMenu"),
        ),
        ("left", "left", "left", "zed::NoAction", Some("SidebarMenu")),
        (
            "right",
            "right",
            "right",
            "zed::NoAction",
            Some("SidebarMenu"),
        ),
        (
            "space",
            "space",
            "space",
            "zed::NoAction",
            Some("SidebarMenu"),
        ),
        ("tab", "tab", "tab", "zed::NoAction", Some("SidebarMenu")),
        (
            "shift-tab",
            "shift-tab",
            "shift-tab",
            "zed::NoAction",
            Some("SidebarMenu"),
        ),
        // J3c : nouvel espace, partout (spec J3 §5.10).
        (
            "cmd-n",
            "ctrl-shift-n",
            "ctrl-shift-n",
            "nyris::NewWorkspace",
            None,
        ),
        // J3c : supprimer l'espace, partout ; la touche seule dans la liste (⌫ sous macOS seulement),
        // jamais dans un champ ou un menu de la barre.
        (
            "cmd-shift-backspace",
            "ctrl-shift-backspace",
            "ctrl-shift-backspace",
            "nyris::DeleteWorkspace",
            None,
        ),
        (
            "delete",
            "delete",
            "delete",
            "sidebar::DeleteSelected",
            Some("Sidebar"),
        ),
        (
            "backspace",
            "",
            "",
            "sidebar::DeleteSelected",
            Some("Sidebar"),
        ),
        (
            "delete",
            "delete",
            "delete",
            "zed::NoAction",
            Some("SidebarEdit"),
        ),
        (
            "backspace",
            "backspace",
            "backspace",
            "zed::NoAction",
            Some("SidebarEdit"),
        ),
        (
            "delete",
            "delete",
            "delete",
            "zed::NoAction",
            Some("SidebarMenu"),
        ),
        (
            "backspace",
            "backspace",
            "backspace",
            "zed::NoAction",
            Some("SidebarMenu"),
        ),
        // J3d : Alt-↑/↓ déplacent la ligne sélectionnée ; inertes dans le champ et le menu (C14).
        (
            "alt-up",
            "alt-up",
            "alt-up",
            "sidebar::MoveUp",
            Some("Sidebar"),
        ),
        (
            "alt-down",
            "alt-down",
            "alt-down",
            "sidebar::MoveDown",
            Some("Sidebar"),
        ),
        (
            "alt-up",
            "alt-up",
            "alt-up",
            "zed::NoAction",
            Some("SidebarEdit"),
        ),
        (
            "alt-down",
            "alt-down",
            "alt-down",
            "zed::NoAction",
            Some("SidebarEdit"),
        ),
        (
            "alt-up",
            "alt-up",
            "alt-up",
            "zed::NoAction",
            Some("SidebarMenu"),
        ),
        (
            "alt-down",
            "alt-down",
            "alt-down",
            "zed::NoAction",
            Some("SidebarMenu"),
        ),
        // Liste du panneau « Modifications » (J5a).
        (
            "space",
            "space",
            "space",
            "source_control::ToggleStage",
            Some("SourceControlList"),
        ),
        (
            "enter",
            "enter",
            "enter",
            "source_control::OpenEntry",
            Some("SourceControlList"),
        ),
        (
            "alt-enter",
            "alt-enter",
            "alt-enter",
            "source_control::OpenInSystemEditor",
            Some("SourceControlList"),
        ),
        (
            "delete",
            "delete",
            "delete",
            "source_control::DiscardEntry",
            Some("SourceControlList"),
        ),
        (
            "down",
            "down",
            "down",
            "source_control::SelectNext",
            Some("SourceControlList"),
        ),
        (
            "up",
            "up",
            "up",
            "source_control::SelectPrev",
            Some("SourceControlList"),
        ),
        (
            "pagedown",
            "pagedown",
            "pagedown",
            "source_control::SelectPageDown",
            Some("SourceControlList"),
        ),
        (
            "pageup",
            "pageup",
            "pageup",
            "source_control::SelectPageUp",
            Some("SourceControlList"),
        ),
        (
            "home",
            "home",
            "home",
            "source_control::SelectFirst",
            Some("SourceControlList"),
        ),
        (
            "end",
            "end",
            "end",
            "source_control::SelectLast",
            Some("SourceControlList"),
        ),
        (
            "backspace",
            "",
            "",
            "source_control::DiscardEntry",
            Some("SourceControlList"),
        ),
        // J5a (spec J5 §5.19) : barre de droite, Modifications ; ⌘Z (Ctrl-Z hors macOS) dans le
        // panneau seulement, jamais dans le message (l'`Input` l'annule) ; menu de la ligne.
        (
            "cmd-l",
            "ctrl-shift-l",
            "ctrl-shift-l",
            "nyris::ToggleRightSidebar",
            None,
        ),
        (
            "cmd-shift-g",
            "ctrl-shift-g",
            "ctrl-shift-g",
            "nyris::ShowSourceControl",
            None,
        ),
        // J5e : panneau Ports.
        (
            "cmd-shift-i",
            "ctrl-shift-i",
            "ctrl-shift-i",
            "nyris::TogglePortsPanel",
            None,
        ),
        (
            "cmd-z",
            "ctrl-z",
            "ctrl-z",
            "nyris::GitUndo",
            Some("SourceControl"),
        ),
        (
            "shift-f10",
            "shift-f10",
            "shift-f10",
            "source_control::OpenEntryMenu",
            Some("SourceControlList"),
        ),
        (
            "menu",
            "menu",
            "menu",
            "source_control::OpenEntryMenu",
            Some("SourceControlList"),
        ),
        // Graphe (J5c) : ⌘⇧H sous macOS seulement ; déplacements de J5a dans sa liste.
        ("cmd-shift-h", "", "", "nyris::OpenGitGraph", None),
        (
            "down",
            "down",
            "down",
            "source_control::SelectNext",
            Some("Graph"),
        ),
        (
            "up",
            "up",
            "up",
            "source_control::SelectPrev",
            Some("Graph"),
        ),
        (
            "pagedown",
            "pagedown",
            "pagedown",
            "source_control::SelectPageDown",
            Some("Graph"),
        ),
        (
            "pageup",
            "pageup",
            "pageup",
            "source_control::SelectPageUp",
            Some("Graph"),
        ),
        (
            "home",
            "home",
            "home",
            "source_control::SelectFirst",
            Some("Graph"),
        ),
        (
            "end",
            "end",
            "end",
            "source_control::SelectLast",
            Some("Graph"),
        ),
        // Rechercher dans le graphe (exception Ctrl+lettre de la spec §5.19 : aucun terminal dans `Graph`).
        (
            "cmd-f",
            "ctrl-f",
            "ctrl-f",
            "graph::GraphFind",
            Some("Graph"),
        ),
        // Annuler la dernière action du graphe (même exception) ; menu de la ligne choisie (J5c T8).
        ("cmd-z", "ctrl-z", "ctrl-z", "nyris::GitUndo", Some("Graph")),
        (
            "shift-f10",
            "shift-f10",
            "shift-f10",
            "graph::GraphRowMenu",
            Some("Graph"),
        ),
        ("menu", "menu", "menu", "graph::GraphRowMenu", Some("Graph")),
        // Liste des fichiers du détail du graphe (J5b + J5c) : Entrée ouvre le diff du fichier.
        (
            "enter",
            "enter",
            "enter",
            "source_control::OpenEntry",
            Some("GraphFiles"),
        ),
        // J5b (spec J5 §5.19) : le diff et la vue de conflit. `ctrl-shift-a` reste « Tout sélectionner »
        // dans `Terminal`, `cmd-f` / `ctrl-shift-f` la recherche du terminal ; `alt-z` est liée à la
        // touche, la frappe AZERTY (Option-Z, « Â ») la déclenche (`alt_z_azerty_recorded`).
        ("f7", "f7", "f7", "diff::DiffNextHunk", Some("Diff")),
        ("f7", "f7", "f7", "diff::DiffNextHunk", Some("Conflict")),
        (
            "shift-f7",
            "shift-f7",
            "shift-f7",
            "diff::DiffPrevHunk",
            Some("Diff"),
        ),
        (
            "shift-f7",
            "shift-f7",
            "shift-f7",
            "diff::DiffPrevHunk",
            Some("Conflict"),
        ),
        (
            "cmd-shift-a",
            "ctrl-shift-a",
            "ctrl-shift-a",
            "diff::DiffAddNote",
            Some("Diff"),
        ),
        (
            "alt-z",
            "alt-z",
            "alt-z",
            "diff::DiffToggleWrap",
            Some("Diff"),
        ),
        ("cmd-f", "ctrl-f", "ctrl-f", "diff::DiffFind", Some("Diff")),
        (
            "cmd-s",
            "ctrl-s",
            "ctrl-s",
            "conflict::ConflictSave",
            Some("Conflict"),
        ),
        // Champ du message (contexte `CommitMessage`, frère de la liste) : ses touches n'y vont pas.
        (
            "space",
            "space",
            "space",
            "zed::NoAction",
            Some("CommitMessage"),
        ),
        (
            "enter",
            "enter",
            "enter",
            "zed::NoAction",
            Some("CommitMessage"),
        ),
        (
            "alt-enter",
            "alt-enter",
            "alt-enter",
            "zed::NoAction",
            Some("CommitMessage"),
        ),
        (
            "delete",
            "delete",
            "delete",
            "zed::NoAction",
            Some("CommitMessage"),
        ),
        (
            "backspace",
            "backspace",
            "backspace",
            "zed::NoAction",
            Some("CommitMessage"),
        ),
        ("up", "up", "up", "zed::NoAction", Some("CommitMessage")),
        (
            "down",
            "down",
            "down",
            "zed::NoAction",
            Some("CommitMessage"),
        ),
        (
            "pageup",
            "pageup",
            "pageup",
            "zed::NoAction",
            Some("CommitMessage"),
        ),
        (
            "pagedown",
            "pagedown",
            "pagedown",
            "zed::NoAction",
            Some("CommitMessage"),
        ),
        (
            "home",
            "home",
            "home",
            "zed::NoAction",
            Some("CommitMessage"),
        ),
        ("end", "end", "end", "zed::NoAction", Some("CommitMessage")),
    ];

    #[test]
    fn defaults_cover_spec_table() {
        for (i, os) in ALL.into_iter().enumerate() {
            let mut expected: Vec<(&str, &str, Option<&str>)> = SPEC
                .iter()
                .map(|row| ([row.0, row.1, row.2][i], row.3, row.4))
                .filter(|(keys, ..)| !keys.is_empty())
                .collect();
            expected.sort();
            let bindings = default_bindings(os);
            let mut actual: Vec<(&str, &str, Option<&str>)> = bindings
                .iter()
                .map(|(keys, action, context)| (*keys, action.name(), *context))
                .collect();
            actual.sort();
            assert_eq!(actual, expected, "{os:?}");
        }
    }

    /// Liaisons de J5 (commandes « Git », actions `source_control::`, `diff::`, `conflict::`, `graph::`) :
    /// hors macOS, jamais de Ctrl+lettre nu en global ni dans `Terminal`. Liste blanche entière de la
    /// spec J5 §5.19 (J5b l'écrit toute, J5c n'a rien à y changer) : `ctrl-f` dans `Diff` et `Graph`,
    /// `ctrl-s` dans `Conflict`, `ctrl-z` dans `SourceControl` et `Graph`.
    #[test]
    fn no_j5_ctrl_letter_global_or_terminal() {
        const ALLOWED: &[(&str, &[&str])] = &[
            ("ctrl-f", &["Diff", "Graph"]),
            ("ctrl-s", &["Conflict"]),
            ("ctrl-z", &["SourceControl", "Graph"]),
        ];
        let git: Vec<&str> = crate::commands::commands()
            .into_iter()
            .chain(crate::commands::diff_commands())
            .filter(|c| c.category == "Git")
            .map(|c| c.action.name())
            .collect();
        let j5 = |name: &str| {
            git.contains(&name)
                || ["source_control::", "diff::", "conflict::", "graph::"]
                    .iter()
                    .any(|prefix| name.starts_with(prefix))
        };
        for os in [Os::Linux, Os::Windows] {
            let mut seen = Vec::new();
            for (keys, action, context) in default_bindings(os) {
                let name = action.name();
                if !j5(name) {
                    continue;
                }
                let stroke = Keystroke::parse(keys).unwrap();
                let m = stroke.modifiers;
                let ctrl_letter = m.control
                    && !(m.shift || m.alt || m.platform)
                    && stroke.key.len() == 1
                    && stroke.key.chars().all(|c| c.is_ascii_alphabetic());
                if !ctrl_letter {
                    continue;
                }
                let allowed = ALLOWED.iter().find(|(k, _)| *k == keys).map(|(_, c)| *c);
                assert!(
                    context.is_some_and(|c| allowed.is_some_and(|a| a.contains(&c))),
                    "{os:?} : {keys} → {name} en {context:?}"
                );
                seen.push((keys, name, context));
            }
            // Les cinq de J5a, J5b et J5c sont bien vues : le filtre ne laisse passer ni `diff::`, ni
            // `conflict::`, ni `graph::` sans les regarder.
            seen.sort();
            for expected in [
                ("ctrl-f", "diff::DiffFind", Some("Diff")),
                ("ctrl-f", "graph::GraphFind", Some("Graph")),
                ("ctrl-s", "conflict::ConflictSave", Some("Conflict")),
                ("ctrl-z", "nyris::GitUndo", Some("SourceControl")),
                ("ctrl-z", "nyris::GitUndo", Some("Graph")),
            ] {
                assert!(
                    seen.contains(&expected),
                    "{os:?} : {expected:?} dans {seen:?}"
                );
            }
        }
    }

    /// Espace et Entrée indexent et ouvrent dans la liste (`SourceControlList`) ; jamais dans
    /// `SourceControl`, qui contient aussi le message ; inertes dans `CommitMessage`.
    #[test]
    fn list_keys_only_in_list() {
        for os in ALL {
            let bindings = default_bindings(os);
            let names = |keys: &str, context: &str| -> Vec<&str> {
                bindings
                    .iter()
                    .filter(|(k, _, c)| *k == keys && *c == Some(context))
                    .map(|(_, a, _)| a.name())
                    .collect()
            };
            assert_eq!(
                names("space", "SourceControlList"),
                ["source_control::ToggleStage"]
            );
            assert_eq!(
                names("enter", "SourceControlList"),
                ["source_control::OpenEntry"]
            );
            for keys in ["space", "enter"] {
                assert!(names(keys, "SourceControl").is_empty(), "{os:?} : {keys}");
                assert_eq!(names(keys, "CommitMessage"), ["zed::NoAction"]);
            }
        }
    }

    /// ⌘⌥T (J6b, spec J6 §5.20) : « Nouvel onglet d'agent », global, sous macOS seulement ; aucune
    /// liaison de `NewAgentTab` ailleurs.
    #[test]
    fn cmd_alt_t_mac_only() {
        for os in ALL {
            let found: Vec<(&str, Option<&str>)> = default_bindings(os)
                .iter()
                .filter(|(_, action, _)| action.name() == "nyris::NewAgentTab")
                .map(|(keys, _, context)| (*keys, *context))
                .collect();
            let expected: &[(&str, Option<&str>)] = match os {
                Os::MacOs => &[("cmd-alt-t", None)],
                _ => &[],
            };
            assert_eq!(found, expected, "{os:?}");
        }
    }

    /// ⌘= / ⌘- / ⌘0 : la police dans un terminal, le zoom de l'interface partout ailleurs.
    #[test]
    fn font_bindings_only_in_terminal() {
        for os in ALL {
            for (keys, action, context) in default_bindings(os) {
                let name = action.name();
                if name.starts_with("nyris::FontSize") {
                    assert_eq!(context, Some("Terminal"), "{os:?} : {keys} → {name}");
                }
                if ["nyris::ZoomIn", "nyris::ZoomOut", "nyris::ZoomReset"].contains(&name) {
                    assert_eq!(context, None, "{os:?} : {keys} → {name}");
                }
            }
        }
    }

    /// Frappes dont la première est aussi liée seule (le chord ne pourrait jamais aboutir).
    fn shadowed_chords<'a>(keys: &[&'a str]) -> Vec<&'a str> {
        let singles: Vec<&str> = keys
            .iter()
            .copied()
            .filter(|k| k.split_whitespace().count() == 1)
            .collect();
        keys.iter()
            .copied()
            .filter(|k| {
                let mut parts = k.split_whitespace();
                let first = parts.next().unwrap_or_default();
                parts.next().is_some() && singles.contains(&first)
            })
            .collect()
    }

    #[test]
    fn no_default_chord_shadows_a_single_key() {
        // Le détecteur détecte bien…
        assert_eq!(
            shadowed_chords(&["cmd-k", "cmd-k cmd-s", "cmd-j cmd-s"]),
            ["cmd-k cmd-s"]
        );
        // …et les défauts n'en ont aucun.
        for os in ALL {
            let bindings = default_bindings(os);
            let keys: Vec<&str> = bindings.iter().map(|(keys, ..)| *keys).collect();
            assert_eq!(shadowed_chords(&keys), Vec::<&str>::new(), "{os:?}");
        }
    }

    /// Touches mortes AZERTY : ni `` ` `` ni `^` (ni `¨`) seuls ne produisent de caractère.
    #[test]
    fn no_dead_keys_in_defaults() {
        for os in ALL {
            for (keys, ..) in default_bindings(os) {
                for stroke in keys.split_whitespace() {
                    // Panique sur une frappe invalide : c'est aussi la vérification de syntaxe.
                    let parsed = Keystroke::parse(stroke).unwrap();
                    assert!(
                        !["`", "^", "¨"].contains(&parsed.key.as_str()),
                        "{os:?} : touche morte dans {keys}"
                    );
                }
            }
        }
    }

    /// Alt-←/→ déplacent l'onglet dans la barre seulement : jamais là où l'`Input` du kit les lie
    /// (mot précédent, suivant), ni hors de la barre ; inertes dans son champ et son menu.
    #[gpui::test]
    fn alt_arrows_only_in_tab_bar(cx: &mut gpui::TestAppContext) {
        for os in ALL {
            let mut found: Vec<(&str, &str, Option<&str>)> = default_bindings(os)
                .iter()
                .filter(|(keys, ..)| ["alt-left", "alt-right"].contains(keys))
                .map(|(keys, action, context)| (*keys, action.name(), *context))
                .collect();
            found.sort();
            assert_eq!(
                found,
                [
                    ("alt-left", "nyris::MoveTabLeft", Some("TabBar")),
                    ("alt-left", "zed::NoAction", Some("TabBar > PopupMenu")),
                    ("alt-left", "zed::NoAction", Some("TabMenu")),
                    ("alt-left", "zed::NoAction", Some("TabRename")),
                    ("alt-right", "nyris::MoveTabRight", Some("TabBar")),
                    ("alt-right", "zed::NoAction", Some("TabBar > PopupMenu")),
                    ("alt-right", "zed::NoAction", Some("TabMenu")),
                    ("alt-right", "zed::NoAction", Some("TabRename")),
                ],
                "{os:?}"
            );
        }
        // Le kit les lie dans un champ (`Input`), un contexte que `TabBar` ne recoupe pas.
        cx.update(|cx| {
            gpui_kit::init(cx);
            let keymap = cx.key_bindings();
            let keymap = keymap.borrow();
            let kit: Vec<String> = keymap
                .bindings()
                .filter(|b| {
                    let keys: Vec<String> = b
                        .keystrokes()
                        .iter()
                        .map(|k| k.inner().unparse(gpui::OperatingSystem::Linux))
                        .collect();
                    keys == ["alt-left"] || keys == ["alt-right"]
                })
                .filter_map(|b| b.predicate().map(|p| p.to_string()))
                .collect();
            // Le kit ne les lie que sous macOS (mot précédent, suivant) ; Ctrl-←/→ ailleurs.
            assert_eq!(
                !kit.is_empty(),
                cfg!(target_os = "macos"),
                "liaisons Alt-←/→ du kit : {kit:?}"
            );
            assert!(kit.iter().all(|p| !p.contains("TabBar")), "{kit:?}");
        });
    }

    /// ⌘[ / ⌘] : panneau précédent, suivant dans un terminal ou une vue seulement (macOS) ; jamais
    /// là où le kit les lie (un champ, par exemple).
    #[gpui::test]
    fn pane_brackets_in_terminal_and_view_on_mac(cx: &mut gpui::TestAppContext) {
        for os in ALL {
            let mut found: Vec<(&str, &str, Option<&str>)> = default_bindings(os)
                .iter()
                .filter(|(keys, ..)| ["cmd-[", "cmd-]"].contains(keys))
                .map(|(keys, action, context)| (*keys, action.name(), *context))
                .collect();
            found.sort();
            let expected: &[(&str, &str, Option<&str>)] = match os {
                Os::MacOs => &[
                    ("cmd-[", "nyris::FocusPrevPane", Some("Terminal")),
                    ("cmd-[", "nyris::FocusPrevPane", Some("ViewSlot")),
                    ("cmd-]", "nyris::FocusNextPane", Some("Terminal")),
                    ("cmd-]", "nyris::FocusNextPane", Some("ViewSlot")),
                ],
                _ => &[],
            };
            assert_eq!(found, expected, "{os:?}");
        }
        // Liaisons du kit sur ⌘[ / ⌘] (`secondary-` compris, lu en macOS) : aucune dans `Terminal`.
        cx.update(|cx| {
            gpui_kit::init(cx);
            let keymap = cx.key_bindings();
            let keymap = keymap.borrow();
            let kit: Vec<String> = keymap
                .bindings()
                .filter(|b| {
                    b.keystrokes().first().is_some_and(|k| {
                        let k = k.inner();
                        k.modifiers.platform && ["[", "]"].contains(&k.key.as_str())
                    })
                })
                .map(|b| b.predicate().map(|p| p.to_string()).unwrap_or_default())
                .collect();
            assert!(
                kit.iter()
                    .all(|p| !p.contains("Terminal") && !p.contains("ViewSlot")),
                "{kit:?}"
            );
        });
    }
}
