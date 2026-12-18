use std::process::Stdio;
use std::time::Duration;

use nyris_protocol::v1::{Ping, Pong, PtyHostFrame, pty_host_frame::Kind};
use nyris_protocol::{read_frame, write_frame};

#[tokio::test]
async fn answers_ping_and_exits_on_eof() {
    let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_nyris-pty-host"))
        .arg("--stdio")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();

    for nonce in [7, u64::MAX] {
        let ping = PtyHostFrame {
            kind: Some(Kind::Ping(Ping { nonce })),
        };
        write_frame(&mut stdin, &ping).await.unwrap();
        let pong: PtyHostFrame = read_frame(&mut stdout).await.unwrap().unwrap();
        assert_eq!(pong.kind, Some(Kind::Pong(Pong { nonce })));
    }

    drop(stdin);
    let status = tokio::time::timeout(Duration::from_secs(5), child.wait())
        .await
        .expect("le pty-host doit sortir à l'EOF de stdin")
        .unwrap();
    assert!(status.success(), "{status}");
}
