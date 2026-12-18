//! Octets d'un PTY gardés jusqu'à l'accusé du client.

// Hors Unix, rien ne lit encore de PTY (ConPTY : J2a, tâche 4).
#![cfg_attr(not(unix), allow(dead_code))]

use std::collections::VecDeque;

/// Au-delà, le pty-host cesse de lire le PTY (jamais d'écrasement).
pub const CAP: usize = 8 * 1024 * 1024;

/// Flux d'un PTY : `acked` octets oubliés, puis `buf` en attente d'accusé.
#[derive(Debug, Default)]
pub struct Retention {
    acked: u64,
    buf: VecDeque<u8>,
}

impl Retention {
    pub fn acked(&self) -> u64 {
        self.acked
    }

    /// Offset du prochain octet lu.
    pub fn next(&self) -> u64 {
        self.acked + self.buf.len() as u64
    }

    /// Place libre avant le plafond.
    pub fn room(&self) -> usize {
        CAP.saturating_sub(self.buf.len())
    }

    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend(data);
    }

    /// Oublie les octets avant `offset` ; un accusé en arrière ou au-delà de
    /// ce qui a été lu est borné.
    pub fn ack(&mut self, offset: u64) {
        let n = offset.clamp(self.acked, self.next()) - self.acked;
        self.buf.drain(..n as usize);
        self.acked += n;
    }

    /// Octets non accusés, en morceaux d'au plus `chunk`, avec leur offset.
    pub fn unacked(&self, chunk: usize) -> impl Iterator<Item = (u64, Vec<u8>)> + '_ {
        let (a, b) = self.buf.as_slices();
        a.chunks(chunk)
            .chain(b.chunks(chunk))
            .scan(self.acked, |offset, part| {
                let at = *offset;
                *offset += part.len() as u64;
                Some((at, part.to_vec()))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ack_forgets_prefix_and_is_bounded() {
        let mut r = Retention::default();
        r.push(b"hello");
        r.ack(2);
        assert_eq!((r.acked(), r.next()), (2, 5));
        r.ack(1);
        assert_eq!(r.acked(), 2, "un accusé en arrière est ignoré");
        r.push(b"!");
        let parts: Vec<_> = r.unacked(2).collect();
        assert_eq!(parts, vec![(2, b"ll".to_vec()), (4, b"o!".to_vec())]);
        r.ack(99);
        assert_eq!((r.acked(), r.next(), r.room()), (6, 6, CAP));
    }
}
