//! Registre des commandes Nyris : les actions et ce qu'on en montre (libellé, catégorie).

use gpui::{Action, actions};

actions!(
    nyris,
    [
        OpenPalette,
        OpenJumpPalette,
        OpenSettings,
        OpenKeybindings,
        OpenKeybindingsFile,
        ToggleSidebar,
        ToggleStatusBar,
        FocusNextRegion,
        FocusPrevRegion,
        ThemeSystem,
        ThemeLight,
        ThemeDark,
        RetryDaemon,
        ResetLayout,
        CloseWindow,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        MinimizeWindow,
        ZoomWindow,
        ToggleFullScreen,
        BringAllToFront,
        NewWindow,
        MoveSpaceToNewWindow,
        MoveTabToNewWindow,
        ReturnTabToMainWindow,
        HistoryBack,
        HistoryForward,
        Quit,
        NewTerminal,
        CloseTab,
        CloseOtherTabs,
        CloseTabsToRight,
        RenameTab,
        ClearTabTitle,
        TogglePinTab,
        ChooseTabColor,
        MoveTabLeft,
        MoveTabRight,
        MoveTabToSplit,
        MovePaneToNewTab,
        ToggleZoomPane,
        EqualizePanes,
        NextTab,
        PrevTab,
        RecentTab,
        NextTabSameKind,
        PrevTabSameKind,
        GoToTab1,
        GoToTab2,
        GoToTab3,
        GoToTab4,
        GoToTab5,
        GoToTab6,
        GoToTab7,
        GoToTab8,
        GoToTab9,
        SplitRight,
        SplitDown,
        ClosePane,
        FocusNextPane,
        FocusPrevPane,
        TerminalCopy,
        TerminalPaste,
        TerminalSelectAll,
        TerminalSelectMode,
        TerminalClear,
        TerminalReset,
        TerminalFind,
        TerminalFindNext,
        TerminalFindPrevious,
        FontSizeIncrease,
        FontSizeDecrease,
        FontSizeReset,
        CopyTerminalContext,
        RenamePane,
        ClearPaneTitle,
        OpenQuickCommands,
        ImportTerminalConfig,
        ToggleFloatingTerminal,
        AddProject,
        CreateRepository,
        ImportFromOrca,
        RenameWorkspace,
        TogglePinWorkspace,
        ToggleWorkspaceUnread,
        CopyWorkspacePath,
        CopyWorkspaceBranch,
        RevealWorkspace,
        HideProject,
        RemoveProject,
        ForgetWorkspace,
        NextWorkspace,
        PrevWorkspace,
        GoToWorkspace1,
        GoToWorkspace2,
        GoToWorkspace3,
        GoToWorkspace4,
        GoToWorkspace5,
        GoToWorkspace6,
        GoToWorkspace7,
        GoToWorkspace8,
        GoToWorkspace9,
        ToggleAllProjects,
        NewWorkspace,
        DeleteWorkspace,
        RunSetup,
        CloneRepository,
        ProjectSettings,
        NewGroup,
        RenameGroup,
        RemoveGroup,
        MoveToGroup,
        NewGroupFromProject,
        RemoveFromGroup,
        AddFolder,
        RescanFolder,
        SetWorkspaceStatus,
        EditWorkspaceDetails,
        SetWorkspaceParent,
        RemoveWorkspaceParent,
        ShowHiddenWorktrees,
        ToggleExternalWorktrees,
        SleepWorkspace,
        ChangeProjectIcon,
        EditFilters,
        ClearFilters,
        ToggleRightSidebar,
        ShowSourceControl,
        TogglePortsPanel,
        GitFetch,
        GitPull,
        GitPush,
        GitForcePush,
        GitSync,
        GitPublish,
        GitCommit,
        GitCommitAndPush,
        GitAmend,
        GitStash,
        GitStashPop,
        GitUndo,
        GitContinue,
        GitAbort,
        GitSkip,
        OpenGitGraph,
        AccelerateGitGraph,
        ShowReview,
        CreateReview,
        OpenReview,
        OpenReviewInBrowser,
        ForgeRefresh,
        RerunFailedChecks,
        SendFailuresToTerminal,
        ShowForgeStatus,
        NewWorkspaceFromItem,
        OpenDiskSpace,
        OpenCleanupPreview,
        GoToNextAgentNeedingYou,
        ToggleAgentsSection,
        ToggleWorkspaceMute
    ]
);

// J6c : la machine éveillée n'existe que sous macOS (Linux et Windows → J14).
#[cfg(target_os = "macos")]
actions!(nyris, [ToggleKeepAwake]);

/// Une action et ses libellés, source de vérité de la palette et de l'éditeur de raccourcis.
pub struct CommandInfo {
    pub action: Box<dyn Action>,
    pub label: &'static str,
    pub category: &'static str,
    pub keywords: &'static [&'static str],
}

