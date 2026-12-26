//! Titre de la fenêtre et indicateur d'attention (spec J4 §5.8 ; Orca :
//! `window-title-status-coordinator.ts:15-40`). « Travaille » `◌ ` et l'attention des agents
//! viendront au même endroit (J6).

use super::doc::WinKind;

/// Indicateur d'attention, en tête du titre : un onglet de la fenêtre ou un espace qu'aucune
/// fenêtre ne montre est non lu.
pub(crate) const ATTENTION: &str = "● ";

/// Titre d'une fenêtre : `api — Serveur` (complète), `Serveur — api` (d'onglets), `api` sans onglet,
/// « Nyris » sans espace ; `attention` met `ATTENTION` en tête. `space` : le nom affiché (« Hors
/// projet » compris), pas l'identifiant.
pub(crate) fn window_title(
    kind: WinKind,
    space: Option<&str>,
    tab: Option<&str>,
    attention: bool,
) -> String {
    let base = match (space, tab) {
        (None, _) => "Nyris".to_owned(),
        (Some(space), None) => space.to_owned(),
        (Some(space), Some(tab)) => match kind {
            WinKind::Full => format!("{space} — {tab}"),
            WinKind::Tabs => format!("{tab} — {space}"),
        },
    };
    if attention {
        format!("{ATTENTION}{base}")
    } else {
        base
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
        assert_eq!(window_title(Full, api, tab, true), "● api — Serveur");
        assert_eq!(window_title(Full, api, tab, false), "api — Serveur");
        assert_eq!(window_title(Full, api, None, false), "api");
        assert_eq!(window_title(Full, api, None, true), "● api");
        assert_eq!(window_title(Full, None, None, false), "Nyris");
        assert_eq!(window_title(Full, None, None, true), "● Nyris");
        assert_eq!(window_title(Tabs, api, tab, false), "Serveur — api");
        assert_eq!(window_title(Tabs, api, tab, true), "● Serveur — api");
        assert_eq!(
            window_title(Full, Some("Hors projet"), None, false),
            "Hors projet"
        );
    }
}
