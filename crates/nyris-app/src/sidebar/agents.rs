//! Section « Agents » de la barre de gauche (J6c, spec §5.8) : un rang par terminal d'agent vivant,
//! trié comme Orca (`AGENT_LIST_STATUS_RANK` : besoin de vous, en échec, travaille, fini, au repos),
//! avec espace, titre, ligne d'état et durée ; clic ou Entrée : aller au terminal.

use nyris_protocol::v1;

use crate::agent_badge::AgentStates;
use crate::attention::model;

/// Un rang de la section.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AgentRow {
    pub(crate) terminal: String,
    /// Espace du terminal, tel que la barre le nomme ; « Hors projet » hors espace.
    pub(crate) space_label: String,
    /// Nom de l'agent au catalogue : « Claude ».
    pub(crate) name: String,
    /// Titre de la session ; vide : aucun.
    pub(crate) title: String,
    /// Statut en mots : « travaille », « a fini », « attend votre permission », « tour en échec ».
    pub(crate) status: String,
    /// Ligne d'état de l'agent (message de hook, `msg` d'OSC 7501).
    pub(crate) line: String,
    pub(crate) rank: u8,
    pub(crate) since_ms: i64,
    /// Pour la couleur du point et l'icône du motif.
    pub(crate) state: v1::AgentState,
}

/// Statut en mots, sans le nom de l'agent.
fn status_words(s: &v1::AgentState) -> &'static str {
    match s.status() {
        v1::AgentStatus::Working => "travaille",
        v1::AgentStatus::Blocked => match s.kind() {
            v1::BlockKind::Question => "attend votre réponse",
            v1::BlockKind::Auth => "attend une connexion",
            _ => "attend votre permission",
        },
        v1::AgentStatus::Done if !s.seen => "a fini",
        v1::AgentStatus::Error => "tour en échec",
        _ => "au repos",
    }
}

/// Rangs des terminaux d'agent vivants : rang puis du plus récent au plus ancien. Un terminal dont
/// l'espace est inconnu est nommé par son espace vide (« Hors projet »).
pub(crate) fn rows(states: &AgentStates, snap: Option<&v1::ProjectSnapshot>) -> Vec<AgentRow> {
    let space_label = |terminal: &str| {
        let space = states.space_of(terminal).unwrap_or_default();
        snap.and_then(|s| s.workspaces.iter().find(|w| w.id == space))
            .map_or_else(|| "Hors projet".to_owned(), crate::sidebar::plan::label)
    };
    let mut out: Vec<AgentRow> = states
        .states()
        .iter()
        // Espace inconnu : on ne saurait pas y aller (TerminalList relu au prochain changement).
        .filter(|(id, s)| model::is_agent(s) && states.space_of(id).is_some())
        .map(|(terminal, s)| AgentRow {
            terminal: terminal.clone(),
            space_label: space_label(terminal),
            name: nyris_runtime::agents::find(&s.agent)
                .map_or(s.agent.as_str(), |d| d.name)
                .to_owned(),
            title: s.title.clone(),
            status: status_words(s).to_owned(),
            line: s.line.clone(),
            rank: model::rank(s),
            since_ms: s.since_ms,
            state: s.clone(),
        })
        .collect();
    out.sort_by(|a, b| {
        a.rank
            .cmp(&b.rank)
            .then(b.since_ms.cmp(&a.since_ms))
            .then(a.terminal.cmp(&b.terminal))
    });
    out
}

/// Durée depuis `since_ms` : « à l'instant » sous 60 s, « 3 min », « 2 h », « 3 j ».
pub(crate) fn ago(now_ms: i64, since_ms: i64) -> String {
    let s = (now_ms - since_ms).max(0) / 1000;
    match s {
        0..60 => "à l'instant".into(),
        60..3600 => format!("{} min", s / 60),
        3600..86_400 => format!("{} h", s / 3600),
        _ => format!("{} j", s / 86_400),
    }
}

/// Libellé lu : « Claude, espace login, a fini il y a 2 min » ; « Claude, espace api, travaille
/// depuis 3 min ».
pub(crate) fn row_label(r: &AgentRow, now_ms: i64) -> String {
    let when = ago(now_ms, r.since_ms);
    let when = match (r.rank, when.as_str()) {
        (_, "à l'instant") => when,
        // Un état qui dure : « depuis » ; un état atteint : « il y a ».
        (1 | 3, _) => format!("il y a {when}"),
        _ => format!("depuis {when}"),
    };
    let mut out = format!("{}, espace {}, {} {when}", r.name, r.space_label, r.status);
    if !r.title.is_empty() {
        out.push_str(&format!(", {}", r.title));
    }
    out
}

/// Ce qu'on lit d'un nombre de rangs dans l'en-tête : « AGENTS 3 ».
pub(crate) fn heading(n: usize) -> String {
    if n == 0 {
        "AGENTS".into()
    } else {
        format!("AGENTS {n}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, space: &str, status: &str, rank: u8, since_ms: i64) -> AgentRow {
        AgentRow {
            terminal: "t".into(),
            space_label: space.into(),
            name: name.into(),
            title: String::new(),
            status: status.into(),
            line: String::new(),
            rank,
            since_ms,
            state: v1::AgentState::default(),
        }
    }

    #[gpui::test]
    fn rows_sorted_like_orca(cx: &mut gpui::TestAppContext) {
        use crate::attention::model::tests::st;
        use v1::AgentStatus as S;
        let model = cx.update(AgentStates::install);
        model.update(cx, |m, cx| {
            for (id, status, seen, since) in [
                ("idle", S::Idle, false, 9),
                ("working", S::Working, false, 1),
                ("blocked", S::Blocked, false, 2),
                ("error", S::Error, false, 3),
                ("done", S::Done, false, 4),
                ("blocked2", S::Blocked, false, 8),
            ] {
                let mut s = st(status, seen);
                s.since_ms = since;
                m.set_space(id, "w");
                m.set(id, s, cx);
            }
            m.set_space("sans-espace-connu", "w");
            m.set("inconnu", st(S::Working, false), cx);
            m.set(
                "notice",
                v1::AgentState {
                    notice: "x".into(),
                    ..Default::default()
                },
                cx,
            );
        });
        let order: Vec<String> = model.read_with(cx, |m, _| {
            rows(m, None).into_iter().map(|r| r.terminal).collect()
        });
        assert_eq!(
            order,
            ["blocked2", "blocked", "error", "working", "done", "idle"]
        );
    }

    #[test]
    fn ago_forms() {
        assert_eq!(ago(59_000, 0), "à l'instant");
        assert_eq!(ago(180_000, 0), "3 min");
        assert_eq!(ago(2 * 3_600_000, 0), "2 h");
        assert_eq!(ago(3 * 86_400_000, 0), "3 j");
        assert_eq!(ago(0, 5_000), "à l'instant", "horloge en arrière");
    }

    #[test]
    fn row_label_forms() {
        let done = row("Claude", "login", "a fini", 3, 0);
        assert_eq!(
            row_label(&done, 120_000),
            "Claude, espace login, a fini il y a 2 min"
        );
        let working = row("Claude", "api", "travaille", 2, 0);
        assert_eq!(
            row_label(&working, 180_000),
            "Claude, espace api, travaille depuis 3 min"
        );
        let mut titled = row("Codex", "api", "au repos", 4, 0);
        titled.title = "Corriger le login".into();
        assert_eq!(
            row_label(&titled, 1_000),
            "Codex, espace api, au repos à l'instant, Corriger le login"
        );
        assert_eq!(heading(0), "AGENTS");
        assert_eq!(heading(3), "AGENTS 3");
    }
}
