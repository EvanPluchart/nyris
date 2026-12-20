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
        FocusPrevPane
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
