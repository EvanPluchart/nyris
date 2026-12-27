//! Registre des opérations longues (création, suppression, clonage d'espaces, `git-*` d'un espace) et
//! contexte commun des requêtes de worktrees.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nyris_protocol::v1;
use tokio::sync::{Notify, OwnedMutexGuard, watch};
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
pub(crate) struct OpCtx {
    pub projects: Arc<Projects>,
    pub terminals: Arc<Terminals>,
    pub writes: WriteGate,
    /// `settings.json` du démon.
    pub settings: PathBuf,
    /// Agents du démon (J6c : un agent vivant bloque le nettoyage) ; `None` dans les tests qui n'en ont
    /// pas.
    pub agents: Option<Arc<crate::agents::Agents>>,
}

/// Phase d'une opération annulée dont le git réseau finit seul (`OpHandle::abandon`) : l'app affiche
/// « abandonnée, en cours de fin ».
pub(crate) const ABANDONING: &str = "abandoning";
/// Attente, à l'arrêt, des opérations annulées et de leur nettoyage.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(5);
/// Deux progressions qui ne changent ni la phase ni le pourcentage sont espacées d'autant.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);
/// Fin gardée d'un message d'erreur : la sortie d'un crochet peut dépasser une trame, et chaque
/// instantané porte les opérations en échec.
const MAX_MESSAGE: usize = 4096;

/// Opérations en cours, et finies en erreur jusqu'à leur fermeture (`ProjectSnapshot.operations`).
#[derive(Default)]
pub(crate) struct Operations {
    ops: Mutex<Ops>,
    /// Une opération vient de finir (`shutdown`).
    ended: Notify,
    /// Verrou d'opération de chaque emplacement (`serial`).
    // ponytail: la table ne se vide jamais, une entrée par emplacement ; élaguer si ça compte.
    serial: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Worktrees (`path_key`) dont un setup est en cours de lancement (`starting`).
    starting: Mutex<HashSet<String>>,
    /// Lancements, menés à leur terme même quand leur appelant n'attend plus (`runner::launch`), et
    /// ajouts d'un parcours de dossier (`scan`).
    pub(super) launches: Mutex<JoinSet<()>>,
    /// Arrêt commencé (`shutdown`) : un parcours de dossier s'arrête au plus tôt (`scan`).
    pub(super) stopping: AtomicBool,
    /// Tests : une création attend ce signal juste avant sa dernière occasion d'annuler
    /// (`create::approve_and_start`).
    #[cfg(test)]
    pub(crate) before_setup: Mutex<Option<Arc<Notify>>>,
    /// Tests : une écriture journalisée, verrou rendu, signale le premier `Notify` puis attend le second
    /// avant d'ajouter sa ligne (`journal::push`) ; une fois.
    #[cfg(test)]
    pub(crate) before_journal: Mutex<Option<(Arc<Notify>, Arc<Notify>)>>,
    /// Tests : une suppression arrivée à sa garde n° `.0` (`delete::delete`) signale le premier `Notify`
    /// puis attend le second ; une fois.
    #[cfg(test)]
    #[allow(clippy::type_complexity)]
    pub(crate) before_guard: Mutex<Option<(u8, Arc<Notify>, Arc<Notify>)>>,
    /// Tests : le nettoyage signale ce `Notify` juste avant d'attendre un verrou, celui d'un espace qu'il
    /// réévalue (`evidence::git_evidence`) ou celui de l'emplacement d'une branche (`plan::delete_branch`) ;
    /// une fois.
    #[cfg(test)]
    pub(crate) before_lock: Mutex<Option<Arc<Notify>>>,
}

#[derive(Default)]
struct Ops {
    list: Vec<Entry>,
    /// Arrêt commencé : plus aucune opération ne démarre (`db`).
    closing: bool,
}

struct Entry {
    /// En cours tant que `error` est vide.
    op: v1::Operation,
    cancel: watch::Sender<bool>,
    /// Dernière progression envoyée.
    sent: Option<Instant>,
    /// Annulée pendant un git réseau qui finit seul (`OpHandle::abandon`) : ne retient plus l'arrêt.
    abandoned: bool,
}