pub fn commands() -> Vec<CommandInfo> {
    fn command<A: Action>(
        action: A,
        label: &'static str,
        category: &'static str,
        keywords: &'static [&'static str],
    ) -> CommandInfo {
        CommandInfo {
            action: Box::new(action),
            label,
            category,
            keywords,
        }
    }
    let mut v = vec![
        command(
            OpenPalette,
            "Ouvrir la palette de commandes",
            "Général",
            &["commande", "rechercher", "actions"],
        ),
        command(
            OpenSettings,
            "Ouvrir les réglages",
            "Général",
            &["préférences", "options", "configuration"],
        ),
        command(
            OpenKeybindings,
            "Ouvrir les raccourcis clavier",
            "Général",
            &["raccourcis", "touches", "keybindings"],
        ),
        command(
            OpenKeybindingsFile,
            "Ouvrir le fichier des raccourcis (keybindings.json)",
            "Général",
            &["raccourcis", "json", "éditer"],
        ),
        command(
            OpenJumpPalette,
            "Palette de saut",
            "Général",
            &["espace", "onglet", "aller", "worktree"],
        ),
        command(
            RetryDaemon,
            "Réessayer la connexion au démon",
            "Général",
            &["reconnecter", "démon", "connexion"],
        ),
        command(
            ResetLayout,
            "Réinitialiser une disposition illisible…",
            "Général",
            &["disposition", "onglets", "réparer", "illisible"],
        ),
        command(
            Quit,
            "Quitter Nyris",
            "Général",
            &["fermer", "sortir", "quit"],
        ),
        command(
            ToggleSidebar,
            "Afficher ou masquer la barre de gauche",
            "Fenêtres",
            &["panneau", "latérale", "sidebar"],
        ),
        command(
            ToggleStatusBar,
            "Afficher ou masquer la barre d'état",
            "Fenêtres",
            &["statut", "ressources", "démon", "status bar"],
        ),
        command(
            CloseWindow,
            "Fermer la fenêtre",
            "Fenêtres",
            &["quitter", "close"],
        ),
        command(ZoomIn, "Zoom avant", "Fenêtres", &["interface", "agrandir"]),
        command(
            ZoomOut,
            "Zoom arrière",
            "Fenêtres",
            &["interface", "réduire"],
        ),
        command(
            ZoomReset,
            "Taille réelle",
            "Fenêtres",
            &["interface", "100 %"],
        ),
        // Fenêtre système (menu « Fenêtre » de macOS) : ⌘M et ⌃⌘F sous macOS seulement.
        command(
            MinimizeWindow,
            "Réduire la fenêtre",
            "Fenêtres",
            &["minimiser", "dock", "minimize"],
        ),
        command(
            ZoomWindow,
            "Zoom de la fenêtre",
            "Fenêtres",
            &["agrandir", "maximiser", "zoom"],
        ),
        command(
            ToggleFullScreen,
            "Plein écran",
            "Fenêtres",
            &["fullscreen", "écran"],
        ),
        command(
            NewWindow,
            "Nouvelle fenêtre",
            "Fenêtres",
            &["fenêtre", "ouvrir", "new window"],
        ),
        // Sans raccourci : la carte de l'espace (menu) et la palette.
        command(
            MoveSpaceToNewWindow,
            "Déplacer l'espace vers une nouvelle fenêtre",
            "Fenêtres",
            &["fenêtre", "espace", "détacher", "move to new window"],
        ),
        // Sans raccourci : le menu de l'onglet et la palette.
        command(
            MoveTabToNewWindow,
            "Déplacer l'onglet vers une nouvelle fenêtre",
            "Fenêtres",
            &["fenêtre", "onglet", "détacher", "move tab to new window"],
        ),
        command(
            ReturnTabToMainWindow,
            "Revenir à la fenêtre principale",
            "Fenêtres",
            &["fenêtre", "onglet", "principale", "return to main window"],
        ),
        command(
            BringAllToFront,
            "Tout ramener au premier plan",
            "Fenêtres",
            &["fenêtres", "devant", "front"],
        ),
        // Sans raccourci : ⌘⌥← / → est « région » (J1) ; boutons précédent et suivant de la souris.
        command(
            HistoryBack,
            "Revenir à l'espace précédent",
            "Fenêtres",
            &["historique", "retour", "précédent"],
        ),
        command(
            HistoryForward,
            "Avancer dans l'historique des espaces",
            "Fenêtres",
            &["historique", "avancer", "suivant"],
        ),
        command(
            FocusNextRegion,
            "Aller à la région suivante",
            "Navigation",
            &["focus", "panneau", "zone"],
        ),
        command(
            FocusPrevRegion,
            "Aller à la région précédente",
            "Navigation",
            &["focus", "panneau", "zone"],
        ),
        command(
            ThemeSystem,
            "Thème : suivre le système",
            "Apparence",
            &["clair", "sombre", "automatique"],
        ),
        command(ThemeLight, "Thème : clair", "Apparence", &["jour", "light"]),
        command(ThemeDark, "Thème : sombre", "Apparence", &["nuit", "dark"]),
        // Onglets de l'espace affiché : l'onglet focalisé dans la barre, sinon l'actif.
        command(
            NewTerminal,
            "Nouvel onglet",
            "Onglets",
            &["terminal", "shell", "console", "ouvrir"],
        ),
        command(
            CloseTab,
            "Fermer l'onglet",
            "Onglets",
            &["onglet", "fermer", "close"],
        ),
        command(
            CloseOtherTabs,
            "Fermer les autres onglets",
            "Onglets",
            &["onglets", "fermer", "autres"],
        ),
        command(
            CloseTabsToRight,
            "Fermer les onglets à droite",
            "Onglets",
            &["onglets", "fermer", "droite"],
        ),
        command(
            RenameTab,
            "Renommer l'onglet…",
            "Onglets",
            &["titre", "nom", "rename"],
        ),
        command(
            ClearTabTitle,
            "Effacer le titre de l'onglet",
            "Onglets",
            &["titre", "nom", "retirer"],
        ),
        command(
            TogglePinTab,
            "Épingler / désépingler l'onglet",
            "Onglets",
            &["épingle", "pin", "garder"],
        ),
        command(
            ChooseTabColor,
            "Couleur de l'onglet…",
            "Onglets",
            &["couleur", "teinte", "color"],
        ),
        command(
            MoveTabLeft,
            "Déplacer l'onglet à gauche",
            "Onglets",
            &["déplacer", "ordre", "gauche"],
        ),
        command(
            MoveTabRight,
            "Déplacer l'onglet à droite",
            "Onglets",
            &["déplacer", "ordre", "droite"],
        ),
        command(
            MoveTabToSplit,
            "Déplacer l'onglet vers un split…",
            "Onglets",
            &["scinder", "fusionner", "panneau"],
        ),
        command(
            MovePaneToNewTab,
            "Déplacer le panneau vers un nouvel onglet",
            "Onglets",
            &["panneau", "sortir", "onglet"],
        ),
        command(
            ToggleZoomPane,
            "Agrandir le panneau / revenir",
            "Onglets",
            &["zoom", "plein", "maximiser", "panneau"],
        ),
        command(
            EqualizePanes,
            "Égaliser les panneaux",
            "Onglets",
            &["tailles", "répartir", "scission", "panneau"],
        ),
        command(
            NextTab,
            "Onglet suivant",
            "Onglets",
            &["aller", "suivant", "next"],
        ),
        command(
            PrevTab,
            "Onglet précédent",
            "Onglets",
            &["aller", "précédent", "previous"],
        ),
        command(
            RecentTab,
            "Onglet récent",
            "Onglets",
            &["ctrl-tab", "dernier", "basculer", "récents"],
        ),
        command(
            NextTabSameKind,
            "Onglet suivant de même sorte",
            "Onglets",
            &["aller", "suivant", "sorte", "type"],
        ),
        command(
            PrevTabSameKind,
            "Onglet précédent de même sorte",
            "Onglets",
            &["aller", "précédent", "sorte", "type"],
        ),
        command(
            GoToTab1,
            "Aller à l'onglet 1",
            "Onglets",
            &["aller", "onglet", "numéro"],
        ),
        command(
            GoToTab2,
            "Aller à l'onglet 2",
            "Onglets",
            &["aller", "onglet", "numéro"],
        ),
        command(
            GoToTab3,
            "Aller à l'onglet 3",
            "Onglets",
            &["aller", "onglet", "numéro"],
        ),
        command(
            GoToTab4,
            "Aller à l'onglet 4",
            "Onglets",
            &["aller", "onglet", "numéro"],
        ),
        command(
            GoToTab5,
            "Aller à l'onglet 5",
            "Onglets",
            &["aller", "onglet", "numéro"],
        ),
        command(
            GoToTab6,
            "Aller à l'onglet 6",
            "Onglets",
            &["aller", "onglet", "numéro"],
        ),
        command(
            GoToTab7,
            "Aller à l'onglet 7",
            "Onglets",
            &["aller", "onglet", "numéro"],
        ),
        command(
            GoToTab8,
            "Aller à l'onglet 8",
            "Onglets",
            &["aller", "onglet", "numéro"],
        ),
        command(
            GoToTab9,
            "Aller à l'onglet 9",
            "Onglets",
            &["aller", "onglet", "numéro"],
        ),
        command(
            SplitRight,
            "Scinder à droite",
            "Terminal",
            &["panneau", "diviser", "horizontal"],
        ),
        command(
            SplitDown,
            "Scinder en bas",
            "Terminal",
            &["panneau", "diviser", "vertical"],
        ),
        command(
            ClosePane,
            "Fermer le panneau",
            "Terminal",
            &["terminal", "tuer", "close"],
        ),
        command(
            FocusNextPane,
            "Panneau suivant",
            "Terminal",
            &["focus", "terminal", "aller"],
        ),
        command(
            FocusPrevPane,
            "Panneau précédent",
            "Terminal",
            &["focus", "terminal", "aller"],
        ),
        command(
            TerminalCopy,
            "Copier",
            "Terminal",
            &["sélection", "presse-papiers", "copy"],
        ),
        command(
            TerminalPaste,
            "Coller",
            "Terminal",
            &["presse-papiers", "paste", "insérer"],
        ),
        command(
            TerminalSelectAll,
            "Tout sélectionner",
            "Terminal",
            &["sélection", "tout", "select"],
        ),
        command(
            TerminalSelectMode,
            "Sélection au clavier",
            "Terminal",
            &["sélection", "marque", "clavier", "mark"],
        ),
        command(
            TerminalClear,
            "Effacer l'écran et l'historique",
            "Terminal",
            &["clear", "vider", "nettoyer"],
        ),
        command(
            TerminalReset,
            "Réinitialiser le terminal",
            "Terminal",
            &["reset", "remettre", "zéro"],
        ),
        command(
            TerminalFind,
            "Rechercher dans le terminal",
            "Terminal",
            &["chercher", "trouver", "find"],
        ),
        command(
            TerminalFindNext,
            "Résultat suivant",
            "Terminal",
            &["recherche", "suivant", "next"],
        ),
        command(
            TerminalFindPrevious,
            "Résultat précédent",
            "Terminal",
            &["recherche", "précédent", "previous"],
        ),
        command(
            FontSizeIncrease,
            "Augmenter la taille de police",
            "Terminal",
            &["zoom", "agrandir", "texte"],
        ),
        command(
            FontSizeDecrease,
            "Diminuer la taille de police",
            "Terminal",
            &["zoom", "réduire", "texte"],
        ),
        command(
            FontSizeReset,
            "Rétablir la taille de police",
            "Terminal",
            &["zoom", "défaut", "texte"],
        ),
        command(
            CopyTerminalContext,
            "Copier le contexte du terminal",
            "Terminal",
            &["sortie", "agent", "dernière commande"],
        ),
        // Sans raccourci (Orca, `definitions-core-4.ts`).
        command(
            RenamePane,
            "Renommer le panneau…",
            "Terminal",
            &["titre", "nom", "rename"],
        ),
        command(
            ClearPaneTitle,
            "Effacer le titre du panneau",
            "Terminal",
            &["titre", "nom", "retirer"],
        ),
        // Sans raccourci : menu en haut du panneau actif (`quick_commands` des réglages).
        command(
            OpenQuickCommands,
            "Commandes rapides…",
            "Terminal",
            &["commande", "envoyer", "quick"],
        ),
        // Sans raccourci : dialogue des sources, puis aperçu (`terminal::import::preview`).
        command(
            ImportTerminalConfig,
            "Importer la configuration d'un terminal…",
            "Terminal",
            &["ghostty", "kitty", "warp", "thème"],
        ),
        command(
            ToggleFloatingTerminal,
            "Terminal flottant",
            "Terminal",
            &["flottant", "afficher", "masquer", "floating"],
        ),
        command(
            AddProject,
            "Ajouter un projet…",
            "Projets",
            &["dossier", "dépôt", "ouvrir"],
        ),
        command(
            CreateRepository,
            "Créer un dépôt…",
            "Projets",
            &["nouveau", "git", "init"],
        ),
        command(
            ImportFromOrca,
            "Importer depuis Orca…",
            "Projets",
            &["orca", "projets", "migrer"],
        ),
        // Menus de la barre (tâche 8) : la ligne sélectionnée si le focus est dans la barre, sinon
        // l'espace affiché ; sans raccourci sauf F2 (contexte `Sidebar`).
        command(
            RenameWorkspace,
            "Renommer l'espace",
            "Projets",
            &["nom", "titre", "rename"],
        ),
        command(
            TogglePinWorkspace,
            "Épingler ou désépingler l'espace",
            "Projets",
            &["épingle", "pin", "favori"],
        ),
        command(
            ToggleWorkspaceUnread,
            "Marquer l'espace comme lu ou non lu",
            "Projets",
            &["lu", "non lu", "unread"],
        ),
        command(
            CopyWorkspacePath,
            "Copier le chemin de l'espace",
            "Projets",
            &["chemin", "dossier", "presse-papiers"],
        ),
        command(
            CopyWorkspaceBranch,
            "Copier la branche de l'espace",
            "Projets",
            &["branche", "git", "presse-papiers"],
        ),
        command(
            RevealWorkspace,
            crate::sidebar::menu::REVEAL,
            "Projets",
            &["finder", "explorateur", "dossier"],
        ),
        command(
            HideProject,
            "Masquer le projet",
            "Projets",
            &["cacher", "projet", "hide"],
        ),
        command(
            RemoveProject,
            "Retirer le projet…",
            "Projets",
            &["supprimer", "projet", "remove"],
        ),
        command(
            ForgetWorkspace,
            "Oublier l'espace…",
            "Projets",
            &["disparu", "supprimer", "forget"],
        ),
        // Navigation (tâche 6) : ordre visible de la barre, masquée comprise.
        command(
            NextWorkspace,
            "Espace suivant",
            "Projets",
            &["aller", "suivant", "next"],
        ),
        command(
            PrevWorkspace,
            "Espace précédent",
            "Projets",
            &["aller", "précédent", "previous"],
        ),
        command(
            GoToWorkspace1,
            "Aller à l'espace 1",
            "Projets",
            &["aller", "espace", "numéro"],
        ),
        command(
            GoToWorkspace2,
            "Aller à l'espace 2",
            "Projets",
            &["aller", "espace", "numéro"],
        ),
        command(
            GoToWorkspace3,
            "Aller à l'espace 3",
            "Projets",
            &["aller", "espace", "numéro"],
        ),
        command(
            GoToWorkspace4,
            "Aller à l'espace 4",
            "Projets",
            &["aller", "espace", "numéro"],
        ),
        command(
            GoToWorkspace5,
            "Aller à l'espace 5",
            "Projets",
            &["aller", "espace", "numéro"],
        ),
        command(
            GoToWorkspace6,
            "Aller à l'espace 6",
            "Projets",
            &["aller", "espace", "numéro"],
        ),
        command(
            GoToWorkspace7,
            "Aller à l'espace 7",
            "Projets",
            &["aller", "espace", "numéro"],
        ),
        command(
            GoToWorkspace8,
            "Aller à l'espace 8",
            "Projets",
            &["aller", "espace", "numéro"],
        ),
        command(
            GoToWorkspace9,
            "Aller à l'espace 9",
            "Projets",
            &["aller", "espace", "numéro"],
        ),
        command(
            ToggleAllProjects,
            "Replier ou déplier tous les projets",
            "Projets",
            &["replier", "déplier", "groupes"],
        ),
        command(
            NewWorkspace,
            "Nouvel espace",
            "Projets",
            &["créer", "worktree", "branche"],
        ),
        command(
            DeleteWorkspace,
            "Supprimer l'espace",
            "Projets",
            &["effacer", "worktree", "branche"],
        ),
        command(
            RunSetup,
            "Relancer le setup",
            "Projets",
            &["script", "installer", "orca.yaml"],
        ),
        command(
            CloneRepository,
            "Cloner un dépôt…",
            "Projets",
            &["git", "url", "télécharger"],
        ),
        command(
            ProjectSettings,
            "Réglages du projet…",
            "Projets",
            &["setup", "archive", "base", "scripts", "confiance"],
        ),
    ];
    v.extend(organisation_commands());
    v.extend(git_commands());
    v.extend(forge_commands());
    v.extend(space_commands());
    v.extend(agent_commands());
    v
}

