//! Dialogue du nettoyage (spec J5 §5.18) : « Supprimer 3 espaces ? ». Il montre exactement ce qui
//! partira (espace, chemin, branche), chaque espace gardé avec sa cause, et rien ne part sans « Supprimer
//! définitivement » : le démon n'efface que ce que `CleanupRun` lui confirme. Échap vaut « Plus tard ».
//!
//! Ouverture d'elle-même : à la connexion et à chaque `UpkeepChanged { cleanup }`, le plan en mémoire est
//! relu ; s'il attend une réponse (`pending`), le dialogue s'ouvre une fois par plan, dans la dernière
//! fenêtre complète active, jamais par-dessus un autre dialogue (il attend sa fermeture).
//!
//! Noms, chemins, branches et fichiers ignorés viennent du dépôt : affichés par `hyperlink::display`,
//! une ligne, coupés.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Global, Role, SharedString, Subscription,
    Window, div, prelude::*,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::{DialogFooter, DialogId};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Root, Sizable as _, WindowExt as _, h_flex, v_flex,
};
use nyris_protocol::v1;
use nyris_ui::zoom::scaled;

use super::{conn, format_bytes, shell_of, upkeep_conn};
use crate::daemon_link::{Link, LinkEvent};
use crate::sidebar::trust::{enter_presses_the_button, first_focus};
use crate::sidebar::{call, plan};
use crate::source_control::toast;
use crate::terminal::hyperlink::display;
use gpui_kit::component::notification::Notification;

/// « Supprimer définitivement » n'obéit qu'une fois affiché depuis ce délai : le dialogue s'ouvre de
/// lui-même, peut-être sous une frappe destinée à autre chose (comme `ARMING` de J3c).
const ARMING: Duration = Duration::from_millis(500);
/// Caractères au plus d'un nom, d'un chemin ou d'un fichier montré (l'ellipse coupe aussi à l'écran).
const SHOWN: usize = 120;
const DAY_MS: i64 = 86_400_000;

#[cfg(test)]
thread_local! {
    /// Dialogues de nettoyage ouverts, et le dernier.
    pub(crate) static OPENED: std::cell::RefCell<Vec<Entity<CleanupView>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// `text` affiché (caractères cachés échappés) et coupé à `SHOWN` caractères.
fn shown(text: &str) -> String {
    let text = display(text);
    match text.char_indices().nth(SHOWN) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text,
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n > 1 { many } else { one })
}

/// Lignes à supprimer : verdict `delete`, pas écartées.
fn proposed(plan: &v1::CleanupPlan) -> impl Iterator<Item = &v1::CleanupCandidate> {
    plan.items
        .iter()
        .filter(|c| c.action == "delete" && !c.dismissed)
}

/// Lignes gardées, chacune avec sa cause.
fn kept(plan: &v1::CleanupPlan) -> impl Iterator<Item = &v1::CleanupCandidate> {
    plan.items.iter().filter(|c| c.action == "keep")
}

/// Ce que le bouton supprime, d'après les cases cochées (`rows`, `branches`) : « Supprimer 1 espace et
/// 2 branches ? ». Rien de coché : ce que le plan propose (le bouton est alors désactivé) ; rien du tout :
/// « Nettoyage ».
pub(crate) fn title(plan: &v1::CleanupPlan, rows: &[bool], branches: &[bool]) -> String {
    let checked = |v: &[bool]| v.iter().filter(|on| **on).count();
    let (mut n, mut m) = (checked(rows), checked(branches));
    if n + m == 0 {
        (n, m) = (proposed(plan).count(), plan.branches.len());
    }
    let spaces = plural(n, "espace", "espaces");
    let refs = plural(m, "branche", "branches");
    match (n, m) {
        (0, 0) => "Nettoyage".into(),
        (_, 0) => format!("Supprimer {spaces} ?"),
        (0, _) => format!("Supprimer {refs} ?"),
        _ => format!("Supprimer {spaces} et {refs} ?"),
    }
}

fn days(n: i64) -> String {
    plural(usize::try_from(n.max(0)).unwrap_or(0), "jour", "jours")
}

/// Raison d'une suppression proposée ; « depuis N jours » d'après la dernière activité de `ws` (celle que
/// le démon a jugée), vue à `evaluated_at`.
pub(crate) fn reason_text(reason: &str, ws: Option<&v1::Workspace>, evaluated_at: i64) -> String {
    let since = ws
        .map(|w| w.last_activity_at)
        .filter(|t| *t > 0 && evaluated_at > *t)
        .map(|t| days((evaluated_at - t) / DAY_MS));
    match (reason, since) {
        ("bot-workspace", _) => "Espace de bot".into(),
        ("merged", _) => "Branche fusionnée".into(),
        ("unchanged", Some(d)) => format!("Inchangé depuis {d}"),
        ("unchanged", None) => "Inchangé".into(),
        ("inactive", Some(d)) => format!("Inactif depuis {d}"),
        ("inactive", None) => "Inactif".into(),
        ("automation-run", _) => "Exécution d'une automatisation".into(),
        ("orchestration-worker", _) => "Agent d'orchestration".into(),
        (other, _) => format!("Règle {}", display(other)),
    }
}

/// Fichiers ignorés relevés dans l'espace : « .env, local.json et 3 autres » ; relevé interrompu : dit.
/// Relevé interrompu sans rien trouver : dit aussi, un fichier ignoré peut partir sans qu'on le sache.
fn ignored_text(c: &v1::CleanupCandidate) -> Option<String> {
    if c.ignored_paths.is_empty() && c.ignored_count == 0 {
        return (!c.ignored_complete)
            .then(|| "relevé incomplet : des fichiers ignorés peuvent être perdus".to_owned());
    }
    let mut text = c
        .ignored_paths
        .iter()
        .map(|p| shown(p))
        .collect::<Vec<_>>()
        .join(", ");
    let more = (c.ignored_count as usize).saturating_sub(c.ignored_paths.len());
    if more > 0 {
        text.push_str(&format!(" et {}", plural(more, "autre", "autres")));
    }
    if !c.ignored_complete {
        text.push_str(" (relevé incomplet : il y en a peut-être d'autres)");
    }
    Some(text)
}

/// Cause d'un espace gardé, en français.
pub(crate) fn cause_text(c: &v1::CleanupCandidate) -> String {
    let fixed = match c.keep_cause.as_str() {
        "not-removable" => {
            "Nyris ne le supprime pas (espace principal, dossier ou hors du dossier des espaces)"
        }
        "rules-off" => "Aucune règle active",
        "pinned" => "Épinglé",
        "no-rule-matched" => "Aucune règle ne s'applique",
        "recently-active" => "Actif récemment",
        "active-workspace" => "Ouvert dans une fenêtre",
        "agent-running" => "Un agent y travaille",
        "bot-work-active" => "Un bot y travaille",
        "bot-workspace-shared" => "Espace de bot partagé",
        "bot-storage-unverified" => "Stockage du bot non vérifié",
        "open-pr" => "Une PR ou une MR est ouverte",
        "terminal-running" => "Un terminal ou un processus y tourne",
        "terminal-unknown" => "État d'un terminal inconnu",
        "unsaved-editor-changes" => "Modifications non enregistrées dans l'éditeur",
        "uncommitted-changes" => "Modifications non commitées",
        "stashed-changes" => "Sa branche a une remise (stash)",
        "unpushed-commits" => "Commits non poussés",
        "git-unknown" => "État git inconnu : rien n'a été supprimé",
        "busy" => "Occupé : une opération est en cours",
        "archive-script" => "Script d'archive non approuvé ou en échec",
        "changed" => "A changé depuis l'aperçu",
        "dismissed" => "Écarté : plus proposé tant qu'il ne change pas",
        "waiting" => {
            return format!(
                "En attente : {} sur {}",
                days(i64::from(c.waiting_elapsed_days)),
                days(i64::from(c.waiting_after_days))
            );
        }
        "ignored-files" => {
            return match ignored_text(c) {
                Some(files) => format!("Fichiers ignorés : {files}"),
                None => "Fichiers ignorés".into(),
            };
        }
        other => return format!("Gardé ({})", display(other)),
    };
    fixed.into()
}

