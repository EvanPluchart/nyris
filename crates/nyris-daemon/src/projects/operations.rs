//! Registre des opérations longues (création, suppression, clonage d'espaces) et contexte commun des
//! requêtes de worktrees.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use nyris_protocol::v1;

use super::{Projects, err, lock};
use crate::server::WriteGate;
use crate::terminals::Terminals;

/// Ce qu'une requête de worktrees, ou une opération lancée par elle, touche. Une opération ne tient le
/// `WriteGate` que pendant chaque écriture en base, jamais pendant git ou un script.
#[derive(Clone)]
#[allow(dead_code)] // ponytail: champs lus par les tâches 3, 5, 7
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
