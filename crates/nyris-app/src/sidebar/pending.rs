//! Lignes en attente de la barre (J3c) : une par opération de `ProjectSnapshot.operations` en cours
//! ou finie en erreur, en tête de son projet (C26). Une création dont le projet n'a pas d'en-tête
//! déplié (regroupement par statut, projet replié, masqué ou filtré) et un clonage (sans projet)
//! vont en tête de la racine, sous « Hors projet ». Une suppression n'a pas de ligne : elle se lit
//! sur la carte de l'espace (`deletion`, `card_line2`, `buttons_el`).

use gpui::{AnyElement, Context, Div, SharedString, Stateful, Window, div, prelude::*, px};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, v_flex};
use nyris_protocol::v1;

use super::card::Dot;
use super::menu::MenuItem;
use super::plan::{Plan, Row};
use super::view::{SidebarEvent, SidebarView};
use super::{call, new_workspace, project_conn};
use crate::menus::show_toast;
use crate::shell::Shell;

/// Bouton d'une ligne en attente.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Cancel,
    Retry,
    Close,
}

impl Button {
    pub fn label(self) -> &'static str {
        match self {
            Button::Cancel => "Annuler",
            Button::Retry => "Réessayer",
            Button::Close => "Fermer",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Button::Cancel => "cancel",
            Button::Retry => "retry",
            Button::Close => "close",
        }
    }
}

/// Ce qu'un bouton demande au démon.
#[derive(Clone, Debug, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "valeur d'un clic, jamais gardée en nombre"
)]
pub enum PendingAction {
    /// `operation_cancel` : annule l'opération en cours, ou ferme celle en échec.
    Cancel(String),
    /// Relance la création, puis ferme l'ancienne.
    Retry(v1::WorkspaceCreate, String),
    /// Redemande la suppression de l'espace, son état relu et confirmé de nouveau (C26).
    Delete(String),
    /// Bouton sans effet dans cet état (Réessayer sans requête à relancer).
    Nothing,
}

/// Lignes des opérations montrées, dans l'ordre du démon (profondeur 0). Ni suppression (sa carte
/// la montre), ni opération git (`git-*` : le panneau « Modifications » la montre), ni mesure de
/// l'espace disque (`space_scan` : la vue « Espace disque » la montre).
pub fn pending_rows(ops: &[v1::Operation]) -> Vec<Row> {
    ops.iter()
        .filter(|op| op.kind != "delete" && op.kind != "space_scan" && !op.kind.starts_with("git-"))
        .map(|op| Row::Pending {
            op_id: op.op_id.clone(),
            kind: op.kind.clone(),
            project_id: op.project_id.clone(),
            label: super::mask(&op.label),
            phase: op.phase.clone(),
            percent: op.percent,
            error: op.error.clone(),
            depth: 0,
        })
        .collect()
}

/// Pose les lignes en attente dans `plan` (passe après `plan()`, C26).
pub fn insert(plan: &mut Plan, ops: &[v1::Operation]) {
    // À l'envers : chaque ligne posée au même endroit passe devant la suivante du démon.
    for mut row in pending_rows(ops).into_iter().rev() {
        let Row::Pending {
            project_id, depth, ..
        } = &mut row
        else {
            continue;
        };
        let header = format!("project:{project_id}");
        let under = plan
            .rows
            .iter()
            .position(|r| matches!(r, Row::Header { key, collapsed: false, .. } if *key == header));
        let at = match under {
            Some(i) => {
                if let Row::Header { depth: d, .. } = plan.rows[i] {
                    *depth = d + 1;
                }
                i + 1
            }
            None => usize::from(plan.rows.first() == Some(&Row::OutOfProject)),
        };
        plan.rows.insert(at, row);
    }
}

/// Ligne du golden : `PENDING <op> "<libellé>" <phase>[ <n>%][ error=<code>]`.
#[cfg(test)]
pub(crate) fn dump(row: &Row) -> String {
    let Row::Pending {
        op_id,
        label,
        phase,
        percent,
        error,
        ..
    } = row
    else {
        return String::new();
    };
    let mut out = format!("PENDING {op_id} \"{label}\" {phase}");
    if let Some(n) = percent {
        out += &format!(" {n}%");
    }
    if let Some(e) = error {
        out += &format!(" error={}", e.code);
    }
    out
}