/// `CleanupRun` de la réponse : les lignes cochées supprimées, les décochées écartées (leur empreinte), les
/// branches cochées supprimées.
pub(crate) fn request(plan: &v1::CleanupPlan, rows: &[bool], branches: &[bool]) -> v1::CleanupRun {
    let target = |c: &v1::CleanupCandidate| v1::CleanupTarget {
        workspace_id: c.workspace_id.clone(),
        fingerprint: c.fingerprint.clone(),
    };
    let (mut delete, mut dismiss) = (Vec::new(), Vec::new());
    for (c, on) in proposed(plan).zip(rows) {
        if *on {
            delete.push(target(c));
        } else {
            dismiss.push(target(c));
        }
    }
    let branches = (plan.branches.iter().zip(branches))
        .filter(|(_, on)| **on)
        .map(|(b, _)| b.clone())
        .collect();
    v1::CleanupRun {
        delete,
        branches,
        dismiss,
        later: false,
    }
}

/// `text` avec sa première lettre en minuscule (le reste, un nom de fichier compris, tel quel).
fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_lowercase().chain(chars).collect())
}

/// Cause d'un espace gardé `ws` : sa PR (ou MR) en cache nommée quand c'est elle qui le garde.
pub(crate) fn kept_cause(c: &v1::CleanupCandidate, ws: Option<&v1::Workspace>) -> String {
    let review = ws.and_then(|w| w.review.as_ref());
    match review.filter(|r| c.keep_cause == "open-pr" && crate::review::is_open(r)) {
        Some(r) => format!(
            "La {} {} est ouverte",
            crate::review::kind(&r.provider),
            crate::review::number(r)
        ),
        None => cause_text(c),
    }
}

/// Cause d'une issue du démon, en minuscule d'abord ; sans la liste des fichiers ignorés, que l'issue ne
/// porte pas (l'aperçu les nommait).
fn done_cause(d: &v1::CleanupDone) -> String {
    let c = v1::CleanupCandidate {
        keep_cause: d.keep_cause.clone(),
        ignored_complete: true,
        ..Default::default()
    };
    lower_first(&cause_text(&c))
}

/// Nom montré et branche d'un espace, relevés à l'envoi : un espace supprimé quitte l'instantané.
#[derive(Clone, Default)]
pub(crate) struct Named {
    name: String,
    branch: String,
}

/// Ce qu'un lot a fait, d'après la seule issue que le démon a dite pour lui (`done`, de son identifiant) :
/// jamais d'après le plan, qu'une autre fenêtre peut vider. Vrai : une branche supprimée est au journal.
fn outcome(
    sent: &v1::CleanupRun,
    done: &[v1::CleanupDone],
    names: &HashMap<String, Named>,
) -> (Vec<String>, bool) {
    let unknown = "issue inconnue (nettoyage interrompu)";
    let mut lines = Vec::new();
    for t in &sent.delete {
        let named = names
            .get(&t.workspace_id)
            .cloned()
            .unwrap_or_else(|| Named {
                name: shown(&t.workspace_id),
                branch: String::new(),
            });
        let d = done.iter().find(|d| d.workspace_id == t.workspace_id);
        let what = match d.map(|d| (d, d.outcome.as_str())) {
            Some((d, "deleted")) if d.branch_deleted && !named.branch.is_empty() => format!(
                "supprimé, avec sa branche {} (« Annuler » ne la rend pas)",
                shown(&named.branch)
            ),
            Some((_, "deleted")) => "supprimé".into(),
            Some((d, "skipped")) => format!("gardé, {}", done_cause(d)),
            Some((d, "failed")) => format!("non supprimé, {}", done_cause(d)),
            Some((_, "gone")) => "déjà parti".into(),
            _ => unknown.into(),
        };
        lines.push(format!("{} : {what}", named.name));
    }
    let mut undo = false;
    for b in &sent.branches {
        let d = (done.iter()).find(|d| d.project_id == b.project_id && d.branch == b.branch);
        let what = match d.map(|d| (d.outcome.as_str(), d.journaled)) {
            Some(("deleted", true)) => {
                undo = true;
                "supprimée".into()
            }
            Some(("deleted", false)) => {
                "supprimée, hors du journal (« Annuler » ne la rend pas)".into()
            }
            Some(("failed", _)) => "non supprimée (git l'a refusé)".into(),
            Some(_) => "non supprimée (elle a changé ou n'a pas pu être relue)".into(),
            None => unknown.to_owned(),
        };
        lines.push(format!("Branche {} : {what}", shown(&b.branch)));
    }
    if !sent.dismiss.is_empty() {
        lines.push(format!(
            "{} : plus proposé tant qu'il ne change pas",
            plural(sent.dismiss.len(), "espace écarté", "espaces écartés")
        ));
    }
    (lines, undo)
}

enum State {
    Asking,
    Running {
        sent: v1::CleanupRun,
        names: HashMap<String, Named>,
        /// Identifiant du lot, rendu par la réponse ; `None` avant elle.
        batch: Option<String>,
        /// Fins de lot vues avant la réponse : la sienne peut arriver la première.
        early: Vec<v1::UpkeepChanged>,
    },
    Done {
        lines: Vec<String>,
        /// Une branche supprimée est au journal : « Annuler » la rend.
        undo: bool,
    },
    Failed(String),
}

/// Contenu du dialogue.
pub(crate) struct CleanupView {
    plan: v1::CleanupPlan,
    /// Cases des lignes à supprimer (`proposed`), cochées d'abord.
    pub(crate) rows: Vec<bool>,
    pub(crate) branches: Vec<bool>,
    /// Section « Gardés » dépliée.
    kept_open: bool,
    state: State,
    /// « Plus tard », focalisé à l'ouverture : jamais le bouton qui supprime (lu par les tests ; le
    /// bouton le suit).
    #[cfg_attr(not(test), allow(dead_code))]
    later_focus: FocusHandle,
    shown_at: Instant,
    dialog: Option<DialogId>,
    /// Répondu (« Plus tard », Échap, envoi) ou fermé : plus rien ne part.
    answered: bool,
    _events: Option<Subscription>,
}

impl CleanupView {
    /// Titre du dialogue : la question, puis ce qui se passe (jamais la question au-dessus du résultat).
    pub(crate) fn title(&self) -> String {
        match self.state {
            State::Asking => title(&self.plan, &self.rows, &self.branches),
            State::Running { .. } => "Nettoyage en cours".into(),
            State::Done { .. } => "Nettoyage terminé".into(),
            State::Failed(_) => "Nettoyage non fait".into(),
        }
    }

    fn asks(&self) -> bool {
        matches!(self.state, State::Asking)
            && (proposed(&self.plan).next().is_some() || !self.plan.branches.is_empty())
    }

    fn any_checked(&self) -> bool {
        self.rows.iter().chain(&self.branches).any(|on| *on)
    }

    /// « Plus tard » (bouton, Échap, ✕) : `CleanupRun { later }`, le même plan n'est plus reproposé.
    fn later(&mut self, cx: &mut Context<Self>) {
        if self.answered || !self.asks() {
            self.answered = true;
            return;
        }
        self.answered = true;
        send(
            v1::CleanupRun {
                later: true,
                ..Default::default()
            },
            cx,
        );
    }

