//! Flux d'un client attaché : l'instantané en morceaux, puis au plus une image toutes les 8 ms,
//! calculée à partir des empreintes des lignes déjà envoyées à ce client.
//!
//! Une tâche par client, qui n'attend que sa propre file : un client lent reçoit des images
//! fusionnées (l'état le plus récent quand une place se libère), jamais une file sans fin.

use std::sync::Arc;
use std::time::Duration;

use nyris_protocol::v1::{self, ClientKind, Envelope, envelope, terminal_stream_item::Kind};
use nyris_term::Cursor;
use prost::Message;
use tokio::time::{Instant, sleep_until};

use super::MESSAGE_BUDGET;
use super::session::{Terminal, View};
use crate::server::ConnHandle;

/// Intervalle minimal entre deux images vers un même client.
const FRAME_EVERY: Duration = Duration::from_millis(8);

fn stream_data(stream_id: u64, seq: u64, kind: Kind) -> Envelope {
    let item = v1::TerminalStreamItem { kind: Some(kind) };
    Envelope {
        kind: Some(envelope::Kind::StreamData(v1::StreamData {
            stream_id,
            seq,
            data: item.encode_to_vec(),
        })),
    }
}

/// Sert le flux `stream_id` jusqu'au départ du client, à son `TerminalDetach` (tâche interrompue) ou
/// à la fermeture du terminal (`end` envoyé). `base` : la vue prise au même instant que l'instantané
/// `chunks`.
pub(super) async fn push(
    term: Arc<Terminal>,
    conn: ConnHandle,
    stream_id: u64,
    chunks: Vec<Vec<u8>>,
    base: Arc<View>,
) {
    #[cfg(test)]
    let _live = tests::Live::new();
    let _streaming = Streaming::new(&term, conn.id);
    // Vu comme « changé » dès le départ : rien de ce qui suit l'instantané n'est manqué.
    let mut generation = term.generation();
    let total = chunks.len() as u32;
    let mut seq = 0;
    for (index, data) in chunks.into_iter().enumerate() {
        let chunk = Kind::Chunk(v1::SnapshotChunk {
            index: index as u32,
            total,
            data,
        });
        if conn
            .tx
            .send(stream_data(stream_id, seq, chunk))
            .await
            .is_err()
        {
            return;
        }
        seq += 1;
    }
    let mut sent = Sent::new(&base);
    let mut last: Option<Instant> = None;
    loop {
        tokio::select! {
            changed = generation.changed() => if changed.is_err() { break },
            () = conn.tx.closed() => return,
        }
        if let Some(last) = last {
            sleep_until(last + FRAME_EVERY).await;
        }
        // Une place dans la file de ce client, puis l'état le plus récent : ce qui a changé pendant
        // l'attente part dans la même image.
        let Ok(permit) = conn.tx.reserve().await else {
            return;
        };
        let Some(view) = term.view().await else {
            drop(permit);
            break;
        };
        let clipboard = view.clipboard.is_some() && clipboard_allowed(&term, &conn);
        let Some(frame) = sent.frame(&view, seq, clipboard) else {
            continue;
        };
        let mut permit = Some(permit);
        for mut part in split(frame) {
            let permit = match permit.take() {
                Some(permit) => permit,
                None => match conn.tx.reserve().await {
                    Ok(permit) => permit,
                    Err(_) => return,
                },
            };
            part.seq = seq;
            permit.send(stream_data(stream_id, seq, Kind::Frame(part)));
            seq += 1;
        }
        last = Some(Instant::now());
    }
    // Terminal fermé : le client cesse d'attendre.
    if let Ok(permit) = conn.tx.reserve().await {
        permit.send(stream_data(stream_id, seq, Kind::End(v1::StreamEnd {})));
    }
}

/// Le presse-papiers écrit par un programme (OSC 52) ne va qu'à la connexion pilote (la dernière
/// qui a tapé) si elle a un flux ouvert sur ce terminal, à défaut à chaque client `Desktop` ;
/// jamais à la CLI.
fn clipboard_allowed(term: &Terminal, conn: &ConnHandle) -> bool {
    let meta = term.meta();
    match meta.pilot.filter(|pilot| meta.streams.contains_key(pilot)) {
        Some(pilot) => pilot == conn.id,
        None => conn.kind == ClientKind::Desktop,
    }
}

/// Flux ouvert de `conn` sur `term`, compté dans `Meta.streams` le temps de `push` (tâche
/// interrompue comprise).
struct Streaming(Arc<Terminal>, u64);