/// Opération en cours, tenue par sa tâche. Perdue sans `done` (panique) : finie en erreur.
pub(crate) struct OpHandle {
    pub op_id: String,
    projects: Arc<Projects>,
    cancel: watch::Receiver<bool>,
    open: bool,
    /// `OperationDone.committed` (`committed`).
    committed: bool,
    /// Finie en erreur, elle n'est pas gardée dans la liste (`quiet`).
    quiet: bool,
}

/// Opération git d'un espace (`git-commit`, `git-push`…) : les `git-*` d'un même espace se laissent passer
/// (le `write_lock` les sérialise) ; finie en erreur, elle n'est pas gardée.
fn is_git(kind: &str) -> bool {
    kind.starts_with("git-")
}

/// Inscrit une opération et l'annonce. `op` : `kind`, `project_id`, `workspace_id`, `label` et `retry` ;
/// `op_id` est posé ici. Arrêt commencé : `db` ; une autre en cours sur le même espace : `conflict`, sauf
/// entre deux `git-*` (une création, un clonage ou une suppression restent en conflit avec un `git-*`,
/// dans les deux sens) ; un `git-*` sans espace : `invalid_argument`.
pub(crate) fn start(projects: &Arc<Projects>, op: v1::Operation) -> Result<OpHandle, v1::Error> {
    if is_git(&op.kind) && op.workspace_id.is_empty() {
        let message = format!("{} needs a workspace", op.kind);
        return Err(err("invalid_argument", message));
    }
    let op_id = uuid::Uuid::now_v7().to_string();
    let (cancel, cancelled) = watch::channel(false);
    {
        let mut ops = lock(&projects.operations.ops);
        // Sous le même verrou que `shutdown` : aucune opération ne lui échappe.
        if ops.closing {
            return Err(err("db", "daemon shutting down"));
        }
        // Une seule en cours par espace (suppression), `git-*` entre eux exceptés : vérifié et inscrit sous
        // le même verrou. Une opération abandonnée reste en cours jusqu'à sa vraie fin.
        let running = |e: &Entry| {
            e.op.workspace_id == op.workspace_id
                && e.op.error.is_none()
                && !(is_git(&e.op.kind) && is_git(&op.kind))
        };
        if !op.workspace_id.is_empty() && ops.list.iter().any(running) {
            let message = format!("workspace {} is already being changed", op.workspace_id);
            return Err(err("conflict", message));
        }
        let op = v1::Operation {
            op_id: op_id.clone(),
            ..op
        };
        ops.list.push(Entry {
            op,
            cancel,
            sent: None,
            abandoned: false,
        });
    }
    projects.changed();
    Ok(OpHandle {
        op_id,
        projects: projects.clone(),
        cancel: cancelled,
        open: true,
        committed: false,
        quiet: false,
    })
}

impl OpHandle {
    /// Change l'opération dans la liste ; rend `f(entrée)`.
    fn with<T>(&self, f: impl FnOnce(&mut Entry) -> T) -> Option<T> {
        let mut ops = lock(&self.projects.operations.ops);
        let entry = ops.list.iter_mut().find(|e| e.op.op_id == self.op_id);
        entry.map(f)
    }

    /// Avancement : dans les instantanés suivants, et en `OperationProgress`, sauf s'il ne change que le
    /// message moins de `PROGRESS_EVERY` après le précédent. Abandonnée : plus rien (la phase reste
    /// `ABANDONING`).
    pub(crate) fn progress(&self, phase: &str, percent: Option<u32>, message: &str) {
        let send = self.with(|e| {
            if e.abandoned {
                return false;
            }
            let moved = e.op.phase != phase || e.op.percent != percent;
            e.op.phase = phase.into();
            e.op.percent = percent;
            e.op.message = message.into();
            let send = moved || e.sent.is_none_or(|at| at.elapsed() >= PROGRESS_EVERY);
            if send {
                e.sent = Some(Instant::now());
            }
            send
        });
        if send == Some(true) {
            let progress = v1::OperationProgress {
                op_id: self.op_id.clone(),
                phase: phase.into(),
                percent,
                message: message.into(),
            };
            self.projects
                .publish(v1::event::Kind::OperationProgress(progress));
        }
    }