    /// « Supprimer définitivement ».
    fn confirm(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        if self.answered || !self.any_checked() || now.duration_since(self.shown_at) < ARMING {
            return;
        }
        self.answered = true;
        let sent = request(&self.plan, &self.rows, &self.branches);
        let names = Link::global(cx)
            .and_then(|l| l.read(cx).projects.read(cx).snapshot().cloned())
            .map(|s| {
                (s.workspaces.iter())
                    .map(|w| {
                        let named = Named {
                            name: shown(&plan::label(w)),
                            branch: w.branch.clone(),
                        };
                        (w.id.clone(), named)
                    })
                    .collect()
            })
            .unwrap_or_default();
        // Abonné avant l'envoi : la fin du lot ne peut pas passer avant. Seule celle de son identifiant
        // compte ; une reconnexion perd l'issue, et le dit.
        if let Some(link) = Link::global(cx) {
            self._events = Some(cx.subscribe(&link, |v, _, e: &LinkEvent, cx| match e {
                LinkEvent::Event(v1::Event {
                    kind: Some(v1::event::Kind::UpkeepChanged(u)),
                }) if !u.batch_id.is_empty() => v.ended(u.clone(), cx),
                LinkEvent::Connected { .. } => v.lost(cx),
                _ => {}
            }));
        }
        self.state = State::Running {
            sent: sent.clone(),
            names,
            batch: None,
            early: Vec::new(),
        };
        cx.notify();
        let Some(conn) = conn(cx) else {
            self.state = State::Failed("Démon injoignable : rien n'a été supprimé".into());
            return;
        };
        let task = call(cx, async move { conn.cleanup_run(sent).await });
        cx.spawn(async move |this, cx| {
            let got = task.await;
            this.update(cx, |v, cx| match got {
                Ok(id) => v.started(id, cx),
                Err(e) => {
                    v.state = State::Failed(crate::sidebar::error_text(&e));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Le démon a pris le lot `id` : sa fin, déjà vue, conclut ; un démon qui ne dit pas d'identifiant
    /// (plus ancien) ne dira pas non plus l'issue.
    fn started(&mut self, id: String, cx: &mut Context<Self>) {
        let State::Running { batch, early, .. } = &mut self.state else {
            return;
        };
        if id.is_empty() {
            return self.lost(cx);
        }
        let seen = early.iter().position(|u| u.batch_id == id);
        let seen = seen.map(|at| early.swap_remove(at));
        *batch = Some(id);
        if let Some(u) = seen {
            self.ended(u, cx);
        }
    }

    /// Une fin de lot : la sienne donne le résultat, une autre est ignorée (gardée avant la réponse).
    fn ended(&mut self, u: v1::UpkeepChanged, cx: &mut Context<Self>) {
        let State::Running {
            sent,
            names,
            batch,
            early,
        } = &mut self.state
        else {
            return;
        };
        match batch {
            Some(id) if *id == u.batch_id => {
                let (lines, undo) = outcome(sent, &u.done, names);
                self.state = State::Done { lines, undo };
                self._events = None;
                cx.notify();
            }
            Some(_) => {}
            None => early.push(u),
        }
    }

    /// Liaison retrouvée pendant le lot : sa fin a pu se perdre, l'issue est dite inconnue.
    fn lost(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.state, State::Running { .. }) {
            return;
        }
        let text = "Issue inconnue : la liaison au démon a changé pendant le nettoyage. « Aperçu du nettoyage » montre ce qui reste.";
        self.state = State::Done {
            lines: vec![text.into()],
            undo: false,
        };
        self._events = None;
        cx.notify();
    }

    /// « Ouvrir l'espace » d'une ligne gardée : la question reste pour plus tard, l'espace s'affiche.
    fn open_space(&mut self, ws: String, window: &mut Window, cx: &mut Context<Self>) {
        self.later(cx);
        if let Some(id) = self.dialog {
            window.close_dialog_by_id(id, cx);
        }
        if let Some(shell) = shell_of(window.window_handle(), cx) {
            shell.update(cx, |s, cx| s.activate_workspace(&ws, true, window, cx));
        }
    }

    fn checkbox(
        id: String,
        label: String,
        on: bool,
        cx: &mut Context<Self>,
        flip: impl Fn(&mut Self) -> &mut bool + 'static,
    ) -> Checkbox {
        let selector = id.clone();
        Checkbox::new(SharedString::from(id))
            .checked(on)
            .accessibility_label(label)
            .debug_selector(move || selector)
            .on_click(cx.listener(move |v, on: &bool, _, cx| {
                *flip(v) = *on;
                cx.notify();
            }))
    }

    fn target_el(
        &self,
        i: usize,
        c: &v1::CleanupCandidate,
        snap: Option<&v1::ProjectSnapshot>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ws = snap.and_then(|s| s.workspaces.iter().find(|w| w.id == c.workspace_id));
        let lines = target_lines(c, ws, snap, self.plan.evaluated_at);
        let muted = cx.theme().muted_foreground;
        let on = self.rows.get(i).copied().unwrap_or(false);
        let check = Self::checkbox(
            format!("cleanup-row-{}", c.workspace_id),
            format!("Supprimer {}", lines.name),
            on,
            cx,
            move |v| &mut v.rows[i],
        );
        h_flex()
            .id(SharedString::from(format!(
                "cleanup-target-{}",
                c.workspace_id
            )))
            .role(Role::ListItem)
            .aria_label(format!(
                "{}, {}, {}, {}{}{}",
                lines.name,
                lines.place,
                lines.why,
                lines.size,
                lines
                    .pr
                    .as_ref()
                    .map_or(String::new(), |p| format!(", {p}")),
                lines
                    .branch
                    .as_ref()
                    .map_or(String::new(), |b| format!(", {b}"))
            ))
            .items_start()
            .gap(scaled(8., cx))
            .py(scaled(4., cx))
            .child(div().flex_none().pt(scaled(2., cx)).child(check))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().min_w_0().truncate().text_sm().child(lines.name))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(muted)
                            .child(lines.place),
                    )
                    .child(div().text_xs().text_color(muted).child(lines.why))
                    .children(lines.pr.map(|t| {
                        let color = match lines.open_pr {
                            true => cx.theme().danger,
                            false => muted,
                        };
                        div().text_xs().text_color(color).child(t)
                    }))
                    .children(
                        (lines.branch.clone()).map(|t| div().text_xs().text_color(muted).child(t)),
                    )
                    .children(
                        lines
                            .lost
                            .map(|t| div().text_xs().text_color(cx.theme().danger).child(t)),
                    ),
            )
            .child(div().flex_none().text_sm().child(lines.size))
    }

    fn kept_el(
        &self,
        c: &v1::CleanupCandidate,
        snap: Option<&v1::ProjectSnapshot>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ws = snap.and_then(|s| s.workspaces.iter().find(|w| w.id == c.workspace_id));
        let name = ws.map_or_else(|| shown(&c.workspace_id), |w| shown(&plan::label(w)));
        let cause = kept_cause(c, ws);
        let id = c.workspace_id.clone();
        let open = format!("cleanup-open-{}", c.workspace_id);
        h_flex()
            .id(SharedString::from(format!(
                "cleanup-kept-{}",
                c.workspace_id
            )))
            .role(Role::ListItem)
            .aria_label(format!("{name}, gardé : {cause}"))
            .gap(scaled(8., cx))
            .py(scaled(2., cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().min_w_0().truncate().text_sm().child(name))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(cause),
                    ),
            )
            .when(ws.is_some(), |el| {
                el.child(
                    Button::new(SharedString::from(open.clone()))
                        .label("Ouvrir l'espace")
                        .xsmall()
                        .debug_selector(move || open)
                        .on_click(cx.listener(move |v, _, window, cx| {
                            v.open_space(id.clone(), window, cx)
                        })),
                )
            })
    }
}

/// Textes d'une ligne à supprimer, échappés et coupés.
pub(crate) struct TargetLines {
    pub(crate) name: String,
    /// « <chemin> · branche <branche> · <projet> » : exactement ce qui part.
    pub(crate) place: String,
    pub(crate) why: String,
    pub(crate) size: String,
    /// Fichiers ignorés qui partiront avec l'espace.
    pub(crate) lost: Option<String>,
    /// Sort de sa branche : supprimée avec lui si elle est fusionnée, hors du journal.
    pub(crate) branch: Option<String>,
    /// Sa PR (ou MR) en cache (J5d) : numéro et état ; ouverte, l'avertissement.
    pub(crate) pr: Option<String>,
    pub(crate) open_pr: bool,
}

pub(crate) fn target_lines(
    c: &v1::CleanupCandidate,
    ws: Option<&v1::Workspace>,
    snap: Option<&v1::ProjectSnapshot>,
    evaluated_at: i64,
) -> TargetLines {
    let name = ws.map_or_else(|| shown(&c.workspace_id), |w| shown(&plan::label(w)));
    let mut place = vec![ws.map_or_else(|| "Chemin inconnu".into(), |w| shown(&w.path))];
    if let Some(w) = ws {
        place.push(match w.branch.as_str() {
            "" => "tête détachée".into(),
            b => format!("branche {}", shown(b)),
        });
    }
    let project = ws.and_then(|w| snap?.projects.iter().find(|p| p.id == w.project_id));
    if let Some(p) = project {
        place.push(shown(&p.name));
    }
    // Une seule source, le plan : taille connue d'une mesure entière, sinon dite inconnue (jamais « 0 o »).
    let size = match c.reclaimable_known {
        true => format_bytes(c.reclaimable_bytes),
        false => "taille inconnue".into(),
    };
    let branch = ws.filter(|w| !w.branch.is_empty()).map(|w| {
        format!(
            "Sa branche {} part avec lui si elle est fusionnée ; « Annuler » ne la rend pas",
            shown(&w.branch)
        )
    });
    // Le démon garde l'espace d'une PR ouverte ; un plan d'avant sa lecture peut encore le proposer.
    let review = ws.and_then(|w| w.review.as_ref());
    let open_pr = review.is_some_and(crate::review::is_open);
    let pr = review.map(|r| {
        let text = crate::review::summary_text(r);
        match open_pr {
            true => format!("{text} : encore ouverte, elle perdrait son espace"),
            false => text,
        }
    });
    TargetLines {
        pr,
        open_pr,
        name,
        place: place.join(" · "),
        why: reason_text(&c.reason, ws, evaluated_at),
        size,
        lost: ignored_text(c).map(|f| format!("Fichiers ignorés supprimés avec lui : {f}")),
        branch,
    }
}

/// Envoie `req` ; un refus se dit en toast.
fn send(req: v1::CleanupRun, cx: &mut App) {
    let Some(conn) = conn(cx) else {
        return;
    };
    let task = call(cx, async move { conn.cleanup_run(req).await });
    cx.spawn(async move |cx| {
        if let Err(e) = task.await {
            let text = crate::sidebar::error_text(&e);
            cx.update(|cx| toast(Notification::warning(text.clone()), &text, cx));
        }
    })
    .detach();
}

fn section(id: &'static str, text: String, cx: &App) -> impl IntoElement {
    div()
        .debug_selector(move || id.into())
        .pt(scaled(8., cx))
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

fn note(id: &'static str, text: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    div()
        .debug_selector(move || id.into())
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

impl Render for CleanupView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = v_flex()
            .id("cleanup-body")
            .gap(scaled(4., cx))
            .max_h(scaled(420., cx))
            .overflow_y_scroll();
        match &self.state {
            State::Running { .. } => {
                return body.child(note("cleanup-running", "Nettoyage en cours…", cx));
            }
            State::Failed(text) => {
                return body.child(note("cleanup-failed", text.clone(), cx));
            }
            State::Done { lines, undo } => {
                let undo = *undo;
                return body
                    .child(section("cleanup-done", "Nettoyage terminé".into(), cx))
                    .child(
                        v_flex()
                            .id("cleanup-outcome")
                            .role(Role::List)
                            .aria_label("Ce qui a été fait")
                            .text_sm()
                            .children(lines.iter().map(|l| div().child(l.clone()))),
                    )
                    // Aucun bouton « Annuler » (B2) ; l'indication, seulement si le démon a journalisé.
                    .when(undo, |b| {
                        b.child(note(
                            "cleanup-undo-hint",
                            "« Annuler la dernière opération git » de l'espace principal rend la dernière branche supprimée, sans son suivi amont.",
                            cx,
                        ))
                    });
            }
            State::Asking => {}
        }
        let snap = Link::global(cx).and_then(|l| l.read(cx).projects.read(cx).snapshot().cloned());
        let plan = self.plan.clone();
        let targets: Vec<_> = proposed(&plan).cloned().collect();
        let kept: Vec<_> = kept(&plan).cloned().collect();
        let mut body = body;
        if targets.is_empty() && plan.branches.is_empty() {
            body = body.child(note(
                "cleanup-nothing",
                "Aucun espace ni branche à supprimer selon les règles.",
                cx,
            ));
        }
        if !targets.is_empty() {
            let rows: Vec<_> = (targets.iter().enumerate())
                .map(|(i, c)| self.target_el(i, c, snap.as_ref(), cx))
                .collect();
            body = body.child(
                v_flex()
                    .id("cleanup-targets")
                    .role(Role::List)
                    .aria_label("Espaces à supprimer")
                    .children(rows),
            );
        }
        if !targets.is_empty() {
            body = body.child(note(
                "cleanup-uncheck-note",
                "Une case décochée écarte l'espace : il n'est plus proposé tant qu'il ne change pas.",
                cx,
            ));
        }
        if plan.items_truncated {
            body = body.child(note(
                "cleanup-items-truncated",
                "Liste coupée : 500 espaces au plus sont évalués",
                cx,
            ));
        }
        if !plan.branches.is_empty() {
            let projects = snap.as_ref().map(|s| &s.projects);
            let rows: Vec<_> = (plan.branches.iter().enumerate())
                .map(|(i, b)| {
                    let project = projects
                        .and_then(|ps| ps.iter().find(|p| p.id == b.project_id))
                        .map_or_else(|| shown(&b.project_id), |p| shown(&p.name));
                    let label = format!("{} ({project})", shown(&b.branch));
                    let on = self.branches.get(i).copied().unwrap_or(false);
                    let check = Self::checkbox(
                        format!("cleanup-branch-{i}"),
                        format!("Supprimer la branche {label}"),
                        on,
                        cx,
                        move |v| &mut v.branches[i],
                    );
                    h_flex()
                        .gap(scaled(8., cx))
                        .py(scaled(2., cx))
                        .child(check)
                        .child(div().min_w_0().truncate().text_sm().child(label))
                })
                .collect();
            body = body
                .child(section(
                    "cleanup-branches",
                    "Branches fusionnées sans espace".into(),
                    cx,
                ))
                .child(
                    v_flex()
                        .id("cleanup-branch-list")
                        .role(Role::List)
                        .aria_label("Branches fusionnées sans espace")
                        .children(rows),
                );
            if plan.branches_truncated {
                body = body.child(note(
                    "cleanup-branches-truncated",
                    "Liste coupée : 1 000 branches au plus sont montrées",
                    cx,
                ));
            }
        }
        if !kept.is_empty() {
            let open = self.kept_open;
            let label = format!("Gardés ({})", kept.len());
            body = body.child(
                Button::new("cleanup-kept-toggle")
                    .label(format!("{} {label}", if open { "▾" } else { "▸" }))
                    .accessibility_label(label)
                    .ghost()
                    .xsmall()
                    .debug_selector(|| "cleanup-kept-toggle".into())
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.kept_open = !v.kept_open;
                        cx.notify();
                    })),
            );
            if open {
                let rows: Vec<_> = (kept.iter())
                    .map(|c| self.kept_el(c, snap.as_ref(), cx))
                    .collect();
                body = body.child(
                    v_flex()
                        .id("cleanup-kept")
                        .role(Role::List)
                        .aria_label("Espaces gardés")
                        .children(rows),
                );
            }
        }
        body.child(note(
            "cleanup-promise",
            "Rien n'est supprimé sans votre confirmation.",
            cx,
        ))
    }
}