/// Agents (J6c, spec §5.20) ; catégorie « Agents » (J6b y ajoute les siennes).
fn agent_commands() -> Vec<CommandInfo> {
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut v = vec![
        CommandInfo {
            action: Box::new(GoToNextAgentNeedingYou),
            label: "Aller au prochain agent qui a besoin de vous",
            category: "Agents",
            keywords: &["agent", "attention", "permission", "fini", "suivant"],
        },
        CommandInfo {
            action: Box::new(ToggleWorkspaceMute),
            label: "Couper ou réactiver les notifications de cet espace",
            category: "Agents",
            keywords: &["sourdine", "notifications", "silence", "muet"],
        },
        CommandInfo {
            action: Box::new(ToggleAgentsSection),
            label: "Section Agents",
            category: "Affichage",
            keywords: &["agents", "barre", "section", "afficher", "masquer"],
        },
    ];
    #[cfg(target_os = "macos")]
    v.push(CommandInfo {
        action: Box::new(ToggleKeepAwake),
        label: "Garder la machine éveillée pendant que les agents travaillent",
        category: "Agents",
        keywords: &["caffeinate", "veille", "éveil"],
    });
    v
}

/// Hébergeurs (J5d, spec J5 §5.19) : la PR de l'espace de la fenêtre ; sans raccourci (panneau Revue
/// sans touche). « Ouvrir Revue » va dans « Git », « Créer un espace depuis… » dans « Espaces ».
fn forge_commands() -> Vec<CommandInfo> {
    let command = |action: Box<dyn Action>, label, keywords: &'static [&'static str]| CommandInfo {
        action,
        label,
        category: "Hébergeurs",
        keywords,
    };
    vec![
        command(
            Box::new(CreateReview),
            "Créer la PR",
            &["pull request", "merge request", "mr", "github", "gitlab"],
        ),
        command(
            Box::new(OpenReview),
            "Ouvrir la PR",
            &["pull request", "merge request", "mr", "page", "revue"],
        ),
        command(
            Box::new(OpenReviewInBrowser),
            "Ouvrir la PR dans le navigateur",
            &["pull request", "merge request", "web", "github", "gitlab"],
        ),
        command(
            Box::new(ForgeRefresh),
            "Rafraîchir la revue",
            &["pull request", "vérifications", "relire", "actualiser"],
        ),
        command(
            Box::new(RerunFailedChecks),
            "Relancer les vérifications en échec",
            &["ci", "checks", "pipeline", "rerun", "jobs"],
        ),
        command(
            Box::new(SendFailuresToTerminal),
            "Envoyer les échecs au terminal",
            &["ci", "checks", "journal", "agent", "terminal"],
        ),
        command(
            Box::new(ShowForgeStatus),
            "État des hébergeurs",
            &["gh", "glab", "connexion", "budget", "compte"],
        ),
        CommandInfo {
            action: Box::new(ShowReview),
            label: "Ouvrir Revue",
            category: "Git",
            keywords: &["revue", "pull request", "panneau", "vérifications"],
        },
        CommandInfo {
            action: Box::new(NewWorkspaceFromItem),
            label: "Créer un espace depuis une PR ou une issue",
            category: "Espaces",
            keywords: &["pull request", "merge request", "issue", "worktree", "#"],
        },
    ]
}