    /// Annulée pendant un git réseau, jamais tué : phase `ABANDONING` ; l'entrée reste en cours (sans
    /// erreur) jusqu'à la vraie fin de git, mais ne retient plus l'arrêt (`shutdown`).
    pub(crate) fn abandon(&self) {
        self.progress(ABANDONING, None, "");
        self.with(|e| e.abandoned = true);
        self.projects.operations.ended.notify_waiters();
    }

    /// Annulation demandée, pour un git qui ne doit plus se lancer (`GitCmd::abort`).
    pub(crate) fn cancel_watch(&self) -> watch::Receiver<bool> {
        self.cancel.clone()
    }

    /// Nom montré, connu en cours de route.
    pub(crate) fn set_label(&self, label: &str) {
        let changed = self.with(|e| std::mem::replace(&mut e.op.label, label.into()) != label);
        if changed == Some(true) {
            self.projects.changed();
        }
    }

    /// Attend l'annulation.
    pub(crate) async fn cancelled(&self) {
        let mut cancel = self.cancel.clone();
        // L'émetteur vit dans la liste jusqu'à `finish`.
        let _ = cancel.wait_for(|c| *c).await;
    }

    /// `Err(cancelled)` si l'annulation est demandée.
    pub(crate) fn check(&self) -> Result<(), v1::Error> {
        match *self.cancel.borrow() {
            true => Err(err("cancelled", "cancelled")),
            false => Ok(()),
        }
    }

    /// `work`, lâché dès l'annulation (`cancelled`). Jamais autour d'un lancement de script.
    pub(crate) async fn or_cancelled<T>(
        &self,
        work: impl Future<Output = T>,
    ) -> Result<T, v1::Error> {
        tokio::select! {
            biased;
            () = self.cancelled() => Err(err("cancelled", "cancelled")),
            done = work => Ok(done),
        }
    }

    /// Fin : retirée de la liste, ou gardée avec son erreur jusqu'à `cancel` (jamais un `git-*` : son
    /// `OperationDone` suffit au panneau).
    pub(crate) fn done(mut self, outcome: Result<v1::OperationResult, v1::Error>) {
        self.finish(outcome);
    }

    /// Lancée par le démon, pas par l'utilisateur (suppression du nettoyage) : finie en erreur, elle part de
    /// la liste comme un `git-*`, son issue dite par `OperationDone` seul (aucune carte en échec).
    pub(crate) fn quiet(&mut self) {
        self.quiet = true;
    }

    /// Le commit d'un `git-commit` est fait : dit par `OperationDone.committed`, même si la suite échoue.
    pub(crate) fn committed(&mut self) {
        self.committed = true;
    }

    fn finish(&mut self, outcome: Result<v1::OperationResult, v1::Error>) {
        self.open = false;
        let operations = &self.projects.operations;
        let outcome = match outcome {
            Ok(result) => {
                lock(&operations.ops)
                    .list
                    .retain(|e| e.op.op_id != self.op_id);
                v1::operation_done::Outcome::Result(result)
            }
            Err(mut e) => {
                let cut = e.message.len().saturating_sub(MAX_MESSAGE);
                e.message.drain(..e.message.ceil_char_boundary(cut));
                let mut ops = lock(&operations.ops);
                let at = ops.list.iter().position(|e| e.op.op_id == self.op_id);
                match at {
                    Some(at) if self.quiet || is_git(&ops.list[at].op.kind) => {
                        drop(ops.list.remove(at))
                    }
                    Some(at) => ops.list[at].op.error = Some(e.clone()),
                    None => {}
                }
                v1::operation_done::Outcome::Error(e)
            }
        };
        let done = v1::OperationDone {
            op_id: self.op_id.clone(),
            outcome: Some(outcome),
            committed: self.committed,
        };
        self.projects.publish(v1::event::Kind::OperationDone(done));
        self.projects.changed();
        operations.ended.notify_waiters();
    }
}