/// Ouvre le dialogue sur `plan`.
pub(crate) fn open_cleanup(plan: v1::CleanupPlan, window: &mut Window, cx: &mut App) {
    let later_focus = cx.focus_handle();
    // Relevé des fichiers ignorés incomplet, ou espace absent de l'instantané (nom et chemin inconnus) :
    // décochée d'abord, on la coche en connaissance de cause.
    let snap = Link::global(cx).and_then(|l| l.read(cx).projects.read(cx).snapshot().cloned());
    let known = |ws: &str| {
        snap.as_ref()
            .is_some_and(|s| s.workspaces.iter().any(|w| w.id == ws))
    };
    let rows = proposed(&plan)
        .map(|c| c.ignored_complete && known(&c.workspace_id))
        .collect();
    let branches = vec![true; plan.branches.len()];
    let shown_at = cx.background_executor().now();
    let view = cx.new(|_| CleanupView {
        plan,
        rows,
        branches,
        kept_open: false,
        state: State::Asking,
        later_focus: later_focus.clone(),
        shown_at,
        dialog: None,
        answered: false,
        _events: None,
    });
    #[cfg(test)]
    OPENED.with(|o| o.borrow_mut().push(view.clone()));
    let focus = first_focus(&later_focus);
    let shown = view.clone();
    let id = window.open_dialog(cx, move |dialog, window, cx| {
        focus(window, cx);
        let v = shown.read(cx);
        let (asks, ready) = (v.asks(), v.any_checked());
        let title = v.title();
        let (later, ok, closed) = (shown.clone(), shown.clone(), shown.clone());
        let footer = if asks {
            DialogFooter::new()
                .child(
                    Button::new("cleanup-later")
                        .label("Plus tard")
                        .track_focus(&later_focus)
                        .debug_selector(|| "cleanup-later".into())
                        .on_click(move |_, window, cx| {
                            // `close_dialog` n'appelle pas `on_close`.
                            later.update(cx, |v, cx| v.later(cx));
                            window.close_dialog(cx)
                        }),
                )
                .child(
                    Button::new("cleanup-confirm")
                        .label("Supprimer définitivement")
                        .danger()
                        .disabled(!ready)
                        .debug_selector(|| "cleanup-confirm".into())
                        .on_click(move |_, _, cx| ok.update(cx, |v, cx| v.confirm(cx))),
                )
        } else {
            DialogFooter::new().child(
                Button::new("cleanup-close")
                    .label("Fermer")
                    .track_focus(&later_focus)
                    .debug_selector(|| "cleanup-close".into())
                    .on_click(move |_, window, cx| {
                        later.update(cx, |v, cx| v.later(cx));
                        window.close_dialog(cx)
                    }),
            )
        };
        dialog
            .title(title)
            .keyboard(true)
            .w(scaled(600., cx))
            .child(shown.clone())
            .on_ok(enter_presses_the_button)
            // Échap, ✕ : « Plus tard ».
            .on_close(move |_, _, cx| closed.update(cx, |v, cx| v.later(cx)))
            .footer(footer)
    });
    view.update(cx, |v, _| v.dialog = Some(id));
}