/// Bouton d'une ligne en attente cliqué : annuler ou fermer (`operation_cancel`), ou relancer la
/// création (l'espace s'affichera à la fin) puis fermer l'ancienne, une seule fois par ligne. Un
/// refus : un toast.
pub fn run(shell: &Shell, action: PendingAction, window: &mut Window, cx: &mut Context<Shell>) {
    let (retry, old) = match action {
        PendingAction::Nothing => return,
        PendingAction::Delete(id) => {
            return super::delete::delete_workspace(shell, &id, true, window, cx);
        }
        PendingAction::Cancel(id) => (None, id),
        PendingAction::Retry(req, id) => (Some(req), id),
    };
    let Some(conn) = project_conn(shell, cx) else {
        return;
    };
    let projects = shell.projects.clone();
    if retry.is_some() && !projects.update(cx, |m, _| m.ops.retry(&old)) {
        return;
    }
    let from = shell.current_space(cx);
    let relaunched = retry.map(|req| {
        let shell = cx.weak_entity();
        new_workspace::create(shell, conn.clone(), from, req, true, window, cx)
    });
    cx.spawn(async move |_, cx| {
        let mut done = Ok(());
        if let Some(task) = relaunched {
            done = task.await;
            if done.is_err() {
                projects.update(cx, |m, _| m.ops.retry_refused(&old));
            }
        }
        if done.is_ok() {
            done = call(cx, async move { conn.operation_cancel(&old).await }).await;
        }
        if let Err(e) = done {
            cx.update(|cx| {
                show_toast(
                    Notification::error(super::error_text(&e)).title("Opération non changée"),
                    cx,
                )
            });
        }
    })
    .detach();
}

/// Boutons qu'offre `op`, dans l'ordre.
fn buttons(op: &v1::Operation) -> Vec<Button> {
    [Button::Cancel, Button::Retry, Button::Close]
        .into_iter()
        .filter(|b| action(op, *b) != PendingAction::Nothing)
        .collect()
}

/// Suppression de l'espace `id` que montre sa carte : celle en cours, sinon le dernier échec.
pub(crate) fn deletion<'a>(snap: &'a v1::ProjectSnapshot, id: &str) -> Option<&'a v1::Operation> {
    let ops = snap.operations.iter();
    ops.filter(|op| op.kind == "delete" && op.workspace_id == id)
        .max_by_key(|op| op.error.is_none())
}

/// Opération de la ligne `key` : `op:<id>`, ou la suppression montrée par la carte `ws:<id>`.
fn find<'a>(key: &str, snap: Option<&'a v1::ProjectSnapshot>) -> Option<&'a v1::Operation> {
    if let Some(id) = key.strip_prefix("ws:") {
        return deletion(snap?, id);
    }
    let id = key.strip_prefix("op:")?;
    snap?.operations.iter().find(|op| op.op_id == id)
}

/// Entrées du menu de la ligne `key`, le chemin clavier de ses boutons ; vide si elle n'est plus là.
pub(crate) fn menu_items(key: &str, snap: Option<&v1::ProjectSnapshot>) -> Vec<MenuItem> {
    let buttons = find(key, snap).map(buttons).unwrap_or_default();
    buttons.into_iter().map(MenuItem::Pending).collect()
}

/// Ce que demande l'entrée `button` du menu de `key`, l'opération lue à l'instant.
pub(crate) fn menu_action(
    key: &str,
    button: Button,
    snap: Option<&v1::ProjectSnapshot>,
) -> PendingAction {
    find(key, snap).map_or(PendingAction::Nothing, |op| action(op, button))
}