impl Drop for OpHandle {
    fn drop(&mut self) {
        if self.open {
            self.finish(Err(err("db", "operation interrupted")));
        }
    }
}

/// `OperationCancel` : annule l'opération en cours (elle finit en `cancelled`), ou ferme celle qui a
/// échoué ; inconnue : `not_found`.
pub(crate) fn cancel(projects: &Projects, op_id: &str) -> Result<(), v1::Error> {
    {
        let mut ops = lock(&projects.operations.ops);
        let at = ops.list.iter().position(|e| e.op.op_id == op_id);
        let at = at.ok_or_else(|| err("not_found", format!("unknown operation {op_id}")))?;
        if ops.list[at].op.error.is_none() {
            ops.list[at].cancel.send_replace(true);
            return Ok(());
        }
        ops.list.remove(at);
    }
    projects.changed();
    Ok(())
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
        let ops = lock(&self.ops);
        ops.list.iter().map(|e| e.op.clone()).collect()
    }

    /// Une opération à la fois par emplacement, nettoyage compris. Distinct de `git::write_lock`, que
    /// chaque appel à git prend lui-même.
    pub(crate) async fn serial(&self, checkout_id: &str) -> OwnedMutexGuard<()> {
        let of_checkout = lock(&self.serial)
            .entry(checkout_id.to_owned())
            .or_default()
            .clone();
        of_checkout.lock_owned().await
    }
}

