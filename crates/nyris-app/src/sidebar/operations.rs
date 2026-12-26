//! Opérations longues du démon vues par l'app (J3c) : la progression (`OperationProgress`) posée
//! sur les opérations de l'instantané (C9, donnée du démon et non état optimiste), et l'issue
//! (`OperationDone`) rendue à celui qui a lancé l'opération. L'issue peut arriver avant la réponse
//! qui donne l'identifiant (C8) : elle est gardée 60 s en attendant d'être réclamée.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use gpui::{App, Context, Task};
use gpui_kit::component::notification::Notification;
use nyris_protocol::v1;
use nyris_protocol::v1::event::Kind;

use super::model::ProjectsModel;
use crate::menus::show_toast;

/// Durée de garde d'une issue que personne n'a réclamée.
pub(crate) const KEEP: Duration = Duration::from_secs(60);

/// Suite donnée à l'issue d'une opération lancée par cette app.
pub(crate) type Claim = Box<dyn FnOnce(v1::OperationDone, &mut App)>;

#[derive(Default)]
pub(crate) struct Ops {
    /// Dernière progression de chaque opération en cours.
    progress: HashMap<String, v1::OperationProgress>,
    /// Issues arrivées sans réclamation, avec leur heure d'arrivée.
    done: Vec<(Instant, v1::OperationDone)>,
    claims: HashMap<String, Claim>,
    /// Opérations en échec déjà relancées (« Réessayer »), jusqu'à ce que leur ligne parte.
    retried: HashSet<String>,
    /// Espaces dont la suppression est demandée ici, de la touche à l'issue.
    deleting: HashSet<String>,
    /// Dernière suppression demandée ou finie.
    deleted_at: Option<Instant>,
    /// Une suppression demandée ici courait quand les événements se sont perdus : son issue ne viendra
    /// pas, l'instantané relu la dira.
    delete_lost: bool,
}

/// Délai après une suppression pendant lequel la suivante se confirme : la touche visait encore
/// la première, l'espace d'à côté venant de prendre sa place dans la liste.
const SETTLE: Duration = Duration::from_secs(1);

impl Ops {
    /// Connexion ou événements perdus : la progression connue peut être dépassée. Les réclamations
    /// restent : l'opération continue chez le démon. L'issue d'une suppression a pu se perdre :
    /// l'instantané relu dit seul si elle court encore.
    pub(crate) fn forget_progress(&mut self) {
        self.progress.clear();
        self.delete_lost |= !self.deleting.is_empty();
        self.deleting.clear();
    }

    /// Instantané relu : la suppression perdue de vue a pu y faire passer l'espace d'à côté à la place
    /// du sien. Elle compte comme finie maintenant.
    pub(crate) fn reread(&mut self, now: Instant) {
        if std::mem::take(&mut self.delete_lost) {
            self.deleted_at = Some(now);
        }
    }

    /// Suppression de l'espace `id` demandée.
    pub(crate) fn delete_asked(&mut self, id: &str, now: Instant) {
        self.deleting.insert(id.to_owned());
        self.deleted_at = Some(now);
    }

    /// Celle de `id` est finie, refusée ou abandonnée.
    pub(crate) fn delete_over(&mut self, id: &str, now: Instant) {
        self.deleting.remove(id);
        self.deleted_at = Some(now);
    }

    pub(crate) fn deleting(&self, id: &str) -> bool {
        self.deleting.contains(id)
    }

    /// Une suppression court, ou vient d'être demandée ou de finir.
    pub(crate) fn delete_unsettled(&self, now: Instant) -> bool {
        let recent = |at| now.duration_since(at) < SETTLE;
        !self.deleting.is_empty() || self.deleted_at.is_some_and(recent)
    }

    /// Note que `op_id` est relancée ; faux si elle l'est déjà.
    pub(crate) fn retry(&mut self, op_id: &str) -> bool {
        self.retried.insert(op_id.to_owned())
    }

