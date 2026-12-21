//! État de la connexion au démon et texte de la barre d'état.

use std::time::Duration;

use nyris_protocol::v1;
use nyris_runtime::client::ClosedReason;

#[derive(Debug, Clone, PartialEq)]
pub enum DaemonState {
    Connecting,
    Connected(v1::Status),
    /// Connexion perdue sans arrêt annoncé : nouvel essai automatique après `delay` ; `error` : la
    /// dernière erreur de connexion (binaire introuvable, refus…), montrée avec.
    Retrying {
        delay: Duration,
        error: Option<String>,
    },
    /// Arrêt annoncé (`nyris daemon stop`) : aucun nouvel essai sans « Réessayer ».
    Stopped,
    Failed(String),
}

/// Texte de la barre d'état ; sans type GPUI, testé sans fenêtre.
pub fn status_label(client_version: &str, state: &DaemonState) -> String {
    match state {
        DaemonState::Connecting => "Connexion au démon…".into(),
        DaemonState::Connected(status) => {
            let mut label = format!("Démon connecté · v{}", status.daemon_version);
            if status.daemon_version != client_version {
                label.push_str(&format!(" (app v{client_version})"));
            }
            label.push_str(&format!(" · pid {}", status.pid));
            if !status.pty_host_alive {
                label.push_str(" · terminaux indisponibles");
            }
            label
        }
        DaemonState::Retrying { delay, error } => {
            let mut label = format!(
                "Démon injoignable — nouvel essai dans {} s",
                delay.as_millis().div_ceil(1000)
            );
            if let Some(error) = error {
                label.push_str(&format!(" · {error}"));
            }
            label
        }
        DaemonState::Stopped => "Démon arrêté".into(),
        DaemonState::Failed(error) => format!("Échec de la connexion : {error}"),
    }
}

/// Annonce `PtyHostState` du démon : le pty-host s'attache (ou se perd) après la lecture de
/// `Status`. Rend vrai si l'état a changé.
pub fn set_pty_host_alive(state: &mut DaemonState, alive: bool) -> bool {
    match state {
        DaemonState::Connected(status) if status.pty_host_alive != alive => {
            status.pty_host_alive = alive;
            true
        }
        _ => false,
    }
}

/// Faut-il se reconnecter après la fin de la connexion ? Pas après un arrêt annoncé (l'app ne
/// relance pas un démon qu'on vient d'arrêter) ; oui sinon, qu'il finisse en fin de flux ou, tué
/// brutalement, en erreur d'E/S (ECONNRESET).
pub fn reconnects_after(reason: &ClosedReason) -> bool {
    if let ClosedReason::Error(error) = reason {
        tracing::warn!("connexion au démon perdue : {error}");
    }
    *reason != ClosedReason::ShuttingDown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connected(daemon_version: &str, pty_host_alive: bool) -> DaemonState {
        DaemonState::Connected(v1::Status {
            daemon_version: daemon_version.into(),
            protocol_version: 1,
            pid: 4242,
            pty_host_alive,
            ..Default::default()
        })
    }

    #[test]
    fn pty_host_state_updates_connected_label() {
        let mut state = connected("0.0.1", false);
        assert!(status_label("0.0.1", &state).contains("terminaux indisponibles"));
        assert!(set_pty_host_alive(&mut state, true));
        assert_eq!(
            status_label("0.0.1", &state),
            "Démon connecté · v0.0.1 · pid 4242"
        );
        assert!(!set_pty_host_alive(&mut state, true), "rien ne change");
        let mut stopped = DaemonState::Stopped;
        assert!(!set_pty_host_alive(&mut stopped, true));
        assert_eq!(stopped, DaemonState::Stopped);
    }

    #[test]
    fn label_connecting() {
        assert_eq!(
            status_label("0.0.1", &DaemonState::Connecting),
            "Connexion au démon…"
        );
    }

    #[test]
    fn label_connected() {
        let label = status_label("0.0.1", &connected("0.0.1", true));
        assert_eq!(label, "Démon connecté · v0.0.1 · pid 4242");
    }

    #[test]
    fn label_connected_flags_version_mismatch_and_terminals() {
        let label = status_label("0.0.1", &connected("0.0.2", false));
        assert!(label.contains("Démon connecté"), "{label}");
        assert!(label.contains("v0.0.2 (app v0.0.1)"), "{label}");
        assert!(label.contains("pid 4242"), "{label}");
        assert!(label.contains("terminaux indisponibles"), "{label}");
    }

    #[test]
    fn label_stopped() {
        assert_eq!(status_label("0.0.1", &DaemonState::Stopped), "Démon arrêté");
    }

    #[test]
    fn label_failed() {
        let state = DaemonState::Failed("binaire introuvable : /x".into());
        let label = status_label("0.0.1", &state);
        assert!(label.contains("binaire introuvable : /x"), "{label}");
    }

    #[test]
    fn label_retrying() {
        let label = |ms, error: Option<&str>| {
            status_label(
                "0.0.1",
                &DaemonState::Retrying {
                    delay: Duration::from_millis(ms),
                    error: error.map(Into::into),
                },
            )
        };
        assert_eq!(
            label(500, None),
            "Démon injoignable — nouvel essai dans 1 s"
        );
        assert_eq!(
            label(10_000, None),
            "Démon injoignable — nouvel essai dans 10 s"
        );
        // L'erreur n'est pas masquée : binaire introuvable, connexion refusée…
        assert_eq!(
            label(2000, Some("binaire introuvable : /x")),
            "Démon injoignable — nouvel essai dans 2 s · binaire introuvable : /x"
        );
    }

    /// Un démon tué peut se terminer en ECONNRESET (`Error`) plutôt qu'en EOF : nouvel essai dans
    /// les deux cas ; un arrêt annoncé, jamais.
    #[test]
    fn reconnects_after_mapping() {
        assert!(!reconnects_after(&ClosedReason::ShuttingDown));
        assert!(reconnects_after(&ClosedReason::Eof));
        assert!(reconnects_after(&ClosedReason::Error(
            "connection reset".into()
        )));
    }
}