/// « Aperçu du nettoyage » : le plan relu (preuves fraîches), puis le dialogue, même sans plan en attente.
pub(crate) fn preview_now(window: &mut Window, cx: &mut App) {
    let Some(conn) = upkeep_conn(cx) else {
        return;
    };
    let task = call(cx, async move { conn.cleanup_preview(true).await });
    window
        .spawn(cx, async move |cx| {
            let got = task.await;
            cx.update(|window, cx| match got {
                // L'aperçu annonce `UpkeepChanged { cleanup }` : l'ouverture d'elle-même a pu montrer ce
                // plan déjà ; sinon elle ne le remontrera pas.
                // Montré seulement s'il s'ouvre : sinon l'ouverture d'elle-même le montrera.
                Ok(plan) => {
                    if !window.has_active_dialog(cx) {
                        if plan.pending {
                            cx.global_mut::<Watch>().shown = Some(plan.evaluated_at);
                        }
                        open_cleanup(plan, window, cx)
                    }
                }
                Err(e) => {
                    let text = crate::sidebar::error_text(&e);
                    toast(Notification::warning(text.clone()), &text, cx)
                }
            })
            .ok();
        })
        .detach();
}

/// Ouverture d'elle-même : le dernier plan montré (`evaluated_at`) et, tant qu'un autre dialogue est
/// ouvert, l'observation de la racine de sa fenêtre (elle se redessine à la fermeture d'un dialogue).
#[derive(Default)]
struct Watch {
    shown: Option<i64>,
    waiting: Option<Subscription>,
}

impl Global for Watch {}

/// Branche l'ouverture d'elle-même sur la liaison de l'app (une fois, à son installation). Une fenêtre
/// qui s'ouvre relit aussi le plan : à la connexion du lancement, aucune ne l'est encore.
pub(crate) fn watch(link: &Entity<Link>, cx: &mut App) {
    cx.set_global(Watch::default());
    cx.observe_new(|_: &mut crate::shell::Shell, _, cx| check(cx))
        .detach();
    cx.subscribe(link, |_, e: &LinkEvent, cx| match e {
        LinkEvent::Connected { .. } => check(cx),
        LinkEvent::Event(v1::Event {
            kind: Some(v1::event::Kind::UpkeepChanged(u)),
        }) if u.kinds.iter().any(|k| k == "cleanup") => check(cx),
        _ => {}
    })
    .detach();
}

/// Relit le plan en mémoire (`CleanupPreview { refresh: false }`, sans git) et l'offre s'il attend.
fn check(cx: &mut App) {
    let Some(conn) = conn(cx).filter(|c| c.supports(nyris_protocol::CAP_UPKEEP)) else {
        return;
    };
    let task = call(cx, async move { conn.cleanup_preview(false).await });
    cx.spawn(async move |cx| {
        if let Ok(plan) = task.await {
            cx.update(|cx| offer(plan, cx));
        }
    })
    .detach();
}