/// Ligne en attente peinte dans `base` (le conteneur commun de la vue) : ◐ (✕ en échec), libellé,
/// phase ou erreur en rouge (entière en infobulle), barre ambre du pourcentage ; « Annuler » en
/// cours, « Réessayer » et « Fermer » en échec, hors de l'ordre de Tab : au clavier, le menu de la
/// ligne.
pub(crate) fn paint(
    base: Stateful<Div>,
    row: &Row,
    snap: &v1::ProjectSnapshot,
    cx: &Context<SidebarView>,
) -> AnyElement {
    let Row::Pending {
        op_id,
        kind,
        label,
        phase,
        percent,
        error,
        ..
    } = row
    else {
        return base.into_any_element();
    };
    let theme = cx.theme();
    let op = snap.operations.iter().find(|o| o.op_id == *op_id);
    let buttons = op.map(|op| buttons_el(op, cx)).unwrap_or_default();
    let (dot, dot_color) = match error {
        Some(_) => (Dot::SetupFailed, theme.danger),
        None => (Dot::SetupRunning, theme.ring),
    };
    let bar = percent.map(|n| {
        div().h(px(2.)).w_full().bg(theme.muted).child(
            div()
                .h_full()
                .w(gpui::relative(n.min(100) as f32 / 100.))
                .bg(theme.ring),
        )
    });
    base.child(
        div()
            .flex_shrink_0()
            .text_xs()
            .text_color(dot_color)
            .child(dot.glyph()),
    )
    .child(
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_0p5()
            .child(div().truncate().child(label.clone()))
            .child(state_line(op_id, kind, phase, error.as_ref(), cx))
            .children(bar),
    )
    .children(buttons)
    .into_any_element()
}

