//! Titre de la fenêtre et indicateur d'attention (spec J4 §5.8 ; Orca :
//! `window-title-status-coordinator.ts:15-40`). J6c : « travaille » `◌ ` et l'attention des agents
//! (spec J6 §5.8), `● ` restant prioritaire.

use nyris_protocol::v1;

use super::doc::WinKind;

/// Indicateur d'attention, en tête du titre : un onglet de la fenêtre ou un espace qu'aucune
/// fenêtre ne montre est non lu.
pub(crate) const ATTENTION: &str = "● ";
/// Un agent de la fenêtre travaille (J6c).
pub(crate) const WORKING: &str = "◌ ";

/// Marque en tête du titre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Marker {
    None,
    Working,
    Attention,
}

/// `Attention` sur non-lu (règle de J4c) ou un agent qui a besoin de vous, sinon `Working` si un agent
/// travaille, sinon rien. `states` : agents des terminaux des onglets que montre la fenêtre.
pub(crate) fn marker(unread: bool, states: &[&v1::AgentState]) -> Marker {
    if unread || states.iter().any(|s| crate::attention::model::needs_you(s)) {
        Marker::Attention
    } else if states
        .iter()
        .any(|s| crate::attention::model::is_agent(s) && s.status() == v1::AgentStatus::Working)
    {
        Marker::Working
    } else {
        Marker::None
    }
}

/// Titre d'une fenêtre : `api — Serveur` (complète), `Serveur — api` (d'onglets), `api` sans onglet,
/// « Nyris » sans espace ; `attention` met `ATTENTION` en tête. `space` : le nom affiché (« Hors
/// projet » compris), pas l'identifiant ; `marker` : `● ` ou `◌ ` en tête.
pub(crate) fn window_title(
    kind: WinKind,
    space: Option<&str>,
    tab: Option<&str>,
    marker: Marker,
) -> String {
    let base = match (space, tab) {
        (None, _) => "Nyris".to_owned(),
        (Some(space), None) => space.to_owned(),
        (Some(space), Some(tab)) => match kind {
            WinKind::Full => format!("{space} — {tab}"),
            WinKind::Tabs => format!("{tab} — {space}"),
        },
    };
    match marker {
        Marker::Attention => format!("{ATTENTION}{base}"),
        Marker::Working => format!("{WORKING}{base}"),
        Marker::None => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_forms() {
        use WinKind::{Full, Tabs};
        let api = Some("api");
        let tab = Some("Serveur");
        assert_eq!(
            window_title(Full, api, tab, Marker::Attention),
            "● api — Serveur"
        );
        assert_eq!(window_title(Full, api, tab, Marker::None), "api — Serveur");
        assert_eq!(window_title(Full, api, None, Marker::None), "api");
        assert_eq!(window_title(Full, api, None, Marker::Attention), "● api");
        assert_eq!(window_title(Full, None, None, Marker::None), "Nyris");
        assert_eq!(window_title(Full, None, None, Marker::Attention), "● Nyris");
        assert_eq!(window_title(Tabs, api, tab, Marker::None), "Serveur — api");
        assert_eq!(
            window_title(Tabs, api, tab, Marker::Attention),
            "● Serveur — api"
        );
        assert_eq!(
            window_title(Full, Some("Hors projet"), None, Marker::None),
            "Hors projet"
        );
        assert_eq!(
            window_title(Full, api, tab, Marker::Working),
            "◌ api — Serveur"
        );
    }

    #[test]
    fn marker_precedence() {
        use crate::attention::model::tests::st;
        use v1::AgentStatus as S;
        let working = st(S::Working, false);
        assert_eq!(marker(true, &[&working]), Marker::Attention);
        assert_eq!(marker(false, &[&working]), Marker::Working);
        assert_eq!(marker(false, &[&st(S::Blocked, false)]), Marker::Attention);
        assert_eq!(marker(false, &[&st(S::Done, false)]), Marker::Attention);
        assert_eq!(marker(false, &[&st(S::Done, true)]), Marker::None);
        assert_eq!(marker(false, &[]), Marker::None);
    }
}