/// Étape 4 de l'arrêt, avant la fermeture du `WriteGate`, que leur nettoyage prend : plus de démarrage,
/// opérations en cours annulées et attendues `SHUTDOWN_WAIT` au plus.
pub(crate) async fn shutdown(ctx: &OpCtx) {
    let operations = &ctx.projects.operations;
    operations.stopping.store(true, Ordering::SeqCst);
    {
        let mut ops = lock(&operations.ops);
        ops.closing = true;
        for entry in &ops.list {
            entry.cancel.send_replace(true);
        }
    }
    let ended = tokio::time::timeout(SHUTDOWN_WAIT, async {
        loop {
            // Inscrit avant de lire la liste : aucune fin ne passe entre les deux.
            let ended = operations.ended.notified();
            // Sous le verrou : `list` perd `abandoned`. Un git réseau abandonné finit seul, sans l'arrêt.
            let settled = lock(&operations.ops)
                .list
                .iter()
                .all(|e| e.op.error.is_some() || e.abandoned);
            if settled {
                return;
            }
            ended.await;
        }
    });
    if ended.await.is_err() {
        tracing::warn!("opérations encore en cours à l'arrêt");
    }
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

    use super::*;
    use crate::projects::create::tests::ctx;
    use crate::projects::tests::projects_in;

    fn op(label: &str) -> v1::Operation {
        v1::Operation {
            kind: "create".into(),
            project_id: "p".into(),
            label: label.into(),
            ..Default::default()
        }
    }

    /// Évènements déjà publiés : progressions, fins, `ProjectsChanged`.
    fn count(events: &mut tokio::sync::broadcast::Receiver<v1::Event>) -> [usize; 3] {
        let mut n = [0; 3];
        while let Ok(event) = events.try_recv() {
            match event.kind {
                Some(v1::event::Kind::OperationProgress(_)) => n[0] += 1,
                Some(v1::event::Kind::OperationDone(_)) => n[1] += 1,
                Some(v1::event::Kind::ProjectsChanged(_)) => n[2] += 1,
                other => panic!("{other:?}"),
            }
        }
        n
    }

    #[test]
    fn cancel_unknown_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        assert_eq!(cancel(&projects, "x").unwrap_err().code, "not_found");
    }

    #[test]
    fn snapshot_lists_no_operation() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        assert!(projects.operations.list().is_empty());
        let snapshot = projects.snapshot(&HashMap::new()).unwrap();
        assert!(snapshot.operations.is_empty());
    }

    #[test]
    fn failed_operation_stays_until_dismissed() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        let op = start(&projects, op("a")).unwrap();
        let id = op.op_id.clone();
        op.done(Err(err("git_failed", format!("{}fin", "é".repeat(5000)))));
        let list = projects.operations.list();
        assert_eq!(list.len(), 1);
        let error = list[0].error.clone().unwrap();
        assert_eq!(error.code, "git_failed");
        assert!(error.message.len() <= MAX_MESSAGE && error.message.ends_with("éfin"));
        let mut events = projects.events();
        cancel(&projects, &id).unwrap();
        assert!(projects.operations.list().is_empty());
        assert_eq!(count(&mut events), [0, 0, 1]);
    }

    /// Une fin, un seul `OperationDone` ; lâchée sans fin (panique) : en erreur, pas bloquée.
    #[test]
    fn done_publishes_once() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        let mut events = projects.events();
        let op_a = start(&projects, op("a")).unwrap();
        assert_eq!(count(&mut events), [0, 0, 1]);
        op_a.done(Ok(v1::OperationResult::default()));
        assert_eq!(count(&mut events), [0, 1, 1]);
        assert!(projects.operations.list().is_empty());
        drop(start(&projects, op("b")).unwrap());
        assert_eq!(count(&mut events), [0, 1, 2]);
        assert_eq!(
            projects.operations.list()[0].error.as_ref().unwrap().code,
            "db"
        );
    }

    /// Une phase ou un pourcentage neuf part toujours ; le reste est espacé, et jamais de
    /// `ProjectsChanged` (C9).
    #[test]
    fn progress_is_throttled() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        let op = start(&projects, op("a")).unwrap();
        let mut events = projects.events();
        op.progress("Réception", None, "a");
        op.progress("Réception", None, "b");
        assert_eq!(count(&mut events), [1, 0, 0]);
        assert_eq!(projects.operations.list()[0].message, "b");
        op.progress("Réception", Some(1), "c");
        op.progress("Résolution", Some(1), "d");
        assert_eq!(count(&mut events), [2, 0, 0]);
    }

    /// Une opération en cours sur un espace : une seconde est refusée (`conflict`) ; finie en erreur, elle
    /// ne bloque plus. Sans espace (création, clonage), aucune limite.
    #[test]
    fn one_running_operation_per_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        let delete = |ws: &str| v1::Operation {
            kind: "delete".into(),
            workspace_id: ws.into(),
            ..op("x")
        };
        let first = start(&projects, delete("w")).unwrap();
        assert_eq!(
            start(&projects, delete("w")).err().unwrap().code,
            "conflict"
        );
        let other = start(&projects, delete("v")).unwrap();
        let (a, b) = (start(&projects, op("a")), start(&projects, op("b")));
        assert!(a.is_ok() && b.is_ok());
        first.done(Err(err("archive_hook_failed", "boom")));
        let again = start(&projects, delete("w")).unwrap();
        drop((other, again, a, b));
    }

    fn on(kind: &str, ws: &str) -> v1::Operation {
        v1::Operation {
            kind: kind.into(),
            workspace_id: ws.into(),
            ..op("x")
        }
    }

    /// Règle des opérations git : un `git-*` ignore les autres `git-*` du même espace (le `write_lock`
    /// les sérialise).
    #[test]
    fn git_ops_ignore_each_other() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        let push = start(&projects, on("git-push", "w")).unwrap();
        let commit = start(&projects, on("git-commit", "w")).unwrap();
        drop((push, commit));
    }

    /// … mais une suppression reste refusée tant qu'un git vit sur l'espace.
    #[test]
    fn delete_refused_while_git_runs() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        let fetch = start(&projects, on("git-fetch", "w")).unwrap();
        let e = start(&projects, on("delete", "w")).err().unwrap();
        assert_eq!(e.code, "conflict");
        drop(fetch);
    }

    /// … et un git est refusé tant qu'une suppression est en cours.
    #[test]
    fn git_refused_while_delete_runs() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        let delete = start(&projects, on("delete", "w")).unwrap();
        let e = start(&projects, on("git-commit", "w")).err().unwrap();
        assert_eq!(e.code, "conflict");
        drop(delete);
    }

    /// Jamais de `git-*` sans espace : `start` ne vérifierait plus rien.
    #[test]
    fn git_op_needs_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        let e = start(&projects, on("git-commit", "")).err().unwrap();
        assert_eq!(e.code, "invalid_argument");
        assert!(projects.operations.list().is_empty());
    }

    /// Un `git-*` fini en erreur n'est pas gardé (son `OperationDone` part quand même) ; une création l'est.
    #[test]
    fn failed_git_op_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        let push = start(&projects, on("git-push", "w")).unwrap();
        let mut events = projects.events();
        push.done(Err(err("git_failed", "rejected")));
        assert!(projects.operations.list().is_empty());
        assert_eq!(count(&mut events), [0, 1, 1]);
        let create = start(&projects, op("a")).unwrap();
        create.done(Err(err("git_failed", "boom")));
        assert_eq!(projects.operations.list().len(), 1);
    }

    /// Un git réseau abandonné à l'annulation (il finit seul) ne retient pas l'arrêt : `shutdown` rend
    /// avant `SHUTDOWN_WAIT`, donc sans l'avertissement « opérations encore en cours ».
    #[tokio::test(start_paused = true)]
    async fn abandoned_op_does_not_hold_shutdown() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx(&projects_in(dir.path()), dir.path());
        let push = start(&ctx.projects, on("git-push", "w")).unwrap();
        let work = tokio::spawn(async move {
            push.cancelled().await;
            push.abandon();
            // git vit encore : la tâche ne finit jamais ici.
            std::future::pending::<()>().await;
            drop(push);
        });
        let at = tokio::time::Instant::now();
        shutdown(&ctx).await;
        assert!(at.elapsed() < SHUTDOWN_WAIT, "{:?}", at.elapsed());
        let list = ctx.projects.operations.list();
        assert_eq!((list.len(), list[0].error.is_none()), (1, true));
        work.abort();
    }

    /// `abandon` publie la phase `abandoning` ; l'entrée reste, sans erreur, et une progression de git qui
    /// suit ne la remplace pas.
    #[test]
    fn abandon_publishes_phase() {
        let dir = tempfile::tempdir().unwrap();
        let projects = projects_in(dir.path());
        let push = start(&projects, on("git-push", "w")).unwrap();
        let mut events = projects.events();
        push.abandon();
        match events.try_recv().unwrap().kind {
            Some(v1::event::Kind::OperationProgress(p)) => assert_eq!(p.phase, ABANDONING),
            other => panic!("{other:?}"),
        }
        push.progress("Envoi", None, "Writing objects");
        assert_eq!(count(&mut events), [0, 0, 0]);
        let list = projects.operations.list();
        assert_eq!(list[0].phase, "abandoning");
        assert!(list[0].error.is_none());
        drop(push);
    }

    /// Arrêt : opération annulée et attendue, les suivantes refusées.
    #[tokio::test]
    async fn shutdown_cancels_then_refuses() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx(&projects_in(dir.path()), dir.path());
        let running = start(&ctx.projects, op("a")).unwrap();
        assert!(running.check().is_ok());
        let work = tokio::spawn(async move {
            let e = running.or_cancelled(std::future::pending::<()>()).await;
            assert_eq!(running.check().unwrap_err().code, "cancelled");
            // Nettoyage.
            tokio::task::yield_now().await;
            running.done(e.map(|()| Default::default()));
        });
        tokio::time::timeout(Duration::from_secs(4), shutdown(&ctx))
            .await
            .unwrap();
        let list = ctx.projects.operations.list();
        assert_eq!(list[0].error.as_ref().unwrap().code, "cancelled");
        work.await.unwrap();
        assert_eq!(start(&ctx.projects, op("b")).err().unwrap().code, "db");
    }
}
