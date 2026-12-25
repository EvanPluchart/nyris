//! Raccourcis par défaut, par OS.

use gpui::{Action, NoAction};

use crate::commands::{
    AddProject, ClosePane, CloseWindow, DeleteWorkspace, FocusNextPane, FocusNextRegion,
    FocusPrevPane, FocusPrevRegion, FontSizeDecrease, FontSizeIncrease, FontSizeReset,
    GoToWorkspace1, GoToWorkspace2, GoToWorkspace3, GoToWorkspace4, GoToWorkspace5, GoToWorkspace6,
    GoToWorkspace7, GoToWorkspace8, GoToWorkspace9, NewTerminal, NewWorkspace, NextWorkspace,
    OpenKeybindings, OpenPalette, OpenSettings, PrevWorkspace, Quit, RenameWorkspace, SplitDown,
    SplitRight, TerminalCopy, TerminalFind, TerminalFindNext, TerminalFindPrevious, TerminalPaste,
    TerminalSelectAll, TerminalSelectMode, ToggleAllProjects, ToggleFloatingTerminal,
    ToggleSidebar,
};
use crate::sidebar::nav::{
    CollapseOrParent, Confirm, DeleteSelected, ExpandOrChild, MoveDown, MoveUp, OpenMenu,
    SelectFirst, SelectLast, SelectNext, SelectPageDown, SelectPageUp, SelectPrev, ToggleCollapse,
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
    let quit = match os {
        Os::MacOs => "cmd-q",
        Os::Linux => "ctrl-shift-q",
        Os::Windows => "alt-f4",
    };
    let mut bindings: Vec<Binding> = vec![
        // L'ordre compte : le dernier lié a la priorité à l'affichage (palette, barre de titre).
        // ⌘K, le raccourci annoncé partout, doit donc venir après ⌘⇧P.
        (
            pick("cmd-shift-p", "ctrl-shift-p"),
            Box::new(OpenPalette),
            None,
        ),
        (pick("cmd-k", "ctrl-shift-k"), Box::new(OpenPalette), None),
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
        (pick("cmd-w", "ctrl-shift-w"), Box::new(CloseWindow), None),
        (quit, Box::new(Quit), None),
        // Panneaux de terminal (habitudes Orca) ; ⌘W ferme le panneau dans un terminal, la
        // fenêtre ailleurs.
        (pick("cmd-t", "ctrl-shift-t"), Box::new(NewTerminal), None),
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
        // Taille de police, partout ; ⌘= (Ctrl+=) affiché plutôt que ⌘+.
        (pick("cmd-+", "ctrl-+"), Box::new(FontSizeIncrease), None),
        (pick("cmd-=", "ctrl-="), Box::new(FontSizeIncrease), None),
        (pick("cmd--", "ctrl--"), Box::new(FontSizeDecrease), None),
        (pick("cmd-0", "ctrl-0"), Box::new(FontSizeReset), None),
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
    if mac {
        // La touche Suppr d'un clavier Mac ; fn-⌫ est `delete`.
        bindings.push(("backspace", Box::new(DeleteSelected), Some("Sidebar")));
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
    bindings
}

#[cfg(test)]
mod tests {
    use gpui::Keystroke;

    use super::*;

    const ALL: [Os; 3] = [Os::MacOs, Os::Linux, Os::Windows];

    /// Table de la spec J1 §5.5 (mise à jour par la spec J2 §5.7 point 7) : (macOS, Linux, Windows,
    /// action, contexte) ; `""` : pas de raccourci sur cet OS.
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
        (
            "cmd-w",
            "ctrl-shift-w",
            "ctrl-shift-w",
            "nyris::CloseWindow",
            None,
        ),
        ("cmd-q", "ctrl-shift-q", "alt-f4", "nyris::Quit", None),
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
        ("cmd-=", "ctrl-=", "ctrl-=", "nyris::FontSizeIncrease", None),
        ("cmd-+", "ctrl-+", "ctrl-+", "nyris::FontSizeIncrease", None),
        ("cmd--", "ctrl--", "ctrl--", "nyris::FontSizeDecrease", None),
        ("cmd-0", "ctrl-0", "ctrl-0", "nyris::FontSizeReset", None),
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
}
