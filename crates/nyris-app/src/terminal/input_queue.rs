//! File d'entrée d'un terminal : une requête en vol, ordre gardé, `busy` → même morceau renvoyé avant
//! tout octet plus récent. Vit dans la tâche du lien, seule à voir les réponses du démon.

use std::collections::VecDeque;
use std::time::Duration;

/// Octets recollés par requête, au plus.
const MAX_CHUNK: usize = 64 * 1024;
const BUSY_FIRST: Duration = Duration::from_millis(10);
const BUSY_MAX: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueuedOp {
    Input(Vec<u8>),
    Resize(u16, u16),
    /// Relance d'un processus sorti : les octets tapés après partent une fois elle acceptée.
    Relaunch,
    /// Effacement (écran et historique) et réinitialisation : à leur place parmi les frappes.
    Clear,
    Reset,
    /// Marque d'un envoi (`Outbound::Mark`) : rien ne part, la vue apprend s'il est livré.
    Mark(u64),
}

/// Réponse du démon à la requête en vol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendResult {
    Ok,
    /// File d'écriture pleine, ou shell en cours de relance : le même morceau repart, après une
    /// attente.
    Busy,
    /// Processus sorti : octets en attente jetés jusqu'à la prochaine relance (le bandeau le montre).
    Exited,
    /// Terminal inconnu du démon (`not_found`) : toute la file est jetée.
    Gone,
    /// Toute autre erreur (validation, effacement refusé, connexion perdue) : cette opération seule
    /// est jetée, les suivantes partent.
    Failed,
}

#[derive(Default)]
pub struct InputQueue {
    queued: VecDeque<QueuedOp>,
    /// Requête envoyée, sans réponse encore.
    in_flight: Option<QueuedOp>,
    /// Morceau refusé (`busy`), à renvoyer avant tout le reste.
    retry: Option<QueuedOp>,
    /// Attente avant de renvoyer `retry`.
    backoff: Option<Duration>,
    /// Une entrée s'est perdue (refusée, programme sorti) depuis la dernière marque.
    lost: bool,
}

impl InputQueue {
    pub fn push(&mut self, op: QueuedOp) {
        self.queued.push_back(op);
    }

    /// Requête suivante, à envoyer après [`Self::delay`] ; rien tant qu'une requête est en vol. Les
    /// entrées en attente sont recollées jusqu'à 64 KiB, jamais à travers un `Resize`.
    pub fn next_request(&mut self) -> Option<QueuedOp> {
        if self.in_flight.is_some() {
            return None;
        }
        let op = match self.retry.take() {
            Some(op) => op,
            None => match self.queued.pop_front()? {
                QueuedOp::Input(mut bytes) => {
                    while bytes.len() < MAX_CHUNK
                        && let Some(QueuedOp::Input(next)) = self.queued.front_mut()
                    {
                        let take = next.len().min(MAX_CHUNK - bytes.len());
                        bytes.extend(next.drain(..take));
                        if next.is_empty() {
                            self.queued.pop_front();
                        }
                    }
                    if bytes.len() > MAX_CHUNK {
                        let rest = bytes.split_off(MAX_CHUNK);
                        self.queued.push_front(QueuedOp::Input(rest));
                    }
                    QueuedOp::Input(bytes)
                }
                resize => resize,
            },
        };
        self.in_flight = Some(op.clone());
        Some(op)
    }

    /// Attente avant d'envoyer la requête que rend [`Self::next_request`] : 10 ms après un premier
    /// `busy`, doublée jusqu'à 200 ms.
    pub fn delay(&self) -> Option<Duration> {
        self.backoff.filter(|_| self.retry.is_some())
    }

    /// La marque en vol (`QueuedOp::Mark`) passée sans requête : vrai si aucune entrée ne s'est
    /// perdue depuis la précédente.
    pub fn delivered(&mut self) -> bool {
        self.in_flight = None;
        !std::mem::take(&mut self.lost)
    }

