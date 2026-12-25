//! Titre automatique d'un onglet (spec J4 §5.6). D'après Orca (MIT, commit `aa011193`) :
//! `tab-title-resolution.ts:104-121`, ramené à ce que J4 connaît (le titre généré d'un agent → J6).
//! Valeurs et comportement seulement, code écrit pour Nyris.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;

use crate::terminal::model::sanitize_title;
use crate::view_slot::kind_label;

/// Les sources du titre d'un onglet.
pub(crate) struct TitleInput<'a> {
    /// Choisi par l'utilisateur.
    pub(crate) title: Option<&'a str>,
    /// Fourni à la création (`nyris term new --title`, onglet par défaut).
    pub(crate) label: Option<&'a str>,
    /// Sorte de la feuille active, si c'est une vue (`editor`, `chat`…).
    pub(crate) view: Option<&'a str>,
    /// Titre (OSC) du panneau actif.
    pub(crate) osc: Option<&'a str>,
    /// Dossier courant du panneau actif.
    pub(crate) cwd: Option<&'a str>,
}

/// Nom du dossier `cwd`, comme l'en-tête d'un panneau ; `None` s'il est vide.
pub(crate) fn folder(cwd: &str) -> Option<String> {
    let name = Path::new(cwd)
        .file_name()
        .map_or(Cow::Borrowed(cwd), |n| n.to_string_lossy());
    Some(sanitize_title(&name)).filter(|n| !n.is_empty())
}

/// Titre montré de chaque onglet, dans l'ordre de la barre : `title`, sinon `label`, sinon le nom de
/// la sorte de sa vue active (« Éditeur »), sinon le titre OSC du panneau actif, sinon le nom de son
/// dossier (deux « api » : « api », « api · 2 »), sinon « Terminal N » (N : sa place dans la barre, à
/// partir de 1).
pub(crate) fn titles(tabs: &[TitleInput]) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    tabs.iter()
        .enumerate()
        .map(|(ix, t)| {
            let named = |sources: [Option<&str>; 2]| {
                sources
                    .into_iter()
                    .flatten()
                    .find(|s| !s.trim().is_empty())
                    .map(str::to_owned)
            };
            if let Some(named) = named([t.title, t.label])
                .or_else(|| t.view.map(kind_label))
                .or_else(|| named([t.osc, None]))
            {
                return named;
            }
            match t.cwd.and_then(folder) {
                Some(name) => {
                    let n = seen.entry(name.clone()).or_default();
                    *n += 1;
                    if *n == 1 {
                        name
                    } else {
                        format!("{name} · {n}")
                    }
                }
                None => format!("Terminal {}", ix + 1),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input<'a>(
        title: Option<&'a str>,
        label: Option<&'a str>,
        osc: Option<&'a str>,
        cwd: Option<&'a str>,
    ) -> TitleInput<'a> {
        TitleInput {
            title,
            label,
            view: None,
            osc,
            cwd,
        }
    }

    /// Les quatre sources dans l'ordre ; deux dossiers `api` : « api », « api · 2 » ; aucune source
    /// en 3ᵉ place : « Terminal 3 ».
    #[test]
    fn title_order() {
        let all = Some("/code/api");
        let tabs = [
            input(Some("Serveur"), Some("label"), Some("vim"), all),
            input(None, Some("Tests"), Some("vim"), all),
            input(None, None, None, None),
            input(None, None, Some("vim"), all),
            input(None, None, Some(""), Some("/code/api")),
            input(None, None, None, Some("/autre/api/")),
            input(None, None, None, Some("/code/web")),
            input(None, None, None, Some("")),
        ];
        assert_eq!(
            titles(&tabs),
            [
                "Serveur",
                "Tests",
                "Terminal 3",
                "vim",
                "api",
                "api · 2",
                "web",
                "Terminal 8"
            ]
        );
    }
}
