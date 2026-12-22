//! Registre des commandes Nyris : les actions et ce qu'on en montre (libellé, catégorie).

use gpui::{Action, actions};

actions!(
    nyris,
    [
        OpenPalette,
        OpenSettings,
        OpenKeybindings,
        OpenKeybindingsFile,
        ToggleSidebar,
        FocusNextRegion,
        FocusPrevRegion,
        ThemeSystem,
        ThemeLight,
        ThemeDark,
        RetryDaemon,
        CloseWindow,
        Quit,
        NewTerminal,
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
        ForgetWorkspace
    ]
);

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
    vec![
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
            RetryDaemon,
            "Réessayer la connexion au démon",
            "Général",
            &["reconnecter", "démon", "connexion"],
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
            "Fenêtre",
            &["panneau", "latérale", "sidebar"],
        ),
        command(
            CloseWindow,
            "Fermer la fenêtre",
            "Fenêtre",
            &["quitter", "close"],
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
        command(
            NewTerminal,
            "Nouveau terminal",
            "Terminal",
            &["shell", "console", "ouvrir"],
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
    ]
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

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
        // Six commandes de panneaux, dix de presse-papiers, de sélection, d'écran et de police, trois
        // de recherche, deux de titre, une de commandes rapides, une d'import, une de terminal flottant.
        let terminal = list.iter().filter(|c| c.category == "Terminal").count();
        assert_eq!(terminal, 24);
        // Ajouter un projet, créer un dépôt, importer depuis Orca, et les neuf des menus de la
        // barre ; la navigation (tâche 6) en ajoute.
        let projets = list.iter().filter(|c| c.category == "Projets").count();
        assert_eq!(projets, 12);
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