/// Boutons de `op`, hors de l'ordre de Tab (au clavier : le menu de la ligne).
pub(crate) fn buttons_el(
    op: &v1::Operation,
    cx: &Context<SidebarView>,
) -> Vec<gpui_kit::component::button::Button> {
    let button = |which: Button| {
        let action = action(op, which);
        let selector = format!("pending-{}-{}", which.id(), op.op_id);
        gpui_kit::component::button::Button::new(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .label(which.label())
            .ghost()
            .xsmall()
            .tab_stop(false)
            .on_click(cx.listener(move |_, _, _, cx| {
                // Sur une carte : le clic n'active pas l'espace.
                cx.stop_propagation();
                cx.emit(SidebarEvent::Pending(Box::new(action.clone())))
            }))
    };
    buttons(op).into_iter().map(button).collect()
}

/// Seconde ligne d'une opération : sa phase, ou son erreur en rouge (entière en infobulle).
pub(crate) fn state_line(
    op_id: &str,
    kind: &str,
    phase: &str,
    error: Option<&v1::Error>,
    cx: &Context<SidebarView>,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let tip: Option<SharedString> = error.map(|e| error_text(kind, e).into());
    let color = if error.is_some() {
        theme.danger
    } else {
        theme.muted_foreground
    };
    div()
        .id(SharedString::from(format!("pending-line2-{op_id}")))
        .w_full()
        .min_w_0()
        .truncate()
        .text_xs()
        .text_color(color)
        // Une seule ligne : la sortie d'un script en a plusieurs.
        .child(match &tip {
            Some(tip) => tip.replace('\n', " "),
            None => phase.to_owned(),
        })
        .when_some(tip, |line, tip| {
            line.tooltip(move |window, cx| {
                let tip = tip.clone();
                Tooltip::element(move |_, _| {
                    div()
                        .debug_selector(|| "pending-error-tip".into())
                        .max_w(px(480.))
                        .child(tip.clone())
                })
                .build(window, cx)
            })
        })
}

/// Ce que le lecteur d'écran lit de la suppression `op` d'un espace.
pub(crate) fn read_deletion(op: &v1::Operation) -> String {
    match &op.error {
        Some(e) => format!("échec de la suppression : {}", error_text(&op.kind, e)),
        None => format!("suppression : {}", op.phase),
    }
}

/// Ce que le lecteur d'écran lit de la ligne.
pub fn read(row: &Row) -> String {
    let Row::Pending {
        kind,
        label,
        phase,
        percent,
        error,
        ..
    } = row
    else {
        return String::new();
    };
    match (error, percent) {
        (Some(e), _) => format!("{label}, échec : {}", error_text(kind, e)),
        (None, Some(n)) => format!("{label}, {phase}, {n} %"),
        (None, None) => format!("{label}, {phase}"),
    }
}

/// Erreur d'une opération `kind` en français (`op_error_text`).
pub fn error_text(kind: &str, e: &v1::Error) -> String {
    super::op_error_text(kind, &nyris_runtime::client::ClientError::Daemon(e.clone()))
}

pub fn action(op: &v1::Operation, button: Button) -> PendingAction {
    let id = op.op_id.clone();
    if op.kind == "delete" {
        return match (button, &op.error) {
            (Button::Retry, Some(_)) => PendingAction::Delete(op.workspace_id.clone()),
            (Button::Close, Some(_)) => PendingAction::Cancel(id),
            _ => PendingAction::Nothing,
        };
    }
    match (button, &op.error, &op.retry) {
        (Button::Cancel, None, _) | (Button::Close, Some(_), _) => PendingAction::Cancel(id),
        (Button::Retry, Some(_), Some(retry)) => PendingAction::Retry(retry.clone(), id),
        _ => PendingAction::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar::plan::{PlanInput, fixture, golden, plan};
    use crate::sidebar::state::SidebarDoc;

    fn op(id: &str, kind: &str, project: &str, label: &str) -> v1::Operation {
        v1::Operation {
            op_id: id.into(),
            kind: kind.into(),
            project_id: project.into(),
            label: label.into(),
            phase: "Préparation".into(),
            ..Default::default()
        }
    }

    fn failed(e: &str) -> v1::Error {
        v1::Error {
            code: e.into(),
            message: "fatal: bad object".into(),
        }
    }

    /// Une mesure de l'espace disque n'a pas de carte (la vue « Espace disque » la montre), pas plus
    /// qu'une suppression : seule la création donne une ligne.
    #[test]
    fn space_scan_has_no_pending_card() {
        let ops = [
            op("op-s", "space_scan", "", "Mesure de l'espace disque"),
            op("op-d", "delete", "p-orca", "w2"),
            op("op-c", "create", "p-orca", "crabe"),
        ];
        let rows = pending_rows(&ops);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert!(matches!(&rows[0], Row::Pending { op_id, .. } if op_id == "op-c"));
    }

    /// Une création à 40 % dans `api` (projet racine), une en échec dans `orca` (sous le groupe
    /// « Work »), un clonage (sans projet) et une suppression (sans ligne).
    fn ops() -> Vec<v1::Operation> {
        let mut creating = op("op-1", "create", "p-api", "crabe");
        creating.phase = "Création".into();
        creating.percent = Some(40);
        let mut broken = op("op-2", "create", "p-orca", "homard");
        broken.phase = "Création".into();
        broken.error = Some(failed("git_failed"));
        broken.retry = Some(v1::WorkspaceCreate {
            project_id: "p-orca".into(),
            name: "homard".into(),
            ..Default::default()
        });
        let mut clone = op("op-3", "clone", "", "repo");
        clone.phase = "Réception".into();
        clone.percent = Some(12);
        let deleting = op("op-4", "delete", "p-api", "api-y");
        vec![creating, broken, clone, deleting]
    }

    fn planned(ops: Vec<v1::Operation>) -> Plan {
        let mut snapshot = fixture();
        snapshot.operations = ops;
        plan(&PlanInput {
            snapshot: &snapshot,
            state: &SidebarDoc::default().resolve(),
            active: "w2",
            main_terminals: 1,
        })
    }

    #[test]
    fn pending_golden() {
        let dump = planned(ops()).dump();
        if std::env::var("NYRIS_UPDATE_GOLDENS").is_ok_and(|v| v == "1") {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src/sidebar/goldens/pending.txt");
            std::fs::write(path, &dump).unwrap();
            return;
        }
        assert_eq!(golden("pending"), dump);
    }

    /// Clonage échoué en route sur son dossier parent (`invalid_parent`) : la ligne parle du
    /// dossier, pas d'une boucle de groupes ; une autre opération garde le texte des boucles.
    #[test]
    fn clone_failed_on_parent_names_the_folder() {
        let mut clone = op("op-3", "clone", "", "repo");
        clone.error = Some(failed("invalid_parent"));
        let row = pending_rows(&[clone]).remove(0);
        assert_eq!(
            read(&row),
            "repo, échec : Dossier parent invalide ou impossible à créer"
        );
        let e = failed("invalid_parent");
        assert_eq!(
            error_text("create", &e),
            "Parent impossible (boucle, ou espace d'un autre projet)"
        );
    }

    /// Libellé et erreur d'un clonage : jamais le mot de passe de l'URL.
    #[test]
    fn clone_row_hides_the_password() {
        let url = "https://evan:s3cret@h/r";
        let mut clone = op("op", "clone", "", url);
        let label = |op: &v1::Operation| read(&pending_rows(std::slice::from_ref(op))[0]);
        assert_eq!(label(&clone), "https://***@h/r, Préparation");
        clone.error = Some(v1::Error {
            code: "git_failed".into(),
            message: format!("bad {url}"),
        });
        assert!(!label(&clone).contains("s3cret"), "{}", label(&clone));
    }

    /// Les lignes en attente ne comptent ni dans ⌘1–9, ni dans les nombres des en-têtes : le plan
    /// sans elles est le même, lignes en attente ôtées.
    #[test]
    fn pending_rows_change_nothing_else() {
        let with = planned(ops());
        let without = planned(Vec::new());
        assert_eq!(with.workspaces(), without.workspaces());
        let kept: Vec<_> = with
            .rows
            .iter()
            .filter(|r| !matches!(r, Row::Pending { .. }))
            .cloned()
            .collect();
        assert_eq!(kept, without.rows);
        let keys: Vec<_> = with
            .rows
            .iter()
            .filter(|r| matches!(r, Row::Pending { .. }))
            .map(Row::key)
            .collect();
        assert_eq!(keys, ["op:op-3", "op:op-1", "op:op-2"]);
    }

    /// Projet replié : la ligne remonte en tête de la racine plutôt que de disparaître.
    #[test]
    fn collapsed_project_sends_row_to_root() {
        let mut snapshot = fixture();
        snapshot.operations = vec![op("op-1", "create", "p-api", "crabe")];
        let mut state = SidebarDoc::default().resolve();
        state.collapsed.insert("project:p-api".into());
        let p = plan(&PlanInput {
            snapshot: &snapshot,
            state: &state,
            active: "w2",
            main_terminals: 1,
        });
        assert_eq!(p.rows[0], Row::OutOfProject);
        assert_eq!(p.rows[1].key(), "op:op-1");
    }

    /// Les opérations git (`git-*`), en cours ou en échec, ne font aucune ligne : le panneau
    /// « Modifications » les montre ; une création reste.
    #[test]
    fn pending_rows_skip_git_ops() {
        let mut failed_commit = op("op-5", "git-commit", "p-api", "Commit « x »");
        failed_commit.error = Some(failed("hook_failed"));
        let ops = [
            op("op-1", "create", "p-api", "crabe"),
            op("op-2", "git-push", "p-api", "Pousser"),
            failed_commit,
            op("op-6", "git-undo", "p-api", "Annulation"),
        ];
        let rows = pending_rows(&ops);
        let keys: Vec<_> = rows.iter().map(Row::key).collect();
        assert_eq!(keys, ["op:op-1"]);
    }

    #[test]
    fn pending_rows_skip_deletions() {
        let rows = pending_rows(&ops());
        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows[0],
            Row::Pending {
                op_id: "op-1".into(),
                kind: "create".into(),
                project_id: "p-api".into(),
                label: "crabe".into(),
                phase: "Création".into(),
                percent: Some(40),
                error: None,
                depth: 0,
            }
        );
    }

    #[test]
    fn pending_row_actions() {
        let all = ops();
        let (running, broken) = (&all[0], &all[1]);
        assert_eq!(
            action(running, Button::Cancel),
            PendingAction::Cancel("op-1".into())
        );
        assert_eq!(
            action(broken, Button::Retry),
            PendingAction::Retry(broken.retry.clone().unwrap(), "op-2".into())
        );
        assert_eq!(
            action(broken, Button::Close),
            PendingAction::Cancel("op-2".into())
        );
        // En cours : ni Réessayer ni Fermer ; en échec sans requête : rien à relancer.
        assert_eq!(action(running, Button::Retry), PendingAction::Nothing);
        let mut no_retry = broken.clone();
        no_retry.retry = None;
        assert_eq!(action(&no_retry, Button::Retry), PendingAction::Nothing);
    }
}
