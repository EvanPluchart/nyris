//! Processus au premier plan des terminaux, en cache (J6a, décision 6 du plan) : une inspection du
//! pty-host par rapport OSC 7501 serait trop chère. Relu quand l'entrée est plus vieille que l'âge demandé
//! (0 à chaque sonde 7501, 2 s pour un rapport, 1 s pour un changement de session), et à +500 ms et +3 s
//! après un OSC 133 C (`Agents::after_command`) ; oublié sur 133 A et à la sortie du terminal.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Mutex;
use std::time::Duration;

use nyris_runtime::agents::{AgentDef, by_process};
use tokio::time::Instant;

/// Dernière lecture d'un terminal : groupe au premier plan et son nom ; `None` : inconnu.
#[derive(Debug, Clone)]
struct Entry {
    found: Option<(u32, String)>,
    at: Instant,
}

/// Cache par terminal du processus au premier plan.
#[derive(Debug, Default)]
pub(crate) struct ForegroundCache {
    entries: Mutex<HashMap<String, Entry>>,
    /// Génération par terminal, avancée par `forget` : une lecture commencée avant n'est pas rangée.
    forgotten: Mutex<HashMap<String, u64>>,
}

impl ForegroundCache {
    /// Groupe au premier plan de `id` et l'agent du catalogue qu'il est, relu par `read` si la dernière
    /// lecture a plus de `max_age` ; `None` : pas un agent, ou inconnu (pty-host d'avant J6 sans nom).
    pub(crate) async fn agent<F, Fut>(
        &self,
        read: F,
        id: &str,
        max_age: Duration,
    ) -> Option<(u32, &'static AgentDef)>
    where
        F: FnOnce(String) -> Fut,
        Fut: Future<Output = Option<(u32, String)>>,
    {
        let cached = {
            let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            entries
                .get(id)
                .filter(|e| !max_age.is_zero() && e.at.elapsed() <= max_age)
                .map(|e| e.found.clone())
        };
        let found = match cached {
            Some(found) => found,
            None => self.refresh(read, id).await,
        };
        let (pid, name) = found?;
        Some((pid, by_process(&name)?))
    }

    /// Groupe au premier plan de `id` et l'agent du catalogue qu'il est (`None` : pas un agent), relu si
    /// la dernière lecture a plus de `max_age` ; `None` dehors : premier plan inconnu (pty-host d'avant J6,
    /// lecture en échec).
    pub(crate) async fn lookup<F, Fut>(
        &self,
        read: F,
        id: &str,
        max_age: Duration,
    ) -> Option<(u32, Option<&'static AgentDef>)>
    where
        F: FnOnce(String) -> Fut,
        Fut: Future<Output = Option<(u32, String)>>,
    {
        let cached = {
            let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            entries
                .get(id)
                .filter(|e| !max_age.is_zero() && e.at.elapsed() <= max_age)
                .map(|e| e.found.clone())
        };
        let found = match cached {
            Some(found) => found,
            None => self.refresh(read, id).await,
        };
        let (pid, name) = found?;
        Some((pid, by_process(&name)))
    }

    /// Groupe au premier plan de `id`, quel qu'il soit, relu par `read` si la dernière lecture a plus de
    /// `max_age` ; `None` : inconnu.
    pub(crate) async fn pid<F, Fut>(&self, read: F, id: &str, max_age: Duration) -> Option<u32>
    where
        F: FnOnce(String) -> Fut,
        Fut: Future<Output = Option<(u32, String)>>,
    {
        let cached = {
            let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            entries
                .get(id)
                .filter(|e| !max_age.is_zero() && e.at.elapsed() <= max_age)
                .map(|e| e.found.clone())
        };
        let found = match cached {
            Some(found) => found,
            None => self.refresh(read, id).await,
        };
        found.map(|(pid, _)| pid)
    }

    /// Relit `id` par `read` et range la lecture.
    pub(crate) async fn refresh<F, Fut>(&self, read: F, id: &str) -> Option<(u32, String)>
    where
        F: FnOnce(String) -> Fut,
        Fut: Future<Output = Option<(u32, String)>>,
    {
        let generation = self.generation(id);
        let found = read(id.to_owned()).await.filter(|(_, n)| !n.is_empty());
        // Vérifiée sous le verrou des entrées, que `forget` prend aussi : aucun `forget` entre les deux.
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if self.generation(id) == generation {
            let entry = Entry {
                found: found.clone(),
                at: Instant::now(),
            };
            entries.insert(id.to_owned(), entry);
        }
        found
    }

    fn generation(&self, id: &str) -> u64 {
        let forgotten = self.forgotten.lock().unwrap_or_else(|e| e.into_inner());
        forgotten.get(id).copied().unwrap_or_default()
    }

    /// Oublie `id` (OSC 133 A, sortie du terminal) : la prochaine question relit.
    pub(crate) fn forget(&self, id: &str) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let mut forgotten = self.forgotten.lock().unwrap_or_else(|e| e.into_inner());
        *forgotten.entry(id.to_owned()).or_default() += 1;
        entries.remove(id);
    }

    /// Terminal oublié pour de bon (sorti) : plus rien de lui n'est gardé.
    pub(crate) fn drop_terminal(&self, id: &str) {
        self.forget(id);
        let mut forgotten = self.forgotten.lock().unwrap_or_else(|e| e.into_inner());
        forgotten.remove(id);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Relu au-delà de l'âge demandé, pas avant ; âge 0 : toujours relu.
    #[tokio::test(start_paused = true)]
    async fn cache_refreshes_when_stale() {
        let cache = ForegroundCache::default();
        let reads = AtomicUsize::new(0);
        let read = |_: String| {
            reads.fetch_add(1, Ordering::SeqCst);
            async { Some((42, "claude".to_owned())) }
        };
        let two = Duration::from_secs(2);
        let (pid, def) = cache.agent(read, "t", two).await.unwrap();
        assert_eq!((pid, def.id), (42, "claude"));
        cache.agent(read, "t", two).await.unwrap();
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        tokio::time::advance(Duration::from_secs(3)).await;
        cache.agent(read, "t", two).await.unwrap();
        assert_eq!(reads.load(Ordering::SeqCst), 2);
        cache.agent(read, "t", Duration::ZERO).await.unwrap();
        assert_eq!(reads.load(Ordering::SeqCst), 3);
        cache.forget("t");
        cache.agent(read, "t", two).await.unwrap();
        assert_eq!(reads.load(Ordering::SeqCst), 4);
        // Une lecture commencée avant un `forget` n'est pas rangée.
        let late = |_: String| {
            cache.forget("t");
            async { Some((9, "codex".to_owned())) }
        };
        cache.refresh(late, "t").await;
        assert!(cache.entries.lock().unwrap().get("t").is_none());
    }

    #[tokio::test]
    async fn node_is_not_an_agent() {
        let cache = ForegroundCache::default();
        let node = |_: String| async { Some((7, "node".to_owned())) };
        assert!(cache.agent(node, "t", Duration::ZERO).await.is_none());
        let shell = |_: String| async { Some((7, "zsh".to_owned())) };
        assert!(cache.agent(shell, "t", Duration::ZERO).await.is_none());
    }

    /// Un pty-host d'avant J6 rend un nom vide : inconnu, sans erreur.
    #[tokio::test]
    async fn old_host_without_name_is_unknown() {
        let cache = ForegroundCache::default();
        let old = |_: String| async { Some((7, String::new())) };
        assert!(cache.agent(old, "t", Duration::ZERO).await.is_none());
        let none = |_: String| async { None };
        assert!(cache.agent(none, "t", Duration::ZERO).await.is_none());
    }
}