/// Un plan qui attend, pas encore montré : le dialogue ; si un autre dialogue est ouvert, le plan est
/// relu à sa fermeture (il a pu recevoir sa réponse entre-temps), sans minuterie.
fn offer(plan: v1::CleanupPlan, cx: &mut App) {
    if !plan.pending || cx.global::<Watch>().shown == Some(plan.evaluated_at) {
        return;
    }
    let Some(handle) = Link::global(cx).and_then(|l| l.read(cx).last_full()) else {
        return;
    };
    let at = plan.evaluated_at;
    let opened = handle
        .update(cx, |_, window, cx| {
            if window.has_active_dialog(cx) {
                return false;
            }
            open_cleanup(plan, window, cx);
            true
        })
        .unwrap_or(false);
    if opened {
        let watch = cx.global_mut::<Watch>();
        watch.shown = Some(at);
        watch.waiting = None;
        return;
    }
    // La racine (`gpui_base::Root`) est notifiée par l'état de la fenêtre à chaque dialogue fermé.
    let root = handle.update(cx, |_, window, _| window.root::<Root>().flatten());
    let Some(root) = root.ok().flatten() else {
        return;
    };
    let waiting = cx.observe(&root, move |_, cx| {
        let free = handle.update(cx, |_, window, cx| !window.has_active_dialog(cx));
        if free.unwrap_or(true) {
            cx.global_mut::<Watch>().waiting = None;
            check(cx);
        }
    });
    cx.global_mut::<Watch>().waiting = Some(waiting);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(ws: &str, action: &str) -> v1::CleanupCandidate {
        v1::CleanupCandidate {
            workspace_id: ws.into(),
            action: action.into(),
            reason: "unchanged".into(),
            fingerprint: format!("fp-{ws}"),
            ignored_complete: true,
            ..Default::default()
        }
    }

    /// Relevé des fichiers ignorés interrompu sans rien trouver : dit, jamais tu ; entier et vide : rien.
    #[test]
    fn ignored_incomplete_warns() {
        let mut c = candidate("a", "delete");
        assert_eq!(ignored_text(&c), None);
        c.ignored_complete = false;
        let text = ignored_text(&c).expect("relevé incomplet tu");
        assert!(
            text.contains("relevé incomplet : des fichiers ignorés peuvent être perdus"),
            "{text}"
        );
        let lines = target_lines(&c, None, None, 0);
        assert!(lines.lost.is_some());
    }

    fn branch(name: &str) -> v1::KeptBranch {
        v1::KeptBranch {
            project_id: "p-orca".into(),
            branch: name.into(),
            sha: "a".repeat(40),
            proof: "base".into(),
        }
    }

    fn plan_of(items: Vec<v1::CleanupCandidate>, branches: Vec<v1::KeptBranch>) -> v1::CleanupPlan {
        v1::CleanupPlan {
            items,
            branches,
            evaluated_at: 10 * DAY_MS,
            pending: true,
            ..Default::default()
        }
    }

    #[test]
    fn title_counts() {
        let three = plan_of(
            vec![
                candidate("a", "delete"),
                candidate("b", "delete"),
                candidate("c", "delete"),
                candidate("k", "keep"),
            ],
            vec![branch("x")],
        );
        // Les cases cochées, branches comprises (I2).
        assert_eq!(
            title(&three, &[true, true, true], &[true]),
            "Supprimer 3 espaces et 1 branche ?"
        );
        assert_eq!(
            title(&three, &[true, false, false], &[false]),
            "Supprimer 1 espace ?"
        );
        assert_eq!(
            title(&three, &[false, false, false], &[true]),
            "Supprimer 1 branche ?"
        );
        // Rien de coché : ce que le plan propose.
        assert_eq!(
            title(&three, &[false; 3], &[false]),
            "Supprimer 3 espaces et 1 branche ?"
        );
        let one = plan_of(vec![candidate("a", "delete")], Vec::new());
        assert_eq!(title(&one, &[true], &[]), "Supprimer 1 espace ?");
        let branches = plan_of(vec![candidate("k", "keep")], vec![branch("x"), branch("y")]);
        assert_eq!(
            title(&branches, &[], &[true, true]),
            "Supprimer 2 branches ?"
        );
        let mut dismissed = candidate("d", "delete");
        dismissed.dismissed = true;
        assert_eq!(
            title(&plan_of(vec![dismissed], Vec::new()), &[], &[]),
            "Nettoyage"
        );
    }

    /// Ligne décochée : dans `dismiss`, avec son empreinte ; branche décochée : ni supprimée ni écartée.
    #[test]
    fn request_splits_checked() {
        let plan = plan_of(
            vec![candidate("a", "delete"), candidate("b", "delete")],
            vec![branch("x"), branch("y")],
        );
        let req = request(&plan, &[true, false], &[false, true]);
        let ids = |t: &[v1::CleanupTarget]| -> Vec<(String, String)> {
            t.iter()
                .map(|t| (t.workspace_id.clone(), t.fingerprint.clone()))
                .collect()
        };
        assert_eq!(ids(&req.delete), [("a".into(), "fp-a".into())]);
        assert_eq!(ids(&req.dismiss), [("b".into(), "fp-b".into())]);
        assert_eq!(req.branches, [branch("y")]);
        assert!(!req.later);
    }

    /// Raisons et causes en français ; « depuis N jours » d'après la dernière activité.
    #[test]
    fn reasons_and_causes_in_french() {
        let ws = v1::Workspace {
            last_activity_at: 7 * DAY_MS,
            ..Default::default()
        };
        assert_eq!(
            reason_text("unchanged", Some(&ws), 10 * DAY_MS),
            "Inchangé depuis 3 jours"
        );
        assert_eq!(
            reason_text("inactive", Some(&ws), 8 * DAY_MS),
            "Inactif depuis 1 jour"
        );
        assert_eq!(reason_text("merged", None, 0), "Branche fusionnée");
        let mut c = candidate("a", "keep");
        c.keep_cause = "ignored-files".into();
        c.ignored_paths = vec![".env".into(), "local.json".into()];
        c.ignored_count = 5;
        c.ignored_complete = true;
        assert_eq!(
            cause_text(&c),
            "Fichiers ignorés : .env, local.json et 3 autres"
        );
        c.ignored_complete = false;
        assert!(cause_text(&c).ends_with("(relevé incomplet : il y en a peut-être d'autres)"));
        c.keep_cause = "waiting".into();
        c.waiting_elapsed_days = 3;
        c.waiting_after_days = 5;
        assert_eq!(cause_text(&c), "En attente : 3 jours sur 5 jours");
        for (cause, text) in [
            ("stashed-changes", "Sa branche a une remise (stash)"),
            ("busy", "Occupé : une opération est en cours"),
            (
                "archive-script",
                "Script d'archive non approuvé ou en échec",
            ),
            ("changed", "A changé depuis l'aperçu"),
            (
                "dismissed",
                "Écarté : plus proposé tant qu'il ne change pas",
            ),
            ("git-unknown", "État git inconnu : rien n'a été supprimé"),
        ] {
            c.keep_cause = cause.into();
            assert_eq!(cause_text(&c), text);
        }
    }

    /// Chaque raison et chaque cause que le démon peut rendre (`rules.rs`) a son texte, jamais le repli.
    #[test]
    fn every_daemon_cause_is_french() {
        let rules = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../nyris-daemon/src/upkeep/cleanup/rules.rs"
        ))
        .unwrap();
        let ids = |kind: &str| -> Vec<String> {
            rules
                .lines()
                .map(str::trim)
                .filter(|l| l.starts_with(&format!("{kind}::")) && l.contains("=> \""))
                .filter_map(|l| l.split('"').nth(1).map(str::to_owned))
                .collect()
        };
        let (reasons, causes) = (ids("Reason"), ids("KeepCause"));
        assert!(
            reasons.len() >= 6 && causes.len() >= 24,
            "{reasons:?} {causes:?}"
        );
        for r in reasons {
            assert!(!reason_text(&r, None, 0).starts_with("Règle "), "{r}");
        }
        for k in causes {
            let mut c = candidate("a", "keep");
            c.keep_cause = k.clone();
            assert!(!cause_text(&c).starts_with("Gardé ("), "{k}");
        }
    }

    /// J5d : la PR en cache de l'espace (numéro, état) sur sa ligne ; ouverte, signalée ; gardé pour elle,
    /// « MR » sur GitLab.
    #[test]
    fn cleanup_rows_name_the_review() {
        let mut ws = v1::Workspace {
            id: "a".into(),
            review: Some(v1::ReviewSummary {
                provider: "github".into(),
                number: 412,
                state: "merged".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let c = candidate("a", "delete");
        let l = target_lines(&c, Some(&ws), None, 0);
        assert_eq!(l.pr.as_deref(), Some("PR #412 fusionnée"));
        assert!(!l.open_pr);
        ws.review.as_mut().unwrap().state = "draft".into();
        let l = target_lines(&c, Some(&ws), None, 0);
        assert_eq!(
            l.pr.as_deref(),
            Some("PR #412 brouillon : encore ouverte, elle perdrait son espace")
        );
        assert!(l.open_pr);
        ws.review = None;
        assert_eq!(target_lines(&c, Some(&ws), None, 0).pr, None);
        let mut kept = candidate("a", "keep");
        kept.keep_cause = "open-pr".into();
        assert_eq!(kept_cause(&kept, None), "Une PR ou une MR est ouverte");
        ws.review = Some(v1::ReviewSummary {
            provider: "gitlab".into(),
            number: 45,
            state: "open".into(),
            ..Default::default()
        });
        assert_eq!(kept_cause(&kept, Some(&ws)), "La MR !45 est ouverte");
    }

    /// Nom, chemin, branche et fichiers ignorés viennent du dépôt : échappés, une ligne, coupés.
    #[test]
    fn cleanup_rows_escape_hidden() {
        let ws = v1::Workspace {
            id: "a".into(),
            display_name: "x\u{202e}y".into(),
            path: format!("/r/\u{200b}{}", "p".repeat(300)),
            branch: "fe\nat".into(),
            ..Default::default()
        };
        let mut c = candidate("a", "delete");
        c.ignored_paths = vec![".e\u{202e}nv".into()];
        c.ignored_count = 1;
        c.ignored_complete = true;
        let l = target_lines(&c, Some(&ws), None, 0);
        assert_eq!(l.name, "x\\u{202e}y");
        assert!(l.place.starts_with("/r/\\u{200b}ppp"), "{}", l.place);
        assert!(l.place.contains("…"), "chemin coupé : {}", l.place);
        assert!(l.place.ends_with("branche fe\\u{a}at"), "{}", l.place);
        assert!(!l.place.contains('\n'));
        assert_eq!(
            l.lost.as_deref(),
            Some("Fichiers ignorés supprimés avec lui : .e\\u{202e}nv")
        );
        // Taille inconnue du plan : dite, jamais « 0 o », même si l'instantané a mesuré depuis (I4).
        assert_eq!(l.size, "taille inconnue");
        let measured = v1::Workspace {
            disk_bytes: Some(4 << 20),
            ..ws.clone()
        };
        assert_eq!(
            target_lines(&c, Some(&measured), None, 0).size,
            "taille inconnue"
        );
        c.reclaimable_bytes = 3 << 20;
        c.reclaimable_known = true;
        assert_eq!(target_lines(&c, Some(&ws), None, 0).size, "3 Mo");
        c.reclaimable_bytes = 0;
        assert_eq!(target_lines(&c, None, None, 0).size, "0 o", "0 mesuré");
        // Sa branche part avec lui si elle est fusionnée, hors du journal (I3) ; sans branche, rien.
        let fate = l.branch.expect("sort de la branche dit");
        assert_eq!(
            fate,
            "Sa branche fe\\u{a}at part avec lui si elle est fusionnée ; « Annuler » ne la rend pas"
        );
        assert_eq!(target_lines(&c, None, None, 0).branch, None);
    }

    fn done(ws: &str, outcome: &str, cause: &str) -> v1::CleanupDone {
        v1::CleanupDone {
            workspace_id: ws.into(),
            outcome: outcome.into(),
            keep_cause: cause.into(),
            ..Default::default()
        }
    }

    fn branch_done(name: &str, outcome: &str, journaled: bool) -> v1::CleanupDone {
        v1::CleanupDone {
            project_id: "p-orca".into(),
            branch: name.into(),
            outcome: outcome.into(),
            journaled,
            ..Default::default()
        }
    }

    /// L'issue vient du démon seul (I1) : supprimé (avec sa branche), gardé ou refusé avec sa cause, déjà
    /// parti, inconnu s'il n'en dit rien ; une branche n'est « rendue par Annuler » que journalisée (I3).
    #[test]
    fn outcome_after_run() {
        let sent = v1::CleanupRun {
            delete: vec![
                v1::CleanupTarget {
                    workspace_id: "a".into(),
                    fingerprint: "fp-a".into(),
                },
                v1::CleanupTarget {
                    workspace_id: "b".into(),
                    fingerprint: "fp-b".into(),
                },
            ],
            branches: vec![branch("x"), branch("y")],
            ..Default::default()
        };
        let named = |name: &str, branch: &str| Named {
            name: name.into(),
            branch: branch.into(),
        };
        let names = HashMap::from([("a".to_owned(), named("A", "feat"))]);
        let mut deleted = done("a", "deleted", "");
        deleted.branch_deleted = true;
        let all = [
            deleted,
            done("b", "skipped", "ignored-files"),
            branch_done("x", "deleted", true),
            branch_done("y", "skipped", false),
        ];
        let (lines, undo) = outcome(&sent, &all, &names);
        assert_eq!(
            lines,
            [
                "A : supprimé, avec sa branche feat (« Annuler » ne la rend pas)",
                "b : gardé, fichiers ignorés",
                "Branche x : supprimée",
                "Branche y : non supprimée (elle a changé ou n'a pas pu être relue)",
            ]
        );
        assert!(undo);
        // Rien dit par le démon (lot interrompu, ou un plan vidé ailleurs) : jamais « supprimé ».
        let (lines, undo) = outcome(&sent, &[], &names);
        assert!(
            lines
                .iter()
                .all(|l| l.ends_with("issue inconnue (nettoyage interrompu)")),
            "{lines:?}"
        );
        assert!(!undo);
        let failed = [
            done("a", "failed", "uncommitted-changes"),
            done("b", "gone", ""),
            branch_done("x", "deleted", false),
            branch_done("y", "failed", false),
        ];
        let (lines, undo) = outcome(&sent, &failed, &names);
        assert_eq!(
            lines,
            [
                "A : non supprimé, modifications non commitées",
                "b : déjà parti",
                "Branche x : supprimée, hors du journal (« Annuler » ne la rend pas)",
                "Branche y : non supprimée (git l'a refusé)",
            ]
        );
        assert!(!undo, "rien de journalisé : pas d'indication d'annulation");
        assert_eq!(lower_first("Fichiers .ENV"), "fichiers .ENV");
    }

    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;

    use crate::daemon_link::tests::{Fake, until};
    use crate::windows::tests::{Win, first, frame, launched};

    fn runs(fake: &Fake) -> Vec<v1::CleanupRun> {
        fake.sent(|m| match m {
            Method::CleanupRun(r) => Some(r.clone()),
            _ => None,
        })
    }

    fn opened_count() -> usize {
        OPENED.with(|o| o.borrow().len())
    }

    /// Faux démon (`super::tests::CAPS`) qui rend `plan` à chaque `CleanupPreview`.
    fn fake(cx: &mut TestAppContext, plan: v1::CleanupPlan) -> Fake {
        OPENED.with(|o| o.borrow_mut().clear());
        let fake = Fake::with(cx, &super::super::tests::CAPS, &[], Vec::new());
        *fake.answer.lock().unwrap() = Some(Box::new(move |m| match m {
            Method::CleanupPreview(_) => Some(response::Result::CleanupPlan(plan.clone())),
            Method::CleanupRun(_) => Some(started()),
            _ => None,
        }));
        fake
    }

    fn started() -> response::Result {
        response::Result::CleanupStarted(v1::CleanupStarted {
            batch_id: "lot-1".into(),
        })
    }

    /// Plan en attente : `w2` et `w10` à supprimer, `api-y` gardé.
    fn pending() -> v1::CleanupPlan {
        let mut keep = candidate("api-y", "keep");
        keep.keep_cause = "uncommitted-changes".into();
        plan_of(
            vec![candidate("w2", "delete"), candidate("w10", "delete"), keep],
            vec![branch("fini")],
        )
    }

    /// Fenêtre lancée, le dialogue ouvert de lui-même à la connexion (plan en attente).
    fn launched_with_dialog(cx: &mut TestAppContext, fake: &Fake) -> (Win, Entity<CleanupView>) {
        let link = launched(cx, fake);
        let win = first(cx, &link);
        until(cx, "dialogue ouvert", |cx| {
            frame(cx, win.1);
            opened_count() > 0
        });
        let view = OPENED.with(|o| o.borrow().last().cloned().unwrap());
        (win, view)
    }

    fn click(vcx: &mut VisualTestContext, selector: &'static str) {
        let b = vcx.debug_bounds(selector).expect(selector);
        vcx.simulate_click(b.center(), Modifiers::none());
        vcx.run_until_parked();
    }

    /// `w10` décoché, puis « Supprimer définitivement » : `delete` porte `w2`, `dismiss` porte `w10` et
    /// son empreinte ; la branche cochée part aussi. Le focus d'ouverture est sur « Plus tard ».
    #[gpui::test]
    fn unchecked_rows_dismissed(cx: &mut TestAppContext) {
        let fake = fake(cx, pending());
        let (win, view) = launched_with_dialog(cx, &fake);
        let mut vcx = frame(cx, win.1);
        let later_focused = vcx.update(|window, cx| view.read(cx).later_focus.is_focused(window));
        assert!(later_focused, "focus d'ouverture sur « Plus tard »");
        click(&mut vcx, "cleanup-row-w10");
        assert_eq!(view.read_with(&vcx, |v, _| v.rows.clone()), [true, false]);
        cx.executor().advance_clock(ARMING);
        let mut vcx = frame(cx, win.1);
        click(&mut vcx, "cleanup-confirm");
        until(cx, "lot envoyé", |_| !runs(&fake).is_empty());
        let run = runs(&fake).remove(0);
        let ids = |t: &[v1::CleanupTarget]| -> Vec<(String, String)> {
            t.iter()
                .map(|t| (t.workspace_id.clone(), t.fingerprint.clone()))
                .collect()
        };
        assert_eq!(ids(&run.delete), [("w2".into(), "fp-w2".into())]);
        assert_eq!(ids(&run.dismiss), [("w10".into(), "fp-w10".into())]);
        assert_eq!(run.branches, [branch("fini")]);
        assert!(!run.later);
        let title = view.read_with(cx, |v, _| v.title());
        assert_eq!(title, "Nettoyage en cours");
    }

    /// Une ligne dont le relevé des fichiers ignorés est incomplet part décochée (on peut la cocher).
    #[gpui::test]
    fn incomplete_survey_starts_unchecked(cx: &mut TestAppContext) {
        let mut plan = pending();
        plan.items[1].ignored_complete = false;
        let fake = fake(cx, plan);
        let (_, view) = launched_with_dialog(cx, &fake);
        assert_eq!(view.read_with(cx, |v, _| v.rows.clone()), [true, false]);
        assert_eq!(
            view.read_with(cx, |v, _| v.title()),
            "Supprimer 1 espace et 1 branche ?"
        );
    }

    /// Une cible absente de l'instantané (nom et chemin inconnus) part décochée (I5).
    #[gpui::test]
    fn unknown_workspace_starts_unchecked(cx: &mut TestAppContext) {
        let mut plan = pending();
        plan.items[0].workspace_id = "inconnu".into();
        let fake = fake(cx, plan);
        let (_, view) = launched_with_dialog(cx, &fake);
        assert_eq!(view.read_with(cx, |v, _| v.rows.clone()), [false, true]);
    }

    fn batch_end(id: &str, done: Vec<v1::CleanupDone>) -> LinkEvent {
        LinkEvent::Event(v1::Event {
            kind: Some(v1::event::Kind::UpkeepChanged(v1::UpkeepChanged {
                kinds: vec!["cleanup".into()],
                batch_id: id.into(),
                done,
                ..Default::default()
            })),
        })
    }

    /// Branches seules : la fin d'un autre lot ne conclut pas ; celle de son identifiant donne l'issue que
    /// le démon dit, même arrivée avant la réponse (I1, lot identifié).
    #[gpui::test]
    fn result_matches_batch_id(cx: &mut TestAppContext) {
        // Rien en attente : seul ce dialogue-ci s'ouvre.
        let mut plan = plan_of(Vec::new(), vec![branch("fini")]);
        plan.pending = false;
        let fake = fake(cx, plan.clone());
        let link = launched(cx, &fake);
        let win = first(cx, &link);
        let mut vcx = frame(cx, win.1);
        vcx.update(|window, cx| open_cleanup(plan, window, cx));
        let view = OPENED.with(|o| o.borrow().last().cloned().unwrap());
        // La fin du lot passe avant la réponse : gardée, puis reconnue à l'arrivée de l'identifiant.
        fake.held.lock().unwrap().insert("CleanupRun".into());
        cx.executor().advance_clock(ARMING);
        let mut vcx = frame(cx, win.1);
        click(&mut vcx, "cleanup-confirm");
        until(cx, "lot envoyé", |_| !runs(&fake).is_empty());
        link.update(cx, |_, cx| cx.emit(batch_end("autre", Vec::new())));
        let ended = vec![branch_done("fini", "deleted", true)];
        link.update(cx, |_, cx| cx.emit(batch_end("lot-1", ended)));
        assert_eq!(view.read_with(cx, |v, _| v.title()), "Nettoyage en cours");
        fake.held.lock().unwrap().remove("CleanupRun");
        until(cx, "issue du lot", |cx| {
            view.read_with(cx, |v, _| v.title()) == "Nettoyage terminé"
        });
        let lines = view.read_with(cx, |v, _| match &v.state {
            State::Done { lines, undo } => (lines.clone(), *undo),
            _ => unreachable!(),
        });
        assert_eq!(lines, (vec!["Branche fini : supprimée".to_owned()], true));
    }

    /// Réponse reçue, une fin étrangère (un autre lot, une autre fenêtre) ne conclut pas (I1).
    #[gpui::test]
    fn foreign_batch_end_ignored(cx: &mut TestAppContext) {
        // Rien en attente : seul ce dialogue-ci s'ouvre.
        let mut plan = plan_of(Vec::new(), vec![branch("fini")]);
        plan.pending = false;
        let fake = fake(cx, plan.clone());
        let link = launched(cx, &fake);
        let win = first(cx, &link);
        let mut vcx = frame(cx, win.1);
        vcx.update(|window, cx| open_cleanup(plan, window, cx));
        let view = OPENED.with(|o| o.borrow().last().cloned().unwrap());
        cx.executor().advance_clock(ARMING);
        let mut vcx = frame(cx, win.1);
        click(&mut vcx, "cleanup-confirm");
        until(cx, "réponse reçue", |cx| {
            view.read_with(cx, |v, _| {
                matches!(&v.state, State::Running { batch: Some(_), .. })
            })
        });
        // Un `CleanupPolicySet` d'une autre fenêtre : annonce sans lot, plan vidé.
        let policy = LinkEvent::Event(v1::Event {
            kind: Some(v1::event::Kind::UpkeepChanged(v1::UpkeepChanged {
                kinds: vec!["cleanup".into()],
                ..Default::default()
            })),
        });
        link.update(cx, |_, cx| cx.emit(policy));
        link.update(cx, |_, cx| cx.emit(batch_end("autre", Vec::new())));
        frame(cx, win.1);
        assert_eq!(view.read_with(cx, |v, _| v.title()), "Nettoyage en cours");
    }

    /// Un clic sur « Supprimer définitivement » dès l'ouverture (frappe destinée à autre chose) : rien.
    #[gpui::test]
    fn confirm_waits_for_arming(cx: &mut TestAppContext) {
        let fake = fake(cx, pending());
        let (win, _) = launched_with_dialog(cx, &fake);
        let mut vcx = frame(cx, win.1);
        click(&mut vcx, "cleanup-confirm");
        crate::daemon_link::tests::barrier(cx, &fake.conn);
        assert!(runs(&fake).is_empty());
    }

    /// « Plus tard » : `CleanupRun { later }`, rien d'autre.
    #[gpui::test]
    fn later_sends_later(cx: &mut TestAppContext) {
        let fake = fake(cx, pending());
        let (win, _) = launched_with_dialog(cx, &fake);
        let mut vcx = frame(cx, win.1);
        click(&mut vcx, "cleanup-later");
        until(cx, "réponse envoyée", |_| !runs(&fake).is_empty());
        let run = runs(&fake).remove(0);
        assert!(run.later);
        assert!(run.delete.is_empty() && run.dismiss.is_empty() && run.branches.is_empty());
    }

    /// Échap vaut « Plus tard » ; une seule réponse.
    #[gpui::test]
    fn escape_is_later(cx: &mut TestAppContext) {
        let fake = fake(cx, pending());
        let (win, _) = launched_with_dialog(cx, &fake);
        let mut vcx = frame(cx, win.1);
        vcx.update(|window, _| window.activate_window());
        vcx.simulate_keystrokes("escape");
        cx.executor().advance_clock(Duration::from_secs(1));
        until(cx, "réponse envoyée", |_| !runs(&fake).is_empty());
        crate::daemon_link::tests::barrier(cx, &fake.conn);
        let runs = runs(&fake);
        assert_eq!(runs.len(), 1, "{runs:?}");
        assert!(runs[0].later);
        assert!(!frame(cx, win.1).update(|window, cx| window.has_active_dialog(cx)));
    }

    /// Deux `UpkeepChanged { cleanup }` sur le même plan en attente : un seul dialogue.
    #[gpui::test]
    fn pending_opens_once(cx: &mut TestAppContext) {
        let fake = fake(cx, pending());
        let (win, _) = launched_with_dialog(cx, &fake);
        // Fermé sans réponse (`close_dialog` n'appelle pas `on_close`) : le plan attend toujours, et
        // plus aucun dialogue ne retient le suivant.
        frame(cx, win.1).update(|window, cx| window.close_dialog(cx));
        assert!(runs(&fake).is_empty());
        let link = cx.update(|cx| Link::global(cx)).unwrap();
        let before = fake.asked("CleanupPreview");
        for _ in 0..2 {
            let event = v1::Event {
                kind: Some(v1::event::Kind::UpkeepChanged(v1::UpkeepChanged {
                    kinds: vec!["cleanup".into()],
                    workspace_ids: Vec::new(),
                    ..Default::default()
                })),
            };
            link.update(cx, |_, cx| cx.emit(LinkEvent::Event(event)));
        }
        until(cx, "plans relus", |cx| {
            frame(cx, win.1);
            fake.asked("CleanupPreview") >= before + 2
        });
        frame(cx, win.1);
        assert_eq!(opened_count(), 1);
    }

    /// Un autre dialogue ouvert : le nettoyage attend sa fermeture, puis s'ouvre.
    #[gpui::test]
    fn waits_for_other_dialog(cx: &mut TestAppContext) {
        let mut plan = pending();
        plan.pending = false;
        let fake = fake(cx, plan);
        let link = launched(cx, &fake);
        let win = first(cx, &link);
        let mut vcx = frame(cx, win.1);
        vcx.update(|window, cx| {
            window.open_dialog(cx, |d, _, _| d.title("Autre"));
        });
        *fake.answer.lock().unwrap() = Some(Box::new(|m| match m {
            Method::CleanupPreview(_) => Some(response::Result::CleanupPlan(pending())),
            _ => None,
        }));
        let event = v1::Event {
            kind: Some(v1::event::Kind::UpkeepChanged(v1::UpkeepChanged {
                kinds: vec!["cleanup".into()],
                workspace_ids: Vec::new(),
                ..Default::default()
            })),
        };
        let asked = fake.asked("CleanupPreview");
        link.update(cx, |_, cx| cx.emit(LinkEvent::Event(event)));
        until(cx, "plan relu", |cx| {
            frame(cx, win.1);
            fake.asked("CleanupPreview") > asked
        });
        // Aucune relecture tant que l'autre dialogue reste ouvert : pas de minuterie.
        let read = fake.asked("CleanupPreview");
        cx.executor().advance_clock(Duration::from_secs(10));
        frame(cx, win.1);
        assert_eq!(opened_count(), 0, "pas par-dessus un autre dialogue");
        assert_eq!(fake.asked("CleanupPreview"), read, "relu sans évènement");
        // Sa fermeture suffit, sans avancer l'horloge.
        frame(cx, win.1).update(|window, cx| window.close_dialog(cx));
        until(cx, "ouvert après la fermeture", |cx| {
            frame(cx, win.1);
            opened_count() == 1
        });
    }
}
