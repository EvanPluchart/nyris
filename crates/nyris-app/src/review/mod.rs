//! Revue (J5d, spec J5 §5.14) : textes communs aux pastilles des cartes, au panneau « Revue » de la
//! barre de droite (`panel`), à l'élément « Hébergeur » de la barre d'état et au dialogue
//! « Hébergeurs » (`hosts`).
//!
//! Tout texte venu de l'hébergeur (titres, noms, comptes, journaux) est non fiable : une ligne passe
//! par `hyperlink::display` (caractères cachés en `\u{…}`) puis est coupée (`one_line`) ; plusieurs
//! lignes, par `trust::escape_hidden`. Les deux lisent la table unique `nyris_runtime::hidden`.

pub(crate) mod command;
pub(crate) mod conversation;
pub(crate) mod create;
pub(crate) mod hosts;
pub(crate) mod mentions;
pub(crate) mod page;
pub(crate) mod panel;

use gpui::App;
use nyris_protocol::v1;
use nyris_runtime::client::ClientError;

use crate::daemon_link::Link;
use crate::terminal::hyperlink::display;

/// État des hébergeurs chez un démon sans `forge.v1` (dit sans toast : rien n'y est demandé de lui-même).
pub(crate) const OLD_DAEMON: &str = "Hébergeurs : indisponible (démon trop ancien)";

/// Le démon connecté sait les hébergeurs (`forge.v1`) ; sinon pastilles, panneau « Revue » et
/// élément de la barre d'état se masquent.
pub(crate) fn supported(cx: &App) -> bool {
    Link::global(cx)
        .and_then(|l| l.read(cx).connection())
        .is_some_and(|c| c.supports(nyris_protocol::CAP_FORGE))
}

/// Connecté à un démon sans `forge.v1` (ruling c2 : l'état des hébergeurs le dit, sans toast).
pub(crate) fn old_daemon(cx: &App) -> bool {
    Link::global(cx)
        .and_then(|l| l.read(cx).connection())
        .is_some_and(|c| !c.supports(nyris_protocol::CAP_FORGE))
}

/// Texte d'hébergeur sur une ligne : caractères cachés et fins de ligne échappés, au plus `max`
/// caractères, « … » au-delà.
pub(crate) fn one_line(text: &str, max: usize) -> String {
    let shown = display(text);
    if shown.chars().count() <= max {
        return shown;
    }
    shown
        .chars()
        .take(max.saturating_sub(1))
        .chain(['…'])
        .collect()
}

/// « PR » (GitHub) ou « MR » (GitLab).
pub(crate) fn kind(provider: &str) -> &'static str {
    if provider == "gitlab" { "MR" } else { "PR" }
}

/// « #412 » (GitHub) ou « !45 » (GitLab).
pub(crate) fn number(r: &v1::ReviewSummary) -> String {
    let sign = if r.provider == "gitlab" { '!' } else { '#' };
    format!("{sign}{}", r.number)
}

/// « PR #412 ouverte », « MR !45 fusionnée » : numéro et état, du démon (jamais un texte de l'hébergeur).
pub(crate) fn summary_text(r: &v1::ReviewSummary) -> String {
    format!(
        "{} {} {}",
        kind(&r.provider),
        number(r),
        state_word(&r.state)
    )
}

/// Ouverte (brouillon compris).
pub(crate) fn is_open(r: &v1::ReviewSummary) -> bool {
    matches!(r.state.as_str(), "open" | "draft")
}

/// « GitHub » ou « GitLab » ; autre fournisseur : aucun.
pub(crate) fn provider_name(provider: &str) -> Option<&'static str> {
    match provider {
        "github" => Some("GitHub"),
        "gitlab" => Some("GitLab"),
        _ => None,
    }
}

/// État d'une PR en mots ; vide ou inconnu : « état inconnu » (jamais deviné).
pub(crate) fn state_word(state: &str) -> &'static str {
    match state {
        "draft" => "brouillon",
        "open" => "ouverte",
        "merged" => "fusionnée",
        "closed" => "fermée",
        _ => "état inconnu",
    }
}

/// Icône de l'état : la couleur ne porte jamais seule l'information.
pub(crate) fn state_glyph(state: &str) -> &'static str {
    match state {
        "draft" => "◌",
        "open" => "○",
        "merged" => "✓",
        "closed" => "✕",
        _ => "?",
    }
}

/// Vérifications d'un résumé en mots ; `none` ou inconnu : aucun.
pub(crate) fn checks_word(checks: &str) -> Option<&'static str> {
    match checks {
        "pending" => Some("vérifications en cours"),
        "success" => Some("vérifications réussies"),
        "failure" => Some("vérifications en échec"),
        _ => None,
    }
}

/// Point des vérifications.
pub(crate) fn checks_glyph(checks: &str) -> Option<&'static str> {
    match checks {
        "pending" => Some("●"),
        "success" => Some("✓"),
        "failure" => Some("✕"),
        _ => None,
    }
}

/// Résultat d'une lecture posé dans `slot` ; relecture de fond (`refresh`) refusée (plancher du budget,
/// hors ligne) : ce qui est déjà lu reste à l'écran.
pub(crate) fn settle<T>(
    slot: &mut Option<Result<T, String>>,
    got: Result<T, String>,
    refresh: bool,
) {
    if !(refresh && got.is_err() && matches!(slot, Some(Ok(_)))) {
        *slot = Some(got);
    }
}