/// Espaces (J5e, spec J5 §5.18) : la vue « Espace disque » et l'aperçu du nettoyage.
fn space_commands() -> Vec<CommandInfo> {
    let command = |action: Box<dyn Action>, label, keywords: &'static [&'static str]| CommandInfo {
        action,
        label,
        category: "Espaces",
        keywords,
    };
    vec![
        command(
            Box::new(OpenDiskSpace),
            "Espace disque",
            &["disque", "taille", "espace", "mesurer", "place"],
        ),
        command(
            Box::new(OpenCleanupPreview),
            "Aperçu du nettoyage",
            &["nettoyage", "supprimer", "espaces", "règles", "disque"],
        ),
    ]
}

/// Git (J5a, spec J5 §5.19) : sur l'espace de la fenêtre ; sans espace git, le panneau
/// Modifications s'ouvre sur son état vide.
fn git_commands() -> Vec<CommandInfo> {
    use crate::diff::notes::DiffAddNote;
    use crate::diff::send::SendNotesToTerminal;
    use crate::diff::{
        DiffIgnoreWhitespace, DiffNextHunk, DiffPrevHunk, DiffToggleSplit, DiffToggleWrap,
        OpenBranchChanges, OpenChangesInTabs, OpenStagedChanges, OpenWorkspaceChanges,
    };
    let command = |action: Box<dyn Action>, label, keywords: &'static [&'static str]| CommandInfo {
        action,
        label,
        category: "Git",
        keywords,
    };
    vec![
        command(
            Box::new(ToggleRightSidebar),
            "Afficher ou masquer la barre de droite",
            &["barre", "droite", "panneau", "modifications"],
        ),
        command(
            Box::new(ShowSourceControl),
            "Ouvrir Modifications",
            &["git", "changements", "index", "panneau", "scm"],
        ),
        command(
            Box::new(TogglePortsPanel),
            "Ouvrir Ports",
            &[
                "ports",
                "serveur",
                "localhost",
                "écoute",
                "processus",
                "panneau",
            ],
        ),
        command(
            Box::new(OpenGitGraph),
            "Ouvrir le graphe",
            &["git", "graphe", "historique", "commits", "log"],
        ),
        command(
            Box::new(AccelerateGitGraph),
            "Accélérer le graphe",
            &["git", "graphe", "commit-graph", "lent", "historique"],
        ),
        command(
            Box::new(GitFetch),
            "Récupérer",
            &["git", "fetch", "distant"],
        ),
        command(Box::new(GitPull), "Tirer", &["git", "pull", "distant"]),
        command(Box::new(GitPush), "Pousser", &["git", "push", "distant"]),
        command(
            Box::new(GitForcePush),
            "Forcer la poussée",
            &["git", "push", "force", "lease"],
        ),
        command(
            Box::new(GitSync),
            "Synchroniser",
            &["git", "sync", "tirer", "pousser"],
        ),
        command(
            Box::new(GitPublish),
            "Publier la branche",
            &["git", "publish", "amont", "upstream"],
        ),
        command(
            Box::new(GitCommit),
            "Valider",
            &["git", "commit", "message"],
        ),
        command(
            Box::new(GitCommitAndPush),
            "Valider et pousser",
            &["git", "commit", "push"],
        ),
        command(
            Box::new(GitAmend),
            "Modifier le dernier commit",
            &["git", "amend", "commit"],
        ),
        command(Box::new(GitStash), "Remiser", &["git", "stash"]),
        command(
            Box::new(GitStashPop),
            "Restaurer le dernier stash",
            &["git", "stash", "pop"],
        ),
        command(
            Box::new(GitUndo),
            "Annuler la dernière opération git",
            &["git", "undo", "annuler"],
        ),
        command(
            Box::new(GitContinue),
            "Continuer l'opération",
            &["git", "fusion", "rebase", "continue"],
        ),
        command(
            Box::new(GitAbort),
            "Abandonner l'opération",
            &["git", "fusion", "rebase", "abort"],
        ),
        command(
            Box::new(GitSkip),
            "Passer le commit",
            &["git", "rebase", "cherry-pick", "skip"],
        ),
        // J5b : le diff, les notes de revue. Actions des espaces `diff::` (comme `source_control::`).
        command(
            Box::new(OpenWorkspaceChanges),
            "Ouvrir les modifications de l'espace",
            &["git", "diff", "changements", "head"],
        ),
        command(
            Box::new(OpenBranchChanges),
            "Ouvrir les modifications de la branche",
            &["git", "diff", "branche", "base"],
        ),
        command(
            Box::new(OpenStagedChanges),
            "Ouvrir les modifications indexées",
            &["git", "diff", "index", "staged"],
        ),
        command(
            Box::new(OpenChangesInTabs),
            "Ouvrir les modifications en onglets",
            &["git", "diff", "onglets", "fichiers"],
        ),
        command(
            Box::new(SendNotesToTerminal),
            "Envoyer les notes au terminal",
            &["revue", "notes", "agent", "terminal"],
        ),
        command(
            Box::new(DiffNextHunk),
            "Bloc suivant",
            &["diff", "hunk", "suivant", "conflit"],
        ),
        command(
            Box::new(DiffPrevHunk),
            "Bloc précédent",
            &["diff", "hunk", "précédent", "conflit"],
        ),
        command(
            Box::new(DiffAddNote),
            "Noter la ligne",
            &["diff", "revue", "note", "commentaire"],
        ),
        command(
            Box::new(DiffToggleWrap),
            "Diff : retour à la ligne",
            &["diff", "wrap", "lignes longues"],
        ),
        command(
            Box::new(DiffToggleSplit),
            "Diff : côte à côte",
            &["diff", "split", "unifié"],
        ),
        command(
            Box::new(DiffIgnoreWhitespace),
            "Diff : ignorer les espaces",
            &["diff", "espaces", "whitespace", "-w"],
        ),
    ]
}

