//! Titre automatique d'un onglet (spec J4 §5.6). D'après Orca (MIT, commit `aa011193`) :
//! `tab-title-resolution.ts:104-121`, ramené à ce que J4 connaît. Valeurs et comportement seulement,
//! code écrit pour Nyris. J6b (spec J6 §5.6) : le titre de session de l'agent du panneau actif
//! (`AgentState.title`) passe avant le titre du programme ; un titre choisi par l'utilisateur
//! (onglet ou panneau) gagne toujours.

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
    /// Titre propre de cette vue, tiré de sa feuille (« Δ app.rs », `view_slot::view_title`).
    pub(crate) view_title: Option<String>,
    /// Titre choisi pour le panneau actif (renommage du panneau).
    pub(crate) pane: Option<&'a str>,
    /// Titre de session de l'agent du panneau actif (J6b).
    pub(crate) agent: Option<&'a str>,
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

/// Titre montré de chaque onglet, dans l'ordre de la barre : `title`, sinon `label`, sinon le titre
/// propre de sa vue active (« Δ app.rs »), sinon le nom de sa sorte (« Éditeur »), sinon le titre
/// choisi du panneau actif, sinon le titre de session de son agent, sinon son titre OSC, sinon le nom
/// de son dossier (deux « api » : « api », « api · 2 »), sinon « Terminal N » (N : sa place dans la barre, à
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
                .or_else(|| t.view.and(t.view_title.clone()))
                .or_else(|| t.view.map(kind_label))
                .or_else(|| named([t.pane, t.agent]))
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
            view_title: None,
            pane: None,
            agent: None,
            osc,
            cwd,
        }
    }

    /// Titre choisi (onglet ou panneau) > titre de session de l'agent > titre OSC > dossier.
    #[test]
    fn user_title_beats_session_title() {
        let agent = |title, pane, osc| TitleInput {
            pane,
            agent: Some("Corrige le test de connexion"),
            ..input(title, None, osc, Some("/code/api"))
        };
        assert_eq!(
            titles(&[
                agent(Some("Serveur"), Some("Volet"), Some("claude")),
                agent(None, Some("Volet"), Some("claude")),
                agent(None, None, Some("claude")),
                TitleInput {
                    agent: Some("  "),
                    ..input(None, None, Some("claude"), None)
                },
            ]),
            ["Serveur", "Volet", "Corrige le test de connexion", "claude"]
        );
    }

    /// Titre propre d'une vue avant le nom de sa sorte.
    #[test]
    fn view_title_before_kind_label() {
        let diff = |view_title: Option<&str>| TitleInput {
            view: Some("diff"),
            view_title: view_title.map(str::to_owned),
            ..input(None, None, Some("vim"), None)
        };
        assert_eq!(
            titles(&[diff(Some("Δ app.rs")), diff(None)]),
            ["Δ app.rs", "Diff"]
        );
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
