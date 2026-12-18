use std::time::Duration;

use nyris_protocol::v1::{ClientKind, Envelope, Hello, envelope, hello};
use nyris_protocol::{FrameError, MAX_FRAME_LEN, read_frame, write_frame};
use tokio::io::{AsyncWriteExt, duplex};
use tokio::time::timeout;

fn hello_envelope() -> Envelope {
    Envelope {
        kind: Some(envelope::Kind::Hello(Hello {
            protocol_version: 1,
            client_kind: ClientKind::Cli as i32,
            auth: Some(hello::Auth::LocalToken(vec![7; 32])),
            ..Default::default()
        })),
    }
}

#[tokio::test]
async fn roundtrip_envelope() {
    let (mut w, mut r) = duplex(1024);
    let sent = hello_envelope();
    write_frame(&mut w, &sent).await.unwrap();
    let got: Envelope = read_frame(&mut r).await.unwrap().unwrap();
    assert_eq!(got, sent);
}

#[tokio::test]
async fn clean_eof_returns_none() {
    let (w, mut r) = duplex(1024);
    drop(w);
    let got: Option<Envelope> = read_frame(&mut r).await.unwrap();
    assert_eq!(got, None);
}

#[tokio::test]
async fn truncated_prefix_is_error() {
    let (mut w, mut r) = duplex(1024);
    w.write_all(&[0, 0]).await.unwrap();
    drop(w);
    let got = read_frame::<_, Envelope>(&mut r).await;
    assert!(matches!(got, Err(FrameError::Truncated)), "{got:?}");
}

#[tokio::test]
async fn truncated_body_is_error() {
    let (mut w, mut r) = duplex(1024);
    w.write_all(&10u32.to_be_bytes()).await.unwrap();
    w.write_all(&[1, 2, 3, 4]).await.unwrap();
    drop(w);
    let got = read_frame::<_, Envelope>(&mut r).await;
    assert!(matches!(got, Err(FrameError::Truncated)), "{got:?}");
}

#[tokio::test]
async fn oversize_rejected_before_alloc() {
    let (mut w, mut r) = duplex(1024);
    let announced = (MAX_FRAME_LEN + 1) as u32;
    w.write_all(&announced.to_be_bytes()).await.unwrap();
    // `w` reste ouvert : lire le corps bloquerait, le refus doit être immédiat.
    let got = timeout(Duration::from_secs(1), read_frame::<_, Envelope>(&mut r))
        .await
        .expect("le refus doit précéder toute lecture du corps");
    assert!(
        matches!(got, Err(FrameError::TooLarge(n)) if n == announced),
        "{got:?}"
    );
}

#[tokio::test]
async fn oversize_write_rejected() {
    let (mut w, _r) = duplex(1024);
    let big = nyris_protocol::v1::StreamData {
        data: vec![0; MAX_FRAME_LEN + 1],
        ..Default::default()
    };
    let got = write_frame(&mut w, &big).await;
    assert!(matches!(got, Err(FrameError::TooLarge(_))), "{got:?}");
}
