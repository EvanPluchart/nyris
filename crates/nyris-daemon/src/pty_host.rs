//! Processus enfant `nyris-pty-host --stdio`, piloté par trames sur
//! stdin/stdout (chemin J0 : `Ping` seulement). Le pty-host détaché, sur son
//! propre socket, prend le relais quand le démon s'y attache (J2a, tâche 5).

use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use nyris_protocol::v1::{Ping, Pong, PtyHostFrame, pty_host_frame::Kind};
use nyris_protocol::{read_frame, write_frame};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::time::timeout;

const PING_TIMEOUT: Duration = Duration::from_secs(1);
/// Délai de sortie après fermeture de stdin, avant `kill`.
const STOP_TIMEOUT: Duration = Duration::from_secs(2);

/// `NYRIS_PTY_HOST_BIN` s'il est défini, sinon `nyris-pty-host` à côté de
/// l'exécutable courant.
pub fn default_binary() -> PathBuf {
    if let Some(bin) = std::env::var_os("NYRIS_PTY_HOST_BIN").filter(|v| !v.is_empty()) {
        return bin.into();
    }
    let name = format!("nyris-pty-host{}", std::env::consts::EXE_SUFFIX);
    match std::env::current_exe() {
        Ok(exe) => exe.with_file_name(name),
        Err(_) => name.into(),
    }
}

pub struct PtyHost {
    child: Child,
    /// `None` une fois arrêté, ou dès qu'un échange a échoué : une réponse
    /// coupée en plein milieu désynchronise le flux (R14), on n'y relit plus.
    pipes: Option<(ChildStdin, ChildStdout)>,
}

impl PtyHost {
    pub fn spawn(bin: &Path) -> io::Result<PtyHost> {
        let mut command = Command::new(bin);
        command
            .arg("--stdio")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            // Filet de sécurité si le démon s'arrête sans passer par `stop`.
            .kill_on_drop(true);
        // Démon détaché, sans console : sans ce drapeau, Windows en ouvrirait
        // une fenêtre pour le pty-host.
        #[cfg(windows)]
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        let mut child = command.spawn()?;
        let pipes = child.stdin.take().zip(child.stdout.take());
        Ok(PtyHost { child, pipes })
    }

    /// `Ping` avec un nonce aléatoire ; vivant si le même nonce revient en 1 s.
    pub async fn alive(&mut self) -> bool {
        let Some((stdin, stdout)) = &mut self.pipes else {
            return false;
        };
        let nonce = getrandom::u64().unwrap_or_default();
        let ping = PtyHostFrame {
            kind: Some(Kind::Ping(Ping { nonce })),
        };
        let answer = timeout(PING_TIMEOUT, async {
            write_frame(stdin, &ping).await?;
            read_frame::<_, PtyHostFrame>(stdout).await
        })
        .await;
        let alive = matches!(
            answer,
            Ok(Ok(Some(PtyHostFrame { kind: Some(Kind::Pong(Pong { nonce: got })) }))) if got == nonce
        );
        if !alive {
            // ponytail: un seul ping lent (> 1 s) condamne le pty-host pour la
            // vie du démon ; J2 doit ajouter tolérance et relance.
            tracing::warn!(?answer, "le pty-host ne répond plus");
            self.pipes = None;
        }
        alive
    }

    /// Ferme stdin (le pty-host sort à l'EOF) et attend sa sortie, puis le tue
    /// s'il traîne.
    pub async fn stop(&mut self) {
        self.pipes = None;
        if timeout(STOP_TIMEOUT, self.child.wait()).await.is_err() {
            tracing::warn!("le pty-host ne sort pas, kill");
            let _ = self.child.kill().await;
        }
    }
}