impl Streaming {
    fn new(term: &Arc<Terminal>, conn: u64) -> Streaming {
        *term.meta().streams.entry(conn).or_default() += 1;
        Streaming(term.clone(), conn)
    }
}

impl Drop for Streaming {
    fn drop(&mut self) {
        let mut meta = self.0.meta();
        if let Some(n) = meta.streams.get_mut(&self.1) {
            *n -= 1;
            if *n == 0 {
                meta.streams.remove(&self.1);
            }
        }
    }
}

/// Découpe une image de plus de `MESSAGE_BUDGET` octets : la première garde tout l'en-tête, les
/// suivantes ne portent que des lignes (ni défilement, ni remise à zéro, ni titre, ni couleurs, ni
/// presse-papiers).
fn split(mut frame: v1::Frame) -> Vec<v1::Frame> {
    if frame.encoded_len() <= MESSAGE_BUDGET {
        return vec![frame];
    }
    let rows = std::mem::take(&mut frame.rows);
    let next = v1::Frame {
        scrolled_into_history: 0,
        history_reset: false,
        title: None,
        colors: Vec::new(),
        colors_changed: false,
        clipboard: None,
        ..frame.clone()
    };
    let mut parts = Vec::new();
    let mut part = frame;
    let mut size = part.encoded_len();
    for row in rows {
        // Étiquette et longueur du champ répété : 6 octets au plus.
        let len = row.encoded_len() + 6;
        if size + len > MESSAGE_BUDGET && !part.rows.is_empty() {
            parts.push(std::mem::replace(&mut part, next.clone()));
            size = part.encoded_len();
        }
        size += len;
        part.rows.push(row);
    }
    parts.push(part);
    parts
}

/// Ce que le client affiche, d'après ce qu'on lui a envoyé.
struct Sent {
    cols: u16,
    lines: u16,
    /// Empreinte de chaque ligne visible ; `None` : inconnue du client, à envoyer.
    hashes: Vec<Option<u64>>,
    cursor: Cursor,
    modes: u32,
    style: (u8, bool, bool),
    title: Option<String>,
    colors: Vec<(u16, [u8; 3])>,
    scrolled: u64,
    epoch: u64,
    /// Numéro de la dernière écriture OSC 52 vue (envoyée ou non) ; celle de l'attachement n'est
    /// jamais envoyée.
    clipboard: u64,
}

impl Sent {
    fn new(view: &View) -> Sent {
        Sent {
            cols: view.cols,
            lines: view.lines,
            hashes: view.hashes.iter().copied().map(Some).collect(),
            cursor: view.cursor,
            modes: view.modes,
            style: view.style,
            title: view.title.clone(),
            colors: view.colors.clone(),
            scrolled: view.scrolled,
            epoch: view.epoch,
            clipboard: view.clipboard.as_ref().map_or(0, |(n, _)| *n),
        }
    }