    pub fn on_result(&mut self, r: SendResult) {
        let op = self.in_flight.take();
        let input = matches!(op, Some(QueuedOp::Input(_)));
        if input
            && matches!(
                r,
                SendResult::Failed | SendResult::Exited | SendResult::Gone
            )
        {
            self.lost = true;
        }
        // Relance acceptée : un programme neuf, ce qui s'est perdu avant n'est plus l'affaire de l'envoi
        // suivant (ses notes arrivent).
        if r == SendResult::Ok && op == Some(QueuedOp::Relaunch) {
            self.lost = false;
        }
        match r {
            SendResult::Ok => self.backoff = None,
            SendResult::Busy => {
                self.retry = op;
                self.backoff = Some(self.backoff.map_or(BUSY_FIRST, |d| (d * 2).min(BUSY_MAX)));
            }
            SendResult::Failed => self.backoff = None,
            SendResult::Gone => {
                self.queued.clear();
                self.backoff = None;
            }
            // Octets jetés jusqu'à la prochaine relance : ceux d'après iront au nouveau processus.
            // Tailles, effacements et réinitialisations restent (l'émulateur vit encore).
            SendResult::Exited => {
                self.backoff = None;
                let barrier = self
                    .queued
                    .iter()
                    .position(|op| *op == QueuedOp::Relaunch)
                    .unwrap_or(self.queued.len());
                let mut i = 0;
                self.queued.retain(|op| {
                    i += 1;
                    i > barrier || !matches!(op, QueuedOp::Input(_))
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(s: &str) -> QueuedOp {
        QueuedOp::Input(s.as_bytes().to_vec())
    }

    #[test]
    fn input_queue_keeps_order_under_busy() {
        let mut q = InputQueue::default();
        q.push(input("a"));
        q.push(input("b"));
        assert_eq!(q.next_request(), Some(input("ab")));
        assert_eq!(q.next_request(), None, "une requête en vol");
        q.push(input("c"));
        q.on_result(SendResult::Busy);
        assert_eq!(q.delay(), Some(Duration::from_millis(10)));
        assert_eq!(
            q.next_request(),
            Some(input("ab")),
            "même morceau, sans « c »"
        );
        q.on_result(SendResult::Busy);
        assert_eq!(q.delay(), Some(Duration::from_millis(20)));
        assert_eq!(q.next_request(), Some(input("ab")));
        q.on_result(SendResult::Ok);
        assert_eq!(q.delay(), None);
        assert_eq!(q.next_request(), Some(input("c")));
        q.on_result(SendResult::Ok);

        // Un `Resize` entre deux entrées reste à sa place.
        q.push(input("d"));
        q.push(QueuedOp::Resize(80, 24));
        q.push(input("e"));
        assert_eq!(q.next_request(), Some(input("d")));
        q.on_result(SendResult::Ok);
        assert_eq!(q.next_request(), Some(QueuedOp::Resize(80, 24)));
        q.on_result(SendResult::Ok);
        assert_eq!(q.next_request(), Some(input("e")));
        q.on_result(SendResult::Ok);
        assert_eq!(q.next_request(), None);
    }

    /// Marque d'un envoi : jamais recollée à une entrée ; elle dit si une entrée d'avant s'est
    /// perdue (refusée, programme sorti), puis repart de zéro.
    #[test]
    fn mark_reports_lost_input() {
        let mut q = InputQueue::default();
        q.push(input("a"));
        q.push(QueuedOp::Mark(1));
        q.push(input("b"));
        assert_eq!(q.next_request(), Some(input("a")));
        q.on_result(SendResult::Failed);
        assert_eq!(q.next_request(), Some(QueuedOp::Mark(1)));
        assert!(!q.delivered(), "« a » perdu");
        assert_eq!(q.next_request(), Some(input("b")));
        q.on_result(SendResult::Ok);
        q.push(QueuedOp::Mark(2));
        assert_eq!(q.next_request(), Some(QueuedOp::Mark(2)));
        assert!(q.delivered());
        assert_eq!(q.next_request(), None);
    }

    /// T9 tour 5 : une frappe tombe sur « programme sorti », puis la relance est acceptée : l'envoi
    /// d'après n'est pas dit perdu (ses notes sont arrivées) ; une relance refusée n'efface rien.
    #[test]
    fn relaunch_clears_lost() {
        let relaunched = |result| {
            let mut q = InputQueue::default();
            q.push(input("a"));
            assert_eq!(q.next_request(), Some(input("a")));
            q.on_result(SendResult::Exited);
            q.push(QueuedOp::Relaunch);
            assert_eq!(q.next_request(), Some(QueuedOp::Relaunch));
            q.on_result(result);
            q.push(input("b"));
            q.push(QueuedOp::Mark(1));
            assert_eq!(q.next_request(), Some(input("b")));
            q.on_result(SendResult::Ok);
            assert_eq!(q.next_request(), Some(QueuedOp::Mark(1)));
            q.delivered()
        };
        assert!(relaunched(SendResult::Ok), "relance acceptée : livré");
        assert!(!relaunched(SendResult::Failed), "relance refusée : perdu");
    }

    #[test]
    fn busy_backoff_caps_at_200ms() {
        let mut q = InputQueue::default();
        q.push(input("x"));
        for _ in 0..10 {
            q.next_request();
            q.on_result(SendResult::Busy);
        }
        assert_eq!(q.delay(), Some(BUSY_MAX));
    }

    #[test]
    fn chunks_stop_at_64_kib() {
        let mut q = InputQueue::default();
        q.push(QueuedOp::Input(vec![b'a'; 40 * 1024]));
        q.push(QueuedOp::Input(vec![b'b'; 40 * 1024]));
        let Some(QueuedOp::Input(first)) = q.next_request() else {
            panic!("entrée attendue")
        };
        assert_eq!(first.len(), MAX_CHUNK);
        q.on_result(SendResult::Ok);
        let Some(QueuedOp::Input(rest)) = q.next_request() else {
            panic!("entrée attendue")
        };
        assert_eq!(first.len() + rest.len(), 80 * 1024, "rien perdu");
        assert!(rest.iter().all(|&b| b == b'b'));
    }

    /// Relance : barrière dans la file. Une frappe d'avant revenue `exited` ne jette que les octets
    /// d'avant ; ceux tapés après partent une fois la relance acceptée.
    #[test]
    fn relaunch_keeps_bytes_typed_after_it() {
        let mut q = InputQueue::default();
        q.push(input("a"));
        assert_eq!(q.next_request(), Some(input("a")));
        q.push(input("b"));
        q.push(QueuedOp::Relaunch);
        q.push(input("c"));
        q.push(input("d"));
        q.on_result(SendResult::Exited);
        assert_eq!(q.next_request(), Some(QueuedOp::Relaunch), "« b » jeté");
        assert_eq!(q.next_request(), None, "rien avant la réponse");
        q.on_result(SendResult::Ok);
        assert_eq!(q.next_request(), Some(input("cd")));
        q.on_result(SendResult::Ok);

        // Relance refusée : elle seule est jetée ; « e » part, et le démon, qui la voit sortie,
        // répond `exited`.
        q.push(QueuedOp::Relaunch);
        q.push(input("e"));
        assert_eq!(q.next_request(), Some(QueuedOp::Relaunch));
        q.on_result(SendResult::Failed);
        assert_eq!(q.next_request(), Some(input("e")));
        q.on_result(SendResult::Exited);
        assert_eq!(q.next_request(), None);
    }

    /// ⌘K tapé entre deux frappes : ce qui précède part avant l'effacement, ce qui suit après,
    /// jamais recollé à travers lui ; un effacement derrière une frappe revenue `exited` reste.
    #[test]
    fn clear_and_reset_keep_their_place() {
        let mut q = InputQueue::default();
        q.push(input("a"));
        q.push(QueuedOp::Clear);
        q.push(input("b"));
        q.push(QueuedOp::Reset);
        q.push(input("c"));
        for expected in [
            input("a"),
            QueuedOp::Clear,
            input("b"),
            QueuedOp::Reset,
            input("c"),
        ] {
            assert_eq!(q.next_request(), Some(expected));
            q.on_result(SendResult::Ok);
        }
        q.push(input("d"));
        assert_eq!(q.next_request(), Some(input("d")));
        q.push(QueuedOp::Clear);
        q.push(input("e"));
        q.on_result(SendResult::Exited);
        assert_eq!(
            q.next_request(),
            Some(QueuedOp::Clear),
            "« e » jeté, pas lui"
        );
        q.on_result(SendResult::Busy);
        assert_eq!(
            q.next_request(),
            Some(QueuedOp::Clear),
            "renvoyé après busy"
        );
        q.on_result(SendResult::Ok);
        assert_eq!(q.next_request(), None);
    }

    /// Collage de 200 KiB sur plusieurs lignes, entre deux frappes, le démon répondant `busy` :
    /// morceaux de 64 KiB au plus, tout arrive une fois, dans l'ordre.
    #[test]
    fn large_paste_arrives_once_in_order() {
        let text: String = (0..20_000).map(|i| format!("ligne {i:05}\n")).collect();
        let paste = crate::terminal::clipboard::paste_bytes(&text, true);
        assert!(paste.len() > 3 * MAX_CHUNK);
        let mut q = InputQueue::default();
        q.push(input("<"));
        q.push(QueuedOp::Input(paste.clone()));
        let mut received = Vec::new();
        let mut n = 0;
        while let Some(op) = q.next_request() {
            let QueuedOp::Input(bytes) = op else {
                panic!("entrée attendue")
            };
            assert!(bytes.len() <= MAX_CHUNK);
            n += 1;
            // Frappe pendant que le premier morceau est en vol : après tout le collage.
            if n == 1 {
                q.push(input(">"));
            }
            // Un `busy` sur deux : le même morceau repart, rien n'est doublé.
            if n % 2 == 0 {
                q.on_result(SendResult::Busy);
            } else {
                received.extend(bytes);
                q.on_result(SendResult::Ok);
            }
        }
        assert_eq!(received, [b"<".as_slice(), &paste, b">"].concat());
    }

    #[test]
    fn exited_drops_pending_bytes() {
        let mut q = InputQueue::default();
        q.push(input("a"));
        q.next_request();
        q.push(input("b"));
        q.push(QueuedOp::Resize(10, 5));
        q.on_result(SendResult::Exited);
        assert_eq!(q.next_request(), Some(QueuedOp::Resize(10, 5)));
        q.on_result(SendResult::Ok);
        assert_eq!(q.next_request(), None);
    }

    /// Une frappe refusée par une erreur autre que `not_found` (validation…) : elle seule est
    /// jetée, la suite part dans l'ordre (report 12).
    #[test]
    fn failed_validation_keeps_pending_input() {
        let mut q = InputQueue::default();
        q.push(input("a"));
        assert_eq!(q.next_request(), Some(input("a")));
        q.push(input("b"));
        q.push(QueuedOp::Resize(10, 5));
        q.push(input("c"));
        q.on_result(SendResult::Failed);
        assert_eq!(q.next_request(), Some(input("b")));
        q.on_result(SendResult::Ok);
        assert_eq!(q.next_request(), Some(QueuedOp::Resize(10, 5)));
        q.on_result(SendResult::Ok);
        assert_eq!(q.next_request(), Some(input("c")));
        q.on_result(SendResult::Ok);
        assert_eq!(q.next_request(), None);
    }

    /// Effacement ou réinitialisation en erreur (autre que `busy`) : les octets tapés après partent
    /// quand même (report 13).
    #[test]
    fn clear_error_keeps_pending_input() {
        for op in [QueuedOp::Clear, QueuedOp::Reset] {
            let mut q = InputQueue::default();
            q.push(op.clone());
            q.push(input("a"));
            assert_eq!(q.next_request(), Some(op.clone()));
            q.on_result(SendResult::Failed);
            assert_eq!(q.next_request(), Some(input("a")), "{op:?}");
            q.on_result(SendResult::Ok);
            assert_eq!(q.next_request(), None, "{op:?}");
        }
    }

    /// Terminal disparu : plus rien à envoyer, frappes, tailles, relance, effacement compris.
    #[test]
    fn gone_drops_everything() {
        let mut q = InputQueue::default();
        q.push(input("a"));
        assert_eq!(q.next_request(), Some(input("a")));
        for op in [
            input("b"),
            QueuedOp::Resize(10, 5),
            QueuedOp::Clear,
            QueuedOp::Relaunch,
            input("c"),
        ] {
            q.push(op);
        }
        q.on_result(SendResult::Gone);
        assert_eq!(q.next_request(), None);
    }
}