    /// Relance refusée : « Réessayer » vaut de nouveau.
    pub(crate) fn retry_refused(&mut self, op_id: &str) {
        self.retried.remove(op_id);
    }

    /// Pose la dernière progression connue sur les opérations de `snap` ; oublie celle des
    /// opérations qu'il n'a plus.
    pub(crate) fn overlay(&mut self, snap: &mut v1::ProjectSnapshot) {
        // ponytail: un instantané relu avant la progression qu'il précède la perd un tic ; la
        // suivante la repose.
        let listed = |id: &String| snap.operations.iter().any(|op| op.op_id == *id);
        self.progress.retain(|id, _| listed(id));
        self.retried.retain(listed);
        for op in &mut snap.operations {
            if let Some(p) = self.progress.get(&op.op_id) {
                op.phase = p.phase.clone();
                op.percent = p.percent;
                op.message = p.message.clone();
            }
        }
    }

    fn progress(&mut self, p: v1::OperationProgress) {
        self.progress.insert(p.op_id.clone(), p);
    }

    /// Issue arrivée : sa réclamation, ou gardée.
    fn finished(
        &mut self,
        done: v1::OperationDone,
        now: Instant,
    ) -> Option<(Claim, v1::OperationDone)> {
        self.progress.remove(&done.op_id);
        if let Some(claim) = self.claims.remove(&done.op_id) {
            return Some((claim, done));
        }
        self.done.retain(|(at, _)| now.duration_since(*at) <= KEEP);
        self.done.push((now, done));
        None
    }

    /// Réclame l'issue de `op_id` : déjà arrivée, elle est rendue ; sinon `claim` l'attend.
    fn take(
        &mut self,
        op_id: &str,
        claim: Claim,
        now: Instant,
    ) -> Option<(Claim, v1::OperationDone)> {
        self.done.retain(|(at, _)| now.duration_since(*at) <= KEEP);
        match self.done.iter().position(|(_, d)| d.op_id == op_id) {
            Some(i) => Some((claim, self.done.remove(i).1)),
            None => {
                self.claims.insert(op_id.to_owned(), claim);
                None
            }
        }
    }
}

impl ProjectsModel {
    /// `then` reçoit l'issue de `op_id`, hors de la mise à jour du modèle.
    pub(crate) fn claim(&mut self, op_id: &str, then: Claim, cx: &mut Context<Self>) {
        if let Some((then, done)) = self.ops.take(op_id, then, Instant::now()) {
            cx.defer(move |cx| then(done, cx));
        }
    }
}

/// `OperationProgress` et `OperationDone` (un bras de `ProjectsModel::on_event`, C28).
pub(crate) fn on_event(
    ops: &mut Ops,
    snapshot: Option<&mut v1::ProjectSnapshot>,
    event: &v1::Event,
    cx: &mut Context<ProjectsModel>,
) -> Option<Task<()>> {
    match event.kind.as_ref()? {
        Kind::OperationProgress(p) => {
            ops.progress(p.clone());
            if let Some(snap) = snapshot {
                ops.overlay(snap);
                cx.notify();
            }
        }
        Kind::OperationDone(done) => {
            if let Some((then, done)) = ops.finished(done.clone(), Instant::now()) {
                cx.defer(move |cx| then(done, cx));
            }
        }
        _ => {}
    }
    None
}

/// Démon sans `CAP_WORKTREE` (J3b) : la barre marche, pas la création ni la suppression d'espaces
/// (C13). Un seul toast, à son propre identifiant.
pub(crate) fn unavailable(cx: &mut App) {
    struct WorktreeUnavailable;
    show_toast(
        Notification::warning("Création d'espaces indisponible : redémarrez le démon")
            .id::<WorktreeUnavailable>(),
        cx,
    );
}

