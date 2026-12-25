//! Files d'admission des processus git. Valeurs d'Orca (MIT, commit `aa011193`,
//! `src/shared/git/admission/git-admission-state.ts` : plafond réseau 3, vieillissement 15 s), ramenées aux trois
//! files de la spec J5 §5.2 ; code écrit pour Nyris.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use nyris_protocol::v1;
use tokio::sync::Notify;
use tokio::time::Instant;

use crate::projects::err;

/// File d'une demande : un geste de l'utilisateur ne doit jamais attendre une relecture d'arrière-plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Queue {
    Interactive,
    // ponytail: sans appelant avant les relectures de statut (tâche 4).
    #[allow(dead_code)]
    Status,
    Background,
}

/// Processus git en même temps, par file (`Queue as usize`).
const CAPS: [usize; 3] = [4, 2, 2];
/// Processus réseau en même temps (fetch, pull, push), toutes files confondues.
const NET_CAP: usize = 3;
/// Une attente aussi longue monte d'une file.
const AGING: Duration = Duration::from_secs(15);
/// Attente d'un créneau au plus (`admit`).
pub(crate) const ADMISSION_WAIT: Duration = Duration::from_secs(60);

/// Admission des processus git ; un seul pour le démon (`scm::admission()`).
#[derive(Default)]
pub(crate) struct Admission {
    inner: Arc<Inner>,
}

#[derive(Default)]
struct Inner {
    state: Mutex<State>,
    /// Un créneau rendu, une demande servie ou retirée : chaque demande en attente se réexamine.
    changed: Notify,
}

#[derive(Default)]
struct State {
    used: [usize; 3],
    net: usize,
    waiting: Vec<Waiter>,
    next_id: u64,
}

struct Waiter {
    id: u64,
    queue: Queue,
    net: bool,
    since: Instant,
}

impl Waiter {
    /// File où il attend à `now` : une de plus haut par `AGING` attendu.
    fn rank(&self, now: Instant) -> usize {
        let aged = now.duration_since(self.since).as_nanos() / AGING.as_nanos();
        (self.queue as usize).saturating_sub(usize::try_from(aged).unwrap_or(usize::MAX))
    }
}

impl State {
    fn free(&self, rank: usize, net: bool) -> bool {
        self.used[rank] < CAPS[rank] && (!net || self.net < NET_CAP)
    }

    /// File où `id` est servi à `now`, s'il peut l'être : un créneau libre, et personne devant lui qui
    /// puisse l'être aussi (arrivé avant dans la même file, ou de plus haut pour le même créneau réseau).
    fn admit(&self, id: u64, now: Instant) -> Option<usize> {
        let me = self.waiting.iter().find(|w| w.id == id)?;
        let rank = me.rank(now);
        if !self.free(rank, me.net) {
            return None;
        }
        let ahead = self.waiting.iter().any(|o| {
            let o_rank = o.rank(now);
            o.id != id
                && self.free(o_rank, o.net)
                && ((o_rank == rank && o.id < id) || (me.net && o.net && o_rank < rank))
        });
        (!ahead).then_some(rank)
    }
}

impl Admission {
    /// Attend un créneau de `queue` (et un réseau si `net`). Lâcher le futur retire la demande.
    pub(crate) async fn acquire(&self, queue: Queue, net: bool) -> Permit {
        let since = Instant::now();
        let id = {
            let mut state = self.lock();
            state.next_id += 1;
            let id = state.next_id;
            state.waiting.push(Waiter {
                id,
                queue,
                net,
                since,
            });
            id
        };
        // Retire la demande, servie ou lâchée, et réveille les autres.
        let _leave = Leave {
            inner: &self.inner,
            id,
        };
        loop {
            let changed = self.inner.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            let now = Instant::now();
            {
                let mut state = self.lock();
                if let Some(rank) = state.admit(id, now) {
                    state.used[rank] += 1;
                    state.net += usize::from(net);
                    return Permit {
                        inner: self.inner.clone(),
                        rank,
                        net,
                    };
                }
            }
            // Prochaine montée de file, tant qu'il en reste une au-dessus.
            let aged = (now.duration_since(since).as_nanos() / AGING.as_nanos()) as u32;
            let promote = (aged < queue as u32).then(|| since + AGING * (aged + 1));
            tokio::select! {
                () = changed => {}
                () = tokio::time::sleep_until(promote.unwrap_or(now)), if promote.is_some() => {}
            }
        }
    }

