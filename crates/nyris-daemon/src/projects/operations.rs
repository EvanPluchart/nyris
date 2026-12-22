//! Registre des opérations longues (création, suppression, clonage d'espaces) et contexte commun des
//! requêtes de worktrees.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use nyris_protocol::v1;
use tokio::task::JoinSet;

use super::{Projects, err, lock, path_key};
use crate::server::WriteGate;
use crate::terminals::Terminals;

/// Ce qu'une requête de worktrees, ou une opération lancée par elle, touche. Une opération ne tient le
/// `WriteGate` que pendant chaque écriture en base, jamais pendant git ou un script. Seule exception, le
/// lancement d'un setup (`runner::start_setup`, `SetupRun` compris) : un `git rev-parse` et la création du
/// terminal y passent sous la barrière, bornés, pour que `running` soit écrit dès que le script tourne.
/// Le script lui-même tourne hors d'elle.
#[derive(Clone)]
#[allow(dead_code)] // ponytail: `writes` lu par la tâche 5
pub(crate) struct OpCtx {
    pub projects: Arc<Projects>,
    pub terminals: Arc<Terminals>,
    pub writes: WriteGate,
    /// `settings.json` du démon.
    pub settings: PathBuf,
}

/// Opérations en cours, et finies en erreur jusqu'à leur fermeture (`ProjectSnapshot.operations`).
#[derive(Default)]
pub(crate) struct Operations {
    ops: Mutex<Vec<v1::Operation>>,
    /// Arrêt commencé : plus aucune opération ne démarre (`db`), les cours sont annulés puis nettoyés
    /// avant la fermeture du `WriteGate`.
    closing: AtomicBool,
    /// Worktrees (`path_key`) dont un setup est en cours de lancement (`starting`).
    starting: Mutex<HashSet<String>>,
    /// Lancements, menés à leur terme même quand leur appelant n'attend plus (`runner::launch`).
    pub(super) launches: Mutex<JoinSet<()>>,
}

/// Lancement en cours d'un setup, jusqu'à sa destruction.
pub(crate) struct Starting(Arc<Projects>, String);

impl Drop for Starting {
    fn drop(&mut self) {
        lock(&self.0.operations.starting).remove(&self.1);
    }
}

/// Réserve le lancement d'un setup dans `worktree`, que deux espaces peuvent partager, comme son
/// lanceur ; `None` s'il est déjà en cours. N'attend jamais : l'appelant tient la barrière d'écriture, que
/// l'arrêt attend.
pub(crate) fn starting(projects: &Arc<Projects>, worktree: &Path) -> Option<Starting> {
    let key = path_key(worktree);
    lock(&projects.operations.starting)
        .insert(key.clone())
        .then(|| Starting(projects.clone(), key))
}

impl Operations {
    pub(crate) fn list(&self) -> Vec<v1::Operation> {
        lock(&self.ops).clone()
    }

    /// Annule l'opération `op_id` ; inconnue : `not_found`.
    pub(crate) fn cancel(&self, op_id: &str) -> Result<(), v1::Error> {
        // ponytail: aucune opération ne démarre avant la tâche 5, qui signale l'annulation ici.
        if lock(&self.ops).iter().any(|o| o.op_id == op_id) {
            return Ok(());
        }
        Err(err("not_found", format!("unknown operation {op_id}")))
    }
}

/// Étape 4 de l'arrêt, avant la fermeture du `WriteGate` : plus de démarrage, puis (tâche 5) les
/// opérations en cours annulées et nettoyées.
pub(crate) async fn shutdown(ctx: &OpCtx) {
    ctx.projects
        .operations
        .closing
        .store(true, Ordering::SeqCst);
}

/// Étape 4 de l'arrêt, une fois le `WriteGate` fermé (plus aucun lancement ne commence) : abandonne ceux
/// que personne n'attend plus.
pub(crate) async fn abandon_launches(ctx: &OpCtx) {
    let mut launches = std::mem::take(&mut *lock(&ctx.projects.operations.launches));
    launches.shutdown().await;
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use crate::projects::tests::projects_in;

    #[test]
    fn cancel_unknown_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        assert_eq!(
            projects.operations.cancel("x").unwrap_err().code,
            "not_found"
        );
    }

    #[test]
    fn snapshot_lists_no_operation() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        assert!(projects.operations.list().is_empty());
        let snapshot = projects.snapshot(&HashMap::new()).unwrap();
        assert!(snapshot.operations.is_empty());
    }
}