/// Avertissements d'une opération réussie (C29) : un toast qui les liste en français.
pub(crate) fn warnings_toast(title: &str, warnings: &[String], cx: &mut App) {
    if warnings.is_empty() {
        return;
    }
    let lines: Vec<String> = warnings.iter().map(|w| super::warning_text(w)).collect();
    show_toast(
        Notification::warning(lines.join("\n")).title(title.to_owned()),
        cx,
    );
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    fn done(id: &str) -> v1::OperationDone {
        v1::OperationDone {
            op_id: id.into(),
            outcome: Some(v1::operation_done::Outcome::Result(v1::OperationResult {
                workspace_id: format!("ws-{id}"),
                ..Default::default()
            })),
            ..Default::default()
        }
    }

    /// Réclamation qui note l'issue reçue.
    fn recorder() -> (Claim, Rc<RefCell<Vec<String>>>) {
        let got = Rc::new(RefCell::new(Vec::new()));
        let seen = got.clone();
        let claim: Claim = Box::new(move |d, _| seen.borrow_mut().push(d.op_id));
        (claim, got)
    }

    fn id(taken: Option<(Claim, v1::OperationDone)>) -> Option<String> {
        taken.map(|(_, d)| d.op_id)
    }

    /// Issue arrivée avant la réponse (C8) : gardée, rendue à la réclamation.
    #[test]
    fn done_before_claim_is_kept() {
        let mut ops = Ops::default();
        let t0 = Instant::now();
        assert!(ops.finished(done("a"), t0).is_none());
        let (claim, _) = recorder();
        assert_eq!(id(ops.take("a", claim, t0)), Some("a".into()));
        let (claim, _) = recorder();
        assert!(ops.take("a", claim, t0).is_none(), "rendue une fois");
    }

    #[test]
    fn claim_then_done() {
        let mut ops = Ops::default();
        let t0 = Instant::now();
        let (claim, _) = recorder();
        assert!(ops.take("a", claim, t0).is_none());
        assert!(ops.finished(done("b"), t0).is_none(), "pas la nôtre");
        assert_eq!(id(ops.finished(done("a"), t0)), Some("a".into()));
    }

    /// Plus de 60 s sans réclamation : oubliée.
    #[test]
    fn unclaimed_done_expires() {
        let mut ops = Ops::default();
        let t0 = Instant::now();
        ops.finished(done("old"), t0);
        ops.finished(done("new"), t0 + KEEP);
        let late = t0 + KEEP + Duration::from_secs(1);
        let (claim, _) = recorder();
        assert!(ops.take("old", claim, late).is_none());
        let (claim, _) = recorder();
        assert_eq!(id(ops.take("new", claim, late)), Some("new".into()));
    }

    /// Progression posée sur l'instantané, reposée sur un instantané relu, oubliée à la fin.
    #[test]
    fn progress_overlays_snapshot() {
        let snap = || v1::ProjectSnapshot {
            operations: vec![v1::Operation {
                op_id: "a".into(),
                phase: "Préparation".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut ops = Ops::default();
        ops.progress(v1::OperationProgress {
            op_id: "a".into(),
            phase: "Création".into(),
            percent: Some(40),
            message: String::new(),
        });
        let mut s = snap();
        ops.overlay(&mut s);
        assert_eq!(
            (s.operations[0].phase.as_str(), s.operations[0].percent),
            ("Création", Some(40))
        );
        let mut reloaded = snap();
        ops.overlay(&mut reloaded);
        assert_eq!(reloaded.operations[0].phase, "Création");
        ops.overlay(&mut v1::ProjectSnapshot::default());
        let mut after = snap();
        ops.overlay(&mut after);
        assert_eq!(after.operations[0].phase, "Préparation", "oubliée");
    }

    #[test]
    fn done_forgets_progress() {
        let mut ops = Ops::default();
        ops.progress(v1::OperationProgress {
            op_id: "a".into(),
            phase: "Création".into(),
            ..Default::default()
        });
        ops.finished(done("a"), Instant::now());
        assert!(ops.progress.is_empty());
    }
}
