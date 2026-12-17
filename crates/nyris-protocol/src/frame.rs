//! Trame : longueur `u32` big-endian, puis message protobuf.

use prost::Message;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::MAX_FRAME_LEN;

#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("erreur d'entrée/sortie : {0}")]
    Io(#[from] std::io::Error),
    #[error("trame de {0} octets, au-delà de la limite")]
    TooLarge(u32),
    #[error("flux coupé au milieu d'une trame")]
    Truncated,
    #[error("message protobuf invalide : {0}")]
    Decode(#[from] prost::DecodeError),
}

/// Écrit `msg` précédé de sa longueur, puis vide le tampon du flux.
pub async fn write_frame<W, M>(w: &mut W, msg: &M) -> Result<(), FrameError>
where
    W: AsyncWrite + Unpin,
    M: Message,
{
    let len = msg.encoded_len();
    if len > MAX_FRAME_LEN {
        return Err(FrameError::TooLarge(u32::try_from(len).unwrap_or(u32::MAX)));
    }
    let mut buf = Vec::with_capacity(4 + len);
    buf.extend_from_slice(&(len as u32).to_be_bytes());
    msg.encode(&mut buf).expect("la capacité couvre le message");
    w.write_all(&buf).await?;
    w.flush().await?;
    Ok(())
}

/// Lit une trame. `Ok(None)` si le flux se termine proprement avant le premier
/// octet du préfixe ; fin de flux en cours de trame : `Truncated`.
pub async fn read_frame<R, M>(r: &mut R) -> Result<Option<M>, FrameError>
where
    R: AsyncRead + Unpin,
    M: Message + Default,
{
    let mut prefix = [0u8; 4];
    let mut got = 0;
    while got < prefix.len() {
        match r.read(&mut prefix[got..]).await? {
            0 if got == 0 => return Ok(None),
            0 => return Err(FrameError::Truncated),
            n => got += n,
        }
    }
    let len = u32::from_be_bytes(prefix);
    // Refus avant toute allocation : la longueur annoncée vient du pair.
    if len as usize > MAX_FRAME_LEN {
        return Err(FrameError::TooLarge(len));
    }
    // `take` + `read_to_end` : le tampon grandit avec les octets reçus, un pair
    // qui annonce 16 Mio puis se tait ne nous fait pas réserver 16 Mio.
    let mut body = Vec::new();
    let read = r.take(u64::from(len)).read_to_end(&mut body).await?;
    if read != len as usize {
        return Err(FrameError::Truncated);
    }
    Ok(Some(M::decode(body.as_slice())?))
}