/// Hébergeur du projet de l'espace `space` (instantané de la liaison) : (projet, hébergeur).
pub(crate) fn forge_of(space: &str, cx: &App) -> Option<(String, v1::ForgeRef)> {
    let link = Link::global(cx)?;
    let projects = link.read(cx).projects.read(cx);
    let snap = projects.snapshot()?;
    let ws = snap.workspaces.iter().find(|w| w.id == space)?;
    let project = snap.projects.iter().find(|p| p.id == ws.project_id)?;
    let forge = project.forge.clone()?;
    provider_name(&forge.provider)?;
    Some((project.id.clone(), forge))
}

/// L'espace `space` de l'instantané.
pub(crate) fn workspace_of(space: &str, cx: &App) -> Option<v1::Workspace> {
    let link = Link::global(cx)?;
    let projects = link.read(cx).projects.read(cx);
    let snap = projects.snapshot()?;
    snap.workspaces.iter().find(|w| w.id == space).cloned()
}

/// Refus d'une requête d'hébergeur en français. Démon sans `forge.v1` (`unknown_method`) :
/// « Hébergeurs : indisponible (démon trop ancien) », sans toast.
pub(crate) fn error_text(e: &ClientError) -> String {
    if matches!(e, ClientError::Daemon(d) if d.code == "unknown_method") {
        return OLD_DAEMON.into();
    }
    crate::sidebar::error_text(e)
}

/// « il y a 2 h » depuis `at` (ms depuis l'époque), `now` en ms.
pub(crate) fn ago(at: i64, now: i64) -> String {
    let s = (now - at).max(0) / 1000;
    match s {
        0..60 => "à l'instant".into(),
        60..3600 => format!("il y a {} min", s / 60),
        3600..86_400 => format!("il y a {} h", s / 3600),
        _ => format!("il y a {} j", s / 86_400),
    }
}

/// Maintenant, en ms depuis l'époque.
pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// L'URL `url` d'un résumé n'est ouverte que vers l'hôte du projet, par `hyperlink::open` (`http`
/// et `https` au navigateur, rien d'autre) ; sinon rien.
pub(crate) fn open_url(url: &str, host: &str, cx: &App) -> bool {
    let same_host = url::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https" && u.host_str().is_some_and(|h| h.eq_ignore_ascii_case(host))
    });
    if same_host {
        crate::terminal::hyperlink::open(url, cx);
    }
    same_host
}

#[cfg(test)]
pub(crate) mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::daemon_link::tests::{Fake, in_space};
    use crate::source_control::tests::{CAPS, set_snapshot};
    use crate::windows::tests::tabs_json;

    /// Démon J5d : celui des tests de « Modifications », avec `forge.v1`.
    pub(crate) const FORGE_CAPS: [&str; 7] = [
        CAPS[0],
        CAPS[1],
        CAPS[2],
        CAPS[3],
        CAPS[4],
        CAPS[5],
        nyris_protocol::CAP_FORGE,
    ];

    /// Faux démon `forge.v1` : espaces `lab` (projet `p-lab`, GitHub) et `api` (projet `p-api`,
    /// GitLab), un terminal chacun ; hébergeurs en état `lab` et `api`.
    pub(crate) fn forge_fake(cx: &mut TestAppContext, lab: &str, api: &str) -> Fake {
        let (l, a) = (tabs_json(&["l1"]), tabs_json(&["a1"]));
        let fake = Fake::with(
            cx,
            &FORGE_CAPS,
            &[("ws:lab", &l), ("ws:api", &a)],
            vec![in_space("l1", "lab"), in_space("a1", "api")],
        );
        set_forges(&fake, lab, api);
        fake
    }

    /// Hébergeurs de `p-lab` (github.com) et `p-api` (gitlab.com) : `state` ou `state/budget`.
    pub(crate) fn set_forges(fake: &Fake, lab: &str, api: &str) {
        let forge = |provider: &str, host: &str, spec: &str| {
            let (state, budget) = spec.split_once('/').unwrap_or((spec, "ok"));
            v1::ForgeRef {
                provider: provider.into(),
                host: host.into(),
                repo: "o/r".into(),
                remote: "origin".into(),
                state: state.into(),
                budget: budget.into(),
            }
        };
        set_snapshot(fake, |snap| {
            for p in &mut snap.projects {
                match p.id.as_str() {
                    "p-lab" => p.forge = Some(forge("github", "github.com", lab)),
                    "p-api" => p.forge = Some(forge("gitlab", "gitlab.com", api)),
                    _ => {}
                }
            }
        });
    }

    #[test]
    fn one_line_escapes_and_cuts() {
        assert_eq!(one_line("a\u{202e}b", 80), "a\\u{202e}b");
        assert_eq!(one_line("ligne\nautre", 80), "ligne\\u{a}autre");
        assert_eq!(one_line("abcdef", 4), "abc…");
        assert_eq!(one_line("abcd", 4), "abcd");
    }

    #[test]
    fn ago_forms() {
        let h = 3_600_000;
        assert_eq!(ago(0, 2 * h), "il y a 2 h");
        assert_eq!(ago(0, 5 * 60_000), "il y a 5 min");
        assert_eq!(ago(0, 10), "à l'instant");
        assert_eq!(ago(0, 50 * h), "il y a 2 j");
    }
}
