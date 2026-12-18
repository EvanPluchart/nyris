//! État de la connexion au démon et texte affiché par la fenêtre.

use nyris_protocol::v1;

pub enum ConnectionState {
    Connecting,
    Connected(v1::Status),
    Failed(String),
}

/// Lignes affichées pour `state` ; sans type GPUI, testées sans fenêtre.
pub fn status_lines(client_version: &str, state: &ConnectionState) -> Vec<String> {
    let mut lines = vec![format!("Nyris {client_version}")];
    match state {
        ConnectionState::Connecting => lines.push("Connexion au démon…".into()),
        ConnectionState::Connected(status) => {
            lines.push(format!(
                "Démon {} · protocole {}",
                status.daemon_version, status.protocol_version
            ));
            let terminals = if status.pty_host_alive {
                "prêt"
            } else {
                "indisponible"
            };
            lines.push(format!("Terminaux : {terminals}"));
        }
        ConnectionState::Failed(error) => lines.push(format!("Erreur : {error}")),
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connected(pty_host_alive: bool) -> ConnectionState {
        ConnectionState::Connected(v1::Status {
            daemon_version: "0.0.1".into(),
            protocol_version: 1,
            pty_host_alive,
            ..Default::default()
        })
    }

    #[test]
    fn connecting() {
        assert_eq!(
            status_lines("0.0.1", &ConnectionState::Connecting),
            ["Nyris 0.0.1", "Connexion au démon…"]
        );
    }

    #[test]
    fn connected_with_terminals() {
        let lines = status_lines("0.0.1", &connected(true));
        assert!(
            lines.contains(&"Démon 0.0.1 · protocole 1".to_string()),
            "{lines:?}"
        );
        assert!(lines.contains(&"Terminaux : prêt".to_string()), "{lines:?}");
    }

    #[test]
    fn connected_without_terminals() {
        let lines = status_lines("0.0.1", &connected(false));
        assert!(
            lines.contains(&"Terminaux : indisponible".to_string()),
            "{lines:?}"
        );
    }

    #[test]
    fn failed() {
        let state = ConnectionState::Failed("binaire introuvable : /x".into());
        let lines = status_lines("0.0.1", &state);
        assert!(
            lines.contains(&"Erreur : binaire introuvable : /x".to_string()),
            "{lines:?}"
        );
    }
}