/// Organisation de la barre (J3d) : sans raccourci ; la ligne sélectionnée si le focus est dans
/// la barre, sinon le projet de l'espace affiché.
fn organisation_commands() -> Vec<CommandInfo> {
    let command = |action: Box<dyn Action>, label, keywords: &'static [&'static str]| CommandInfo {
        action,
        label,
        category: "Projets",
        keywords,
    };
    vec![
        command(
            Box::new(NewGroup),
            "Nouveau groupe…",
            &["groupe", "dossier", "créer"],
        ),
        command(
            Box::new(RenameGroup),
            "Renommer le groupe…",
            &["groupe", "nom", "rename"],
        ),
        command(
            Box::new(RemoveGroup),
            "Supprimer le groupe…",
            &["groupe", "effacer", "remove"],
        ),
        command(
            Box::new(MoveToGroup),
            "Déplacer vers le groupe…",
            &["groupe", "ranger", "imbriquer"],
        ),
        command(
            Box::new(NewGroupFromProject),
            "Nouveau groupe depuis le projet…",
            &["groupe", "projet", "créer"],
        ),
        command(
            Box::new(RemoveFromGroup),
            "Sortir du groupe",
            &["groupe", "remonter", "racine"],
        ),
        command(
            Box::new(AddFolder),
            "Ajouter un dossier…",
            &["dossier", "dépôts", "parcourir", "scan"],
        ),
        command(
            Box::new(RescanFolder),
            "Réanalyser le dossier",
            &["groupe", "dossier", "dépôts", "scan"],
        ),
        command(
            Box::new(SetWorkspaceStatus),
            "Changer le statut de l'espace…",
            &["statut", "état", "status", "espace"],
        ),
        command(
            Box::new(EditWorkspaceDetails),
            "Détails de l'espace…",
            &["nom", "note", "liens", "emoji", "espace"],
        ),
        command(
            Box::new(SetWorkspaceParent),
            "Définir le parent de l'espace…",
            &["lignée", "enfant", "parent", "espace"],
        ),
        command(
            Box::new(RemoveWorkspaceParent),
            "Retirer l'espace de son parent",
            &["lignée", "enfant", "parent", "racine"],
        ),
        command(
            Box::new(ShowHiddenWorktrees),
            "Afficher les worktrees masqués…",
            &["worktree", "externe", "masqué", "montrer"],
        ),
        command(
            Box::new(ToggleExternalWorktrees),
            "Afficher ou masquer les worktrees externes du projet",
            &["worktree", "externe", "masqué", "projet"],
        ),
        command(
            Box::new(SleepWorkspace),
            "Mettre l'espace en veille…",
            &["veille", "dormir", "terminaux", "fermer", "espace"],
        ),
        command(
            Box::new(ChangeProjectIcon),
            "Changer l'icône du projet…",
            &["icône", "couleur", "emoji", "lettres", "image", "projet"],
        ),
        command(
            Box::new(EditFilters),
            "Filtrer la barre…",
            &["filtre", "projets", "veille", "branche", "détachée"],
        ),
        command(
            Box::new(ClearFilters),
            "Effacer les filtres",
            &["filtre", "réinitialiser", "tout montrer"],
        ),
    ]
}