    /// `acquire`, au plus `ADMISSION_WAIT`.
    /// Un réseau plein de distants muets ne bloque pas les gestes suivants : ils échouent, réessayables.
    pub(crate) async fn admit(&self, queue: Queue, net: bool) -> Result<Permit, v1::Error> {
        tokio::time::timeout(ADMISSION_WAIT, self.acquire(queue, net))
            .await
            .map_err(|_| {
                let what = if net { "git réseau" } else { "git" };
                err(
                    "git_timeout",
                    format!("Trop de {what} en cours : réessayez dans un moment"),
                )
            })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.inner.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Créneaux réseau libres.
    #[cfg(test)]
    pub(crate) fn net_free(&self) -> usize {
        NET_CAP - self.lock().net
    }
}

struct Leave<'a> {
    inner: &'a Inner,
    id: u64,
}

impl Drop for Leave<'_> {
    fn drop(&mut self) {
        let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        state.waiting.retain(|w| w.id != self.id);
        drop(state);
        self.inner.changed.notify_waiters();
    }
}

/// Créneau tenu ; rendu au `Drop`. Un git réseau abandonné le garde dans la tâche qui attend sa vraie fin.
pub(crate) struct Permit {
    inner: Arc<Inner>,
    rank: usize,
    net: bool,
}

impl Drop for Permit {
    fn drop(&mut self) {
        let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        state.used[self.rank] -= 1;
        state.net -= usize::from(self.net);
        drop(state);
        self.inner.changed.notify_waiters();
    }
}

#[cfg(test)]
mod tests {
    use tokio::task::JoinHandle;

    use super::*;

    /// Laisse tourner les tâches prêtes, horloge arrêtée.
    async fn settle() {
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
    }

    fn ask(a: &Arc<Admission>, queue: Queue, net: bool) -> JoinHandle<Permit> {
        let a = a.clone();
        tokio::spawn(async move { a.acquire(queue, net).await })
    }

    fn served(asks: &[JoinHandle<Permit>]) -> usize {
        asks.iter().filter(|h| h.is_finished()).count()
    }

    #[tokio::test(start_paused = true)]
    async fn queues_cap_and_age() {
        let a = Arc::new(Admission::default());
        let interactive: Vec<_> = (0..5).map(|_| ask(&a, Queue::Interactive, false)).collect();
        settle().await;
        assert_eq!(served(&interactive), 4, "Interactive : 4");

        let background: Vec<_> = (0..3).map(|_| ask(&a, Queue::Background, false)).collect();
        settle().await;
        assert_eq!(served(&background), 2, "Background : 2");

        // Status pleine ; une demande `Status` arrive 10 s après la `Background` qui attend.
        let status: Vec<_> = (0..2).map(|_| ask(&a, Queue::Status, false)).collect();
        settle().await;
        assert_eq!(served(&status), 2);
        tokio::time::advance(Duration::from_secs(10)).await;
        let late = ask(&a, Queue::Status, false);
        settle().await;
        // À 16 s, la `Background` est montée en `Status` ; un créneau `Status` se libère : il est à elle.
        tokio::time::advance(Duration::from_secs(6)).await;
        settle().await;
        assert!(!background[2].is_finished() && !late.is_finished());
        let mut status = status;
        status.remove(0).await.unwrap();
        settle().await;
        assert!(
            background[2].is_finished(),
            "Background montée servie d'abord"
        );
        assert!(!late.is_finished(), "Status arrivée après : attend");

        // Réseau : 3, toutes files confondues.
        let b = Arc::new(Admission::default());
        let net = [
            Queue::Interactive,
            Queue::Interactive,
            Queue::Status,
            Queue::Background,
        ];
        let net: Vec<_> = net.into_iter().map(|q| ask(&b, q, true)).collect();
        settle().await;
        assert_eq!(served(&net), 3, "réseau : 3");
        assert_eq!(b.net_free(), 0);
    }

    /// Réseau plein (un distant muet) : la demande suivante échoue après `ADMISSION_WAIT`, sans bloquer.
    #[tokio::test(start_paused = true)]
    async fn admission_wait_is_bounded() {
        let a = Admission::default();
        let held: Vec<_> = futures_held(&a).await;
        let waited =
            tokio::time::timeout(ADMISSION_WAIT * 2, a.admit(Queue::Interactive, true)).await;
        let e = waited
            .expect("attente sans fin")
            .err()
            .expect("refus attendu");
        assert_eq!(e.code, "git_timeout");
        assert!(e.message.contains("réessayez"), "{}", e.message);
        drop(held);
        assert!(a.admit(Queue::Interactive, true).await.is_ok());
    }

    async fn futures_held(a: &Admission) -> Vec<Permit> {
        let mut held = Vec::new();
        for _ in 0..NET_CAP {
            held.push(a.acquire(Queue::Background, true).await);
        }
        held
    }
}