    /// Image qui amène le client de ce qu'il affiche à `view` ; `None` si rien n'a changé. Le
    /// client applique les mêmes règles (voir `Frame` dans `terminal.proto`). `clipboard` : ce flux
    /// reçoit le presse-papiers (`clipboard_allowed`).
    fn frame(&mut self, view: &View, seq: u64, clipboard: bool) -> Option<v1::Frame> {
        let scrolled = view.scrolled.saturating_sub(self.scrolled);
        // Plus de lignes passées dans l'historique que le client n'en a à l'écran : il ne peut pas
        // les y remonter, son historique est à reprendre.
        let reset = view.epoch != self.epoch || scrolled > u64::from(self.lines);
        let resized = (view.cols, view.lines) != (self.cols, self.lines);
        let scrolled = if reset { 0 } else { scrolled };
        if reset || resized {
            self.hashes = vec![None; view.lines.into()];
        } else {
            let n =
                usize::try_from(scrolled).map_or(self.hashes.len(), |n| n.min(self.hashes.len()));
            self.hashes.drain(..n);
            self.hashes.resize(view.lines.into(), None);
        }
        let rows: Vec<v1::FrameRow> = view
            .hashes
            .iter()
            .zip(&view.rows)
            .enumerate()
            .filter(|&(i, (&hash, _))| self.hashes[i] != Some(hash))
            .map(|(i, (_, row))| v1::FrameRow {
                index: i as u32,
                row: Some(row.clone()),
            })
            .collect();
        let title = (view.title != self.title).then(|| view.title.clone().unwrap_or_default());
        let colors_changed = view.colors != self.colors;
        let clipboard = view
            .clipboard
            .as_ref()
            .filter(|(n, _)| clipboard && *n != self.clipboard)
            .map(|(_, text)| text.to_string());
        let unchanged = rows.is_empty()
            && scrolled == 0
            && !reset
            && !resized
            && title.is_none()
            && !colors_changed
            && view.cursor == self.cursor
            && view.modes == self.modes
            && view.style == self.style
            && clipboard.is_none();
        *self = Sent::new(view);
        (!unchanged).then(|| v1::Frame {
            seq,
            rows,
            scrolled_into_history: u32::try_from(scrolled).unwrap_or(u32::MAX),
            cursor: Some(view.cursor),
            modes: view.modes,
            title,
            cols: view.cols.into(),
            lines: view.lines.into(),
            history_reset: reset,
            cursor_shape: view.style.0.into(),
            cursor_blinking: view.style.1,
            cursor_style_set: view.style.2,
            colors: if colors_changed {
                view.colors
                    .iter()
                    .map(|&(index, [r, g, b])| v1::ColorOverride {
                        index: index.into(),
                        rgb: u32::from_be_bytes([0, r, g, b]),
                    })
                    .collect()
            } else {
                Vec::new()
            },
            colors_changed,
            lines_pushed: view.scrolled,
            epoch: view.epoch,
            clipboard,
        })
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Tâches `push` en cours.
    pub(in crate::terminals) static LIVE: AtomicUsize = AtomicUsize::new(0);

    pub(super) struct Live;

    impl Live {
        pub(super) fn new() -> Live {
            LIVE.fetch_add(1, Ordering::SeqCst);
            Live
        }
    }

    impl Drop for Live {
        fn drop(&mut self) {
            LIVE.fetch_sub(1, Ordering::SeqCst);
        }
    }

    fn row(text: &str) -> v1::Row {
        v1::Row {
            runs: vec![v1::StyleRun {
                text: text.into(),
                ..Default::default()
            }],
            wrapped: false,
            ..Default::default()
        }
    }

    fn view(lines: &[&str], scrolled: u64, epoch: u64) -> View {
        let rows: Vec<v1::Row> = lines.iter().map(|l| row(l)).collect();
        View {
            cols: 80,
            lines: lines.len() as u16,
            hashes: lines
                .iter()
                .map(|l| l.len() as u64 * 31 + l.bytes().map(u64::from).sum::<u64>())
                .collect(),
            rows,
            cursor: Cursor::default(),
            modes: 0,
            style: (0, false, false),
            title: None,
            colors: Vec::new(),
            scrolled,
            epoch,
            clipboard: None,
        }
    }

    fn indexes(frame: &v1::Frame) -> Vec<u32> {
        frame.rows.iter().map(|r| r.index).collect()
    }

    #[test]
    fn oversized_frames_are_split_under_budget() {
        let big = "e\u{301}".repeat(60_000);
        let frame = v1::Frame {
            seq: 0,
            rows: (0..100)
                .map(|i| v1::FrameRow {
                    index: i,
                    row: Some(row(&big)),
                })
                .collect(),
            scrolled_into_history: 3,
            history_reset: true,
            title: Some("t".into()),
            colors: vec![v1::ColorOverride { index: 1, rgb: 2 }],
            colors_changed: true,
            lines: 100,
            clipboard: Some("copié".into()),
            ..Default::default()
        };
        assert!(frame.encoded_len() > 3 * MESSAGE_BUDGET);
        let parts = split(frame);
        assert!(parts.len() >= 4, "{} parties", parts.len());
        assert!(parts.iter().all(|p| p.encoded_len() <= MESSAGE_BUDGET));
        let indexes: Vec<u32> = parts.iter().flat_map(indexes).collect();
        assert_eq!(indexes, (0..100).collect::<Vec<_>>());
        assert!(parts[0].history_reset && parts[0].scrolled_into_history == 3);
        assert!(parts[0].colors_changed && parts[0].colors.len() == 1);
        assert_eq!(parts[0].clipboard.as_deref(), Some("copié"));
        assert!(parts[1..].iter().all(|p| {
            !p.history_reset
                && p.scrolled_into_history == 0
                && p.title.is_none()
                && !p.colors_changed
                && p.colors.is_empty()
                && p.clipboard.is_none()
                && p.lines == 100
        }));
    }

    #[test]
    fn frames_send_only_what_the_client_lacks() {
        let mut sent = Sent::new(&view(&["a", "b", "c"], 0, 0));
        assert_eq!(sent.frame(&view(&["a", "b", "c"], 0, 0), 1, false), None);
        // Une ligne change.
        let f = sent.frame(&view(&["a", "x", "c"], 0, 0), 1, false).unwrap();
        assert_eq!((indexes(&f), f.scrolled_into_history), (vec![1], 0));
        // Défilement d'une ligne : le client remonte les siennes, seule la nouvelle part.
        let f = sent.frame(&view(&["x", "c", "d"], 1, 0), 2, false).unwrap();
        assert_eq!((indexes(&f), f.scrolled_into_history), (vec![2], 1));
        // Compteur absolu et époque : ceux de la vue reflétée.
        assert_eq!((f.lines_pushed, f.epoch), (1, 0));
        // Défilement plus grand que l'écran : historique à reprendre.
        let f = sent.frame(&view(&["e", "f", "g"], 9, 0), 3, false).unwrap();
        assert_eq!(indexes(&f), [0, 1, 2]);
        assert!(f.history_reset && f.scrolled_into_history == 0);
        // Historique remplacé : tout part, sans défilement.
        let f = sent.frame(&view(&["e", "f", "g"], 0, 1), 4, false).unwrap();
        assert_eq!((indexes(&f), f.history_reset), (vec![0, 1, 2], true));
        assert_eq!(f.scrolled_into_history, 0);
        assert_eq!((f.lines_pushed, f.epoch), (0, 1));
    }

    /// Couleurs changées seules : une image, liste complète ; remises à zéro : liste vide, annoncée.
    #[test]
    fn frames_carry_color_changes() {
        let mut sent = Sent::new(&view(&["a"], 0, 0));
        let mut v = view(&["a"], 0, 0);
        v.colors = vec![(1, [0x12, 0x34, 0x56]), (257, [0, 0, 0])];
        let f = sent.frame(&v, 1, false).unwrap();
        assert!(f.colors_changed && f.rows.is_empty());
        let rgb: Vec<(u32, u32)> = f.colors.iter().map(|c| (c.index, c.rgb)).collect();
        assert_eq!(rgb, [(1, 0x12_3456), (257, 0)]);
        assert_eq!(sent.frame(&v, 2, false), None);
        let f = sent.frame(&view(&["a"], 0, 0), 3, false).unwrap();
        assert!(f.colors_changed && f.colors.is_empty());
    }

    /// Un bloc fixe posé par le programme, de forme égale au défaut : une image porte le bit.
    #[test]
    fn frames_carry_program_cursor_style() {
        let mut sent = Sent::new(&view(&["a"], 0, 0));
        let mut v = view(&["a"], 0, 0);
        v.style = (0, false, true);
        let f = sent.frame(&v, 1, false).unwrap();
        assert!(f.cursor_style_set && f.rows.is_empty());
        assert_eq!((f.cursor_shape, f.cursor_blinking), (0, false));
        assert_eq!(sent.frame(&v, 2, false), None);
        assert!(
            !sent
                .frame(&view(&["a"], 0, 0), 3, false)
                .unwrap()
                .cursor_style_set
        );
    }

    /// Presse-papiers (OSC 52) : une image, une fois, même écran inchangé ; jamais celui d'avant
    /// l'attachement ; un flux qui n'y a pas droit le passe pour de bon.
    #[test]
    fn frames_carry_clipboard_once() {
        let mut base = view(&["a"], 0, 0);
        base.clipboard = Some((1, "vieux".into()));
        let mut sent = Sent::new(&base);
        assert_eq!(sent.frame(&base, 1, true), None);
        let mut v = view(&["a"], 0, 0);
        v.clipboard = Some((2, "neuf".into()));
        let f = sent.frame(&v, 2, true).unwrap();
        assert_eq!(f.clipboard.as_deref(), Some("neuf"));
        assert!(f.rows.is_empty());
        assert_eq!(sent.frame(&v, 3, true), None);
        v.clipboard = Some((3, "autre".into()));
        assert_eq!(sent.frame(&v, 4, false), None);
        assert_eq!(sent.frame(&v, 5, true), None);
        v.rows[0] = row("b");
        v.hashes[0] += 1;
        assert_eq!(sent.frame(&v, 6, true).unwrap().clipboard, None);
    }
}