/// Clavier de la liste de la barre (`sidebar::`, contexte `Sidebar`) : rangé dans l'éditeur des
/// raccourcis, jamais dans la palette (une ligne de liste n'a de sens que la liste focalisée).
pub fn sidebar_commands() -> Vec<CommandInfo> {
    use crate::sidebar::nav::{
        CollapseOrParent, Confirm, DeleteSelected, ExpandOrChild, MoveDown, MoveUp, OpenMenu,
        SelectFirst, SelectLast, SelectNext, SelectPageDown, SelectPageUp, SelectPrev,
        ToggleCollapse,
    };
    let command = |action: Box<dyn Action>, label| CommandInfo {
        action,
        label,
        category: "Barre de gauche",
        keywords: &[],
    };
    vec![
        command(Box::new(SelectPrev), "Ligne précédente"),
        command(Box::new(SelectNext), "Ligne suivante"),
        command(Box::new(SelectFirst), "Première ligne"),
        command(Box::new(SelectLast), "Dernière ligne"),
        command(Box::new(SelectPageUp), "Page précédente"),
        command(Box::new(SelectPageDown), "Page suivante"),
        command(Box::new(Confirm), "Ouvrir la ligne"),
        command(Box::new(CollapseOrParent), "Replier ou aller au parent"),
        command(
            Box::new(ExpandOrChild),
            "Déplier ou aller au premier enfant",
        ),
        command(Box::new(ToggleCollapse), "Replier ou déplier"),
        command(Box::new(OpenMenu), "Menu de la ligne"),
        command(Box::new(DeleteSelected), "Supprimer l'espace sélectionné"),
        command(Box::new(MoveUp), "Monter l'élément"),
        command(Box::new(MoveDown), "Descendre l'élément"),
    ]
}

