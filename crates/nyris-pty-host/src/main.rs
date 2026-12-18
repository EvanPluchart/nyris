//! Hôte des terminaux du démon Nyris. En J0, il répond seulement aux `Ping` :
//! une trame `PtyHostFrame` par message sur stdin, réponse sur stdout ; il
//! s'arrête à l'EOF de stdin (le démon ferme le tube) ou si stdout se ferme.

use nyris_protocol::v1::{Pong, PtyHostFrame, pty_host_frame::Kind};
use nyris_protocol::{read_frame, write_frame};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let mut stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    while let Ok(Some(frame)) = read_frame::<_, PtyHostFrame>(&mut stdin).await {
        if let Some(Kind::Ping(ping)) = frame.kind {
            let pong = PtyHostFrame {
                kind: Some(Kind::Pong(Pong { nonce: ping.nonce })),
            };
            if write_frame(&mut stdout, &pong).await.is_err() {
                break;
            }
        }
    }
}
