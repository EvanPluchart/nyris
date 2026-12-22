//! États vides de la barre de projets : chargement, démon injoignable ou trop ancien, aucun projet,
//! tous masqués, filtres qui cachent tout.
//!
//! Cas, textes (traduits) et « Effacer les filtres » repris d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. ») :
//! `src/renderer/src/components/sidebar/worktree-list/listing/EmptyState.tsx`.

use gpui::{Action as _, AnyElement, App, Entity, div, prelude::*};
use gpui_kit::component::button::Button;
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};

use super::model::{ProjectsModel, ProjectsStatus};
use super::plan::Empty;
use super::state::Filters;
use crate::commands::{AddProject, ImportFromOrca};

/// Message à montrer sous les lignes ; `None` : rien. Sans instantané, seul l'état de la connexion
/// compte ; démon trop ancien : l'explication, sans bouton (« Réessayer » est dans la barre d'état).
/// Aucun projet : « Ajouter un projet » (avec `shortcut`, son raccourci), et « Importer depuis
/// Orca » s'il y a un profil.
pub fn empty_state(
    status: ProjectsStatus,
    empty: Option<Empty>,
    has_snapshot: bool,
    model: &Entity<ProjectsModel>,
    shortcut: Option<String>,
    cx: &App,
) -> Option<AnyElement> {
    let text = empty_text(status, empty, has_snapshot)?;
    let usable = status != ProjectsStatus::Unsupported && has_snapshot;
    let filtered = usable && empty == Some(Empty::Filtered);
    let none = usable && empty == Some(Empty::NoProjects);
    let orca = none && model.read(cx).orca_profile() == Some(true);
    let model = model.clone();
    Some(
        v_flex()
            .px_3()
            .py_2()
            .gap_2()
            .items_start()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .debug_selector(|| "sidebar-empty".into())
            .child(div().child(text))
            .when(filtered, |col| {
                col.child(
                    div()
                        .debug_selector(|| "sidebar-clear-filters".into())
                        .child(
                            Button::new("sidebar-clear-filters")
                                .label("Effacer les filtres")
                                .accessibility_label("Effacer les filtres")
                                .outline()
                                .xsmall()
                                .on_click(move |_, _, cx| {
                                    model.update(cx, |m, cx| {
                                        m.update_doc(cx, |d| d.set::<Filters>("filters", None))
                                    })
                                }),
                        ),
                )
            })
            .when(none, |col| {
                col.child(
                    h_flex()
                        .gap_2()
                        .debug_selector(|| "sidebar-empty-add".into())
                        .child(
                            Button::new("sidebar-empty-add")
                                .label("Ajouter un projet")
                                .accessibility_label("Ajouter un projet")
                                .outline()
                                .xsmall()
                                .on_click(|_, window, cx| {
                                    window.dispatch_action(AddProject.boxed_clone(), cx)
                                }),
                        )
                        .children(shortcut.map(Kbd::label)),
                )
            })
            .when(orca, |col| {
                col.child(
                    div().debug_selector(|| "sidebar-empty-orca".into()).child(
                        Button::new("sidebar-empty-orca")
                            .label("Importer depuis Orca")
                            .accessibility_label("Importer depuis Orca")
                            .outline()
                            .xsmall()
                            .on_click(|_, window, cx| {
                                window.dispatch_action(ImportFromOrca.boxed_clone(), cx)
                            }),
                    ),
                )
            })
            .into_any_element(),
    )
}

/// Texte de l'état vide (voir `empty_state`).
pub(crate) fn empty_text(
    status: ProjectsStatus,
    empty: Option<Empty>,
    has_snapshot: bool,
) -> Option<&'static str> {
    Some(match (status, has_snapshot, empty) {
        (ProjectsStatus::Unsupported, ..) => {
            "Démon trop ancien pour les projets. Arrêtez-le (nyris daemon stop), puis Réessayer."
        }
        (ProjectsStatus::Connecting, false, _) => "Chargement des projets…",
        (ProjectsStatus::Offline, false, _) => "Démon injoignable.",
        (_, false, _) | (_, true, None) => return None,
        (_, true, Some(Empty::NoProjects)) => "Aucun projet.",
        (_, true, Some(Empty::AllHidden)) => {
            "Tous les projets sont masqués. Affichez-en un dans « Projets masqués »."
        }
        (_, true, Some(Empty::Filtered)) => "Aucun espace ne correspond aux filtres.",
    })
}