/// Clavier de la liste des modifications (`source_control::`, contexte `SourceControlList`) et du
/// graphe (`graph::GraphFind`, contexte `Graph`) :
/// rangé dans l'éditeur des raccourcis, jamais dans la palette.
pub fn source_control_commands() -> Vec<CommandInfo> {
    use crate::source_control::list::{
        DiscardEntry, OpenEntry, OpenEntryMenu, OpenInSystemEditor, SelectFirst, SelectLast,
        SelectNext, SelectPageDown, SelectPageUp, SelectPrev, ToggleStage,
    };
    let command = |action: Box<dyn Action>, label| CommandInfo {
        action,
        label,
        category: "Git",
        keywords: &[],
    };
    vec![
        command(Box::new(ToggleStage), "Indexer ou retirer la ligne"),
        command(Box::new(OpenEntry), "Ouvrir la ligne"),
        command(
            Box::new(OpenInSystemEditor),
            "Ouvrir dans l'éditeur du système",
        ),
        command(
            Box::new(DiscardEntry),
            "Abandonner les modifications de la ligne",
        ),
        command(Box::new(OpenEntryMenu), "Menu de la ligne"),
        command(Box::new(SelectPrev), "Ligne précédente"),
        command(Box::new(SelectNext), "Ligne suivante"),
        command(Box::new(SelectFirst), "Première ligne"),
        command(Box::new(SelectLast), "Dernière ligne"),
        command(Box::new(SelectPageUp), "Page précédente"),
        command(Box::new(SelectPageDown), "Page suivante"),
        command(
            Box::new(crate::graph::toolbar::GraphFind),
            "Rechercher dans le graphe",
        ),
    ]
}

/// Recherche du diff et enregistrement du conflit (`diff::`, `conflict::`, contextes `Diff` et
/// `Conflict`) : rangés dans l'éditeur des raccourcis, jamais dans la palette (leur espace de noms
/// n'est pas `nyris::`, donc le registre n'a pas à les porter).
pub fn diff_commands() -> Vec<CommandInfo> {
    let command = |action: Box<dyn Action>, label| CommandInfo {
        action,
        label,
        category: "Git",
        keywords: &[],
    };
    vec![
        command(Box::new(crate::diff::DiffFind), "Rechercher dans le diff"),
        command(
            Box::new(crate::conflict::ConflictSave),
            "Enregistrer le conflit",
        ),
    ]
}

/// Clavier de la barre d'onglets (`tab_bar::`, contexte `TabBar`) : rangé dans l'éditeur des
/// raccourcis, jamais dans la palette.
pub fn tab_bar_commands() -> Vec<CommandInfo> {
    vec![CommandInfo {
        action: Box::new(crate::tab_bar::OpenMenu),
        label: "Menu de l'onglet",
        category: "Onglets",
        keywords: &[],
    }]
}

/// Clavier de la palette de saut (`jump::`, contexte `JumpPalette`) : rangé dans l'éditeur des
/// raccourcis, jamais dans la palette.
pub fn jump_commands() -> Vec<CommandInfo> {
    use crate::jump::{NextFilter, PrevFilter, SelectNext, SelectPrev};
    let command = |action: Box<dyn Action>, label| CommandInfo {
        action,
        label,
        category: "Palette de saut",
        keywords: &[],
    };
    vec![
        command(Box::new(SelectNext), "Ligne suivante"),
        command(Box::new(SelectPrev), "Ligne précédente"),
        command(Box::new(NextFilter), "Filtre suivant"),
        command(Box::new(PrevFilter), "Filtre précédent"),
    ]
}

/// Clavier de la barre d'état (`status_bar::`, contexte `StatusBar`) : rangé dans l'éditeur des
/// raccourcis, jamais dans la palette.
pub fn status_bar_commands() -> Vec<CommandInfo> {
    vec![CommandInfo {
        action: Box::new(crate::status_bar::OpenMenu),
        label: "Menu de la barre d'état",
        category: "Fenêtres",
        keywords: &[],
    }]
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    /// `DiffFind` et `ConflictSave` : dans l'éditeur des raccourcis (`diff_commands`), jamais dans la
    /// palette ni dans le décompte « Git » ; hors de l'espace `nyris::`.
    #[test]
    fn diff_commands_stay_out_of_the_palette() {
        let palette: Vec<&str> = commands().iter().map(|c| c.action.name()).collect();
        let listed: Vec<(&str, &str, &str)> = diff_commands()
            .iter()
            .map(|c| (c.action.name(), c.label, c.category))
            .collect();
        assert_eq!(
            listed,
            [
                ("diff::DiffFind", "Rechercher dans le diff", "Git"),
                ("conflict::ConflictSave", "Enregistrer le conflit", "Git"),
            ]
        );
        for (name, ..) in listed {
            assert!(!palette.contains(&name), "{name} dans la palette");
        }
    }

    /// Les onze commandes de J5b, libellés français, dans la palette.
    #[test]
    fn j5b_commands_are_in_the_palette() {
        let list = commands();
        let label = |name: &str| {
            list.iter()
                .find(|c| c.action.name() == name)
                .map(|c| c.label)
        };
        for (name, text) in [
            (
                "diff::OpenWorkspaceChanges",
                "Ouvrir les modifications de l'espace",
            ),
            (
                "diff::OpenBranchChanges",
                "Ouvrir les modifications de la branche",
            ),
            (
                "diff::OpenStagedChanges",
                "Ouvrir les modifications indexées",
            ),
            (
                "diff::OpenChangesInTabs",
                "Ouvrir les modifications en onglets",
            ),
            ("diff::SendNotesToTerminal", "Envoyer les notes au terminal"),
            ("diff::DiffNextHunk", "Bloc suivant"),
            ("diff::DiffPrevHunk", "Bloc précédent"),
            ("diff::DiffAddNote", "Noter la ligne"),
            ("diff::DiffToggleWrap", "Diff : retour à la ligne"),
            ("diff::DiffToggleSplit", "Diff : côte à côte"),
            ("diff::DiffIgnoreWhitespace", "Diff : ignorer les espaces"),
        ] {
            assert_eq!(label(name), Some(text), "{name}");
        }
    }

    /// Les neuf commandes de J5d : libellés et catégories de la spec, aucune liée à une touche.
    #[test]
    fn forge_commands_are_in_the_palette() {
        let list = commands();
        let found = |name: &str| {
            list.iter()
                .find(|c| c.action.name() == name)
                .map(|c| (c.label, c.category))
        };
        for (name, label, category) in [
            ("nyris::CreateReview", "Créer la PR", "Hébergeurs"),
            ("nyris::OpenReview", "Ouvrir la PR", "Hébergeurs"),
            (
                "nyris::OpenReviewInBrowser",
                "Ouvrir la PR dans le navigateur",
                "Hébergeurs",
            ),
            ("nyris::ForgeRefresh", "Rafraîchir la revue", "Hébergeurs"),
            (
                "nyris::RerunFailedChecks",
                "Relancer les vérifications en échec",
                "Hébergeurs",
            ),
            (
                "nyris::SendFailuresToTerminal",
                "Envoyer les échecs au terminal",
                "Hébergeurs",
            ),
            (
                "nyris::ShowForgeStatus",
                "État des hébergeurs",
                "Hébergeurs",
            ),
            ("nyris::ShowReview", "Ouvrir Revue", "Git"),
            (
                "nyris::NewWorkspaceFromItem",
                "Créer un espace depuis une PR ou une issue",
                "Espaces",
            ),
        ] {
            assert_eq!(found(name), Some((label, category)), "{name}");
        }
        // Spec §5.19 : panneau Revue et hébergeurs sans touche, sur aucun système.
        for os in [
            crate::keymap::Os::MacOs,
            crate::keymap::Os::Linux,
            crate::keymap::Os::Windows,
        ] {
            for (keys, action, _) in crate::keymap::default_bindings(os) {
                let category = list
                    .iter()
                    .find(|c| c.action.name() == action.name())
                    .map(|c| c.category);
                let named = ["nyris::ShowReview", "nyris::NewWorkspaceFromItem"];
                assert!(
                    category != Some("Hébergeurs") && !named.contains(&action.name()),
                    "{os:?} : {keys} → {}",
                    action.name()
                );
            }
        }
    }

    #[test]
    fn every_command_has_label_and_category() {
        let list = commands();
        let mut names = HashSet::new();
        for c in &list {
            assert!(
                !c.label.trim().is_empty(),
                "{} sans libellé",
                c.action.name()
            );
            assert!(
                !c.category.trim().is_empty(),
                "{} sans catégorie",
                c.action.name()
            );
            assert!(
                names.insert(c.action.name()),
                "{} en double",
                c.action.name()
            );
        }
        // Cinq commandes de panneaux, dix de presse-papiers, de sélection, d'écran et de police, trois
        // de recherche, deux de titre, une de commandes rapides, une d'import, une de terminal flottant.
        // « Nouveau terminal » est passé aux onglets (« Nouvel onglet »).
        let terminal = list.iter().filter(|c| c.category == "Terminal").count();
        assert_eq!(terminal, 23);
        // Nouvel onglet, fermer (3), renommer, effacer le titre, épingler, couleur, déplacer (2),
        // suivant, précédent, aller à 1 à 9 ; onglet vers un split, panneau vers un onglet, zoom du
        // panneau, égaliser, onglet récent, suivant et précédent de même sorte (J4b).
        let onglets = list.iter().filter(|c| c.category == "Onglets").count();
        assert_eq!(onglets, 28);
        // Ajouter un projet, créer un dépôt, importer depuis Orca (3), les neuf des menus de la
        // barre (9), la navigation : suivant, précédent, aller à 1 à 9, tout replier (12), et
        // « Nouvel espace », « Supprimer l'espace », « Relancer le setup »,
        // « Cloner un dépôt », « Réglages du projet » (J3c, 5), les six des groupes, « Ajouter un
        // dossier… », « Réanalyser le dossier », « Changer le statut de l'espace… », « Détails de
        // l'espace… », « Définir le parent de l'espace… », « Retirer l'espace de son parent »,
        // « Afficher les worktrees masqués… », « Afficher ou masquer les worktrees externes du
        // projet », « Mettre l'espace en veille… », « Changer l'icône du projet… », « Filtrer la
        // barre… » et « Effacer les filtres » (J3d).
        let projets = list.iter().filter(|c| c.category == "Projets").count();
        assert_eq!(projets, 47);
        // Barre de gauche, barre d'état, fermer la fenêtre, zoom avant, arrière, taille réelle,
        // réduire, zoom de la fenêtre, plein écran, tout ramener au premier plan, historique des
        // espaces (2), nouvelle fenêtre, déplacer l'espace vers une nouvelle fenêtre, déplacer
        // l'onglet vers une nouvelle fenêtre, revenir à la fenêtre principale.
        let fenetres = list.iter().filter(|c| c.category == "Fenêtres").count();
        assert_eq!(fenetres, 16);
        assert!(list.iter().all(|c| c.category != "Fenêtre"));
        // J5a : barre de droite, Modifications, récupérer, tirer, pousser, forcer, synchroniser,
        // publier, valider, valider et pousser, modifier, remiser, restaurer, annuler, continuer,
        // abandonner, passer (17) ; J5b : ouvrir les modifications de l'espace, de la branche, indexées et
        // en onglets, envoyer les notes, bloc suivant et précédent, noter la ligne, retour à la ligne, côte
        // à côte, ignorer les espaces (11) ; J5c : ouvrir le graphe, accélérer le graphe (2) ; J5d : ouvrir
        // Revue (1) ; J5e : ouvrir Ports (1).
        let git = list.iter().filter(|c| c.category == "Git").count();
        assert_eq!(git, 32);
        // J5d : créer, ouvrir, ouvrir dans le navigateur, rafraîchir, relancer, envoyer les échecs, état
        // des hébergeurs.
        let hebergeurs = list.iter().filter(|c| c.category == "Hébergeurs").count();
        assert_eq!(hebergeurs, 7);
        // J5d : créer un espace depuis une PR ou une issue ; J5e : « Espace disque », « Aperçu du
        // nettoyage ».
        let espaces = list.iter().filter(|c| c.category == "Espaces").count();
        assert_eq!(espaces, 3);
        // J6c : « Aller au prochain agent qui a besoin de vous », la sourdine de l'espace, « Garder la machine éveillée… »
        // (macOS seulement) ; « Section Agents » dans « Affichage ».
        let agents = list.iter().filter(|c| c.category == "Agents").count();
        assert_eq!(agents, 2 + usize::from(cfg!(target_os = "macos")));
        let affichage = list.iter().filter(|c| c.category == "Affichage").count();
        assert_eq!(affichage, 1);
        // Une action déclarée sans commande n'apparaîtrait jamais dans la palette.
        for registered in gpui::generate_list_of_all_registered_actions() {
            if registered.name.starts_with("nyris::") {
                assert!(
                    names.contains(registered.name),
                    "{} absente du registre",
                    registered.name
                );
            }
        }
    }
}
